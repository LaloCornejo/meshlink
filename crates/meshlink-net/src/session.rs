//! Authenticated session transport.
//!
//! Before authentication, frames are JSON text. After `auth_ok`, every frame
//! is a sealed binary blob:
//!
//! `counter u64 | ciphertext | tag[16]`
//!
//! The counter is the nonce. The AAD names the direction.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{Sink, SinkExt, Stream, StreamExt};
use meshlink_crypto::{Opener, Sealer, SessionKeys};
use meshlink_proto::ControlMessage;
use tokio_tungstenite::tungstenite::Message;

/// Which end of the session this process is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Target,
    Controller,
}

impl Role {
    const fn seal_direction(self) -> &'static [u8] {
        match self {
            Self::Target => b"meshlink/control/s2c",
            Self::Controller => b"meshlink/control/c2s",
        }
    }

    const fn open_direction(self) -> &'static [u8] {
        match self {
            Self::Target => b"meshlink/control/c2s",
            Self::Controller => b"meshlink/control/s2c",
        }
    }
}

/// Sealed WebSocket control channel.
pub struct SealedControl<Si, St> {
    sink: Si,
    source: St,
    sealer: Sealer,
    opener: Opener,
}

impl<Si, St> SealedControl<Si, St>
where
    Si: Sink<Message> + Unpin,
    Si::Error: std::error::Error + Send + Sync + 'static,
    St: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    /// Wrap the two halves of a WebSocket after authentication.
    #[must_use]
    pub fn new(sink: Si, source: St, keys: &SessionKeys, role: Role) -> Self {
        let (seal_key, open_key) = match role {
            Role::Target => (&keys.control_s2c, &keys.control_c2s),
            Role::Controller => (&keys.control_c2s, &keys.control_s2c),
        };
        Self {
            sink,
            source,
            sealer: Sealer::new(seal_key, role.seal_direction()),
            opener: Opener::new(open_key, role.open_direction()),
        }
    }

    /// Seal and send one control message.
    pub async fn send(&mut self, message: &ControlMessage) -> Result<()> {
        let json = message.to_json()?;
        let sealed = self.sealer.seal(json.as_bytes())?;
        self.sink
            .send(Message::Binary(sealed.into()))
            .await
            .context("send sealed frame")
    }

    /// Receive and open one control message.
    pub async fn recv(&mut self) -> Result<ControlMessage> {
        loop {
            let frame = self
                .source
                .next()
                .await
                .ok_or_else(|| anyhow!("connection closed"))??;
            match frame {
                Message::Binary(bytes) => {
                    let plaintext = self.opener.open(&bytes)?;
                    let text = std::str::from_utf8(&plaintext).context("sealed utf8")?;
                    return Ok(ControlMessage::from_json(text)?);
                }
                Message::Ping(_) | Message::Pong(_) => {}
                Message::Close(_) => bail!("peer closed the session"),
                Message::Text(_) => bail!("plaintext frame after authentication"),
                Message::Frame(_) => bail!("unexpected raw frame"),
            }
        }
    }
}

/// Read one plaintext control message with a timeout.
pub async fn recv_plain<St>(source: &mut St, timeout: Duration) -> Result<ControlMessage>
where
    St: Stream<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin,
{
    let frame = tokio::time::timeout(timeout, source.next())
        .await
        .map_err(|_| anyhow!("timed out waiting for a frame"))?
        .ok_or_else(|| anyhow!("connection closed"))??;
    match frame {
        Message::Text(text) => Ok(ControlMessage::from_json(&text)?),
        Message::Binary(bytes) => Ok(ControlMessage::from_json(std::str::from_utf8(&bytes)?)?),
        Message::Ping(_) | Message::Pong(_) | Message::Close(_) => {
            bail!("unexpected control frame")
        }
        Message::Frame(_) => bail!("unexpected raw frame"),
    }
}

/// Send one plaintext control message.
pub async fn send_plain<Si>(sink: &mut Si, message: &ControlMessage) -> Result<()>
where
    Si: Sink<Message> + Unpin,
    Si::Error: std::error::Error + Send + Sync + 'static,
{
    let json = message.to_json()?;
    sink.send(Message::Text(json.into()))
        .await
        .context("send frame")
}

/// Reply to a ping with a pong and report whether the message was handled.
pub async fn handle_keepalive<Si>(sink: &mut Si, message: &ControlMessage) -> Result<bool>
where
    Si: Sink<Message> + Unpin,
    Si::Error: std::error::Error + Send + Sync + 'static,
{
    if let ControlMessage::Ping(ping) = message {
        send_plain(
            sink,
            &ControlMessage::Pong(meshlink_proto::Pong { ts_ms: ping.ts_ms }),
        )
        .await?;
        return Ok(true);
    }
    Ok(false)
}
