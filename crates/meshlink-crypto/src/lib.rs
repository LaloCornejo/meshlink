//! Identity keys, session key schedule, sealing, and the pairing SAS.
//!
//! Design:
//! - Long-term identity is Ed25519. It authenticates the device.
//! - Session keys come from an ephemeral X25519 exchange, signed by the
//!   identity key. A leaked identity key cannot decrypt past sessions.
//! - Traffic uses ChaCha20-Poly1305 with a counter nonce.
//! - Every stream gets its own key and its own nonce space.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use hkdf::Hkdf;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use thiserror::Error;
use x25519_dalek::{EphemeralSecret, PublicKey, StaticSecret};
use zeroize::Zeroize;

const KEY_LEN: usize = 32;
const TAG_LEN: usize = 16;
const NONCE_LEN: usize = 12;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CryptoError {
    #[error("authentication failed")]
    Aead,
    #[error("packet is too short")]
    ShortPacket,
    #[error("replayed packet")]
    Replay,
    #[error("packet is outside the replay window")]
    TooOld,
    #[error("bad key material")]
    BadKey,
}

/// Long-term device identity. Store the seed in the platform keystore.
pub struct Identity {
    signing: SigningKey,
    agreement: StaticSecret,
}

/// The public half of an identity, safe to publish during pairing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicIdentity {
    pub signing: [u8; 32],
    pub agreement: [u8; 32],
}

impl Identity {
    /// Fresh 32-byte seed from the OS random source.
    #[must_use]
    pub fn random_seed() -> [u8; 32] {
        let mut seed = [0_u8; 32];
        OsRng.fill_bytes(&mut seed);
        seed
    }

    /// Generate a fresh identity from the OS random source.
    #[must_use]
    pub fn generate() -> Self {
        Self::from_seed(&Self::random_seed())
    }

    /// Rebuild an identity from a stored 32-byte seed.
    #[must_use]
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        let signing = SigningKey::from_bytes(seed);
        // Domain-separate the agreement key so signing and DH never share bits.
        let mut hasher = Sha256::new();
        hasher.update(b"meshlink/agreement/v1");
        hasher.update(seed);
        let agreement_seed: [u8; 32] = hasher.finalize().into();
        let agreement = StaticSecret::from(agreement_seed);
        Self { signing, agreement }
    }

    /// The public identity to send to a peer.
    #[must_use]
    pub fn public(&self) -> PublicIdentity {
        PublicIdentity {
            signing: self.signing.verifying_key().to_bytes(),
            agreement: PublicKey::from(&self.agreement).to_bytes(),
        }
    }

    /// Sign a transcript.
    #[must_use]
    pub fn sign(&self, message: &[u8]) -> [u8; 64] {
        self.signing.sign(message).to_bytes()
    }

    /// Static Diffie-Hellman, used only during pairing.
    #[must_use]
    pub fn agree(&self, peer: &[u8; 32]) -> [u8; 32] {
        self.agreement
            .diffie_hellman(&PublicKey::from(*peer))
            .to_bytes()
    }
}

impl PublicIdentity {
    /// Verify a signature from this identity.
    pub fn verify(&self, message: &[u8], signature: &[u8; 64]) -> bool {
        let Ok(key) = VerifyingKey::from_bytes(&self.signing) else {
            return false;
        };
        key.verify(message, &Signature::from_bytes(signature))
            .is_ok()
    }

    /// Encode as `signing || agreement`, 64 bytes.
    #[must_use]
    pub fn to_bytes(&self) -> [u8; 64] {
        let mut out = [0_u8; 64];
        out[..32].copy_from_slice(&self.signing);
        out[32..].copy_from_slice(&self.agreement);
        out
    }

    /// Decode a 64-byte public identity.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != 64 {
            return Err(CryptoError::BadKey);
        }
        Ok(Self {
            signing: bytes[..32].try_into().expect("fixed slice"),
            agreement: bytes[32..].try_into().expect("fixed slice"),
        })
    }

    /// Short fingerprint shown in the UI and encoded in the pairing cloud.
    #[must_use]
    pub fn fingerprint(&self) -> [u8; 8] {
        let mut hasher = Sha256::new();
        hasher.update(b"meshlink/fingerprint/v1");
        hasher.update(self.signing);
        let digest = hasher.finalize();
        let mut out = [0_u8; 8];
        out.copy_from_slice(&digest[..8]);
        out
    }
}

