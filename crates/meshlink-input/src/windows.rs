//! Windows input injection through `SendInput`.
//!
//! Input lands in the foreground user session. Elevated windows reject it
//! because of UIPI. The UAC desktop is out of scope.

#![allow(unsafe_code)]

use std::collections::{HashSet, VecDeque};
use std::mem::size_of;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ::windows::core::BOOL;
use ::windows::Win32::Foundation::RECT;
use ::windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};

use ::windows::Win32::Media::timeBeginPeriod;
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
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXSCREEN, SM_CXVIRTUALSCREEN, SM_CYSCREEN,
    SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};
use meshlink_proto::{ButtonEvent, DisplayInfo, KeyEvent, ScrollEvent, TextEvent};

/// Windows does not gate injection behind a permission prompt.
#[must_use]
pub fn accessibility_trusted() -> bool {
    true
}

/// Whether the local Ctrl+Alt+Space home chord is held.
#[must_use]
pub fn home_shortcut_pressed() -> bool {
    let ctrl = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0;
    let alt = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;
    let space = unsafe { GetAsyncKeyState(0x20) } < 0;
    ctrl && alt && space
}

/// Move the local pointer to the center of the primary display.
pub fn warp_cursor_home() {
    let x = unsafe { GetSystemMetrics(SM_CXSCREEN) } / 2;
    let y = unsafe { GetSystemMetrics(SM_CYSCREEN) } / 2;
    unsafe {
        let _ = SetCursorPos(x, y);
    }
    pointer_smoother().reset();
}

/// No-op on Windows.
pub fn open_accessibility_settings() {}

/// All active displays, primary first.
#[must_use]
#[allow(clippy::cast_sign_loss)]
pub fn displays() -> Vec<DisplayInfo> {
    unsafe extern "system" fn collect(
        monitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = unsafe { &mut *(data.0 as *mut Vec<DisplayInfo>) };
        let mut info = MONITORINFO::default();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
            list.push(DisplayInfo {
                id: 0,
                name: String::new(),
                x: info.rcMonitor.left,
                y: info.rcMonitor.top,
                width: (info.rcMonitor.right - info.rcMonitor.left).max(1) as u32,
                height: (info.rcMonitor.bottom - info.rcMonitor.top).max(1) as u32,
                scale: 1.0,
                primary: info.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        BOOL(1)
    }

    let mut list: Vec<DisplayInfo> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM((&mut list as *mut Vec<DisplayInfo>) as isize),
        );
    }

    if list.is_empty() {
        let width = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(1) as u32;
        let height = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(1) as u32;
        list.push(DisplayInfo {
            id: 0,
            name: "Primary Display".to_owned(),
            x: 0,
            y: 0,
            width,
            height,
            scale: 1.0,
            primary: true,
        });
    }

    list.sort_by_key(|display| (!display.primary, display.x, display.y));
    for (index, display) in list.iter_mut().enumerate() {
        display.id = index as u32;
        display.name = if display.primary {
            "Primary Display".to_owned()
        } else {
            format!("Display {}", index + 1)
        };
    }
    list
}

