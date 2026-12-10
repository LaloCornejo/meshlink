//! Display capture and JPEG encoding.
//!
//! M6a uses `xcap` to grab a monitor and encodes JPEG frames. Hardware H.264
//! arrives in M6b.

#![allow(unsafe_code)]

use anyhow::{Context, Result};
use image::codecs::jpeg::JpegEncoder;
use std::io::Cursor;

/// A display the target can share.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    pub id: u32,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub primary: bool,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn displays() -> Result<Vec<Display>> {
    let monitors = xcap::Monitor::all().context("list monitors")?;
    Ok(monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| Display {
            id: monitor.id().unwrap_or(u32::try_from(index).unwrap_or(0)),
            name: monitor
                .name()
                .unwrap_or_else(|_| format!("Display {}", index + 1)),
            width: monitor.width().unwrap_or(0),
            height: monitor.height().unwrap_or(0),
            primary: index == 0,
        })
        .collect())
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn displays() -> Result<Vec<Display>> {
    anyhow::bail!("screen capture is not supported on this platform")
}

/// Capture one monitor and encode a JPEG. Returns width, height, bytes.
#[cfg(any(target_os = "macos", target_os = "windows"))]
pub fn capture_jpeg(index: u8, quality: u8) -> Result<(u32, u32, Vec<u8>)> {
    let monitors = xcap::Monitor::all().context("list monitors")?;
    let monitor = monitors
        .get(usize::from(index))
        .or_else(|| monitors.first())
        .context("no monitor available")?;
    let image = monitor.capture_image().context("capture monitor")?;
    let (width, height) = (image.width(), image.height());
    let mut cursor = Cursor::new(Vec::new());
    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality.clamp(10, 95));
    encoder.encode_image(&image).context("encode jpeg")?;
    Ok((width, height, cursor.into_inner()))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn capture_jpeg(_index: u8, _quality: u8) -> Result<(u32, u32, Vec<u8>)> {
    anyhow::bail!("screen capture is not supported on this platform")
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

/// Whether the process may record the screen.
#[cfg(target_os = "macos")]
pub fn screen_recording_trusted() -> bool {
    unsafe { CGPreflightScreenCaptureAccess() }
}

#[cfg(not(target_os = "macos"))]
pub fn screen_recording_trusted() -> bool {
    true
}

/// Ask the system for Screen Recording permission.
#[cfg(target_os = "macos")]
pub fn request_screen_recording() -> bool {
    unsafe { CGRequestScreenCaptureAccess() }
}

#[cfg(not(target_os = "macos"))]
pub fn request_screen_recording() -> bool {
    true
}

/// Encoders planned for 1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoder {
    Mjpeg,
    H264Hardware,
}

impl Encoder {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mjpeg => "mjpeg",
            Self::H264Hardware => "h264",
        }
    }
}
