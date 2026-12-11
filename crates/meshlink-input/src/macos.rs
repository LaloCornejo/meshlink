//! macOS input injection through Core Graphics.
//!
//! Requires Accessibility trust. Posting silently does nothing without it.
//! Secure input fields and the login window are out of scope by platform rule.

#![allow(unsafe_code)]

use std::collections::BTreeSet;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use core_graphics::display::CGDisplay;
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, ScrollEventUnit,
};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::{CGPoint, CGRect};
use core_graphics::sys::CGEventRef;
use foreign_types::ForeignType;
use meshlink_proto::{ButtonEvent, DisplayInfo, KeyEvent, ScrollEvent, TextEvent};

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceKeyState(state: u32, key: u16) -> bool;
    fn CGEventSourceFlagsState(state: u32) -> u64;
}

extern "C" {
    fn CGEventKeyboardSetUnicodeString(
        event: CGEventRef,
        string_len: libc::c_ulong,
        unicode_string: *const u16,
    );
}

/// Whether the process may post events.
#[must_use]
pub fn accessibility_trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Open the Accessibility pane so the user can add this binary.
pub fn open_accessibility_settings() {
    let _ = Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

/// Whether the local Ctrl+Option+H home chord is held.
#[must_use]
pub fn home_shortcut_pressed() -> bool {
    const HID: u32 = 1;
    const CONTROL: u64 = 0x0004_0000;
    const ALTERNATE: u64 = 0x0008_0000;
    let flags = unsafe { CGEventSourceFlagsState(HID) };
    let key = unsafe { CGEventSourceKeyState(HID, 0x04) };
    key && flags & CONTROL != 0 && flags & ALTERNATE != 0
}

/// Move the local pointer to the center of the main display.
pub fn warp_cursor_home() {
    let bounds = CGDisplay::main().bounds();
    unsafe {
        let _ = CGWarpMouseCursorPosition(CGPoint::new(
            bounds.origin.x + bounds.size.width / 2.0,
            bounds.origin.y + bounds.size.height / 2.0,
        ));
    }
}

/// Active displays in the global coordinate space.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn displays() -> Vec<DisplayInfo> {
    let ids = CGDisplay::active_displays().unwrap_or_default();
    let main_id = CGDisplay::main().id;
    ids.iter()
        .enumerate()
        .map(|(index, id)| {
            let bounds = CGDisplay::new(*id).bounds();
            DisplayInfo {
                id: *id,
                name: if *id == main_id {
                    "Main Display".to_owned()
                } else {
                    format!("Display {}", index + 1)
                },
                x: bounds.origin.x.round() as i32,
                y: bounds.origin.y.round() as i32,
                width: bounds.size.width.round() as u32,
                height: bounds.size.height.round() as u32,
                scale: 1.0,
                primary: *id == main_id,
            }
        })
        .collect()
}

#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
struct State {
    shift: bool,
    control: bool,
    alt: bool,
    meta: bool,
    caps: bool,
    last: CGPoint,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u8>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            shift: false,
            control: false,
            alt: false,
            meta: false,
            caps: false,
            last: CGPoint::new(0.0, 0.0),
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
        }
    }
}

impl State {
    fn flags(&self) -> CGEventFlags {
        let mut flags = CGEventFlags::empty();
        if self.shift {
            flags |= CGEventFlags::CGEventFlagShift;
        }
        if self.control {
            flags |= CGEventFlags::CGEventFlagControl;
        }
        if self.alt {
            flags |= CGEventFlags::CGEventFlagAlternate;
        }
        if self.meta {
            flags |= CGEventFlags::CGEventFlagCommand;
        }
        if self.caps {
            flags |= CGEventFlags::CGEventFlagAlphaShift;
        }
        flags
    }
}

/// Thread-safe event sink.
pub struct Injector {
    state: Mutex<State>,
}

impl Default for Injector {
    fn default() -> Self {
        Self::new()
    }
}

impl Injector {
    #[must_use]
    pub fn new() -> Self {
        let main = CGDisplay::main().bounds();
        Self {
            state: Mutex::new(State {
                last: CGPoint::new(
                    main.origin.x + main.size.width / 2.0,
                    main.origin.y + main.size.height / 2.0,
                ),
                ..State::default()
            }),
        }
    }