/// Event sink. `SendInput` is thread-safe, so there is no shared state.
pub struct Injector {
    keys: Mutex<HashSet<u16>>,
    buttons: Mutex<HashSet<u8>>,
}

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
        Self {
            keys: Mutex::new(HashSet::new()),
            buttons: Mutex::new(HashSet::new()),
        }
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
        if event.down {
            if let Ok(mut keys) = self.keys.lock() {
                keys.insert(event.usage);
            }
        } else if let Ok(mut keys) = self.keys.lock() {
            keys.remove(&event.usage);
        }
        send_key(vk, !event.down, extended(event.usage), None);
    }

    /// Post a mouse button event at a normalized position.
    #[allow(clippy::cast_possible_truncation)]
    pub fn button(&self, event: &ButtonEvent) {
        // Buttons carry their own position. Drop pending interpolation so the
        // click lands exactly where the controller pressed.
        pointer_smoother().snap(event.x, event.y);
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
        if event.down {
            if let Ok(mut buttons) = self.buttons.lock() {
                buttons.insert(event.button);
            }
        } else if let Ok(mut buttons) = self.buttons.lock() {
            buttons.remove(&event.button);
        }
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

    /// Release every key and button this injector pressed.
    pub fn release_all(&self) {
        let keys: Vec<u16> = self
            .keys
            .lock()
            .map(|mut keys| keys.drain().collect())
            .unwrap_or_default();
        for usage in keys {
            if let Some(vk) = virtual_key(usage) {
                send_key(vk, true, extended(usage), None);
            }
        }
        let buttons: Vec<u8> = self
            .buttons
            .lock()
            .map(|mut buttons| buttons.drain().collect())
            .unwrap_or_default();
        for button in buttons {
            let flag = match button {
                0 => MOUSEEVENTF_LEFTUP,
                1 => MOUSEEVENTF_RIGHTUP,
                _ => MOUSEEVENTF_MIDDLEUP,
            };
            send_mouse(flag, 0, 0, 0);
        }
    }

    /// Move the pointer without a click.
    pub fn move_pointer(&self, _display: u32, x: u16, y: u16) {
        pointer_smoother().push(x, y);
    }
}

/// One received pointer sample, stamped when the target opened the datagram.
#[derive(Clone, Copy)]
struct PointerSample {
    x: f64,
    y: f64,
    at: Instant,
}

struct PointerState {
    queue: VecDeque<PointerSample>,
    applied: Option<(i32, i32)>,
}

/// Replays pointer samples on a 250 Hz clock.
///
/// A controller reports at its device rate, which can be 60 Hz or bursty. The
/// animator interpolates the last segment so the target cursor changes every
/// 4 ms instead of jumping once per datagram. Samples are old by at most one
/// report interval, and a long idle gap resets the queue so the first move
/// after a pause snaps into place.
struct PointerSmoother {
    state: Mutex<PointerState>,
}

const POINTER_TICK: Duration = Duration::from_millis(4);
const POINTER_QUEUE: usize = 3;
const POINTER_IDLE: Duration = Duration::from_millis(80);
const POINTER_MAX_SPAN: f64 = 0.012;

impl PointerSmoother {
    fn new() -> Arc<Self> {
        // Windows sleeps in 15.6 ms ticks unless the process asks for finer
        // resolution. The animator needs 4 ms ticks to fill pointer gaps.
        unsafe {
            let _ = timeBeginPeriod(1);
        }
        let smoother = Arc::new(Self {
            state: Mutex::new(PointerState {
                queue: VecDeque::with_capacity(POINTER_QUEUE),
                applied: None,
            }),
        });
        let worker = Arc::clone(&smoother);
        let _ = std::thread::Builder::new()
            .name("meshlink-pointer".to_owned())
            .spawn(move || worker.run());
        smoother
    }

    fn push(&self, x: u16, y: u16) {
        let now = Instant::now();
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        if state
            .queue
            .back()
            .is_some_and(|last| now.duration_since(last.at) > POINTER_IDLE)
        {
            state.queue.clear();
        }
        if state.queue.len() >= POINTER_QUEUE {
            state.queue.pop_front();
        }
        state.queue.push_back(PointerSample {
            x: f64::from(x),
            y: f64::from(y),
            at: now,
        });
    }

