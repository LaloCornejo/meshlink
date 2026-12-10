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
