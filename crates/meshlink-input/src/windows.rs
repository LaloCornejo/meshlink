//! Windows input injection through `SendInput`.
//!
//! Input lands in the foreground user session. Elevated windows reject it
//! because of UIPI. The UAC desktop is out of scope.

#![allow(unsafe_code)]

use std::mem::size_of;
use std::sync::OnceLock;

use ::windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use ::windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
use meshlink_proto::{ButtonEvent, DisplayInfo, KeyEvent, ScrollEvent, TextEvent};

/// Windows does not gate injection behind a permission prompt.
#[must_use]
pub fn accessibility_trusted() -> bool {
    true
}

/// No-op on Windows.
pub fn open_accessibility_settings() {}

/// The primary display.
#[must_use]
#[allow(clippy::cast_sign_loss)]
pub fn displays() -> Vec<DisplayInfo> {
    let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
    let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;
    vec![DisplayInfo {
        id: 0,
        name: "Primary Display".to_owned(),
        x: 0,
        y: 0,
        width,
        height,
        scale: 1.0,
        primary: true,
    }]
}

/// Event sink. `SendInput` is thread-safe, so there is no shared state.
pub struct Injector;

impl Default for Injector {
    fn default() -> Self {
        Self::new()
    }
}

impl Injector {
    #[must_use]
    pub fn new() -> Self {
        static DPI: OnceLock<()> = OnceLock::new();
        DPI.get_or_init(|| {
            let _ = unsafe {
                SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)
            };
        });
        Self
    }

    /// Post one keyboard event.
    #[allow(clippy::cast_possible_truncation)]
    pub fn key(&self, event: &KeyEvent) {
        let Some(vk) = virtual_key(event.usage) else {
            return;
        };
        // Caps Lock toggles on key up. Emit one full press and ignore the up.
        if event.usage == 0x39 {
            if event.down {
                send_key(vk, false, false, None);
                send_key(vk, true, false, None);
            }
            return;
        }
        send_key(vk, !event.down, extended(event.usage), None);
    }

    /// Post a mouse button event at a normalized position.
    #[allow(clippy::cast_possible_truncation)]
    pub fn button(&self, event: &ButtonEvent) {
        let flags = match (event.button, event.down) {
            (0, true) => MOUSEEVENTF_LEFTDOWN,
            (0, false) => MOUSEEVENTF_LEFTUP,
            (1, true) => MOUSEEVENTF_RIGHTDOWN,
            (1, false) => MOUSEEVENTF_RIGHTUP,
            (_, true) => MOUSEEVENTF_MIDDLEDOWN,
            (_, false) => MOUSEEVENTF_MIDDLEUP,
        };
        let combined = MOUSE_EVENT_FLAGS(
            MOUSEEVENTF_MOVE.0 | MOUSEEVENTF_ABSOLUTE.0 | MOUSEEVENTF_VIRTUALDESK.0 | flags.0,
        );
        send_mouse(combined, i32::from(event.x), i32::from(event.y), 0);
    }

    /// Post scroll deltas.
    pub fn scroll(&self, event: &ScrollEvent) {
        if event.dy != 0 {
            send_mouse(MOUSEEVENTF_WHEEL, 0, 0, wheel_data(event.dy));
        }
        if event.dx != 0 {
            send_mouse(MOUSEEVENTF_HWHEEL, 0, 0, wheel_data(event.dx));
        }
    }

    /// Post a Unicode string.
    #[allow(clippy::cast_possible_truncation)]
    pub fn text(&self, event: &TextEvent) {
        for unit in event.text.encode_utf16() {
            send_key(VIRTUAL_KEY(0), false, false, Some(unit));
            send_key(VIRTUAL_KEY(0), true, false, Some(unit));
        }
    }

    /// Move the pointer without a click.
    pub fn move_pointer(&self, _display: u32, x: u16, y: u16) {
        let flags = MOUSE_EVENT_FLAGS(
            MOUSEEVENTF_MOVE.0 | MOUSEEVENTF_ABSOLUTE.0 | MOUSEEVENTF_VIRTUALDESK.0,
        );
        send_mouse(flags, i32::from(x), i32::from(y), 0);
    }
}