    /// Move the tracking state to `x, y` without sending a move.
    fn snap(&self, x: u16, y: u16) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.queue.clear();
        state.queue.push_back(PointerSample {
            x: f64::from(x),
            y: f64::from(y),
            at: Instant::now(),
        });
        state.applied = Some((i32::from(x), i32::from(y)));
    }

    fn reset(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        state.queue.clear();
        state.applied = None;
    }

    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positions are clamped to the normalized u16 range first"
    )]
    fn run(&self) {
        loop {
            std::thread::sleep(POINTER_TICK);
            let next = {
                let Ok(mut state) = self.state.lock() else {
                    continue;
                };
                let Some(first) = state.queue.front().copied() else {
                    continue;
                };
                let now = Instant::now();
                let point = if state.queue.len() >= 2 {
                    let second = state.queue[1];
                    let span = second
                        .at
                        .duration_since(first.at)
                        .as_secs_f64()
                        .clamp(0.003, POINTER_MAX_SPAN);
                    let elapsed = now.duration_since(second.at).as_secs_f64();
                    let t = (elapsed / span).clamp(0.0, 1.0);
                    if t >= 1.0 {
                        state.queue.pop_front();
                    }
                    (
                        first.x + (second.x - first.x) * t,
                        first.y + (second.y - first.y) * t,
                    )
                } else {
                    (first.x, first.y)
                };
                let (x, y) = (
                    point.0.round().clamp(0.0, 65_535.0) as i32,
                    point.1.round().clamp(0.0, 65_535.0) as i32,
                );
                if state.applied == Some((x, y)) {
                    continue;
                }
                state.applied = Some((x, y));
                (x as u16, y as u16)
            };
            send_pointer(next.0, next.1);
        }
    }
}

fn pointer_smoother() -> &'static Arc<PointerSmoother> {
    static SMOOTHER: OnceLock<Arc<PointerSmoother>> = OnceLock::new();
    SMOOTHER.get_or_init(PointerSmoother::new)
}

fn send_pointer(x: u16, y: u16) {
    let flags = MOUSE_EVENT_FLAGS(
        MOUSEEVENTF_MOVE.0 | MOUSEEVENTF_ABSOLUTE.0 | MOUSEEVENTF_VIRTUALDESK.0,
    );
    send_mouse(flags, i32::from(x), i32::from(y), 0);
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
    // The Windows keys are extended virtual keys. MapVirtualKeyW can return 0
    // for them, and a scancode of 0 is dropped. Send the virtual key instead.
    let is_win = unicode.is_none() && (vk.0 == 0x5B || vk.0 == 0x5C);
    let use_scancode = unicode.is_none() && !is_win;

    let mut flags = if unicode.is_some() {
        KEYEVENTF_UNICODE.0
    } else if use_scancode {
        KEYEVENTF_SCANCODE.0
    } else {
        0
    };
    if up {
        flags |= KEYEVENTF_KEYUP.0;
    }
    if extended_key {
        flags |= KEYEVENTF_EXTENDEDKEY.0;
    }
    let scan = if let Some(unit) = unicode {
        unit
    } else if use_scancode {
        unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) }
            .try_into()
            .unwrap_or(0)
    } else {
        0
    };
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

// MARK: - Edge capture

use std::cell::RefCell;

use ::windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use ::windows::Win32::System::Threading::GetCurrentThreadId;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_ESCAPE, VK_MENU,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetCursorInfo, GetCursorPos, GetMessageW, PostThreadMessageW,
    SetCursorPos, SetWindowsHookExW, ShowCursor, TranslateMessage, UnhookWindowsHookEx, CURSORINFO,
    CURSOR_SHOWING, KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_APP,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::{EdgeEvent, EdgeSide};

thread_local! {
    static EDGE: RefCell<Option<EdgeRuntime>> = RefCell::new(None);
}

static EDGE_THREAD: AtomicU32 = AtomicU32::new(0);

/// Return the hook thread to local input and show its cursor.
pub fn cancel_edge_capture() {
    let id = EDGE_THREAD.load(Ordering::SeqCst);
    if id != 0 {
        unsafe {
            let _ = PostThreadMessageW(id, WM_APP + 1, WPARAM(0), LPARAM(0));
        }
    }
}

struct EdgeRuntime {
    side: EdgeSide,
    boundary: Option<i32>,
    last_x: i32,
    entered_from_left: bool,
    origin_x: i32,
    origin_y: i32,
    width: f64,
    height: f64,
    sender: UnboundedSender<EdgeEvent>,
    remote: bool,
    entered: bool,
    vx: f64,
    vy: f64,
    center: POINT,
    warp_guard: bool,
    cursor_hidden: bool,
}