    /// Post one keyboard event.
    pub fn key(&self, event: &KeyEvent) {
        let Some(code) = keycode(event.usage) else {
            return;
        };
        let mut state = self.state.lock().expect("input state");
        if event.usage != 0x39 {
            if event.down {
                state.keys.insert(event.usage);
            } else {
                state.keys.remove(&event.usage);
            }
        }
        match event.usage {
            0xE0 | 0xE4 => state.control = event.down,
            0xE1 | 0xE5 => state.shift = event.down,
            0xE2 | 0xE6 => state.alt = event.down,
            0xE3 | 0xE7 => state.meta = event.down,
            0x39 if event.down => state.caps = !state.caps,
            _ => {}
        }
        let flags = state.flags();
        drop(state);

        let source = source();
        if let Ok(cg) = CGEvent::new_keyboard_event(source, code, event.down) {
            cg.set_flags(flags);
            cg.post(CGEventTapLocation::HID);
        }
    }

    /// Post a mouse button event at a normalized position.
    #[allow(clippy::cast_possible_truncation)]
    pub fn button(&self, event: &ButtonEvent) {
        let point = point_for(event.display, event.x, event.y);
        let (down_type, up_type, button) = match event.button {
            0 => (
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGMouseButton::Left,
            ),
            1 => (
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGMouseButton::Right,
            ),
            _ => (
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
                CGMouseButton::Center,
            ),
        };
        let source = source();
        if event.down {
            if let Ok(moved) =
                CGEvent::new_mouse_event(source.clone(), CGEventType::MouseMoved, point, button)
            {
                moved.post(CGEventTapLocation::HID);
            }
        }
        let mouse_type = if event.down { down_type } else { up_type };
        if let Ok(cg) = CGEvent::new_mouse_event(source, mouse_type, point, button) {
            cg.post(CGEventTapLocation::HID);
        }
        if let Ok(mut state) = self.state.lock() {
            state.last = point;
            if event.down {
                state.buttons.insert(event.button);
            } else {
                state.buttons.remove(&event.button);
            }
        }
    }

    /// Release every key and button this injector pressed.
    pub fn release_all(&self) {
        let (keys, buttons, point): (Vec<u16>, Vec<u8>, CGPoint) = {
            let mut state = self.state.lock().expect("input state");
            state.shift = false;
            state.control = false;
            state.alt = false;
            state.meta = false;
            (
                state.keys.iter().copied().collect(),
                state.buttons.iter().copied().collect(),
                state.last,
            )
        };
        for usage in keys {
            if let Some(code) = keycode(usage) {
                if let Ok(cg) = CGEvent::new_keyboard_event(source(), code, false) {
                    cg.post(CGEventTapLocation::HID);
                }
            }
        }
        for button in buttons {
            let (up_type, mouse) = match button {
                1 => (CGEventType::RightMouseUp, CGMouseButton::Right),
                2 => (CGEventType::OtherMouseUp, CGMouseButton::Center),
                _ => (CGEventType::LeftMouseUp, CGMouseButton::Left),
            };
            if let Ok(cg) = CGEvent::new_mouse_event(source(), up_type, point, mouse) {
                cg.post(CGEventTapLocation::HID);
            }
        }
    }

    /// Post a scroll event at the last known pointer position.
    pub fn scroll(&self, event: &ScrollEvent) {
        let point = self
            .state
            .lock()
            .map_or_else(|_| CGPoint::new(0.0, 0.0), |state| state.last);
        let source = source();
        if let Ok(cg) =
            CGEvent::new_scroll_event(source, ScrollEventUnit::PIXEL, 2, event.dy, event.dx, 0)
        {
            cg.set_location(point);
            cg.post(CGEventTapLocation::HID);
        }
    }

    /// Post a Unicode string.
    pub fn text(&self, event: &TextEvent) {
        let utf16: Vec<u16> = event.text.encode_utf16().collect();
        if utf16.is_empty() {
            return;
        }
        let source = source();
        if let Ok(cg) = CGEvent::new_keyboard_event(source.clone(), 0, true) {
            unsafe {
                CGEventKeyboardSetUnicodeString(
                    cg.as_ptr(),
                    utf16.len() as libc::c_ulong,
                    utf16.as_ptr(),
                );
            }
            cg.post(CGEventTapLocation::HID);
        }
        if let Ok(cg) = CGEvent::new_keyboard_event(source, 0, false) {
            cg.post(CGEventTapLocation::HID);
        }
    }

