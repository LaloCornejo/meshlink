//! Long-lived target: advertise, authenticate paired controllers, keep sessions.
//!
//! Input injection arrives in M2. M1b proves the authenticated, sealed channel
//! and the keepalive.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use futures_util::StreamExt;
use meshlink_crypto::{auth_transcript, derive_session, Ephemeral, Identity, PublicIdentity};
use meshlink_input::{accessibility_trusted, Injector};
use meshlink_net::input::InputOpener;
use meshlink_net::media::MediaSealer;
use meshlink_net::session::{recv_plain, send_plain, Role, SealedControl};
use meshlink_proto::{
    AuthChallenge, AuthOk, ClipboardData, ControlMessage, DisplayList, ErrorMsg, FileAccept,
    FileDone, HelloOk, InputKind, LeaseDenied, LeaseGrant, MediaHeader, Pong, MAX_MEDIA_FRAGMENT,
    MEDIA_FLAG_LAST, PROTOCOL_VERSION,
};
use sha2::{Digest, Sha256};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

use crate::rate_limit::RateLimiter;

use crate::store::{self, PeerStore, StoredPeer};

/// How long a controller keeps the pointer without renewing.
const LEASE_TTL: Duration = Duration::from_secs(2);

struct LeaseOwner {
    lease: u64,
    peer: String,
    expires: Instant,
}

enum LeaseDecision {
    Granted,
    Denied(String),
}

struct RevokedLease {
    peer: String,
    lease: u64,
    until: Instant,
}

#[derive(Default)]
struct LeaseArbiter {
    owner: Option<LeaseOwner>,
    revoked: Option<RevokedLease>,
}

impl LeaseArbiter {
    fn request(&mut self, peer: &str, lease: u64) -> LeaseDecision {
        let now = Instant::now();
        if let Some(revoked) = &self.revoked {
            if revoked.until > now && revoked.peer == peer && revoked.lease == lease {
                return LeaseDecision::Denied(peer.to_owned());
            }
            if revoked.until <= now {
                self.revoked = None;
            }
        }
        if let Some(owner) = &self.owner {
            if owner.expires > now && owner.peer != peer {
                return LeaseDecision::Denied(owner.peer.clone());
            }
        }
        self.owner = Some(LeaseOwner {
            lease,
            peer: peer.to_owned(),
            expires: now + LEASE_TTL,
        });
        LeaseDecision::Granted
    }

    fn is_owner(&mut self, peer: &str) -> bool {
        if self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.expires <= Instant::now())
        {
            self.owner = None;
        }
        self.owner.as_ref().is_some_and(|owner| owner.peer == peer)
    }

    fn release(&mut self, peer: &str, lease: u64) -> bool {
        if self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.peer == peer && owner.lease == lease)
        {
            self.owner = None;
            return true;
        }
        false
    }

    fn release_peer(&mut self, peer: &str) -> bool {
        if self.owner.as_ref().is_some_and(|owner| owner.peer == peer) {
            self.owner = None;
            return true;
        }
        false
    }

    fn revoke(&mut self) -> Option<LeaseOwner> {
        let owner = self.owner.take()?;
        self.revoked = Some(RevokedLease {
            peer: owner.peer.clone(),
            lease: owner.lease,
            until: Instant::now() + Duration::from_secs(2),
        });
        Some(owner)
    }

    fn expire(&mut self) -> Option<LeaseOwner> {
        if self
            .owner
            .as_ref()
            .is_some_and(|owner| owner.expires <= Instant::now())
        {
            self.owner.take()
        } else {
            None
        }
    }
}

struct ActiveInput {
    opener: InputOpener,
    peer: String,
    lease: u64,
}