impl EdgeRuntime {
    fn new(
        side: EdgeSide,
        boundary: Option<i32>,
        last_x: i32,
        origin_x: i32,
        origin_y: i32,
        width: f64,
        height: f64,
        center: POINT,
        sender: UnboundedSender<EdgeEvent>,
    ) -> Self {
        Self {
            side,
            boundary,
            last_x,
            entered_from_left: false,
            origin_x,
            origin_y,
            width,
            height,
            sender,
            remote: false,
            entered: false,
            vx: 0.0,
            vy: 0.5,
            center,
            warp_guard: false,
            cursor_hidden: false,
        }
    }

    fn mouse(&mut self, message: u32, info: &MSLLHOOKSTRUCT) -> bool {
        if info.flags & 1 != 0 {
            return false;
        }
        match message {
            WM_MOUSEMOVE => self.mouse_move(info),
            WM_LBUTTONDOWN => self.button(0, true),
            WM_LBUTTONUP => self.button(0, false),
            WM_RBUTTONDOWN => self.button(1, true),
            WM_RBUTTONUP => self.button(1, false),
            WM_MBUTTONDOWN => self.button(2, true),
            WM_MBUTTONUP => self.button(2, false),
            WM_MOUSEWHEEL => self.wheel(info, false),
            WM_MOUSEHWHEEL => self.wheel(info, true),
            _ => false,
        }
    }