    /// Move the pointer without a click.
    pub fn move_pointer(&self, display: u32, x: u16, y: u16) {
        let point = point_for(display, x, y);
        let source = source();
        if let Ok(cg) =
            CGEvent::new_mouse_event(source, CGEventType::MouseMoved, point, CGMouseButton::Left)
        {
            cg.post(CGEventTapLocation::HID);
        }
        if let Ok(mut state) = self.state.lock() {
            state.last = point;
        }
    }
}

fn source() -> CGEventSource {
    CGEventSource::new(CGEventSourceStateID::HIDSystemState)
        .or_else(|()| CGEventSource::new(CGEventSourceStateID::Private))
        .expect("event source")
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn point_for(display: u32, x: u16, y: u16) -> CGPoint {
    let bounds = bounds_for(display);
    CGPoint::new(
        bounds.origin.x + f64::from(x) / 65535.0 * bounds.size.width,
        bounds.origin.y + f64::from(y) / 65535.0 * bounds.size.height,
    )
}

fn bounds_for(display: u32) -> CGRect {
    let ids = CGDisplay::active_displays().unwrap_or_default();
    let id = ids
        .get(display as usize)
        .copied()
        .unwrap_or_else(|| CGDisplay::main().id);
    CGDisplay::new(id).bounds()
}

/// USB HID usage ids to macOS virtual key codes for the ANSI layout.
#[must_use]
pub const fn keycode(usage: u16) -> Option<u16> {
    Some(match usage {
        0x04 => 0x00,
        0x05 => 0x0B,
        0x06 => 0x08,
        0x07 => 0x02,
        0x08 => 0x0E,
        0x09 => 0x03,
        0x0A => 0x05,
        0x0B => 0x04,
        0x0C => 0x22,
        0x0D => 0x26,
        0x0E => 0x28,
        0x0F => 0x25,
        0x10 => 0x2E,
        0x11 => 0x2D,
        0x12 => 0x1F,
        0x13 => 0x23,
        0x14 => 0x0C,
        0x15 => 0x0F,
        0x16 => 0x01,
        0x17 => 0x11,
        0x18 => 0x20,
        0x19 => 0x09,
        0x1A => 0x0D,
        0x1B => 0x07,
        0x1C => 0x10,
        0x1D => 0x06,
        0x1E => 0x12,
        0x1F => 0x13,
        0x20 => 0x14,
        0x21 => 0x15,
        0x22 => 0x17,
        0x23 => 0x16,
        0x24 => 0x1A,
        0x25 => 0x1C,
        0x26 => 0x19,
        0x27 => 0x1D,
        0x28 => 0x24,
        0x29 => 0x35,
        0x2A => 0x33,
        0x2B => 0x30,
        0x2C => 0x31,
        0x2D => 0x1B,
        0x2E => 0x18,
        0x2F => 0x21,
        0x30 => 0x1E,
        0x31 => 0x2A,
        0x33 => 0x29,
        0x34 => 0x27,
        0x35 => 0x32,
        0x36 => 0x2B,
        0x37 => 0x2F,
        0x38 => 0x2C,
        0x39 => 0x39,
        0x3A => 0x7A,
        0x3B => 0x78,
        0x3C => 0x63,
        0x3D => 0x76,
        0x3E => 0x60,
        0x3F => 0x61,
        0x40 => 0x62,
        0x41 => 0x64,
        0x42 => 0x65,
        0x43 => 0x6D,
        0x44 => 0x67,
        0x45 => 0x6F,
        0x49 => 0x72,
        0x4A => 0x73,
        0x4B => 0x74,
        0x4C => 0x75,
        0x4D => 0x77,
        0x4E => 0x79,
        0x4F => 0x7C,
        0x50 => 0x7B,
        0x51 => 0x7D,
        0x52 => 0x7E,
        0xE0 => 0x3B,
        0xE1 => 0x38,
        0xE2 => 0x3A,
        0xE3 => 0x37,
        0xE4 => 0x3E,
        0xE5 => 0x3C,
        0xE6 => 0x3D,
        0xE7 => 0x36,
        _ => return None,
    })
}

// MARK: - Edge capture

use crate::{EdgeEvent, EdgeSide};
use core_foundation::runloop::CFRunLoop;

static CANCEL_EDGE: AtomicBool = AtomicBool::new(false);

/// Return the edge capture to local input and move the cursor home.
pub fn cancel_edge_capture() {
    CANCEL_EDGE.store(true, Ordering::SeqCst);
    warp_cursor_home();
}
use core_graphics::event::{
    CGEventTap, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy, CallbackResult, EventField,
};
use std::cell::Cell;
use tokio::sync::mpsc::UnboundedSender;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint) -> i32;
}

