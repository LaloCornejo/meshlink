//! Edge controller: capture local input and forward it to a paired neighbor.

use std::collections::HashSet;
use std::io::{BufRead, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use meshlink_clipboard::Content;
use meshlink_crypto::SessionKeys;
use meshlink_input::{EdgeEvent, EdgeSide};
use meshlink_net::controller::{connect_controller, ClientControl};
use meshlink_net::input::InputSealer;
use meshlink_proto::{
    ButtonEvent, ClipboardData, ControlMessage, FileChunk, FileDone, FileOffer, InputKind,
    InputPacket, KeyEvent, LeaseDenied, LeaseGrant, LeaseRelease, LeaseRequest, LeaseRevoke,
    ScrollEvent,
};
use tokio::net::UdpSocket;
use url::Url;

use crate::store::{self, load_or_create_identity, load_target, TargetRecord};
use crate::util::hash_file;

enum EdgeCommand {
    Stop,
    FileSend(String),
}

/// Run an edge session until stopped.
#[allow(
    clippy::too_many_lines,
    reason = "the capture and forwarding state machine is easier to audit in one place"
)]
pub async fn run(side_name: &str, boundary: Option<i32>) -> Result<()> {
    let side = if boundary.is_some() {
        EdgeSide::Right
    } else {
        match side_name {
            "left" => EdgeSide::Left,
            "right" => EdgeSide::Right,
            "top" => EdgeSide::Top,
            "bottom" => EdgeSide::Bottom,
            other => bail!("edge must be left, right, top, or bottom, got {other}"),
        }
    };

    let (mut control, target, keys) = connect().await?;
    println!("edge session with {}", target.name);

    let parsed = Url::parse(&target.url).context("target url")?;
    let host = parsed
        .host_str()
        .ok_or_else(|| anyhow!("target URL has no host"))?
        .to_owned();
    let socket = Arc::new(UdpSocket::bind("0.0.0.0:0").await.context("bind udp")?);
    socket
        .connect((host.as_str(), meshlink_proto::DATA_PORT))
        .await
        .context("connect udp")?;
    let sealer = InputSealer::new(&keys.input_c2s);
    let displays = meshlink_input::displays();
    let display = displays
        .iter()
        .find(|display| display.primary)
        .or_else(|| displays.first())
        .ok_or_else(|| anyhow!("no display"))?
        .clone();
    let width = f64::from(display.width.max(1));
    let height = f64::from(display.height.max(1));

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
    if let Some(boundary) = boundary {
        meshlink_input::start_boundary_capture(boundary, sender)?;
        println!("edge capture active; inner monitor boundary at {boundary}");
    } else {
        meshlink_input::start_edge_capture(side, width, height, sender)?;
        println!(
            "edge capture active; cross the {} edge",
            match side {
                EdgeSide::Left => "left",
                EdgeSide::Right => "right",
                EdgeSide::Top => "top",
                EdgeSide::Bottom => "bottom",
            }
        );
    }

    // The desktop shell sends commands on stdin. "stop" releases held keys
    // and buttons before exit.
    let (command_tx, mut command_rx) = tokio::sync::mpsc::channel::<EdgeCommand>(8);
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines().map_while(Result::ok) {
            let trimmed = line.trim();
            let command = if trimmed == "stop" {
                EdgeCommand::Stop
            } else if let Some(path) = trimmed.strip_prefix("file-send ") {
                EdgeCommand::FileSend(path.to_owned())
            } else {
                continue;
            };
            let stop = matches!(command, EdgeCommand::Stop);
            if command_tx.blocking_send(command).is_err() {
                break;
            }
            if stop {
                break;
            }
        }
    });

    let mut sequence = 0_u32;
    let mut x = 0_u16;
    let mut y = 32_768_u16;
    let mut keys_down: HashSet<u16> = HashSet::new();
    let mut buttons_down: HashSet<u8> = HashSet::new();
    let mut lease_id: u64 = 0;
    let mut owns = false;
    let mut pending_enter: Option<(u16, u16)> = None;
    let mut last_grant = Instant::now();
    let mut renewal = tokio::time::interval(Duration::from_millis(250));
    renewal.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let (mut clipboard_rx, clipboard) = crate::clipboard_sync::spawn();

    loop {
        tokio::select! {
            event = receiver.recv() => {
                let Some(event) = event else { break };
                match event {
                    EdgeEvent::Enter { x: enter_x, y: enter_y } => {
                        x = normalized(enter_x);
                        y = normalized(enter_y);
                        lease_id = u64::from(now_ms());
                        pending_enter = Some((x, y));
                        owns = false;
                        if !store::try_claim_pointer("outbound") {
                            meshlink_input::cancel_edge_capture();
                            println!("pointer stays local: this device is under remote control");
                            continue;
                        }
                        control
                            .send(&ControlMessage::LeaseRequest(LeaseRequest { lease: lease_id }))
                            .await?;
                        println!("edge requested pointer lease");
                    }
                    EdgeEvent::Move { x: next_x, y: next_y } => {
                        x = normalized(next_x);
                        y = normalized(next_y);
                        if owns {
                            send_move(&socket, &sealer, &mut sequence, x, y).await?;
                        }
                    }
                    EdgeEvent::Button { button, down } => {
                        if !owns {
                            continue;
                        }
                        if down {
                            buttons_down.insert(button);
                        } else {
                            buttons_down.remove(&button);
                        }
                        control
                            .send(&ControlMessage::Button(ButtonEvent {
                                button,
                                down,
                                display: 0,
                                x,
                                y,
                            }))
                            .await?;
                    }
                    EdgeEvent::Scroll { dx, dy } => {
                        if !owns {
                            continue;
                        }
                        control
                            .send(&ControlMessage::Scroll(ScrollEvent {
                                display: 0,
                                dx: i32::try_from(dx).unwrap_or(0),
                                dy: i32::try_from(dy).unwrap_or(0),
                            }))
                            .await?;
                    }
                    EdgeEvent::Key { usage, down } => {
                        if !owns {
                            continue;
                        }
                        if down {
                            keys_down.insert(usage);
                        } else {
                            keys_down.remove(&usage);
                        }
                        control
                            .send(&ControlMessage::Key(KeyEvent {
                                usage,
                                modifiers: 0,
                                down,
                            }))
                            .await?;
                    }
                    EdgeEvent::Exit | EdgeEvent::ReleaseAll => {
                        if owns {
                            release(
                                &mut control,
                                &mut keys_down,
                                &mut buttons_down,
                                x,
                                y,
                            )
                            .await?;
                            control
                                .send(&ControlMessage::LeaseRelease(LeaseRelease {
                                    lease: lease_id,
                                }))
                                .await?;
                            owns = false;
                            pending_enter = None;
                        }
                        store::release_pointer("outbound");
                    }
                }
            }
            message = control.recv() => {
                match message {
                    Ok(ControlMessage::LeaseGrant(LeaseGrant { lease, .. })) if lease == lease_id => {
                        if !store::try_claim_pointer("outbound") {
                            control
                                .send(&ControlMessage::LeaseRelease(LeaseRelease { lease }))
                                .await?;
                            owns = false;
                            pending_enter = None;
                            meshlink_input::cancel_edge_capture();
                            println!("pointer stays local: this device is under remote control");
                            continue;
                        }
                        owns = true;
                        last_grant = Instant::now();
                        if let Some((enter_x, enter_y)) = pending_enter.take() {
                            send_move(&socket, &sealer, &mut sequence, enter_x, enter_y).await?;
                        }
                        println!("edge owns the pointer");
                    }
                    Ok(ControlMessage::LeaseDenied(LeaseDenied { lease, reason, .. })) if lease == lease_id => {
                        owns = false;
                        pending_enter = None;
                        store::release_pointer("outbound");
                        meshlink_input::cancel_edge_capture();
                        println!("edge lease denied: {reason}");
                    }
                    Ok(ControlMessage::LeaseRevoke(LeaseRevoke { lease, reason })) if lease == lease_id => {
                        owns = false;
                        pending_enter = None;
                        keys_down.clear();
                        buttons_down.clear();
                        store::release_pointer("outbound");
                        meshlink_input::cancel_edge_capture();
                        println!("edge lease revoked: {reason}");
                    }
                    Ok(ControlMessage::ClipboardData(data)) => {
                        let bytes = STANDARD.decode(&data.data).context("clipboard base64")?;
                        let content = if data.kind == "png" {
                            Content::Png(bytes)
                        } else {
                            Content::Text(String::from_utf8(bytes)?)
                        };
                        let kind = content.kind();
                        clipboard.write_remote(content).await?;
                        println!("clipboard received ({kind})");
                    }
                    Ok(ControlMessage::Error(error)) => {
                        eprintln!("target error: {} {}", error.code, error.message);
                        if error.code == "clipboard" {
                            println!("clipboard error: {}", error.message);
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        println!("edge control closed: {error}");
                        break;
                    }
                }
            }
            _ = renewal.tick() => {
                if owns {
                    if last_grant.elapsed() > Duration::from_millis(1_500) {
                        owns = false;
                        keys_down.clear();
                        buttons_down.clear();
                        store::release_pointer("outbound");
                        meshlink_input::cancel_edge_capture();
                        println!("edge lease expired");
                    } else {
                        control
                            .send(&ControlMessage::LeaseRequest(LeaseRequest { lease: lease_id }))
                            .await?;
                    }
                }
            }
            content = clipboard_rx.recv() => {
                if let Some(content) = content {
                    let data = STANDARD.encode(content.bytes());
                    control
                        .send(&ControlMessage::ClipboardData(ClipboardData {
                            kind: content.kind().to_owned(),
                            data,
                        }))
                        .await?;
                    println!("clipboard sent");
                }
            }
            _ = tokio::signal::ctrl_c() => {
                println!("edge stopped");
                break;
            }
            command = command_rx.recv() => {
                match command {
                    Some(EdgeCommand::Stop) | None => {
                        println!("edge stopped");
                        break;
                    }
                    Some(EdgeCommand::FileSend(path)) => {
                        match send_file(&mut control, Path::new(&path)).await {
                            Ok(()) => {}
                            Err(error) => println!("file error: {error:#}"),
                        }
                    }
                }
            }
        }
    }

    if owns {
        release(&mut control, &mut keys_down, &mut buttons_down, x, y).await?;
        control
            .send(&ControlMessage::LeaseRelease(LeaseRelease {
                lease: lease_id,
            }))
            .await?;
    }
    Ok(())
}