/// Run until stopped.
#[allow(
    clippy::too_many_lines,
    reason = "the target owns the listener, UDP input, lease watcher, and sessions"
)]
pub async fn run(name: String, port: u16) -> Result<()> {
    let identity = Arc::new(store::load_or_create_identity()?);
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());
    let injector = Arc::new(Injector::new());
    let lease = Arc::new(Mutex::new(LeaseArbiter::default()));
    let active_input: Arc<Mutex<Option<ActiveInput>>> = Arc::new(Mutex::new(None));
    let _advertisement = meshlink_net::advertise(&name, port, 0b11)?;
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind tcp {port}"))?;

    let udp = Arc::new(
        UdpSocket::bind(("0.0.0.0", meshlink_proto::DATA_PORT))
            .await
            .with_context(|| format!("bind udp {}", meshlink_proto::DATA_PORT))?,
    );
    let last_source: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
    let udp_active = Arc::clone(&active_input);
    let udp_injector = Arc::clone(&injector);
    let udp_socket = Arc::clone(&udp);
    let udp_source = Arc::clone(&last_source);
    tokio::spawn(async move {
        if let Err(error) = udp_loop(udp_socket, udp_active, udp_injector, udp_source).await {
            eprintln!("UDP input stopped: {error:#}");
        }
    });

    let home_lease = Arc::clone(&lease);
    let home_input = Arc::clone(&active_input);
    let home_injector = Arc::clone(&injector);
    tokio::spawn(async move {
        let mut latch = false;
        let mut tick = tokio::time::interval(Duration::from_millis(80));
        loop {
            tick.tick().await;
            let expired = home_lease.lock().expect("lease").expire();
            if expired.is_some() {
                *home_input.lock().expect("active input") = None;
                home_injector.release_all();
                crate::store::release_pointer("inbound");
                println!("input lease expired");
            }
            let down = meshlink_input::home_shortcut_pressed();
            if down && !latch {
                let revoked = home_lease.lock().expect("lease").revoke();
                if revoked.is_some() {
                    *home_input.lock().expect("active input") = None;
                    home_injector.release_all();
                    crate::store::release_pointer("inbound");
                    meshlink_input::warp_cursor_home();
                    println!("home: input lease revoked");
                }
            }
            latch = down;
        }
    });

    println!("meshlink target");
    println!("  device:      {name} ({device_id})");
    println!(
        "  listen:      0.0.0.0:{port} + udp {}",
        meshlink_proto::DATA_PORT
    );
    println!("  displays:    {}", meshlink_input::displays().len());
    if accessibility_trusted() {
        println!("  accessibility: granted");
    } else {
        println!("  accessibility: MISSING");
        println!("  add this binary in System Settings > Privacy & Security > Accessibility");
    }
    if meshlink_capture::screen_recording_trusted() {
        println!("  screen:        granted");
    } else {
        println!("  screen:        MISSING Screen Recording permission");
    }
    println!("  pairing:     run `meshlinkd pair` to add a controller");

    let limiter = Arc::new(Mutex::new(RateLimiter::new(
        8,
        Duration::from_secs(10),
        Duration::from_secs(5),
        Duration::from_secs(300),
    )));
    loop {
        let (tcp, addr) = listener.accept().await.context("accept")?;
        let ip = addr.ip();
        let retry = limiter
            .lock()
            .map(|mut guard| guard.retry_after(ip))
            .ok()
            .flatten();
        if let Some(wait) = retry {
            println!("session from {addr} rate limited for {}s", wait.as_secs().max(1));
            drop(tcp);
            continue;
        }
        let identity = Arc::clone(&identity);
        let device_id = device_id.clone();
        let session_name = name.clone();
        let session_injector = Arc::clone(&injector);
        let session_lease = Arc::clone(&lease);
        let session_input = Arc::clone(&active_input);
        let session_udp = Arc::clone(&udp);
        let session_source = Arc::clone(&last_source);
        let session_limiter = Arc::clone(&limiter);
        tokio::spawn(async move {
            match handle(
                tcp,
                &session_name,
                &device_id,
                &identity,
                &session_injector,
                &session_lease,
                &session_input,
                session_udp,
                session_source,
            )
            .await
            {
                Ok(()) => {
                    if let Ok(mut guard) = session_limiter.lock() {
                        guard.success(ip);
                    }
                    println!("session from {addr} closed");
                }
                Err(error) => {
                    let block = session_limiter
                        .lock()
                        .map(|mut guard| guard.failure(ip))
                        .unwrap_or(Duration::ZERO);
                    if block.is_zero() {
                        println!("session from {addr} rejected: {error:#}");
                    } else {
                        println!(
                            "session from {addr} rejected: {error:#}; backing off {}s",
                            block.as_secs().max(1)
                        );
                    }
                }
            }
        });
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
async fn handle(
    tcp: TcpStream,
    name: &str,
    device_id: &str,
    identity: &Identity,
    injector: &Injector,
    lease: &Mutex<LeaseArbiter>,
    active_input: &Mutex<Option<ActiveInput>>,
    udp: Arc<UdpSocket>,
    last_source: Arc<Mutex<Option<SocketAddr>>>,
) -> Result<()> {
    let ws = tokio_tungstenite::accept_async(tcp)
        .await
        .context("websocket handshake")?;
    let (mut sink, mut source) = ws.split();

    let ControlMessage::Hello(hello) = recv_plain(&mut source, Duration::from_secs(15)).await?
    else {
        bail!("expected hello");
    };
    if hello.proto != PROTOCOL_VERSION {
        send_error(&mut sink, "version", "unsupported protocol").await;
        bail!("controller speaks protocol {}", hello.proto);
    }

    let peers = PeerStore::load()?;
    let peer = peers
        .peers
        .iter()
        .find(|known| known.device_id == hello.device_id)
        .cloned()
        .ok_or_else(|| anyhow!("controller {} is not paired", hello.device_id))?;

    let controller = decode_public(
        hello
            .identity
            .as_deref()
            .ok_or_else(|| anyhow!("hello without identity"))?,
    )?;
    if controller.signing != decode_fixed::<32>(&peer.signing)? {
        send_error(&mut sink, "auth", "identity does not match the paired key").await;
        bail!("identity does not match the stored peer");
    }

    let target = identity.public();
    send_plain(
        &mut sink,
        &ControlMessage::HelloOk(HelloOk {
            proto: PROTOCOL_VERSION,
            device_id: device_id.to_owned(),
            name: name.to_owned(),
            capabilities: 0b11,
            identity: STANDARD.encode(target.to_bytes()),
        }),
    )
    .await?;

    let nonce = Identity::random_seed();
    let ephemeral = Ephemeral::generate();
    let target_ephemeral = ephemeral.public();
    send_plain(
        &mut sink,
        &ControlMessage::AuthChallenge(AuthChallenge {
            nonce: STANDARD.encode(nonce),
            ephemeral: STANDARD.encode(target_ephemeral),
        }),
    )
    .await?;

    let ControlMessage::AuthResponse(response) =
        recv_plain(&mut source, Duration::from_secs(30)).await?
    else {
        send_error(&mut sink, "auth", "expected auth response").await;
        bail!("expected auth response");
    };
    if response.device_id != peer.device_id {
        send_error(&mut sink, "auth", "device id mismatch").await;
        bail!("device id mismatch");
    }

    let controller_ephemeral = decode_fixed::<32>(&response.ephemeral)?;
    let signature = decode_fixed::<64>(&response.signature)?;
    let transcript = auth_transcript(
        &peer.device_id,
        device_id,
        &nonce,
        &controller_ephemeral,
        &target_ephemeral,
    );
    if !controller.verify(&transcript, &signature) {
        send_error(&mut sink, "auth", "bad signature").await;
        bail!("controller signature is invalid");
    }

    let shared = ephemeral.agree(&controller_ephemeral);
    let session = derive_session(&shared, &transcript);
    send_plain(
        &mut sink,
        &ControlMessage::AuthOk(AuthOk {
            device_id: device_id.to_owned(),
        }),
    )
    .await?;

    println!("authenticated {} ({})", peer.name, peer.device_id);
    let result = serve(
        &mut sink,
        &mut source,
        &session,
        &peer,
        injector,
        lease,
        active_input,
        &udp,
        &last_source,
    )
    .await;
    let was_owner = lease.lock().expect("lease").release_peer(&peer.device_id);
    if was_owner {
        crate::store::release_pointer("inbound");
    }
    let mut input = active_input.lock().expect("active input");
    if input
        .as_ref()
        .is_some_and(|active| active.peer == peer.device_id)
    {
        *input = None;
        drop(input);
        println!("input channel cleared");
    }
    result
}

async fn udp_loop(
    socket: Arc<UdpSocket>,
    active: Arc<Mutex<Option<ActiveInput>>>,
    injector: Arc<Injector>,
    last_source: Arc<Mutex<Option<SocketAddr>>>,
) -> Result<()> {
    let mut buffer = [0_u8; 64];
    let mut moves = 0_u64;
    loop {
        let (len, from) = socket.recv_from(&mut buffer).await.context("recv udp")?;
        let packet = {
            let mut guard = active.lock().expect("active input");
            guard
                .as_mut()
                .and_then(|active| active.opener.open(&buffer[..len]).ok())
        };
        if let Some(packet) = packet {
            *last_source.lock().expect("last source") = Some(from);
            if packet.kind == InputKind::Move {
                injector.move_pointer(u32::from(packet.display), packet.x, packet.y);
                moves += 1;
                if moves % 24 == 0 {
                    println!("{moves} pointer samples applied");
                }
            }
        }
    }
}

#[allow(
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "the target session state machine keeps its channels explicit"
)]
async fn serve<Si, St>(
    sink: &mut Si,
    source: &mut St,
    session: &meshlink_crypto::SessionKeys,
    peer: &StoredPeer,
    injector: &Injector,
    lease: &Mutex<LeaseArbiter>,
    active_input: &Mutex<Option<ActiveInput>>,
    udp: &Arc<UdpSocket>,
    last_source: &Arc<Mutex<Option<SocketAddr>>>,
) -> Result<()>
where
    Si: futures_util::Sink<tokio_tungstenite::tungstenite::Message> + Unpin,
    Si::Error: std::error::Error + Send + Sync + 'static,
    St: futures_util::Stream<
            Item = Result<
                tokio_tungstenite::tungstenite::Message,
                tokio_tungstenite::tungstenite::Error,
            >,
        > + Unpin,
{
    let (mut clipboard_rx, clipboard) = crate::clipboard_sync::spawn();
    let mut control = SealedControl::new(sink, source, session, Role::Target);
    let mut events = 0_u64;
    let mut transfers: HashMap<u64, Transfer> = HashMap::new();
    let mut video_stop: Option<Arc<AtomicBool>> = None;
    loop {
        tokio::select! {
            message = control.recv() => {
        let owned = lease.lock().expect("lease").is_owner(&peer.device_id);
        match message {
            Ok(ControlMessage::Ping(ping)) => {
                control
                    .send(&ControlMessage::Pong(Pong { ts_ms: ping.ts_ms }))
                    .await?;
            }
            Ok(ControlMessage::DisplayListRequest) => {
                control
                    .send(&ControlMessage::DisplayList(DisplayList {
                        displays: meshlink_input::displays(),
                    }))
                    .await?;
            }
            Ok(ControlMessage::LayoutRequest) => {
                control
                    .send(&ControlMessage::Layout(crate::store::load_shared_layout()))
                    .await?;
            }
            Ok(ControlMessage::Layout(layout)) => match crate::store::save_shared_layout(&layout) {
                Ok(true) => println!("layout updated"),
                Ok(false) => {}
                Err(error) => eprintln!("layout: {error}"),
            },
            Ok(ControlMessage::LeaseRequest(request)) => {
                let decision = lease
                    .lock()
                    .expect("lease")
                    .request(&peer.device_id, request.lease);
                match decision {
                    LeaseDecision::Granted => {
                        if !crate::store::try_claim_pointer("inbound") {
                            lease
                                .lock()
                                .expect("lease")
                                .release(&peer.device_id, request.lease);
                            control
                                .send(&ControlMessage::LeaseDenied(LeaseDenied {
                                    lease: request.lease,
                                    owner: "local".into(),
                                    reason: "this device is controlling the other side".into(),
                                }))
                                .await?;
                            continue;
                        }
                        let fresh = {
                            let mut input = active_input.lock().expect("active input");
                            let current = input.as_ref().is_some_and(|active| {
                                active.peer == peer.device_id && active.lease == request.lease
                            });
                            if !current {
                                *input = Some(ActiveInput {
                                    opener: InputOpener::new(&session.input_c2s),
                                    peer: peer.device_id.clone(),
                                    lease: request.lease,
                                });
                            }
                            !current
                        };
                        control
                            .send(&ControlMessage::LeaseGrant(LeaseGrant {
                                lease: request.lease,
                                owner: peer.device_id.clone(),
                                ttl_ms: 2_000,
                            }))
                            .await?;
                        if fresh {
                            println!("input channel active");
                        }
                    }
                    LeaseDecision::Denied(holder) => {
                        control
                            .send(&ControlMessage::LeaseDenied(LeaseDenied {
                                lease: request.lease,
                                owner: holder,
                                reason: "another controller owns the pointer".into(),
                            }))
                            .await?;
                    }
                }
            }
            Ok(ControlMessage::LeaseRelease(release)) => {
                let released = lease
                    .lock()
                    .expect("lease")
                    .release(&peer.device_id, release.lease);
                if released {
                    crate::store::release_pointer("inbound");
                }
                let mut input = active_input.lock().expect("active input");
                if input.as_ref().is_some_and(|active| {
                    active.peer == peer.device_id && active.lease == release.lease
                }) {
                    *input = None;
                    drop(input);
                    println!("input lease released");
                }
            }
            Ok(ControlMessage::Key(key)) if owned => {
                injector.key(&key);
                events = count(events, peer);
            }
            Ok(ControlMessage::Button(button)) if owned => {
                injector.button(&button);
                events = count(events, peer);
            }
            Ok(ControlMessage::Scroll(scroll)) if owned => {
                injector.scroll(&scroll);
                events = count(events, peer);
            }
            Ok(ControlMessage::Text(text)) if owned => {
                injector.text(&text);
                events = count(events, peer);
            }
            Ok(
                ControlMessage::Key(_)
                | ControlMessage::Button(_)
                | ControlMessage::Scroll(_)
                | ControlMessage::Text(_)
                | ControlMessage::Error(_),
            ) => {}
            Ok(ControlMessage::ClipboardRequest(request)) => {
                let wanted = request.kind.clone();
                let content = tokio::task::spawn_blocking(meshlink_clipboard::read).await??;
                match content {
                    Some(content) if wanted == "any" || wanted == content.kind() => {
                        control
                            .send(&ControlMessage::ClipboardData(ClipboardData {
                                kind: content.kind().to_owned(),
                                data: STANDARD.encode(content.bytes()),
                            }))
                            .await?;
                    }
                    _ => {
                        control
                            .send(&ControlMessage::Error(ErrorMsg {
                                code: "clipboard".into(),
                                message: "clipboard is empty or has another kind".into(),
                            }))
                            .await?;
                    }
                }
            }
            Ok(ControlMessage::ClipboardData(data)) => {
                let bytes = STANDARD.decode(&data.data).context("clipboard base64")?;
                let content = if data.kind == "png" {
                    meshlink_clipboard::Content::Png(bytes)
                } else {
                    meshlink_clipboard::Content::Text(String::from_utf8(bytes)?)
                };
                let kind = content.kind();
                match clipboard.write_remote(content).await {
                    Ok(()) => println!("clipboard updated from {} ({kind})", peer.name),
                    Err(error) => println!("clipboard write failed: {error:#}"),
                }
            }
            Ok(ControlMessage::FileOffer(offer)) => {
                let directory = downloads_dir().join("meshlink");
                let parts = directory.join(".parts");
                std::fs::create_dir_all(&parts)?;
                let part_path = parts.join(format!("{}.part", offer.sha256));
                let mut offset = std::fs::metadata(&part_path)
                    .map(|meta| meta.len())
                    .unwrap_or(0);
                if offset > offer.size {
                    let _ = std::fs::remove_file(&part_path);
                    offset = 0;
                }
                let mut file = std::fs::OpenOptions::new()
                    .create(true)
                    .truncate(false)
                    .write(true)
                    .open(&part_path)?;
                file.seek(SeekFrom::Start(offset))?;
                let final_path = unique_path(directory.join(safe_name(&offer.name)));
                transfers.insert(
                    offer.transfer_id,
                    Transfer {
                        file,
                        path: final_path.clone(),
                        part_path: part_path.clone(),
                        received: offset,
                    },
                );
                println!(
                    "receiving {} ({} bytes) into {} at {offset}",
                    offer.name,
                    offer.size,
                    final_path.display()
                );
                control
                    .send(&ControlMessage::FileAccept(FileAccept {
                        transfer_id: offer.transfer_id,
                        offset,
                    }))
                    .await?;
            }
            Ok(ControlMessage::FileChunk(chunk)) => {
                let Some(transfer) = transfers.get_mut(&chunk.transfer_id) else {
                    continue;
                };
                if chunk.offset != transfer.received {
                    transfer.file.seek(SeekFrom::Start(chunk.offset))?;
                    transfer.received = chunk.offset;
                }
                let bytes = STANDARD.decode(&chunk.data).context("chunk base64")?;
                transfer.file.write_all(&bytes)?;
                transfer.received += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            }
            Ok(ControlMessage::FileDone(done)) => {
                let Some(mut transfer) = transfers.remove(&done.transfer_id) else {
                    continue;
                };
                transfer.file.flush()?;
                drop(transfer.file);
                let digest = hash_path(&transfer.part_path)?;
                if digest == done.sha256 {
                    let final_path = unique_path(transfer.path);
                    std::fs::rename(&transfer.part_path, &final_path)?;
                    println!("file saved: {}", final_path.display());
                    control
                        .send(&ControlMessage::FileDone(FileDone {
                            transfer_id: done.transfer_id,
                            sha256: digest,
                        }))
                        .await?;
                } else {
                    let _ = std::fs::remove_file(&transfer.part_path);
                    control
                        .send(&ControlMessage::Error(ErrorMsg {
                            code: "file".into(),
                            message: "checksum mismatch".into(),
                        }))
                        .await?;
                }
            }
            Ok(ControlMessage::VideoStart(video)) => {
                if meshlink_capture::screen_recording_trusted() {
                    if let Some(flag) = video_stop.take() {
                        flag.store(true, Ordering::Relaxed);
                    }
                    let stop = Arc::new(AtomicBool::new(false));
                    video_stop = Some(Arc::clone(&stop));
                    let socket = Arc::clone(udp);
                    let source = Arc::clone(last_source);
                    let key = session.media_s2c;
                    let fps = video.fps.clamp(1, 30);
                    let quality = video.quality.clamp(10, 90);
                    let display = video.display;
                    println!(
                        "video started at {fps} fps, quality {quality}, display {display}, codec {}",
                        video.codec
                    );
                    if video.codec.eq_ignore_ascii_case("h264") {
                        tokio::spawn(h264_loop(socket, source, key, fps, quality, stop));
                    } else {
                        tokio::spawn(video_loop(
                            socket, source, key, fps, quality, display, stop,
                        ));
                    }
                } else {
                    meshlink_capture::request_screen_recording();
                    control
                        .send(&ControlMessage::Error(ErrorMsg {
                            code: "permission".into(),
                            message: "Screen Recording permission is required".into(),
                        }))
                        .await?;
                }
            }
            Ok(ControlMessage::VideoStop(_)) => {
                if let Some(flag) = video_stop.take() {
                    flag.store(true, Ordering::Relaxed);
                }
                println!("video stopped");
            }
            Ok(other) => println!("unhandled message: {other:?}"),
            Err(error) => {
                if let Some(flag) = video_stop.take() {
                    flag.store(true, Ordering::Relaxed);
                }
                println!("session with {} ended: {error}", peer.name);
                return Ok(());
            }
        }
            }
            content = clipboard_rx.recv() => {
                if let Some(content) = content {
                    control
                        .send(&ControlMessage::ClipboardData(ClipboardData {
                            kind: content.kind().to_owned(),
                            data: STANDARD.encode(content.bytes()),
                        }))
                        .await?;
                }
            }
        }
    }
}

