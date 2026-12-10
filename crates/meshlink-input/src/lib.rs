//! Input injection and capture hooks.
//!
//! M2 implements macOS (`CGEvent`). M3 implements Windows (`SendInput`).
//! The public surface stays platform-neutral so the session layer never
//! branches on the host OS.

/// macOS backend.
#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub use macos::{accessibility_trusted, displays, open_accessibility_settings, Injector};

/// Windows backend.
#[cfg(target_os = "windows")]
pub mod windows;
#[cfg(target_os = "windows")]
pub use windows::{accessibility_trusted, displays, open_accessibility_settings, Injector};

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
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub use stub::{accessibility_trusted, displays, open_accessibility_settings, Injector};
