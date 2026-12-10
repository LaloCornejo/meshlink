//! Long-lived target: advertise, authenticate paired controllers, keep sessions.
//!
//! Input injection arrives in M2. M1b proves the authenticated, sealed channel
//! and the keepalive.

use std::collections::HashMap;
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use futures_util::StreamExt;
use meshlink_crypto::{auth_transcript, derive_session, Ephemeral, Identity, PublicIdentity};
use meshlink_input::{accessibility_trusted, Injector};
use meshlink_net::input::InputOpener;
use meshlink_net::session::{recv_plain, send_plain, Role, SealedControl};
use meshlink_proto::{
    AuthChallenge, AuthOk, ClipboardData, ControlMessage, ErrorMsg, FileAccept, FileDone, HelloOk,
    InputKind, LeaseGrant, Pong, PROTOCOL_VERSION,
};
use sha2::{Digest, Sha256};
use tokio::net::{TcpListener, TcpStream, UdpSocket};

use crate::store::{self, PeerStore, StoredPeer};

/// Run until stopped.
pub async fn run(name: String, port: u16) -> Result<()> {
    let identity = Arc::new(store::load_or_create_identity()?);
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());
    let injector = Arc::new(Injector::new());
    let active_input: Arc<Mutex<Option<InputOpener>>> = Arc::new(Mutex::new(None));
    let _advertisement = meshlink_net::advertise(&name, port, 0b11)?;
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind tcp {port}"))?;

    let udp_active = Arc::clone(&active_input);
    let udp_injector = Arc::clone(&injector);
    tokio::spawn(async move {
        if let Err(error) = udp_loop(udp_active, udp_injector).await {
            eprintln!("UDP input stopped: {error:#}");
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
    println!("  pairing:     run `meshlinkd pair` to add a controller");

    loop {
        let (tcp, addr) = listener.accept().await.context("accept")?;
        let identity = Arc::clone(&identity);
        let device_id = device_id.clone();
        let session_name = name.clone();
        let session_injector = Arc::clone(&injector);
        let session_input = Arc::clone(&active_input);
        tokio::spawn(async move {
            match handle(
                tcp,
                &session_name,
                &device_id,
                &identity,
                &session_injector,
                &session_input,
            )
            .await
            {
                Ok(()) => println!("session from {addr} closed"),
                Err(error) => println!("session from {addr} rejected: {error:#}"),
            }
        });
    }
}

async fn handle(
    tcp: TcpStream,
    name: &str,
    device_id: &str,
    identity: &Identity,
    injector: &Injector,
    active_input: &Mutex<Option<InputOpener>>,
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
    *active_input.lock().expect("active input") = Some(InputOpener::new(&session.input_c2s));
    println!("input channel active");
    let result = serve(&mut sink, &mut source, &session, &peer, injector).await;
    *active_input.lock().expect("active input") = None;
    println!("input channel cleared");
    result
}

async fn udp_loop(active: Arc<Mutex<Option<InputOpener>>>, injector: Arc<Injector>) -> Result<()> {
    let socket = UdpSocket::bind(("0.0.0.0", meshlink_proto::DATA_PORT))
        .await
        .with_context(|| format!("bind udp {}", meshlink_proto::DATA_PORT))?;
    let mut buffer = [0_u8; 64];
    let mut moves = 0_u64;
    loop {
        let (len, _) = socket.recv_from(&mut buffer).await.context("recv udp")?;
        let packet = {
            let mut guard = active.lock().expect("active input");
            guard
                .as_mut()
                .and_then(|opener| opener.open(&buffer[..len]).ok())
        };
        if let Some(packet) = packet {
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

#[allow(clippy::too_many_lines)]
async fn serve<Si, St>(
    sink: &mut Si,
    source: &mut St,
    session: &meshlink_crypto::SessionKeys,
    peer: &StoredPeer,
    injector: &Injector,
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
    let mut control = SealedControl::new(sink, source, session, Role::Target);
    let mut events = 0_u64;
    let mut transfers: HashMap<u64, Transfer> = HashMap::new();
    loop {
        match control.recv().await {
            Ok(ControlMessage::Ping(ping)) => {
                control
                    .send(&ControlMessage::Pong(Pong { ts_ms: ping.ts_ms }))
                    .await?;
            }
            Ok(ControlMessage::LeaseRequest(request)) => {
                control
                    .send(&ControlMessage::LeaseGrant(LeaseGrant {
                        lease: request.lease,
                        owner: peer.device_id.clone(),
                        ttl_ms: 2_000,
                    }))
                    .await?;
            }
            Ok(ControlMessage::Key(key)) => {
                injector.key(&key);
                events = count(events, peer);
            }
            Ok(ControlMessage::Button(button)) => {
                injector.button(&button);
                events = count(events, peer);
            }
            Ok(ControlMessage::Scroll(scroll)) => {
                injector.scroll(&scroll);
                events = count(events, peer);
            }
            Ok(ControlMessage::Text(text)) => {
                injector.text(&text);
                events = count(events, peer);
            }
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
                match tokio::task::spawn_blocking(move || meshlink_clipboard::write(&content))
                    .await?
                {
                    Ok(()) => println!("clipboard updated from {} ({kind})", peer.name),
                    Err(error) => println!("clipboard write failed: {error:#}"),
                }
            }
            Ok(ControlMessage::FileOffer(offer)) => {
                let directory = downloads_dir().join("meshlink");
                std::fs::create_dir_all(&directory)?;
                let path = directory.join(safe_name(&offer.name));
                let file = File::create(&path)?;
                transfers.insert(
                    offer.transfer_id,
                    Transfer {
                        file,
                        hasher: Sha256::new(),
                        path: path.clone(),
                        received: 0,
                    },
                );
                println!(
                    "receiving {} ({} bytes) into {}",
                    offer.name,
                    offer.size,
                    path.display()
                );
                control
                    .send(&ControlMessage::FileAccept(FileAccept {
                        transfer_id: offer.transfer_id,
                        offset: 0,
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
                transfer.hasher.update(&bytes);
                transfer.received += u64::try_from(bytes.len()).unwrap_or(u64::MAX);
            }
            Ok(ControlMessage::FileDone(done)) => {
                let Some(mut transfer) = transfers.remove(&done.transfer_id) else {
                    continue;
                };
                transfer.file.flush()?;
                drop(transfer.file);
                let digest = hex::encode(transfer.hasher.finalize());
                if digest == done.sha256 {
                    println!("file saved: {}", transfer.path.display());
                    control
                        .send(&ControlMessage::FileDone(FileDone {
                            transfer_id: done.transfer_id,
                            sha256: digest,
                        }))
                        .await?;
                } else {
                    let _ = std::fs::remove_file(&transfer.path);
                    control
                        .send(&ControlMessage::Error(ErrorMsg {
                            code: "file".into(),
                            message: "checksum mismatch".into(),
                        }))
                        .await?;
                }
            }
            Ok(ControlMessage::LeaseRelease(_) | ControlMessage::Error(_)) => {}
            Ok(other) => println!("unhandled message: {other:?}"),
            Err(error) => {
                println!("session with {} ended: {error}", peer.name);
                return Ok(());
            }
        }
    }
}

struct Transfer {
    file: File,
    hasher: Sha256,
    path: PathBuf,
    received: u64,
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
