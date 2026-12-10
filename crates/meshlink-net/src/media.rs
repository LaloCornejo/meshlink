//! Sealed media fragments.
//!
//! `header[16] | payload | tag[16]`. The header is authenticated as AAD and
//! carries the frame length so a receiver can validate before decrypting.

use anyhow::{anyhow, bail, Result};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use meshlink_proto::MediaHeader;

/// Encrypts fragments for one direction.
pub struct MediaSealer {
    cipher: ChaCha20Poly1305,
}

impl MediaSealer {
    #[must_use]
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
        }
    }

    /// Seal one fragment.
    pub fn seal(&self, header: &MediaHeader, payload: &[u8]) -> Result<Vec<u8>> {
        let header_bytes = header.encode();
        let tag = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce_for(header.sequence)),
                Payload {
                    msg: payload,
                    aad: &header_bytes,
                },
            )
            .map_err(|_| anyhow!("media seal failed"))?;
        let mut out = Vec::with_capacity(header_bytes.len() + tag.len());
        out.extend_from_slice(&header_bytes);
        out.extend_from_slice(&tag);
        Ok(out)
    }
}

/// Decrypts fragments and rejects replays.
pub struct MediaOpener {
    cipher: ChaCha20Poly1305,
    max_sequence: u32,
    window: u64,
}

impl MediaOpener {
    #[must_use]
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
            max_sequence: 0,
            window: 0,
        }
    }

    /// Open one fragment. Returns the header and payload.
    pub fn open(&mut self, datagram: &[u8]) -> Result<(MediaHeader, Vec<u8>)> {
        if datagram.len() < 16 + 16 {
            bail!("media datagram is too short");
        }
        let header = MediaHeader::decode(&datagram[..16])?;
        if usize::from(header.length) + 16 + 16 != datagram.len() {
            bail!("media length does not match the datagram");
        }
        let (next_max, next_window) = self.advance(header.sequence)?;
        let payload = self
            .cipher
            .decrypt(
                Nonce::from_slice(&nonce_for(header.sequence)),
                Payload {
                    msg: &datagram[16..],
                    aad: &datagram[..16],
                },
            )
            .map_err(|_| anyhow!("media authentication failed"))?;
        self.max_sequence = next_max;
        self.window = next_window;
        Ok((header, payload))
    }

    fn advance(&self, sequence: u32) -> Result<(u32, u64)> {
        if sequence == 0 {
            bail!("invalid media sequence");
        }
        if sequence > self.max_sequence {
            let shift = sequence - self.max_sequence;
            let window = if shift >= 64 { 0 } else { self.window << shift };
            return Ok((sequence, window | 1));
        }
        let delta = self.max_sequence - sequence;
        if delta >= 64 {
            bail!("media packet outside the replay window");
        }
        if self.window & (1_u64 << delta) != 0 {
            bail!("replayed media packet");
        }
        Ok((self.max_sequence, self.window | (1_u64 << delta)))
    }
}

fn nonce_for(sequence: u32) -> [u8; 12] {
    let mut nonce = [0_u8; 12];
    nonce[4..].copy_from_slice(&u64::from(sequence).to_le_bytes());
    nonce
}

#[cfg(test)]
mod tests {
    use super::*;
    use meshlink_proto::MEDIA_FLAG_LAST;

    fn header(sequence: u32) -> MediaHeader {
        MediaHeader {
            kind: 0,
            flags: MEDIA_FLAG_LAST,
            sequence,
            timestamp_ms: 1,
            length: 3,
        }
    }

    #[test]
    fn roundtrip() {
        let sealer = MediaSealer::new(&[5_u8; 32]);
        let mut opener = MediaOpener::new(&[5_u8; 32]);
        let blob = sealer.seal(&header(1), &[1, 2, 3]).expect("seal");
        let (decoded, payload) = opener.open(&blob).expect("open");
        assert_eq!(decoded.sequence, 1);
        assert_eq!(payload, [1, 2, 3]);
    }

    #[test]
    fn rejects_replay() {
        let sealer = MediaSealer::new(&[5_u8; 32]);
        let mut opener = MediaOpener::new(&[5_u8; 32]);
        let blob = sealer.seal(&header(1), &[1, 2, 3]).expect("seal");
        opener.open(&blob).expect("first");
        assert!(opener.open(&blob).is_err());
    }

    #[test]
    fn rejects_tamper() {
        let sealer = MediaSealer::new(&[5_u8; 32]);
        let mut opener = MediaOpener::new(&[5_u8; 32]);
        let mut blob = sealer.seal(&header(1), &[1, 2, 3]).expect("seal");
        let last = blob.len() - 1;
        blob[last] ^= 0xFF;
        assert!(opener.open(&blob).is_err());
    }
}