#[allow(clippy::cast_possible_truncation)]
async fn h264_loop(
    socket: Arc<UdpSocket>,
    last_source: Arc<Mutex<Option<SocketAddr>>>,
    key: [u8; 32],
    fps: u8,
    quality: u8,
    stop: Arc<AtomicBool>,
) {
    let bitrate = u32::from(quality) * 60;
    let (mut child, stdout) = match meshlink_capture::start_h264(fps, bitrate) {
        Ok(pair) => pair,
        Err(error) => {
            println!("cannot start h264: {error:#}");
            return;
        }
    };

    let (sender, mut receiver) = tokio::sync::mpsc::channel::<Vec<u8>>(16);
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut buffer = vec![0_u8; 8192];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(count) => {
                    if sender.blocking_send(buffer[..count].to_vec()).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let sealer = MediaSealer::new(&key);
    let mut sequence = 1_u32;
    loop {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match tokio::time::timeout(Duration::from_millis(200), receiver.recv()).await {
            Ok(Some(chunk)) => {
                let address = *last_source.lock().expect("last source");
                if let Some(address) = address {
                    let timestamp = now_ms_u32();
                    let mut offset = 0_usize;
                    while offset < chunk.len() {
                        let end = (offset + MAX_MEDIA_FRAGMENT).min(chunk.len());
                        let last = end == chunk.len();
                        let header = MediaHeader {
                            kind: 1,
                            flags: if last { MEDIA_FLAG_LAST } else { 0 },
                            sequence,
                            timestamp_ms: timestamp,
                            length: u16::try_from(end - offset).expect("fragment length"),
                        };
                        if let Ok(datagram) = sealer.seal(&header, &chunk[offset..end]) {
                            let _ = socket.send_to(&datagram, address).await;
                        }
                        sequence = sequence.wrapping_add(1);
                        if sequence == 0 {
                            sequence = 1;
                        }
                        offset = end;
                    }
                }
            }
            Ok(None) => break,
            Err(_) => {}
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    println!("h264 stopped");
}

#[allow(clippy::cast_possible_truncation)]
async fn video_loop(
    socket: Arc<UdpSocket>,
    last_source: Arc<Mutex<Option<SocketAddr>>>,
    key: [u8; 32],
    fps: u8,
    quality: u8,
    display: u8,
    stop: Arc<AtomicBool>,
) {
    let sealer = MediaSealer::new(&key);
    let interval = Duration::from_millis(1000 / u64::from(fps));
    let mut sequence = 1_u32;
    let mut frames = 0_u64;

    while !stop.load(Ordering::Relaxed) {
        let started = Instant::now();
        let address = *last_source.lock().expect("last source");
        if let Some(address) = address {
            let frame = tokio::task::spawn_blocking(move || {
                meshlink_capture::capture_jpeg(display, quality)
            })
            .await;
            match frame {
                Ok(Ok((_width, _height, jpeg))) => {
                    let timestamp = now_ms_u32();
                    let mut offset = 0_usize;
                    while offset < jpeg.len() {
                        let end = (offset + MAX_MEDIA_FRAGMENT).min(jpeg.len());
                        let last = end == jpeg.len();
                        let header = MediaHeader {
                            kind: 0,
                            flags: if last { MEDIA_FLAG_LAST } else { 0 },
                            sequence,
                            timestamp_ms: timestamp,
                            length: u16::try_from(end - offset).expect("fragment length"),
                        };
                        if let Ok(datagram) = sealer.seal(&header, &jpeg[offset..end]) {
                            let _ = socket.send_to(&datagram, address).await;
                        }
                        sequence = sequence.wrapping_add(1);
                        if sequence == 0 {
                            sequence = 1;
                        }
                        offset = end;
                    }
                    frames += 1;
                    if frames % 30 == 0 {
                        println!("{frames} video frames sent");
                    }
                }
                Ok(Err(error)) => {
                    println!("capture failed: {error:#}");
                    stop.store(true, Ordering::Relaxed);
                }
                Err(_) => {}
            }
        }
        let elapsed = started.elapsed();
        if elapsed < interval {
            tokio::time::sleep(interval.saturating_sub(elapsed)).await;
        }
    }
}

fn now_ms_u32() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u32::try_from(duration.as_millis() & u128::from(u32::MAX)).unwrap_or(0))
        .unwrap_or(0)
}

struct Transfer {
    file: File,
    path: PathBuf,
    part_path: PathBuf,
    received: u64,
}

fn hash_path(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 65_536];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn unique_path(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("file");
    let extension = path.extension().and_then(|value| value.to_str());
    for index in 1..10_000 {
        let name = match extension {
            Some(extension) => format!("{stem}-{index}.{extension}"),
            None => format!("{stem}-{index}"),
        };
        let candidate = path.with_file_name(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    path
}

fn downloads_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|dirs| dirs.download_dir().map(Path::to_path_buf))
        .unwrap_or_else(std::env::temp_dir)
}

fn safe_name(name: &str) -> String {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("file")
        .replace("..", "_");
    if base.is_empty() {
        "file".to_owned()
    } else {
        base
    }
}

fn count(events: u64, peer: &StoredPeer) -> u64 {
    let next = events + 1;
    if next % 120 == 0 {
        println!("{next} input events from {}", peer.name);
    }
    next
}

async fn send_error<Si>(sink: &mut Si, code: &str, message: &str)
where
    Si: futures_util::Sink<tokio_tungstenite::tungstenite::Message> + Unpin,
    Si::Error: std::error::Error + Send + Sync + 'static,
{
    let _ = send_plain(
        sink,
        &ControlMessage::Error(ErrorMsg {
            code: code.to_owned(),
            message: message.to_owned(),
        }),
    )
    .await;
}

fn decode_public(value: &str) -> Result<PublicIdentity> {
    let bytes = STANDARD.decode(value).context("identity base64")?;
    PublicIdentity::from_bytes(&bytes).map_err(|error| anyhow!(error))
}

fn decode_fixed<const N: usize>(value: &str) -> Result<[u8; N]> {
    STANDARD
        .decode(value)
        .context("base64")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("expected {N} bytes"))
}

