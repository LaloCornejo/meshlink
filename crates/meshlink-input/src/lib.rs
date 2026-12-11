//! Input injection and capture hooks.
//!
//! M2 implements macOS (`CGEvent`). M3 implements Windows (`SendInput`).
//! The public surface stays platform-neutral so the session layer never
//! branches on the host OS.

/// macOS backend.
#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub use macos::{
    accessibility_trusted, cancel_edge_capture, displays, home_shortcut_pressed,
    open_accessibility_settings, warp_cursor_home, Injector,
};

/// Windows backend.
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::{
    accessibility_trusted, cancel_edge_capture, displays, home_shortcut_pressed,
    open_accessibility_settings, warp_cursor_home, Injector,
};

/// One captured input event for the edge controller.
#[derive(Debug, Clone, Copy)]
pub enum EdgeEvent {
    /// The pointer crossed into the neighbor; x and y are normalized.
    Enter {
        x: f64,
        y: f64,
    },
    /// Pointer position on the neighbor, normalized.
    Move {
        x: f64,
        y: f64,
    },
    Button {
        button: u8,
        down: bool,
    },
    Scroll {
        dx: i64,
        dy: i64,
    },
    Key {
        usage: u16,
        down: bool,
    },
    /// The pointer returned locally; release everything held remotely.
    Exit,
    /// Emergency hotkey; release everything and stay local.
    ReleaseAll,
}

/// Which local screen edge leads to the neighbor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeSide {
    Left,
    Right,
    Top,
    Bottom,
}

#[cfg(target_os = "macos")]
pub use macos::{start_boundary_capture, start_edge_capture};
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::start_edge_capture;
#[cfg(target_os = "windows")]
pub use windows::{start_boundary_capture, start_edge_capture};

/// Injection backends this build can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// macOS `CGEvent` posting.
    MacOsCoreGraphics,
    /// Windows `SendInput`.
    WindowsSendInput,
    /// Not implemented on this target.
    Unsupported,
}

/// The backend compiled into this build.
#[must_use]
pub const fn current_backend() -> Backend {
    #[cfg(target_os = "macos")]
    {
        Backend::MacOsCoreGraphics
    }
    #[cfg(target_os = "windows")]
    {
        Backend::WindowsSendInput
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        Backend::Unsupported
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_matches_target() {
        #[cfg(target_os = "macos")]
        assert_eq!(current_backend(), Backend::MacOsCoreGraphics);
        #[cfg(target_os = "windows")]
        assert_eq!(current_backend(), Backend::WindowsSendInput);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
mod stub {
    use meshlink_proto::{ButtonEvent, DisplayInfo, KeyEvent, ScrollEvent, TextEvent};

    pub struct Injector;

    impl Injector {
        #[must_use]
        pub fn new() -> Self {
            Self
        }

        pub fn key(&self, _event: &KeyEvent) {}

        pub fn button(&self, _event: &ButtonEvent) {}

        pub fn scroll(&self, _event: &ScrollEvent) {}

        pub fn text(&self, _event: &TextEvent) {}

        pub fn move_pointer(&self, _display: u32, _x: u16, _y: u16) {}
    }

    impl Default for Injector {
        fn default() -> Self {
            Self::new()
        }
    }

    #[must_use]
    pub fn accessibility_trusted() -> bool {
        false
    }

    #[must_use]
    pub fn displays() -> Vec<DisplayInfo> {
        Vec::new()
    }

    pub fn open_accessibility_settings() {}

    pub fn start_boundary_capture(
        _boundary: i32,
        _sender: tokio::sync::mpsc::UnboundedSender<crate::EdgeEvent>,
    ) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "boundary capture needs Windows",
        ))
    }

    pub fn start_edge_capture(
        _side: crate::EdgeSide,
        _width: f64,
        _height: f64,
        _sender: tokio::sync::mpsc::UnboundedSender<crate::EdgeEvent>,
    ) -> std::io::Result<()> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "edge capture needs macOS or Windows",
        ))
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{accessibility_trusted, displays, open_accessibility_settings, Injector};