async fn send_file(control: &mut ClientControl, path: &Path) -> Result<()> {
    let path = path.to_path_buf();
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file")
        .to_owned();
    let hash_path = path.clone();
    let (size, digest) = tokio::task::spawn_blocking(move || hash_file(&hash_path)).await??;
    let transfer_id = u64::from(now_ms());
    control
        .send(&ControlMessage::FileOffer(FileOffer {
            transfer_id,
            name: name.clone(),
            size,
            sha256: digest.clone(),
        }))
        .await?;
    let offset = loop {
        match control.recv().await? {
            ControlMessage::FileAccept(accept) if accept.transfer_id == transfer_id => {
                break accept.offset;
            }
            ControlMessage::Error(error) => {
                bail!("file offer: {} {}", error.code, error.message);
            }
            _ => {}
        }
    };
    let mut file = std::fs::File::open(&path).context("open file")?;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset))?;
    }
    let mut buffer = vec![0_u8; 262_144];
    let mut sent = offset;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        control
            .send(&ControlMessage::FileChunk(FileChunk {
                transfer_id,
                offset: sent,
                data: STANDARD.encode(&buffer[..read]),
            }))
            .await?;
        sent += u64::try_from(read).unwrap_or(u64::MAX);
        println!("file {name} {}%", sent.saturating_mul(100) / size.max(1));
    }
    control
        .send(&ControlMessage::FileDone(FileDone {
            transfer_id,
            sha256: digest,
        }))
        .await?;
    loop {
        match control.recv().await? {
            ControlMessage::FileDone(done) if done.transfer_id == transfer_id => {
                println!("file sent: {name}");
                break;
            }
            ControlMessage::Error(error) => {
                bail!("file send: {} {}", error.code, error.message);
            }
            _ => {}
        }
    }
    Ok(())
}