fn warp_cursor(x: f64, y: f64) {
    unsafe {
        CGWarpMouseCursorPosition(CGPoint::new(x, y));
    }
}

fn keycode_of(event: &core_graphics::event::CGEvent) -> u16 {
    u16::try_from(event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE))
        .unwrap_or(0xFFFF)
}

/// Install an active event tap that forwards input while the pointer is on the
/// neighbor and suppresses it locally.
///
/// `Ctrl+Option+Esc` releases everything and stays local.
pub fn start_boundary_capture(
    _boundary: i32,
    _sender: UnboundedSender<EdgeEvent>,
) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "boundary capture needs Windows",
    ))
}

#[allow(
    clippy::too_many_lines,
    clippy::if_not_else,
    reason = "the CoreGraphics tap state machine is easier to audit in one place"
)]
pub fn start_edge_capture(
    side: EdgeSide,
    width: f64,
    height: f64,
    sender: UnboundedSender<EdgeEvent>,
) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("meshlink-edge".to_owned())
        .spawn(move || {
            let remote = Cell::new(false);
            let vx = Cell::new(0.0_f64);
            let vy = Cell::new(0.5_f64);

            let events = vec![
                CGEventType::MouseMoved,
                CGEventType::LeftMouseDragged,
                CGEventType::RightMouseDragged,
                CGEventType::OtherMouseDragged,
                CGEventType::LeftMouseDown,
                CGEventType::LeftMouseUp,
                CGEventType::RightMouseDown,
                CGEventType::RightMouseUp,
                CGEventType::OtherMouseDown,
                CGEventType::OtherMouseUp,
                CGEventType::ScrollWheel,
                CGEventType::KeyDown,
                CGEventType::KeyUp,
                CGEventType::FlagsChanged,
            ];

            let result = CGEventTap::with_enabled(
                CGEventTapLocation::HID,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                events,
                move |_proxy: CGEventTapProxy,
                      kind: CGEventType,
                      event: &core_graphics::event::CGEvent| {
                    if CANCEL_EDGE.swap(false, Ordering::SeqCst) {
                        remote.set(false);
                        return CallbackResult::Keep;
                    }
                    let point = event.location();
                    match kind {
                        CGEventType::MouseMoved
                        | CGEventType::LeftMouseDragged
                        | CGEventType::RightMouseDragged
                        | CGEventType::OtherMouseDragged => {
                            if !remote.get() {
                                let at_edge = match side {
                                    EdgeSide::Left => point.x <= 2.0,
                                    EdgeSide::Right => point.x >= width - 2.0,
                                    EdgeSide::Top => point.y <= 2.0,
                                    EdgeSide::Bottom => point.y >= height - 2.0,
                                };
                                if at_edge {
                                    remote.set(true);
                                    let (start_x, start_y) = match side {
                                        EdgeSide::Left => (1.0, (point.y / height).clamp(0.0, 1.0)),
                                        EdgeSide::Right => {
                                            (0.0, (point.y / height).clamp(0.0, 1.0))
                                        }
                                        EdgeSide::Top => ((point.x / width).clamp(0.0, 1.0), 1.0),
                                        EdgeSide::Bottom => {
                                            ((point.x / width).clamp(0.0, 1.0), 0.0)
                                        }
                                    };
                                    vx.set(start_x);
                                    vy.set(start_y);
                                    let _ = sender.send(EdgeEvent::Enter {
                                        x: vx.get(),
                                        y: vy.get(),
                                    });
                                    return CallbackResult::Drop;
                                }
                                CallbackResult::Keep
                            } else {
                                let dx = i32::try_from(
                                    event.get_integer_value_field(EventField::MOUSE_EVENT_DELTA_X),
                                )
                                .unwrap_or(0);
                                let dy = i32::try_from(
                                    event.get_integer_value_field(EventField::MOUSE_EVENT_DELTA_Y),
                                )
                                .unwrap_or(0);
                                let next_x = vx.get() + f64::from(dx) / width;
                                let next_y = vy.get() + f64::from(dy) / height;
                                let exit = match side {
                                    EdgeSide::Left => next_x >= 1.0,
                                    EdgeSide::Right => next_x <= 0.0,
                                    EdgeSide::Top => next_y >= 1.0,
                                    EdgeSide::Bottom => next_y <= 0.0,
                                };
                                if exit
                                    && ((side == EdgeSide::Left && vx.get() < 0.97)
                                        || (side == EdgeSide::Right && vx.get() > 0.03)
                                        || (side == EdgeSide::Top && vy.get() < 0.97)
                                        || (side == EdgeSide::Bottom && vy.get() > 0.03))
                                {
                                    remote.set(false);
                                    let (local_x, local_y) = match side {
                                        EdgeSide::Left => (4.0, vy.get() * height),
                                        EdgeSide::Right => (width - 4.0, vy.get() * height),
                                        EdgeSide::Top => (vx.get() * width, 4.0),
                                        EdgeSide::Bottom => (vx.get() * width, height - 4.0),
                                    };
                                    warp_cursor(local_x, local_y);
                                    let _ = sender.send(EdgeEvent::Exit);
                                    return CallbackResult::Drop;
                                }
                                vx.set(next_x.clamp(0.0, 1.0));
                                vy.set(next_y.clamp(0.0, 1.0));
                                let _ = sender.send(EdgeEvent::Move {
                                    x: vx.get(),
                                    y: vy.get(),
                                });
                                CallbackResult::Drop
                            }
                        }
                        CGEventType::LeftMouseDown
                        | CGEventType::LeftMouseUp
                        | CGEventType::RightMouseDown
                        | CGEventType::RightMouseUp
                        | CGEventType::OtherMouseDown
                        | CGEventType::OtherMouseUp => {
                            if remote.get() {
                                let button = match kind {
                                    CGEventType::LeftMouseDown | CGEventType::LeftMouseUp => 0,
                                    CGEventType::RightMouseDown | CGEventType::RightMouseUp => 1,
                                    _ => 2,
                                };
                                let down = matches!(
                                    kind,
                                    CGEventType::LeftMouseDown
                                        | CGEventType::RightMouseDown
                                        | CGEventType::OtherMouseDown
                                );
                                let _ = sender.send(EdgeEvent::Button { button, down });
                                CallbackResult::Drop
                            } else {
                                CallbackResult::Keep
                            }
                        }
                        CGEventType::ScrollWheel => {
                            if remote.get() {
                                let dy = event.get_integer_value_field(
                                    EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_1,
                                );
                                let _ = sender.send(EdgeEvent::Scroll { dx: 0, dy: -dy });
                                CallbackResult::Drop
                            } else {
                                CallbackResult::Keep
                            }
                        }
                        CGEventType::KeyDown => {
                            let code = keycode_of(event);
                            let flags = event.get_flags();
                            let chord = flags.contains(CGEventFlags::CGEventFlagControl)
                                && flags.contains(CGEventFlags::CGEventFlagAlternate);
                            if remote.get() && chord && code == 0x35 {
                                remote.set(false);
                                let (local_x, local_y) = match side {
                                    EdgeSide::Left => (4.0, vy.get() * height),
                                    EdgeSide::Right => (width - 4.0, vy.get() * height),
                                    EdgeSide::Top => (vx.get() * width, 4.0),
                                    EdgeSide::Bottom => (vx.get() * width, height - 4.0),
                                };
                                warp_cursor(local_x, local_y);
                                let _ = sender.send(EdgeEvent::ReleaseAll);
                                return CallbackResult::Drop;
                            }
                            if remote.get() {
                                if let Some(usage) = hid_usage(code) {
                                    let _ = sender.send(EdgeEvent::Key { usage, down: true });
                                }
                                CallbackResult::Drop
                            } else {
                                CallbackResult::Keep
                            }
                        }
                        CGEventType::KeyUp => {
                            if remote.get() {
                                let code = keycode_of(event);
                                if let Some(usage) = hid_usage(code) {
                                    let _ = sender.send(EdgeEvent::Key { usage, down: false });
                                }
                                CallbackResult::Drop
                            } else {
                                CallbackResult::Keep
                            }
                        }
                        CGEventType::FlagsChanged => {
                            if remote.get() {
                                let code = keycode_of(event);
                                let flags = event.get_flags();
                                let (usage, down) = match code {
                                    0x37 | 0x36 => {
                                        (0xE3, flags.contains(CGEventFlags::CGEventFlagCommand))
                                    }
                                    0x38 | 0x3C => {
                                        (0xE1, flags.contains(CGEventFlags::CGEventFlagShift))
                                    }
                                    0x3A | 0x3D => {
                                        (0xE2, flags.contains(CGEventFlags::CGEventFlagAlternate))
                                    }
                                    0x3B | 0x3E => {
                                        (0xE0, flags.contains(CGEventFlags::CGEventFlagControl))
                                    }
                                    0x39 => (0x39, true),
                                    _ => (0, false),
                                };
                                if usage != 0 {
                                    let _ = sender.send(EdgeEvent::Key { usage, down });
                                }
                                CallbackResult::Drop
                            } else {
                                CallbackResult::Keep
                            }
                        }
                        _ => CallbackResult::Keep,
                    }
                },
                CFRunLoop::run_current,
            );

            if result.is_err() {
                eprintln!("event tap could not be installed; grant Accessibility");
            }
        })?;
    Ok(())
}

