//! Long-lived target: advertise, authenticate paired controllers, keep sessions.
//!
//! Input injection arrives in M2. M1b proves the authenticated, sealed channel
//! and the keepalive.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use futures_util::StreamExt;
use meshlink_crypto::{auth_transcript, derive_session, Ephemeral, Identity, PublicIdentity};
use meshlink_net::session::{recv_plain, send_plain, Role, SealedControl};
use meshlink_proto::{
    AuthChallenge, AuthOk, ControlMessage, ErrorMsg, HelloOk, LeaseGrant, Pong, PROTOCOL_VERSION,
};
use tokio::net::{TcpListener, TcpStream};

use crate::store::{self, PeerStore, StoredPeer};

/// Run until stopped.
pub async fn run(name: String, port: u16) -> Result<()> {
    let identity = Arc::new(store::load_or_create_identity()?);
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());
    let _advertisement = meshlink_net::advertise(&name, port, 0b11)?;
    let listener = TcpListener::bind(("0.0.0.0", port))
        .await
        .with_context(|| format!("bind tcp {port}"))?;

    println!("meshlink target");
    println!("  device:      {name} ({device_id})");
    println!("  listen:      0.0.0.0:{port}");
    println!("  pairing:     run `meshlinkd pair` to add a controller");

    loop {
        let (tcp, addr) = listener.accept().await.context("accept")?;
        let identity = Arc::clone(&identity);
        let device_id = device_id.clone();
        let session_name = name.clone();
        tokio::spawn(async move {
            match handle(tcp, &session_name, &device_id, &identity).await {
                Ok(()) => println!("session from {addr} closed"),
                Err(error) => println!("session from {addr} rejected: {error:#}"),
            }
        });
    }
}

async fn handle(tcp: TcpStream, name: &str, device_id: &str, identity: &Identity) -> Result<()> {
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
    serve(&mut sink, &mut source, &session, &peer).await
}

async fn serve<Si, St>(
    sink: &mut Si,
    source: &mut St,
    session: &meshlink_crypto::SessionKeys,
    peer: &StoredPeer,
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
            Ok(ControlMessage::Key(_) | ControlMessage::Button(_) | ControlMessage::Scroll(_)) => {
                events += 1;
                if events % 120 == 0 {
                    println!("{events} input events from {}", peer.name);
                }
            }
            Ok(ControlMessage::Text(text)) => {
                events += 1;
                if !text.text.is_empty() {
                    println!("text from {}: {} bytes", peer.name, text.text.len());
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
