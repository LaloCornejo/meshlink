//! Clipboard push and pull against a paired target.

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use meshlink_proto::{ClipboardData, ClipboardRequest, ControlMessage};

use crate::session;

pub async fn run(get: bool, text: Option<String>) -> Result<()> {
    let (mut control, target, _keys) = session::connect().await?;
    println!("authenticated with {}", target.name);

    if let Some(text) = text {
        control
            .send(&ControlMessage::ClipboardData(ClipboardData {
                kind: "text".to_owned(),
                data: STANDARD.encode(text.as_bytes()),
            }))
            .await?;
        println!("sent {} bytes of clipboard text", text.len());
    } else if get {
        control
            .send(&ControlMessage::ClipboardRequest(ClipboardRequest {
                kind: "text".to_owned(),
            }))
            .await?;
        loop {
            match control.recv().await? {
                ControlMessage::ClipboardData(data) => {
                    let bytes = STANDARD.decode(&data.data).context("clipboard data")?;
                    println!("{}", String::from_utf8_lossy(&bytes));
                    break;
                }
                ControlMessage::Error(error) => {
                    bail!("target error: {} {}", error.code, error.message)
                }
                _ => {}
            }
        }
    } else {
        bail!("pass --get or --text");
    }

    Ok(())
}
