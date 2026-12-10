//! Reconnect to a paired target, authenticate, and exchange sealed frames.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::StreamExt;
use meshlink_crypto::{auth_transcript, derive_session, Ephemeral, PublicIdentity, SessionKeys};
use meshlink_net::session::{recv_plain, send_plain, Role, SealedControl};
use meshlink_proto::{AuthResponse, ControlMessage, Hello, LeaseRequest, Ping, PROTOCOL_VERSION};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

use crate::store::TargetRecord;

type ClientSink = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;
type ClientStream = SplitStream<WebSocketStream<MaybeTlsStream<TcpStream>>>;

/// Authenticated, sealed control channel.
pub type ClientControl = SealedControl<ClientSink, ClientStream>;

/// Connect, authenticate, and return the sealed channel plus session keys.
pub async fn connect() -> Result<(ClientControl, TargetRecord, SessionKeys)> {
    let identity = crate::store::load_or_create_identity()?;
    let target = crate::store::load_target()?;
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());

    let (ws, _) = connect_async(&target.url)
        .await
        .with_context(|| format!("connect {}", target.url))?;
    let (mut sink, mut source) = ws.split();

    send_plain(
        &mut sink,
        &ControlMessage::Hello(Hello {
            proto: PROTOCOL_VERSION,
            device_id: device_id.clone(),
            name: "meshlink probe".to_owned(),
            capabilities: 0b11,
            identity: Some(STANDARD.encode(public.to_bytes())),
        }),
    )
    .await?;

    let hello_ok = match recv_plain(&mut source, Duration::from_secs(20)).await? {
        ControlMessage::HelloOk(hello) => hello,
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected hello_ok, got {other:?}"),
    };
    if hello_ok.device_id != target.device_id {
        bail!("target device id changed");
    }
    let seen = PublicIdentity::from_bytes(&STANDARD.decode(&hello_ok.identity)?)
        .map_err(|error| anyhow!(error))?;
    let expected_signing: [u8; 32] = STANDARD
        .decode(&target.signing)?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("stored signing key must be 32 bytes"))?;
    if seen.signing != expected_signing {
        bail!("target identity changed since pairing");
    }

    let challenge = match recv_plain(&mut source, Duration::from_secs(20)).await? {
        ControlMessage::AuthChallenge(challenge) => challenge,
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected auth_challenge, got {other:?}"),
    };
    let nonce = STANDARD.decode(&challenge.nonce).context("nonce")?;
    let target_ephemeral: [u8; 32] = STANDARD
        .decode(&challenge.ephemeral)
        .context("target ephemeral")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("ephemeral must be 32 bytes"))?;

    let ephemeral = Ephemeral::generate();
    let controller_ephemeral = ephemeral.public();
    let transcript = auth_transcript(
        &device_id,
        &target.device_id,
        &nonce,
        &controller_ephemeral,
        &target_ephemeral,
    );
    let signature = identity.sign(&transcript);

    send_plain(
        &mut sink,
        &ControlMessage::AuthResponse(AuthResponse {
            device_id: device_id.clone(),
            signature: STANDARD.encode(signature),
            ephemeral: STANDARD.encode(controller_ephemeral),
        }),
    )
    .await?;

    match recv_plain(&mut source, Duration::from_secs(20)).await? {
        ControlMessage::AuthOk(ok) if ok.device_id == target.device_id => {}
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected auth_ok, got {other:?}"),
    }

    let shared = ephemeral.agree(&target_ephemeral);
    let keys = derive_session(&shared, &transcript);
    let control = SealedControl::new(sink, source, &keys, Role::Controller);
    Ok((control, target, keys))
}

/// Ping the target and request one lease.
#[allow(clippy::too_many_lines)]
pub async fn run(pings: u32) -> Result<()> {
    let (mut control, target, _keys) = connect().await?;
    println!("authenticated with {}", target.name);

    for index in 0..pings {
        let stamp = now_ms();
        let started = Instant::now();
        control
            .send(&ControlMessage::Ping(Ping { ts_ms: stamp }))
            .await?;
        match control.recv().await? {
            ControlMessage::Pong(pong) if pong.ts_ms == stamp => {
                println!("pong {index} in {:?}", started.elapsed());
            }
            other => bail!("expected pong, got {other:?}"),
        }
        if index + 1 < pings {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }

    control
        .send(&ControlMessage::LeaseRequest(LeaseRequest { lease: 1 }))
        .await?;
    match control.recv().await? {
        ControlMessage::LeaseGrant(grant) => println!(
            "lease {} granted to {} for {}ms",
            grant.lease, grant.owner, grant.ttl_ms
        ),
        other => bail!("expected lease_grant, got {other:?}"),
    }

    Ok(())
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}