    fn mouse_move(&mut self, info: &MSLLHOOKSTRUCT) -> bool {
        if self.warp_guard {
            let at_center = info.pt.x == self.center.x && info.pt.y == self.center.y;
            self.warp_guard = false;
            if at_center {
                return true;
            }
        }

        let x = f64::from(info.pt.x);
        let y = f64::from(info.pt.y);

        if !self.remote {
            let previous_x = self.last_x;
            self.last_x = info.pt.x;
            if let Some(boundary) = self.boundary {
                let edge = f64::from(boundary);
                let entering_left = x >= edge - 1.0 && f64::from(previous_x) < edge;
                let entering_right = x <= edge + 1.0 && f64::from(previous_x) > edge;
                if !entering_left && !entering_right {
                    return false;
                }
                self.remote = true;
                self.entered = false;
                self.entered_from_left = entering_left;
                self.vx = if entering_left { 0.0 } else { 1.0 };
                self.vy = ((y - f64::from(self.origin_y)) / self.height).clamp(0.0, 1.0);
                let _ = self.sender.send(EdgeEvent::Enter {
                    x: self.vx,
                    y: self.vy,
                });
                self.ensure_hidden();
                self.warp_center();
                return true;
            }

            let at_edge = match self.side {
                EdgeSide::Left => x <= f64::from(self.origin_x) + 1.0,
                EdgeSide::Right => x >= f64::from(self.origin_x) + self.width - 2.0,
                EdgeSide::Top => y <= f64::from(self.origin_y) + 1.0,
                EdgeSide::Bottom => y >= f64::from(self.origin_y) + self.height - 2.0,
            };
            if !at_edge {
                return false;
            }

            self.remote = true;
            self.entered = false;
            self.vx = match self.side {
                EdgeSide::Left => 1.0,
                EdgeSide::Right => 0.0,
                EdgeSide::Top | EdgeSide::Bottom => {
                    ((x - f64::from(self.origin_x)) / self.width).clamp(0.0, 1.0)
                }
            };
            self.vy = match self.side {
                EdgeSide::Top => 1.0,
                EdgeSide::Bottom => 0.0,
                EdgeSide::Left | EdgeSide::Right => {
                    ((y - f64::from(self.origin_y)) / self.height).clamp(0.0, 1.0)
                }
            };
            let _ = self.sender.send(EdgeEvent::Enter {
                x: self.vx,
                y: self.vy,
            });
            self.ensure_hidden();
            self.warp_center();
            return true;
        }

        self.ensure_hidden();
        let dx = x - f64::from(self.center.x);
        let dy = y - f64::from(self.center.y);
        let next_x = self.vx + dx / self.width;
        let next_y_raw = self.vy + dy / self.height;
        let next_y = next_y_raw.clamp(0.0, 1.0);

        if let Some(boundary) = self.boundary {
            let from_left = self.entered_from_left;
            let inside = if from_left {
                next_x > 0.03
            } else {
                next_x < 0.97
            };
            if inside {
                self.entered = true;
            }
            let should_exit = if from_left {
                next_x <= 0.0
            } else {
                next_x >= 1.0
            };
            if self.entered && should_exit {
                self.remote = false;
                self.show_cursor();
                let local_x = boundary + if from_left { -2 } else { 2 };
                let local_y = self.origin_y + (self.vy * self.height) as i32;
                unsafe {
                    let _ = SetCursorPos(local_x, local_y);
                }
                self.warp_guard = true;
                let _ = self.sender.send(EdgeEvent::Exit);
                return true;
            }
            self.vx = next_x.clamp(0.0, 1.0);
            self.vy = next_y;
            let _ = self.sender.send(EdgeEvent::Move {
                x: self.vx,
                y: self.vy,
            });
            self.warp_center();
            return true;
        }

        let inside = match self.side {
            EdgeSide::Left => next_x < 0.97,
            EdgeSide::Right => next_x > 0.03,
            EdgeSide::Top => next_y_raw < 0.97,
            EdgeSide::Bottom => next_y_raw > 0.03,
        };
        if inside {
            self.entered = true;
        }

        let should_exit = self.entered
            && match self.side {
                EdgeSide::Left => next_x >= 1.0,
                EdgeSide::Right => next_x <= 0.0,
                EdgeSide::Top => next_y_raw >= 1.0,
                EdgeSide::Bottom => next_y_raw <= 0.0,
            };

        if should_exit {
            self.remote = false;
            self.show_cursor();
            let (local_x, local_y) = match self.side {
                EdgeSide::Left => (
                    self.origin_x + 2,
                    self.origin_y + (self.vy * self.height) as i32,
                ),
                EdgeSide::Right => (
                    self.origin_x + self.width as i32 - 2,
                    self.origin_y + (self.vy * self.height) as i32,
                ),
                EdgeSide::Top => (
                    self.origin_x + (self.vx * self.width) as i32,
                    self.origin_y + 2,
                ),
                EdgeSide::Bottom => (
                    self.origin_x + (self.vx * self.width) as i32,
                    self.origin_y + self.height as i32 - 2,
                ),
            };
            unsafe {
                let _ = SetCursorPos(local_x, local_y);
            }
            self.warp_guard = true;
            let _ = self.sender.send(EdgeEvent::Exit);
            return true;
        }

        self.vx = next_x.clamp(0.0, 1.0);
        self.vy = next_y;
        let _ = self.sender.send(EdgeEvent::Move {
            x: self.vx,
            y: self.vy,
        });
        self.warp_center();
        true
    }

    fn button(&mut self, button: u8, down: bool) -> bool {
        if !self.remote {
            return false;
        }
        let _ = self.sender.send(EdgeEvent::Button { button, down });
        true
    }

    fn wheel(&mut self, info: &MSLLHOOKSTRUCT, horizontal: bool) -> bool {
        if !self.remote {
            return false;
        }
        let raw = i64::from((info.mouseData >> 16) as u16 as i16) / 3;
        let _ = if horizontal {
            self.sender.send(EdgeEvent::Scroll { dx: raw, dy: 0 })
        } else {
            self.sender.send(EdgeEvent::Scroll { dx: 0, dy: -raw })
        };
        true
    }

