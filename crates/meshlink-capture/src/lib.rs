//! Display capture and JPEG encoding.
//!
//! M6a uses `xcap` to grab a monitor and encodes JPEG frames. Hardware H.264
//! arrives in M6b.

#![allow(unsafe_code)]

#[cfg(any(target_os = "macos", target_os = "windows"))]
use anyhow::Context;
use anyhow::Result;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use image::codecs::jpeg::JpegEncoder;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::io::Cursor;
use std::process::{Child, ChildStdout, Command, Stdio};
#[cfg(target_os = "macos")]
use std::sync::OnceLock;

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
    let mut monitors = xcap::Monitor::all().context("list monitors")?;
    // Match the display list sent to controllers: primary first, then x/y.
    monitors.sort_by_key(|monitor| {
        (
            !monitor.is_primary().unwrap_or(false),
            monitor.x().unwrap_or(0),
            monitor.y().unwrap_or(0),
        )
    });
    let monitor = monitors
        .get(usize::from(index))
        .or_else(|| monitors.first())
        .context("no monitor available")?;
    let origin_x = monitor.x().unwrap_or(0);
    let origin_y = monitor.y().unwrap_or(0);
    let mut image = monitor.capture_image().context("capture monitor")?;
    #[cfg(windows)]
    overlay_cursor(&mut image, origin_x, origin_y);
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

/// Windows desktop duplication does not include the cursor. Draw it onto a
/// reusable 32-bit DIB before JPEG encoding.
#[cfg(windows)]
fn overlay_cursor(image: &mut image::RgbaImage, origin_x: i32, origin_y: i32) {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::null_mut;

    use windows::core::BOOL;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSORINFO_FLAGS, CURSOR_SHOWING,
        DI_NORMAL, HCURSOR, HICON, ICONINFO,
    };

    let width = i32::try_from(image.width()).unwrap_or(0);
    let height = i32::try_from(image.height()).unwrap_or(0);
    if width <= 0 || height <= 0 {
        return;
    }

    unsafe {
        let mut cursor = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            flags: CURSORINFO_FLAGS(0),
            hCursor: HCURSOR::default(),
            ptScreenPos: POINT { x: 0, y: 0 },
        };
        if GetCursorInfo(&mut cursor).is_err()
            || cursor.flags.0 & CURSOR_SHOWING.0 == 0
            || cursor.hCursor.is_invalid()
        {
            return;
        }

        let x = cursor.ptScreenPos.x - origin_x;
        let y = cursor.ptScreenPos.y - origin_y;
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }

        let mut info = ICONINFO {
            fIcon: BOOL(0),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: HBITMAP::default(),
            hbmColor: HBITMAP::default(),
        };
        if GetIconInfo(HICON(cursor.hCursor.0), &mut info).is_err() {
            return;
        }
        let delete_masks = || {
            let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
            let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        };

        let mut header = BITMAPINFO::default();
        header.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bits: *mut c_void = null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &header, DIB_RGB_COLORS, &mut bits, None, 0) else {
            delete_masks();
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            delete_masks();
            return;
        }

        let buffer = std::slice::from_raw_parts_mut(
            bits.cast::<u8>(),
            usize::try_from(width * height * 4).unwrap_or(0),
        );
        for (pixel, target) in image.pixels().zip(buffer.chunks_exact_mut(4)) {
            target[0] = pixel[2];
            target[1] = pixel[1];
            target[2] = pixel[0];
            target[3] = 0xFF;
        }

        let hdc: HDC = CreateCompatibleDC(None);
        let old = SelectObject(hdc, HGDIOBJ(bitmap.0));
        let _ = DrawIconEx(
            hdc,
            x - i32::try_from(info.xHotspot).unwrap_or(0),
            y - i32::try_from(info.yHotspot).unwrap_or(0),
            HICON(cursor.hCursor.0),
            0,
            0,
            0,
            None,
            DI_NORMAL,
        );
        SelectObject(hdc, old);
        let _ = DeleteDC(hdc);

        for (source, pixel) in buffer.chunks_exact(4).zip(image.pixels_mut()) {
            *pixel = image::Rgba([source[2], source[1], source[0], 0xFF]);
        }

        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        delete_masks();
    }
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

/// Whether ffmpeg is on the PATH.
#[must_use]
pub fn ffmpeg_available() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// Start a hardware H.264 stream of the main screen.
///
/// Returns the ffmpeg child and its stdout. Kill the child to stop the stream.
#[cfg(target_os = "macos")]
pub fn start_h264(fps: u8, bitrate_kbps: u32) -> Result<(Child, ChildStdout)> {
    let index = screen_index()?;
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-f",
            "avfoundation",
        ])
        .arg("-framerate")
        .arg(fps.to_string())
        .args(["-capture_cursor", "0", "-i"])
        .arg(format!("{index}:none"))
        .args(["-c:v", "h264_videotoolbox", "-b:v"])
        .arg(format!("{bitrate_kbps}k"))
        .args([
            "-g",
            "10",
            "-realtime",
            "1",
            "-pix_fmt",
            "yuv420p",
            "-f",
            "h264",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = command.spawn().context("start ffmpeg")?;
    let stdout = child.stdout.take().context("ffmpeg stdout")?;
    Ok((child, stdout))
}

#[cfg(not(target_os = "macos"))]
pub fn start_h264(_fps: u8, _bitrate_kbps: u32) -> Result<(Child, ChildStdout)> {
    anyhow::bail!("hardware H.264 capture is only implemented on macOS")
}

#[cfg(target_os = "macos")]
fn screen_index() -> Result<u16> {
    static INDEX: OnceLock<u16> = OnceLock::new();
    if let Some(index) = INDEX.get() {
        return Ok(*index);
    }
    let output = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-f",
            "avfoundation",
            "-list_devices",
            "true",
            "-i",
            "",
        ])
        .output()
        .context("list avfoundation devices")?;
    let text = String::from_utf8_lossy(&output.stderr);
    for line in text.lines() {
        if !line.contains("Capture screen") {
            continue;
        }
        if let Some((_, rest)) = line.rsplit_once("] [") {
            if let Some(number) = rest.split(']').next() {
                if let Ok(index) = number.parse::<u16>() {
                    let _ = INDEX.set(index);
                    return Ok(index);
                }
            }
        }
    }
    anyhow::bail!("no 'Capture screen' device found in ffmpeg")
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
