//! First-pair server: QR code, signed transcript, six-digit SAS.
//!
//! M1a stops after the pair completes. Session encryption and leases arrive with
//! the control loop in M1b and M2.

use std::net::{IpAddr, UdpSocket};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use meshlink_crypto::{derive_session, pair_transcript, Ephemeral, Identity, PublicIdentity};
use meshlink_proto::{
    ControlMessage, ErrorMsg, HelloOk, PairBegin, PairCommit, PairingCode, PROTOCOL_VERSION,
};
use qrcode::render::unicode::Dense1x2;
use qrcode::QrCode;
use tokio::net::{TcpListener, TcpStream};

use crate::rate_limit::RateLimiter;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

use crate::store::{now_secs, PeerStore, StoredPeer};

/// Run the pairing loop until the process is stopped.
pub async fn run(
    name: String,
    port: u16,
    target_port: u16,
    host: Option<String>,
    yes: bool,
) -> Result<()> {
    let identity = crate::store::load_or_create_identity()?;
    let mut peers = PeerStore::load()?;
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());

    let host = host
        .or_else(primary_ipv4)
        .unwrap_or_else(|| "127.0.0.1".to_owned());

    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind tcp {port}"))?;

    println!("meshlink target");
    println!("  device:      {name} ({device_id})");
    println!("  listen:      0.0.0.0:{port}");
    println!("  address:     {host}:{port}");
    println!("  known peers: {}", peers.peers.len());

    let mut nonce = new_nonce();
    print_code(&public, &host, port, target_port, nonce)?;

    let mut limiter = RateLimiter::new(
        5,
        Duration::from_secs(60),
        Duration::from_secs(2),
        Duration::from_secs(300),
    );
    loop {
        let (tcp, addr) = listener.accept().await.context("accept")?;
        let ip = addr.ip();
        if let Some(wait) = limiter.retry_after(ip) {
            println!(
                "\nconnection from {addr} rate limited for {}s",
                wait.as_secs().max(1)
            );
            drop(tcp);
            continue;
        }
        println!("\nconnection from {addr}");
        match handle(tcp, &name, &device_id, &identity, nonce, yes).await {
            Ok(Some(peer)) => {
                limiter.success(ip);
                println!("paired with {} ({})", peer.name, peer.device_id);
                peers.upsert(peer);
                peers.save()?;
                nonce = new_nonce();
                print_code(&public, &host, port, target_port, nonce)?;
            }
            Ok(None) => limiter.success(ip),
            Err(error) => {
                let block = limiter.failure(ip);
                if block.is_zero() {
                    println!("pairing failed: {error:#}");
                } else {
                    println!(
                        "pairing failed: {error:#}; backing off {}s",
                        block.as_secs().max(1)
                    );
                }
            }
        }
    }
}

fn print_code(
    public: &PublicIdentity,
    host: &str,
    port: u16,
    target_port: u16,
    nonce: [u8; 6],
) -> Result<()> {
    let code = PairingCode::new(public.fingerprint(), nonce, 0b11);
    let encoded = URL_SAFE_NO_PAD.encode(code.encode());
    let link = format!("meshlink://pair?v=1&h={host}&p={port}&tp={target_port}&d={encoded}");
    println!("\n  fingerprint: {}", hex::encode(public.fingerprint()));
    println!("  link:        {link}\n");
    let qr = QrCode::new(link.as_bytes()).context("build qr")?;
    println!(
        "{}",
        qr.render::<Dense1x2>()
            .dark_color(Dense1x2::Light)
            .light_color(Dense1x2::Dark)
            .build()
    );
    println!("  waiting for a controller...");
    Ok(())
}