async fn send_move(
    socket: &UdpSocket,
    sealer: &InputSealer,
    sequence: &mut u32,
    x: u16,
    y: u16,
) -> Result<()> {
    *sequence = sequence.wrapping_add(1);
    let packet = InputPacket {
        kind: InputKind::Move,
        sequence: *sequence,
        timestamp_ms: now_ms(),
        display: 0,
        flags: 0,
        x,
        y,
        aux: 0,
    };
    let blob = sealer.seal(&packet)?;
    socket.send(&blob).await.context("send pointer")?;
    Ok(())
}

async fn release(
    control: &mut ClientControl,
    keys: &mut HashSet<u16>,
    buttons: &mut HashSet<u8>,
    x: u16,
    y: u16,
) -> Result<()> {
    for usage in keys.drain() {
        control
            .send(&ControlMessage::Key(KeyEvent {
                usage,
                modifiers: 0,
                down: false,
            }))
            .await?;
    }
    for button in buttons.drain() {
        control
            .send(&ControlMessage::Button(ButtonEvent {
                button,
                down: false,
                display: 0,
                x,
                y,
            }))
            .await?;
    }
    Ok(())
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a clamped unit interval maps exactly onto the u16 input range"
)]
fn normalized(value: f64) -> u16 {
    (value.clamp(0.0, 1.0) * 65_535.0) as u16
}

fn now_ms() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u32::try_from(duration.as_millis()).unwrap_or(0)
        })
}

/// Connect and authenticate as a controller.
async fn connect() -> Result<(ClientControl, TargetRecord, SessionKeys)> {
    let identity = load_or_create_identity()?;
    let target = load_target()?;
    let (control, keys) = connect_controller(
        &identity,
        &target.device_id,
        &target.signing,
        &target.url,
        "PC edge",
    )
    .await?;
    Ok((control, target, keys))
}