/// One side of an ephemeral X25519 exchange.
pub struct Ephemeral {
    secret: EphemeralSecret,
}

impl Ephemeral {
    /// Fresh ephemeral key for one session.
    #[must_use]
    pub fn generate() -> Self {
        Self {
            secret: EphemeralSecret::random_from_rng(OsRng),
        }
    }

    /// Public bytes to send to the peer.
    #[must_use]
    pub fn public(&self) -> [u8; 32] {
        PublicKey::from(&self.secret).to_bytes()
    }

    /// Consume the key and compute the shared secret.
    #[must_use]
    pub fn agree(self, peer: &[u8; 32]) -> [u8; 32] {
        self.secret
            .diffie_hellman(&PublicKey::from(*peer))
            .to_bytes()
    }
}

/// Directional keys for one session.
#[derive(Clone)]
pub struct SessionKeys {
    pub control_c2s: [u8; 32],
    pub control_s2c: [u8; 32],
    pub input_c2s: [u8; 32],
    pub input_s2c: [u8; 32],
    pub media_s2c: [u8; 32],
    pub sas: String,
}

impl Drop for SessionKeys {
    fn drop(&mut self) {
        self.control_c2s.zeroize();
        self.control_s2c.zeroize();
        self.input_c2s.zeroize();
        self.input_s2c.zeroize();
        self.media_s2c.zeroize();
    }
}

/// Derive all session keys from the shared secret and the handshake transcript.
#[must_use]
pub fn derive_session(shared: &[u8; 32], transcript: &[u8]) -> SessionKeys {
    let transcript_hash = Sha256::digest(transcript);
    let sas_bytes = expand(shared, &transcript_hash, b"meshlink/v1/sas", 8);
    let sas_value = u64::from_le_bytes(sas_bytes[..8].try_into().expect("8 bytes")) % 1_000_000;
    SessionKeys {
        control_c2s: expand(
            shared,
            &transcript_hash,
            b"meshlink/v1/control/c2s",
            KEY_LEN,
        ),
        control_s2c: expand(
            shared,
            &transcript_hash,
            b"meshlink/v1/control/s2c",
            KEY_LEN,
        ),
        input_c2s: expand(shared, &transcript_hash, b"meshlink/v1/input/c2s", KEY_LEN),
        input_s2c: expand(shared, &transcript_hash, b"meshlink/v1/input/s2c", KEY_LEN),
        media_s2c: expand(shared, &transcript_hash, b"meshlink/v1/media/s2c", KEY_LEN),
        sas: format!("{sas_value:06}"),
    }
}

fn expand(shared: &[u8; 32], salt: &[u8], info: &[u8], len: usize) -> [u8; 32] {
    let hk = Hkdf::<Sha256>::new(Some(salt), shared);
    let mut out = [0_u8; 32];
    hk.expand(info, &mut out[..len]).expect("valid hkdf length");
    out
}

/// Seal a stream with a monotonic counter nonce.
pub struct Sealer {
    cipher: ChaCha20Poly1305,
    counter: u64,
    aad: Vec<u8>,
}

impl Sealer {
    /// Build a sealer for one direction.
    #[must_use]
    pub fn new(key: &[u8; 32], aad: &[u8]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
            counter: 0,
            aad: aad.to_vec(),
        }
    }

    /// Encrypt one packet. Output is `counter || ciphertext || tag`.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        self.counter = self.counter.checked_add(1).ok_or(CryptoError::BadKey)?;
        let nonce = nonce_for(self.counter);
        let payload = Payload {
            msg: plaintext,
            aad: &self.aad,
        };
        let ciphertext = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce), payload)
            .map_err(|_| CryptoError::Aead)?;
        let mut out = Vec::with_capacity(8 + ciphertext.len());
        out.extend_from_slice(&self.counter.to_le_bytes());
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Current counter. Useful for diagnostics.
    #[must_use]
    pub fn counter(&self) -> u64 {
        self.counter
    }
}

/// Open a sealed stream and reject replays.
pub struct Opener {
    cipher: ChaCha20Poly1305,
    max_sequence: u64,
    window: u64,
    aad: Vec<u8>,
}