/// Reverse map from macOS key code to HID usage for the common keys.
#[must_use]
pub const fn hid_usage(keycode: u16) -> Option<u16> {
    Some(match keycode {
        0x00 => 0x04,
        0x0B => 0x05,
        0x08 => 0x06,
        0x02 => 0x07,
        0x0E => 0x08,
        0x03 => 0x09,
        0x05 => 0x0A,
        0x04 => 0x0B,
        0x22 => 0x0C,
        0x26 => 0x0D,
        0x28 => 0x0E,
        0x25 => 0x0F,
        0x2E => 0x10,
        0x2D => 0x11,
        0x1F => 0x12,
        0x23 => 0x13,
        0x0C => 0x14,
        0x0F => 0x15,
        0x01 => 0x16,
        0x11 => 0x17,
        0x20 => 0x18,
        0x09 => 0x19,
        0x0D => 0x1A,
        0x07 => 0x1B,
        0x10 => 0x1C,
        0x06 => 0x1D,
        0x12 => 0x1E,
        0x13 => 0x1F,
        0x14 => 0x20,
        0x15 => 0x21,
        0x17 => 0x22,
        0x16 => 0x23,
        0x1A => 0x24,
        0x1C => 0x25,
        0x19 => 0x26,
        0x1D => 0x27,
        0x24 => 0x28,
        0x35 => 0x29,
        0x33 => 0x2A,
        0x30 => 0x2B,
        0x31 => 0x2C,
        0x1B => 0x2D,
        0x18 => 0x2E,
        0x21 => 0x2F,
        0x1E => 0x30,
        0x2A => 0x31,
        0x29 => 0x33,
        0x27 => 0x34,
        0x32 => 0x35,
        0x2B => 0x36,
        0x2F => 0x37,
        0x2C => 0x38,
        0x39 => 0x39,
        0x7A => 0x3A,
        0x78 => 0x3B,
        0x63 => 0x3C,
        0x76 => 0x3D,
        0x60 => 0x3E,
        0x61 => 0x3F,
        0x62 => 0x40,
        0x64 => 0x41,
        0x65 => 0x42,
        0x6D => 0x43,
        0x67 => 0x44,
        0x6F => 0x45,
        0x73 => 0x4A,
        0x74 => 0x4B,
        0x75 => 0x4C,
        0x77 => 0x4D,
        0x79 => 0x4E,
        0x7C => 0x4F,
        0x7B => 0x50,
        0x7D => 0x51,
        0x7E => 0x52,
        0x3B => 0xE0,
        0x38 => 0xE1,
        0x3A => 0xE2,
        0x37 => 0xE3,
        0x3E => 0xE4,
        0x3C => 0xE5,
        0x3D => 0xE6,
        0x36 => 0xE7,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_letters_and_modifiers() {
        assert_eq!(keycode(0x04), Some(0x00));
        assert_eq!(keycode(0x1D), Some(0x06));
        assert_eq!(keycode(0x28), Some(0x24));
        assert_eq!(keycode(0xE3), Some(0x37));
        assert_eq!(keycode(0xFFFF), None);
    }

    #[test]
    fn modifier_flags_combine() {
        let state = State {
            shift: true,
            meta: true,
            ..State::default()
        };
        let flags = state.flags();
        assert!(flags.contains(CGEventFlags::CGEventFlagShift));
        assert!(flags.contains(CGEventFlags::CGEventFlagCommand));
        assert!(!flags.contains(CGEventFlags::CGEventFlagControl));
    }
}