fn send_mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: u32) {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

fn send_key(vk: VIRTUAL_KEY, up: bool, extended_key: bool, unicode: Option<u16>) {
    let mut flags = if unicode.is_some() {
        KEYEVENTF_UNICODE.0
    } else {
        KEYEVENTF_SCANCODE.0
    };
    if up {
        flags |= KEYEVENTF_KEYUP.0;
    }
    if extended_key {
        flags |= KEYEVENTF_EXTENDEDKEY.0;
    }
    let scan = unicode.unwrap_or_else(|| {
        unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) }
            .try_into()
            .unwrap_or(0)
    });
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: if unicode.is_some() {
                    VIRTUAL_KEY(0)
                } else {
                    vk
                },
                wScan: scan,
                dwFlags: KEYBD_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

fn wheel_data(pixels: i32) -> u32 {
    let notches = (pixels / 40).clamp(-10, 10);
    let delta = notches * 120;
    u32::from_ne_bytes(delta.to_ne_bytes())
}

const fn virtual_key(usage: u16) -> Option<VIRTUAL_KEY> {
    Some(VIRTUAL_KEY(match usage {
        0x04..=0x1D => 0x41 + (usage - 0x04),
        0x1E..=0x26 => 0x31 + (usage - 0x1E),
        0x27 => 0x30,
        0x28 => 0x0D,
        0x29 => 0x1B,
        0x2A => 0x08,
        0x2B => 0x09,
        0x2C => 0x20,
        0x2D => 0xBD,
        0x2E => 0xBB,
        0x2F => 0xDB,
        0x30 => 0xDD,
        0x31 => 0xDC,
        0x33 => 0xBA,
        0x34 => 0xDE,
        0x35 => 0xC0,
        0x36 => 0xBC,
        0x37 => 0xBE,
        0x38 => 0xBF,
        0x39 => 0x14,
        0x3A..=0x45 => 0x70 + (usage - 0x3A),
        0x49 => 0x2D,
        0x4A => 0x24,
        0x4B => 0x21,
        0x4C => 0x2E,
        0x4D => 0x23,
        0x4E => 0x22,
        0x4F => 0x27,
        0x50 => 0x25,
        0x51 => 0x28,
        0x52 => 0x26,
        0xE0 => 0xA2,
        0xE1 => 0xA0,
        0xE2 => 0xA4,
        0xE3 => 0x5B,
        0xE4 => 0xA3,
        0xE5 => 0xA1,
        0xE6 => 0xA5,
        0xE7 => 0x5C,
        _ => return None,
    }))
}

const fn extended(usage: u16) -> bool {
    matches!(usage, 0x49..=0x52 | 0xE4 | 0xE6 | 0xE7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_letters_and_modifiers() {
        assert_eq!(virtual_key(0x04).map(|vk| vk.0), Some(0x41));
        assert_eq!(virtual_key(0x1D).map(|vk| vk.0), Some(0x5A));
        assert_eq!(virtual_key(0x28).map(|vk| vk.0), Some(0x0D));
        assert_eq!(virtual_key(0xE3).map(|vk| vk.0), Some(0x5B));
        assert!(virtual_key(0xFFFF).is_none());
    }

    #[test]
    fn extended_keys() {
        assert!(extended(0x50));
        assert!(extended(0xE4));
        assert!(!extended(0x04));
    }
}

/// Edge capture arrives with the low-level hooks in M4b.
pub fn start_edge_capture(
    _side: crate::EdgeSide,
    _width: f64,
    _height: f64,
    _sender: tokio::sync::mpsc::UnboundedSender<crate::EdgeEvent>,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "Windows edge capture is not implemented yet",
    ))
}