impl Opener {
    /// Build an opener for one direction.
    #[must_use]
    pub fn new(key: &[u8; 32], aad: &[u8]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new_from_slice(key).expect("32-byte key"),
            max_sequence: 0,
            window: 0,
            aad: aad.to_vec(),
        }
    }

    /// Decrypt one packet and update the replay window.
    pub fn open(&mut self, packet: &[u8]) -> Result<Vec<u8>, CryptoError> {
        if packet.len() < 8 + TAG_LEN {
            return Err(CryptoError::ShortPacket);
        }
        let sequence = u64::from_le_bytes(packet[..8].try_into().expect("fixed slice"));
        if sequence == 0 {
            return Err(CryptoError::Replay);
        }
        let (next_max, next_window) = self.advance(sequence)?;
        let nonce = nonce_for(sequence);
        let payload = Payload {
            msg: &packet[8..],
            aad: &self.aad,
        };
        let plaintext = self
            .cipher
            .decrypt(Nonce::from_slice(&nonce), payload)
            .map_err(|_| CryptoError::Aead)?;
        self.max_sequence = next_max;
        self.window = next_window;
        Ok(plaintext)
    }

    fn advance(&self, sequence: u64) -> Result<(u64, u64), CryptoError> {
        if sequence > self.max_sequence {
            let shift = sequence - self.max_sequence;
            let window = if shift >= 64 { 0 } else { self.window << shift };
            return Ok((sequence, window | 1));
        }
        let delta = self.max_sequence - sequence;
        if delta >= 64 {
            return Err(CryptoError::TooOld);
        }
        if self.window & (1_u64 << delta) != 0 {
            return Err(CryptoError::Replay);
        }
        Ok((self.max_sequence, self.window | (1_u64 << delta)))
    }
}

/// Canonical bytes the controller signs during the first pair.
///
/// Fields are length-prefixed with a little-endian `u32`. Keys are binary and
/// may contain zero bytes, so separators alone are not safe.
#[must_use]
pub fn pair_transcript(
    controller_id: &str,
    target_id: &str,
    nonce: &[u8],
    controller_signing: &[u8; 32],
    target_signing: &[u8; 32],
    controller_ephemeral: &[u8; 32],
    target_ephemeral: &[u8; 32],
) -> Vec<u8> {
    let mut out = b"meshlink/pair/v1".to_vec();
    push_field(&mut out, controller_id.as_bytes());
    push_field(&mut out, target_id.as_bytes());
    push_field(&mut out, nonce);
    push_field(&mut out, controller_signing);
    push_field(&mut out, target_signing);
    push_field(&mut out, controller_ephemeral);
    push_field(&mut out, target_ephemeral);
    out
}

/// Canonical bytes the controller signs on reconnect.
#[must_use]
pub fn auth_transcript(
    controller_id: &str,
    target_id: &str,
    challenge: &[u8],
    controller_ephemeral: &[u8; 32],
    target_ephemeral: &[u8; 32],
) -> Vec<u8> {
    let mut out = b"meshlink/auth/v1".to_vec();
    push_field(&mut out, controller_id.as_bytes());
    push_field(&mut out, target_id.as_bytes());
    push_field(&mut out, challenge);
    push_field(&mut out, controller_ephemeral);
    push_field(&mut out, target_ephemeral);
    out
}

fn push_field(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(
        &u32::try_from(value.len())
            .expect("field length fits in u32")
            .to_le_bytes(),
    );
    out.extend_from_slice(value);
}

