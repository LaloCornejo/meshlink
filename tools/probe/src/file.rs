//! Send a file to a paired target over the sealed control channel.

use std::path::Path;

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use meshlink_proto::{ControlMessage, FileChunk, FileDone, FileOffer};
use sha2::{Digest, Sha256};

use crate::session;

const CHUNK: usize = 262_144;

pub async fn run(path: &Path) -> Result<()> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let name = path
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("file")
        .to_owned();
    let sha = hex::encode(Sha256::digest(&bytes));
    let transfer_id = session::now_ms();
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);

    let (mut control, target, _keys) = session::connect().await?;
    println!("sending {name} ({size} bytes) to {}", target.name);

    control
        .send(&ControlMessage::FileOffer(FileOffer {
            transfer_id,
            name,
            size,
            sha256: sha.clone(),
        }))
        .await?;

    let offset = match control.recv().await? {
        ControlMessage::FileAccept(accept) if accept.transfer_id == transfer_id => accept.offset,
        ControlMessage::Error(error) => {
            bail!("target error: {} {}", error.code, error.message)
        }
        other => bail!("expected file_accept, got {other:?}"),
    };

    let mut cursor = usize::try_from(offset).unwrap_or(0).min(bytes.len());
    while cursor < bytes.len() {
        let end = (cursor + CHUNK).min(bytes.len());
        control
            .send(&ControlMessage::FileChunk(FileChunk {
                transfer_id,
                offset: u64::try_from(cursor).unwrap_or(u64::MAX),
                data: STANDARD.encode(&bytes[cursor..end]),
            }))
            .await?;
        cursor = end;
        if cursor % (CHUNK * 4) == 0 {
            println!("{cursor}/{}", bytes.len());
        }
    }

    control
        .send(&ControlMessage::FileDone(FileDone {
            transfer_id,
            sha256: sha.clone(),
        }))
        .await?;

    match control.recv().await? {
        ControlMessage::FileDone(done) if done.transfer_id == transfer_id && done.sha256 == sha => {
            println!("delivered; checksum verified");
            Ok(())
        }
        ControlMessage::Error(error) => {
            bail!("target error: {} {}", error.code, error.message)
        }
        other => bail!("expected file_done, got {other:?}"),
    }
}
