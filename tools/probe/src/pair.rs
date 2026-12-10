//! Controller side of the first pairing, used to test the target without iOS.

use std::collections::HashMap;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use meshlink_crypto::{derive_session, pair_transcript, Ephemeral, PublicIdentity};
use meshlink_proto::{
    ControlMessage, Hello, PairBegin, PairCommit, PairProof, PairingCode, PROTOCOL_VERSION,
};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use url::Url;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Parse a `meshlink://pair` link and pair with that target.
#[allow(clippy::too_many_lines)]
pub async fn run(link: &str, name: &str, yes: bool) -> Result<()> {
    let parsed = Url::parse(link).context("parse pairing link")?;
    if parsed.scheme() != "meshlink" {
        bail!("expected a meshlink:// link");
    }
    let params: HashMap<String, String> = parsed
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let host = params
        .get("h")
        .ok_or_else(|| anyhow!("link has no h"))?
        .clone();
    let port: u16 = params
        .get("p")
        .ok_or_else(|| anyhow!("link has no p"))?
        .parse()
        .context("port")?;
    let target_port: u16 = params
        .get("tp")
        .map_or(Ok(port), |value| value.parse().context("target port"))?;
    let payload = URL_SAFE_NO_PAD
        .decode(params.get("d").ok_or_else(|| anyhow!("link has no d"))?)
        .context("payload base64")?;
    let code = PairingCode::decode(&payload).context("pairing payload")?;

    let identity = crate::store::load_or_create_identity()?;
    let public = identity.public();
    let device_id = hex::encode(public.fingerprint());

    let (mut ws, _) = connect_async(format!("ws://{host}:{port}"))
        .await
        .with_context(|| format!("connect ws://{host}:{port}"))?;

    send(
        &mut ws,
        &ControlMessage::Hello(Hello {
            proto: PROTOCOL_VERSION,
            device_id: device_id.clone(),
            name: name.to_owned(),
            capabilities: 0b11,
            identity: Some(STANDARD.encode(public.to_bytes())),
        }),
    )
    .await?;

    let hello_ok = match next(&mut ws).await? {
        ControlMessage::HelloOk(hello) => {
            println!("target: {} ({})", hello.name, hello.device_id);
            hello
        }
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected hello_ok, got {other:?}"),
    };

    let begin = match next(&mut ws).await? {
        ControlMessage::PairBegin(begin) => begin,
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected pair_begin, got {other:?}"),
    };

    verify_scan(&code, &begin)?;

    let target = PublicIdentity::from_bytes(&STANDARD.decode(&begin.identity)?)
        .map_err(|error| anyhow!(error))?;
    let target_ephemeral = to_key(&begin.ephemeral)?;

    let ephemeral = Ephemeral::generate();
    let controller_ephemeral = ephemeral.public();
    let transcript = pair_transcript(
        &device_id,
        &begin.device_id,
        &code.nonce,
        &public.signing,
        &target.signing,
        &controller_ephemeral,
        &target_ephemeral,
    );
    let signature = identity.sign(&transcript);

    send(
        &mut ws,
        &ControlMessage::PairProof(PairProof {
            identity: STANDARD.encode(public.to_bytes()),
            ephemeral: STANDARD.encode(controller_ephemeral),
            signature: STANDARD.encode(signature),
        }),
    )
    .await?;

    let shared = ephemeral.agree(&target_ephemeral);
    let session = derive_session(&shared, &transcript);
    println!("SAS: {}", session.sas);

    if !yes {
        println!("Compare the SAS on the target, then press Enter...");
        tokio::task::spawn_blocking(|| {
            let mut input = String::new();
            let _ = std::io::stdin().read_line(&mut input);
        })
        .await?;
    }

    send(
        &mut ws,
        &ControlMessage::PairCommit(PairCommit {
            sas: session.sas.clone(),
        }),
    )
    .await?;

    match next(&mut ws).await? {
        ControlMessage::PairCommit(commit) if commit.sas == session.sas => {
            crate::store::save_target(&crate::store::TargetRecord {
                device_id: begin.device_id.clone(),
                name: hello_ok.name,
                signing: STANDARD.encode(target.signing),
                agreement: STANDARD.encode(target.agreement),
                url: format!("ws://{host}:{target_port}"),
            })?;
            println!(
                "paired with {}; state in {}",
                begin.device_id,
                crate::store::path_display()
            );
            Ok(())
        }
        ControlMessage::PairCommit(_) => bail!("target SAS mismatch"),
        ControlMessage::Error(error) => bail!("target error: {} {}", error.code, error.message),
        other => bail!("expected pair_commit, got {other:?}"),
    }
}

fn verify_scan(code: &PairingCode, begin: &PairBegin) -> Result<()> {
    let target = PublicIdentity::from_bytes(&STANDARD.decode(&begin.identity)?)
        .map_err(|error| anyhow!(error))?;
    if target.fingerprint() != code.fingerprint {
        bail!("scanned fingerprint does not match the target identity");
    }
    if begin.device_id != hex::encode(target.fingerprint()) {
        bail!("target device id does not match its identity key");
    }
    let nonce = STANDARD.decode(&begin.nonce).context("nonce base64")?;
    if nonce != code.nonce {
        bail!("scanned nonce does not match pair_begin");
    }
    Ok(())
}

async fn send(ws: &mut Ws, message: &ControlMessage) -> Result<()> {
    ws.send(Message::Text(message.to_json()?.into()))
        .await
        .context("send frame")
}

async fn next(ws: &mut Ws) -> Result<ControlMessage> {
    let frame = tokio::time::timeout(Duration::from_secs(120), ws.next())
        .await
        .map_err(|_| anyhow!("timed out"))?
        .ok_or_else(|| anyhow!("connection closed"))??;
    match frame {
        Message::Text(text) => Ok(ControlMessage::from_json(&text)?),
        Message::Binary(bytes) => Ok(ControlMessage::from_json(std::str::from_utf8(&bytes)?)?),
        other => bail!("unexpected frame: {other:?}"),
    }
}

fn to_key(value: &str) -> Result<[u8; 32]> {
    STANDARD
        .decode(value)
        .context("key base64")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("key must be 32 bytes"))
}
