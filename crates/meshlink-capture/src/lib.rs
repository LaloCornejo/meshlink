//! Display capture and video encoding.
//!
//! M7 uses `ScreenCaptureKit` on macOS and Windows Graphics Capture on Windows.
//! M6a starts with MJPEG to validate the transport before hardware H.264.

/// A display the target can share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

/// Capture pipeline state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pipeline {
    Stopped,
    Starting,
    Running,
    Failed,
}

/// Encoders planned for 1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    Mjpeg,
    H264Hardware,
}

impl Encoder {
    /// MIME-ish label used on the wire.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mjpeg => "mjpeg",
            Self::H264Hardware => "h264",
        }
    }
}
