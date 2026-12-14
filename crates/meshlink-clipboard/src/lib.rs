//! Clipboard values and platform access.
//!
//! M5 uses `arboard` on macOS and Windows. Linux is unsupported because the
//! product targets Mac and PC. The daemon performs these calls on a blocking
//! task.

use sha2::{Digest, Sha256};

/// A clipboard payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    Text(String),
    Png(Vec<u8>),
}

impl Content {
    /// Wire kind: `text` or `png`.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Text(_) => "text",
            Self::Png(_) => "png",
        }
    }

    /// Raw bytes used for hashing and transfer.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        match self {
            Self::Text(text) => text.as_bytes().to_vec(),
            Self::Png(bytes) => bytes.clone(),
        }
    }

    /// SHA-256 of the payload.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(self.kind().as_bytes());
        hasher.update(self.bytes());
        hasher.finalize().into()
    }

    /// Lowercase hex digest.
    #[must_use]
    pub fn digest_hex(&self) -> String {
        hex::encode(self.digest())
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod platform {
    use std::borrow::Cow;
    use std::io::Cursor;

    use anyhow::{anyhow, Context, Result};

    use crate::Content;

    /// Read the current clipboard. Text wins over images.
    pub fn read() -> Result<Option<Content>> {
        let mut clipboard = arboard::Clipboard::new().context("open clipboard")?;
        if let Ok(text) = clipboard.get_text() {
            if !text.is_empty() {
                return Ok(Some(Content::Text(text)));
            }
        }
        match clipboard.get_image() {
            Ok(image) => {
                let width = u32::try_from(image.width).context("image width")?;
                let height = u32::try_from(image.height).context("image height")?;
                let rgba = image::RgbaImage::from_raw(width, height, image.bytes.into_owned())
                    .ok_or_else(|| anyhow!("clipboard image is malformed"))?;
                let mut cursor = Cursor::new(Vec::new());
                rgba.write_to(&mut cursor, image::ImageFormat::Png)
                    .context("encode png")?;
                Ok(Some(Content::Png(cursor.into_inner())))
            }
            Err(_) => Ok(None),
        }
    }

    /// Replace the clipboard.
    pub fn write(content: &Content) -> Result<()> {
        let mut clipboard = arboard::Clipboard::new().context("open clipboard")?;
        match content {
            Content::Text(text) => clipboard.set_text(text).context("set text")?,
            Content::Png(png) => {
                let image = image::load_from_memory(png)
                    .context("decode png")?
                    .to_rgba8();
                let (width, height) = image.dimensions();
                clipboard
                    .set_image(arboard::ImageData {
                        width: width as usize,
                        height: height as usize,
                        bytes: Cow::Owned(image.into_raw()),
                    })
                    .context("set image")?;
            }
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod platform {
    use anyhow::{bail, Result};

    use crate::Content;

    pub fn read() -> Result<Option<Content>> {
        bail!("clipboard is not supported on this platform")
    }

    pub fn write(_content: &Content) -> Result<()> {
        bail!("clipboard is not supported on this platform")
    }
}

pub use platform::{read, write};

/// Cheap change marker for polling. Windows exposes a sequence number; other
/// platforms fall back to polling the payload.
#[cfg(windows)]
#[must_use]
#[allow(unsafe_code)]
pub fn change_count() -> Option<u32> {
    Some(unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() })
}

/// Cheap change marker for polling. Not available on this platform.
#[cfg(not(windows))]
#[must_use]
pub const fn change_count() -> Option<u32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digest_is_stable_and_distinct() {
        let text = Content::Text("hello".into());
        assert_eq!(text.digest_hex(), text.digest_hex());
        assert_ne!(
            text.digest_hex(),
            Content::Text("other".into()).digest_hex()
        );
        assert_ne!(text.digest_hex(), Content::Png(vec![1, 2, 3]).digest_hex());
    }

    #[test]
    fn kinds() {
        assert_eq!(Content::Text(String::new()).kind(), "text");
        assert_eq!(Content::Png(Vec::new()).kind(), "png");
    }
}