#[cfg(test)]
mod tests {
    use super::{LeaseArbiter, LeaseDecision};

    #[test]
    fn first_controller_gets_the_lease() {
        let mut lease = LeaseArbiter::default();
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Granted));
        assert!(lease.is_owner("mac"));
    }

    #[test]
    fn a_second_controller_is_denied_until_release() {
        let mut lease = LeaseArbiter::default();
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Granted));
        assert!(matches!(
            lease.request("pc", 2),
            LeaseDecision::Denied(holder) if holder == "mac"
        ));
        assert!(!lease.is_owner("pc"));
        lease.release("mac", 1);
        assert!(matches!(lease.request("pc", 2), LeaseDecision::Granted));
        assert!(lease.is_owner("pc"));
    }

    #[test]
    fn renewals_keep_the_same_owner() {
        let mut lease = LeaseArbiter::default();
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Granted));
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Granted));
        assert!(lease.is_owner("mac"));
    }

    #[test]
    fn revoke_clears_the_owner_and_blocks_the_old_lease() {
        let mut lease = LeaseArbiter::default();
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Granted));
        let revoked = lease.revoke().expect("owner");
        assert_eq!(revoked.peer, "mac");
        assert!(!lease.is_owner("mac"));
        assert!(matches!(lease.request("mac", 1), LeaseDecision::Denied(_)));
        assert!(matches!(lease.request("mac", 2), LeaseDecision::Granted));
    }
}