    fn keyboard(&mut self, message: u32, info: &KBDLLHOOKSTRUCT) -> bool {
        if !self.remote {
            return false;
        }
        if info.flags.0 & 0x10 != 0 {
            return false;
        }

        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let vk = info.vkCode as u16;
        let ctrl = unsafe { GetAsyncKeyState(i32::from(VK_CONTROL.0)) } < 0;
        let alt = unsafe { GetAsyncKeyState(i32::from(VK_MENU.0)) } < 0;

        if down && vk == VK_ESCAPE.0 && ctrl && alt {
            self.remote = false;
            self.show_cursor();
            let (local_x, local_y) = match self.side {
                EdgeSide::Left => (
                    self.origin_x + 2,
                    self.origin_y + (self.vy * self.height) as i32,
                ),
                EdgeSide::Right => (
                    self.origin_x + self.width as i32 - 2,
                    self.origin_y + (self.vy * self.height) as i32,
                ),
                EdgeSide::Top => (
                    self.origin_x + (self.vx * self.width) as i32,
                    self.origin_y + 2,
                ),
                EdgeSide::Bottom => (
                    self.origin_x + (self.vx * self.width) as i32,
                    self.origin_y + self.height as i32 - 2,
                ),
            };
            unsafe {
                let _ = SetCursorPos(local_x, local_y);
            }
            self.warp_guard = true;
            let _ = self.sender.send(EdgeEvent::ReleaseAll);
            return true;
        }

        // Home shortcut: Ctrl+Alt+Space. H is avoided because Win+H is voice typing.
        if down && vk == 0x20 && ctrl && alt {
            self.remote = false;
            self.show_cursor();
            unsafe {
                let _ = SetCursorPos(self.center.x, self.center.y);
            }
            self.warp_guard = true;
            let _ = self.sender.send(EdgeEvent::ReleaseAll);
            return true;
        }

        if let Some(usage) = hid_usage(vk) {
            let _ = self.sender.send(EdgeEvent::Key { usage, down });
        }
        true
    }

    fn return_local(&mut self) {
        self.remote = false;
        self.entered = false;
        self.show_cursor();
        let _ = self.sender.send(EdgeEvent::ReleaseAll);
        self.warp_center();
    }

    fn warp_center(&mut self) {
        unsafe {
            let _ = SetCursorPos(self.center.x, self.center.y);
        }
        self.warp_guard = true;
    }

    fn ensure_hidden(&mut self) {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..CURSORINFO::default()
        };
        let visible =
            unsafe { GetCursorInfo(&mut info) }.is_ok() && info.flags.0 & CURSOR_SHOWING.0 != 0;
        if visible {
            unsafe {
                ShowCursor(false);
            }
            self.cursor_hidden = true;
        }
    }

    fn show_cursor(&mut self) {
        if !self.cursor_hidden {
            return;
        }
        for _ in 0..12 {
            let mut info = CURSORINFO {
                cbSize: size_of::<CURSORINFO>() as u32,
                ..CURSORINFO::default()
            };
            let visible =
                unsafe { GetCursorInfo(&mut info) }.is_ok() && info.flags.0 & CURSOR_SHOWING.0 != 0;
            if visible {
                break;
            }
            unsafe {
                ShowCursor(true);
            }
        }
        self.cursor_hidden = false;
    }
}

