//! Clipboard sync primitives.
//!
//! M5 adds text and PNG capture plus loop prevention. This module defines the
//! value type shared by both platform backends.

/// A clipboard payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Png(Vec<u8>),
}

impl Content {
    /// Hash used to suppress echo loops.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        match self {
            Self::Text(text) => {
                hasher.update(b"text");
                hasher.update(text.as_bytes());
            }
            Self::Png(bytes) => {
                hasher.update(b"png");
                hasher.update(bytes);
            }
        }
        hasher.finalize().into()
    }
}