#[allow(clippy::too_many_lines)]
async fn handle(
    tcp: TcpStream,
    name: &str,
    device_id: &str,
    identity: &Identity,
    nonce: [u8; 6],
    yes: bool,
) -> Result<Option<StoredPeer>> {
    let ws = tokio_tungstenite::accept_async(tcp)
        .await
        .context("websocket handshake")?;
    let (mut sink, mut source) = ws.split();

    let ControlMessage::Hello(hello) = read(&mut source, Duration::from_secs(20)).await? else {
        bail!("expected hello");
    };
    if hello.proto != PROTOCOL_VERSION {
        send_error(&mut sink, "version", "unsupported protocol").await;
        bail!("controller speaks protocol {}", hello.proto);
    }
    let identity_b64 = hello
        .identity
        .as_deref()
        .ok_or_else(|| anyhow!("hello without identity"))?;
    let controller = decode_public(identity_b64)?;
    let controller_id = hex::encode(controller.fingerprint());
    if hello.device_id != controller_id {
        send_error(&mut sink, "auth", "device id does not match identity").await;
        bail!("controller device id does not match its identity key");
    }

    let target = identity.public();
    let target_public = STANDARD.encode(target.to_bytes());
    send(
        &mut sink,
        &ControlMessage::HelloOk(HelloOk {
            proto: PROTOCOL_VERSION,
            device_id: device_id.to_owned(),
            name: name.to_owned(),
            capabilities: 0b11,
            identity: target_public.clone(),
        }),
    )
    .await?;

    let ephemeral = Ephemeral::generate();
    let target_ephemeral = ephemeral.public();
    send(
        &mut sink,
        &ControlMessage::PairBegin(PairBegin {
            device_id: device_id.to_owned(),
            identity: target_public,
            ephemeral: STANDARD.encode(target_ephemeral),
            nonce: STANDARD.encode(nonce),
        }),
    )
    .await?;

    let ControlMessage::PairProof(proof) = read(&mut source, Duration::from_secs(30)).await? else {
        send_error(&mut sink, "pairing", "expected pair proof").await;
        bail!("expected pair proof");
    };

    let controller_ephemeral = decode_key(&proof.ephemeral)?;
    let signature = decode_signature(&proof.signature)?;
    let transcript = pair_transcript(
        &controller_id,
        device_id,
        &nonce,
        &controller.signing,
        &target.signing,
        &controller_ephemeral,
        &target_ephemeral,
    );

    if !controller.verify(&transcript, &signature) {
        send_error(&mut sink, "auth", "bad signature").await;
        bail!("controller signature is invalid");
    }

    let shared = ephemeral.agree(&controller_ephemeral);
    let session = derive_session(&shared, &transcript);

    println!("\n  SAS: {}  (compare with the controller)\n", session.sas);
    if !yes {
        println!("  Press Enter to accept this controller...");
        tokio::task::spawn_blocking(|| {
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
        })
        .await?;
    }

    let ControlMessage::PairCommit(commit) = read(&mut source, Duration::from_secs(120)).await?
    else {
        send_error(&mut sink, "pairing", "expected commit").await;
        bail!("expected pair commit");
    };
    if commit.sas != session.sas {
        send_error(&mut sink, "pairing", "sas mismatch").await;
        bail!("SAS mismatch");
    }

    send(
        &mut sink,
        &ControlMessage::PairCommit(PairCommit {
            sas: session.sas.clone(),
        }),
    )
    .await?;
    let _ = sink.send(Message::Close(None)).await;

    Ok(Some(StoredPeer {
        device_id: controller_id,
        name: hello.name,
        signing: STANDARD.encode(controller.signing),
        agreement: STANDARD.encode(controller.agreement),
        paired_at: now_secs(),
    }))
}

async fn read<S>(source: &mut S, timeout: Duration) -> Result<ControlMessage>
where
    S: futures_util::Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let frame = tokio::time::timeout(timeout, source.next())
        .await
        .map_err(|_| anyhow!("timed out waiting for a frame"))?
        .ok_or_else(|| anyhow!("connection closed"))??;
    match frame {
        Message::Text(text) => Ok(ControlMessage::from_json(&text)?),
        Message::Binary(bytes) => Ok(ControlMessage::from_json(std::str::from_utf8(&bytes)?)?),
        other => bail!("unexpected frame: {other:?}"),
    }
}

async fn send(
    sink: &mut futures_util::stream::SplitSink<WebSocketStream<TcpStream>, Message>,
    message: &ControlMessage,
) -> Result<()> {
    let json = message.to_json()?;
    sink.send(Message::Text(json.into()))
        .await
        .context("send frame")
}

async fn send_error(
    sink: &mut futures_util::stream::SplitSink<WebSocketStream<TcpStream>, Message>,
    code: &str,
    message: &str,
) {
    let _ = send(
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

fn decode_key(value: &str) -> Result<[u8; 32]> {
    STANDARD
        .decode(value)
        .context("key base64")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("key must be 32 bytes"))
}

fn decode_signature(value: &str) -> Result<[u8; 64]> {
    STANDARD
        .decode(value)
        .context("signature base64")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("signature must be 64 bytes"))
}

fn new_nonce() -> [u8; 6] {
    let seed = Identity::random_seed();
    seed[..6].try_into().expect("6 bytes")
}

fn primary_ipv4() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(address) if !address.is_loopback() => Some(address.to_string()),
        _ => None,
    }
}
