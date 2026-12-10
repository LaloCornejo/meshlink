//! Send real input to a paired target. Used to verify macOS injection.

use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use meshlink_net::input::InputSealer;
use meshlink_proto::{ControlMessage, InputKind, InputPacket, TextEvent};
use tokio::net::UdpSocket;
use url::Url;

/// Sweep the pointer in a small circle, then type text.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub async fn run(text: &str, sweep: bool) -> Result<()> {
    let (mut control, target, keys) = crate::session::connect().await?;
    println!("authenticated with {}", target.name);

    if sweep {
        let parsed = Url::parse(&target.url)?;
        let host = parsed
            .host_str()
            .ok_or_else(|| anyhow!("no host in target url"))?;
        let address = format!("{host}:{}", meshlink_proto::DATA_PORT);
        let socket = UdpSocket::bind("0.0.0.0:0").await?;
        let sealer = InputSealer::new(&keys.input_c2s);
        let steps = 24_u32;

        for step in 0..steps {
            let angle = f64::from(step) / f64::from(steps) * std::f64::consts::TAU;
            let packet = InputPacket {
                kind: InputKind::Move,
                sequence: step + 1,
                timestamp_ms: u32::try_from(crate::session::now_ms()).unwrap_or(0),
                display: 0,
                flags: 0,
                x: (32_768.0 + 3_000.0 * angle.cos()) as u16,
                y: (32_768.0 + 3_000.0 * angle.sin()) as u16,
                aux: 0,
            };
            let blob = sealer.seal(&packet)?;
            socket.send_to(&blob, &address).await?;
            tokio::time::sleep(Duration::from_millis(16)).await;
        }
        println!("sent {steps} UDP move samples");
    }

    if !text.is_empty() {
        control
            .send(&ControlMessage::Text(TextEvent {
                text: text.to_owned(),
            }))
            .await?;
        println!("sent {} text bytes", text.len());
    }

    if text.is_empty() && !sweep {
        bail!("nothing to send; pass --sweep or --text");
    }

    Ok(())
}