impl Drop for EdgeRuntime {
    fn drop(&mut self) {
        self.show_cursor();
    }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    let handled = EDGE.with(|cell| {
        let mut cell = cell.borrow_mut();
        match cell.as_mut() {
            Some(edge) => {
                let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
                edge.mouse(wparam.0 as u32, info)
            }
            None => false,
        }
    });
    if handled {
        LRESULT(1)
    } else {
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 {
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }
    let handled = EDGE.with(|cell| {
        let mut cell = cell.borrow_mut();
        match cell.as_mut() {
            Some(edge) => {
                let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
                edge.keyboard(wparam.0 as u32, info)
            }
            None => false,
        }
    });
    if handled {
        LRESULT(1)
    } else {
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }
}

/// Install low-level mouse and keyboard hooks on a message-loop thread.
pub fn start_edge_capture(
    side: EdgeSide,
    _width: f64,
    _height: f64,
    sender: UnboundedSender<EdgeEvent>,
) -> std::io::Result<()> {
    start_capture(side, None, sender)
}

/// Enter the neighbor when the local pointer crosses an internal monitor
/// boundary. The boundary is in virtual-desktop pixels.
pub fn start_boundary_capture(
    boundary: i32,
    sender: UnboundedSender<EdgeEvent>,
) -> std::io::Result<()> {
    start_capture(EdgeSide::Right, Some(boundary), sender)
}

fn start_capture(
    side: EdgeSide,
    boundary: Option<i32>,
    sender: UnboundedSender<EdgeEvent>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("meshlink-edge-hooks".to_owned())
        .spawn(move || {
            let origin_x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
            let origin_y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
            let width = f64::from(unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) }.max(1));
            let height = f64::from(unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) }.max(1));
            let center = POINT {
                x: unsafe { GetSystemMetrics(SM_CXSCREEN) } / 2,
                y: unsafe { GetSystemMetrics(SM_CYSCREEN) } / 2,
            };
            let mut last_point = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut last_point);
            }
            EDGE.with(|cell| {
                *cell.borrow_mut() = Some(EdgeRuntime::new(
                    side,
                    boundary,
                    last_point.x,
                    origin_x,
                    origin_y,
                    width,
                    height,
                    center,
                    sender,
                ));
            });

            let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) };
            let keyboard =
                unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0) };

            let (mouse, keyboard) = match (mouse, keyboard) {
                (Ok(mouse), Ok(keyboard)) => (mouse, keyboard),
                _ => {
                    eprintln!("meshlink edge: could not install low-level hooks");
                    EDGE.with(|cell| {
                        *cell.borrow_mut() = None;
                    });
                    return;
                }
            };

            EDGE_THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);

            let mut message = MSG::default();
            loop {
                let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
                if result.0 <= 0 {
                    break;
                }
                if message.message == WM_APP + 1 {
                    EDGE.with(|cell| {
                        if let Some(edge) = cell.borrow_mut().as_mut() {
                            edge.return_local();
                        }
                    });
                    continue;
                }
                unsafe {
                    let _ = TranslateMessage(&message);
                    let _ = DispatchMessageW(&message);
                }
            }
            EDGE_THREAD.store(0, Ordering::SeqCst);

            unsafe {
                let _ = UnhookWindowsHookEx(mouse);
                let _ = UnhookWindowsHookEx(keyboard);
            }
            EDGE.with(|cell| {
                *cell.borrow_mut() = None;
            });
        })
        .map(|_| ())
        .map_err(std::io::Error::other)
}

#[must_use]
fn hid_usage(vk: u16) -> Option<u16> {
    Some(match vk {
        0x41..=0x5A => 0x04 + (vk - 0x41),
        0x31..=0x39 => 0x1E + (vk - 0x31),
        0x30 => 0x27,
        0x0D => 0x28,
        0x1B => 0x29,
        0x08 => 0x2A,
        0x09 => 0x2B,
        0x20 => 0x2C,
        0xBA => 0x33,
        0xBB => 0x2E,
        0xBC => 0x36,
        0xBD => 0x2D,
        0xBE => 0x37,
        0xBF => 0x38,
        0xC0 => 0x35,
        0xDB => 0x2F,
        0xDC => 0x31,
        0xDD => 0x30,
        0xDE => 0x34,
        0xA0 | 0x10 => 0xE1,
        0xA1 => 0xE5,
        0xA2 | 0x11 => 0xE0,
        0xA3 => 0xE4,
        0xA4 | 0x12 => 0xE2,
        0xA5 => 0xE6,
        0x5B => 0xE3,
        0x5C => 0xE7,
        0x14 => 0x39,
        0x25 => 0x50,
        0x26 => 0x52,
        0x27 => 0x4F,
        0x28 => 0x51,
        0x24 => 0x4A,
        0x23 => 0x4D,
        0x21 => 0x4B,
        0x22 => 0x4E,
        0x2E => 0x4C,
        0x2D => 0x49,
        0x70..=0x7B => 0x3A + (vk - 0x70),
        _ => return None,
    })
}
