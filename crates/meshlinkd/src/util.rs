//! Small shared decoding and file hashing helpers.

use std::io::Read;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use meshlink_crypto::PublicIdentity;
use sha2::{Digest, Sha256};

/// Stream a file and return its byte length and lowercase SHA-256 hex digest.
pub fn hash_file(path: &Path) -> Result<(u64, String)> {
    let mut file = std::fs::File::open(path).context("open file for hash")?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 65_536];
    let mut size = 0_u64;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += u64::try_from(read).unwrap_or(u64::MAX);
    }
    Ok((size, hex::encode(hasher.finalize())))
}

/// Decode one base64 `PublicIdentity`.
pub fn decode_public(value: &str) -> Result<PublicIdentity> {
    let bytes = STANDARD.decode(value).context("identity base64")?;
    PublicIdentity::from_bytes(&bytes).map_err(|error| anyhow!(error))
}

/// Decode one base64 value into a fixed-size byte array.
pub fn decode_fixed<const N: usize>(value: &str) -> Result<[u8; N]> {
    STANDARD
        .decode(value)
        .context("base64")?
        .as_slice()
        .try_into()
        .map_err(|_| anyhow!("expected {N} bytes"))
}