fn nonce_for(sequence: u64) -> [u8; NONCE_LEN] {
    let mut nonce = [0_u8; NONCE_LEN];
    nonce[4..].copy_from_slice(&sequence.to_le_bytes());
    nonce
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> [u8; 32] {
        [7_u8; 32]
    }

    #[test]
    fn seal_open_roundtrip() {
        let mut sealer = Sealer::new(&keys(), b"control");
        let mut opener = Opener::new(&keys(), b"control");
        let packet = sealer.seal(b"hello").expect("seal");
        assert_eq!(opener.open(&packet).expect("open"), b"hello");
    }

    #[test]
    fn rejects_replay() {
        let mut sealer = Sealer::new(&keys(), b"control");
        let mut opener = Opener::new(&keys(), b"control");
        let packet = sealer.seal(b"hello").expect("seal");
        opener.open(&packet).expect("first open");
        assert_eq!(opener.open(&packet), Err(CryptoError::Replay));
    }

    #[test]
    fn accepts_reordered_inside_window() {
        let mut sealer = Sealer::new(&keys(), b"control");
        let mut opener = Opener::new(&keys(), b"control");
        let first = sealer.seal(b"one").expect("seal");
        let second = sealer.seal(b"two").expect("seal");
        assert_eq!(opener.open(&second).expect("second"), b"two");
        assert_eq!(opener.open(&first).expect("first"), b"one");
    }

    #[test]
    fn rejects_tamper() {
        let mut sealer = Sealer::new(&keys(), b"control");
        let mut opener = Opener::new(&keys(), b"control");
        let mut packet = sealer.seal(b"hello").expect("seal");
        let last = packet.len() - 1;
        packet[last] ^= 0xFF;
        assert_eq!(opener.open(&packet), Err(CryptoError::Aead));
    }

    #[test]
    fn aad_separates_streams() {
        let mut sealer = Sealer::new(&keys(), b"control");
        let mut opener = Opener::new(&keys(), b"input");
        let packet = sealer.seal(b"hello").expect("seal");
        assert_eq!(opener.open(&packet), Err(CryptoError::Aead));
    }

    #[test]
    fn identity_signs_and_verifies() {
        let identity = Identity::from_seed(&[9_u8; 32]);
        let public = identity.public();
        let signature = identity.sign(b"transcript");
        assert!(public.verify(b"transcript", &signature));
        assert!(!public.verify(b"other", &signature));
    }

    #[test]
    fn shared_secret_matches() {
        let a = Identity::from_seed(&[1_u8; 32]);
        let b = Identity::from_seed(&[2_u8; 32]);
        let ab = a.agree(&b.public().agreement);
        let ba = b.agree(&a.public().agreement);
        assert_eq!(ab, ba);
    }

    #[test]
    fn ephemeral_matches() {
        let a = Ephemeral::generate();
        let b = Ephemeral::generate();
        let a_pub = a.public();
        let b_pub = b.public();
        assert_eq!(a.agree(&b_pub), b.agree(&a_pub));
    }

    #[test]
    fn session_keys_are_directional_and_sas_is_six_digits() {
        let shared = [3_u8; 32];
        let session = derive_session(&shared, b"transcript");
        assert_ne!(session.control_c2s, session.control_s2c);
        assert_ne!(session.input_c2s, session.input_s2c);
        assert_eq!(session.sas.len(), 6);
        assert!(session.sas.chars().all(|c| c.is_ascii_digit()));
    }

    #[test]
    fn matches_swift_vectors() {
        let mut sealer = Sealer::new(&[7_u8; 32], b"control");
        let packet = sealer.seal(b"hello").expect("seal");
        assert_eq!(
            hex(&packet),
            "0100000000000000d2365c0c4a140eac7b89c89016aba6dd3695da3640"
        );
        let session = derive_session(&[3_u8; 32], b"transcript");
        assert_eq!(session.sas, "012946");
        assert_eq!(
            hex(&session.control_c2s),
            "316472362a08a02ee82d901cf4cc5182b917c898eb26596e225c478545be917b"
        );
    }

    fn hex(bytes: &[u8]) -> String {
        hex::encode(bytes)
    }

    #[test]
    fn transcripts_are_length_prefixed() {
        let a = pair_transcript("ab", "cd", b"n", &[1; 32], &[2; 32], &[3; 32], &[4; 32]);
        let b = pair_transcript("a", "bcd", b"n", &[1; 32], &[2; 32], &[3; 32], &[4; 32]);
        assert_ne!(a, b);
        assert!(a.starts_with(b"meshlink/pair/v1"));
        assert_ne!(
            auth_transcript("a", "b", b"c", &[1; 32], &[2; 32]),
            auth_transcript("a", "b", b"d", &[1; 32], &[2; 32])
        );
    }

    #[test]
    fn public_identity_roundtrip() {
        let identity = Identity::from_seed(&[5_u8; 32]);
        let public = identity.public();
        let bytes = public.to_bytes();
        assert_eq!(PublicIdentity::from_bytes(&bytes).expect("decode"), public);
        assert_eq!(
            PublicIdentity::from_bytes(&[0_u8; 3]),
            Err(CryptoError::BadKey)
        );
    }

    #[test]
    fn fingerprints_are_stable() {
        let identity = Identity::from_seed(&[4_u8; 32]);
        assert_eq!(
            identity.public().fingerprint(),
            identity.public().fingerprint()
        );
    }
}
