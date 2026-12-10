//! Sealed UDP input datagrams.
//!
//! Wire format from `docs/protocol.md`:
//!
//! `header[20] | tag[16]`
//!
//! The header is authenticated as AAD and stays readable, so a receiver can
//! drop stale samples before spending CPU on the cipher.

use anyhow::{anyhow, bail, Result};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use meshlink_proto::InputPacket;

/// Encrypts pointer samples for one direction.
pub struct InputSealer {
    cipher: ChaCha20Poly1305,
}

impl InputSealer {
    #[must_use]
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
        }
    }

    /// Seal one sample.
    pub fn seal(&self, packet: &InputPacket) -> Result<Vec<u8>> {
        let header = packet.encode();
        let tag = self
            .cipher
            .encrypt(
                Nonce::from_slice(&nonce_for(packet.sequence)),
                Payload {
                    msg: &[],
                    aad: &header,
                },
            )
            .map_err(|_| anyhow!("seal failed"))?;
        let mut out = Vec::with_capacity(36);
        out.extend_from_slice(&header);
        out.extend_from_slice(&tag);
        Ok(out)
    }
}

/// Decrypts pointer samples and rejects replays.
pub struct InputOpener {
    cipher: ChaCha20Poly1305,
    max_sequence: u32,
    window: u64,
}

impl InputOpener {
    #[must_use]
    pub fn new(key: &[u8; 32]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
            max_sequence: 0,
            window: 0,
        }
    }

    /// Open one datagram.
    pub fn open(&mut self, datagram: &[u8]) -> Result<InputPacket> {
        if datagram.len() != 36 {
            bail!("input datagram must be 36 bytes");
        }
        let packet = InputPacket::decode(&datagram[..20])?;
        let (next_max, next_window) = self.advance(packet.sequence)?;
        let plaintext = self
            .cipher
            .decrypt(
                Nonce::from_slice(&nonce_for(packet.sequence)),
                Payload {
                    msg: &datagram[20..],
                    aad: &datagram[..20],
                },
            )
            .map_err(|_| anyhow!("input authentication failed"))?;
        if !plaintext.is_empty() {
            bail!("unexpected input payload");
        }
        self.max_sequence = next_max;
        self.window = next_window;
        Ok(packet)
    }

    fn advance(&self, sequence: u32) -> Result<(u32, u64)> {
        if sequence == 0 {
            bail!("replayed or invalid sequence");
        }
        if sequence > self.max_sequence {
            let shift = sequence - self.max_sequence;
            let window = if shift >= 64 { 0 } else { self.window << shift };
            return Ok((sequence, window | 1));
        }
        let delta = self.max_sequence - sequence;
        if delta >= 64 {
            bail!("packet outside the replay window");
        }
        if self.window & (1_u64 << delta) != 0 {
            bail!("replayed packet");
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
    use meshlink_proto::InputKind;

    fn sample(sequence: u32) -> InputPacket {
        InputPacket {
            kind: InputKind::Move,
            sequence,
            timestamp_ms: 42,
            display: 0,
            flags: 0,
            x: 1000,
            y: 2000,
            aux: 0,
        }
    }

    #[test]
    fn roundtrip() {
        let sealer = InputSealer::new(&[3_u8; 32]);
        let mut opener = InputOpener::new(&[3_u8; 32]);
        let blob = sealer.seal(&sample(1)).expect("seal");
        let decoded = opener.open(&blob).expect("open");
        assert_eq!(decoded.sequence, 1);
        assert_eq!(decoded.x, 1000);
    }

    #[test]
    fn rejects_replay() {
        let sealer = InputSealer::new(&[3_u8; 32]);
        let mut opener = InputOpener::new(&[3_u8; 32]);
        let blob = sealer.seal(&sample(7)).expect("seal");
        opener.open(&blob).expect("first");
        assert!(opener.open(&blob).is_err());
    }

    #[test]
    fn rejects_tamper() {
        let sealer = InputSealer::new(&[3_u8; 32]);
        let mut opener = InputOpener::new(&[3_u8; 32]);
        let mut blob = sealer.seal(&sample(1)).expect("seal");
        let last = blob.len() - 1;
        blob[last] ^= 0xFF;
        assert!(opener.open(&blob).is_err());
    }

    #[test]
    fn swift_vector() {
        let sealer = InputSealer::new(&[3_u8; 32]);
        let blob = sealer.seal(&sample(1)).expect("seal");
        assert_eq!(
            hex::encode(&blob),
            "4c4d0100010000002a0000000000e803d0070000cee5158afb1344e16aa4aef923ff32ff"
        );
    }

    #[test]
    fn accepts_reordered() {
        let sealer = InputSealer::new(&[3_u8; 32]);
        let mut opener = InputOpener::new(&[3_u8; 32]);
        let first = sealer.seal(&sample(1)).expect("seal");
        let second = sealer.seal(&sample(2)).expect("seal");
        opener.open(&second).expect("second");
        opener.open(&first).expect("first");
    }
}
