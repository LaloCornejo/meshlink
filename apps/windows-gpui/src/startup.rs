//! Launch at login through the per-user Run key.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::state::AppState;
use std::sync::Arc;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "meshlink";

static ENABLED: AtomicBool = AtomicBool::new(false);
static LOADED: AtomicBool = AtomicBool::new(false);

/// Command stored in the Run key. `--minimized` keeps the window in the tray
/// during sign-in.
pub fn command() -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("meshlink.exe"));
    format!("\"{}\" --minimized", exe.display())
}

fn query_entry() -> Option<String> {
    let output = Command::new("reg")
        .args(["query", RUN_KEY, "/v", VALUE])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    for line in text.lines() {
        let Some((_, value)) = line.split_once("REG_SZ") else {
            continue;
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(value.to_owned());
        }
    }
    None
}

/// Cached flag. The watcher thread refreshes it every few seconds so an
/// external registry change does not need an app restart.
pub fn enabled() -> bool {
    if !LOADED.swap(true, Ordering::SeqCst) {
        ENABLED.store(query_entry().is_some(), Ordering::SeqCst);
    }
    ENABLED.load(Ordering::SeqCst)
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let status = if enabled {
        Command::new("reg")
            .args([
                "add",
                RUN_KEY,
                "/v",
                VALUE,
                "/t",
                "REG_SZ",
                "/d",
                &command(),
                "/f",
            ])
            .status()
    } else {
        Command::new("reg")
            .args(["delete", RUN_KEY, "/v", VALUE, "/f"])
            .status()
    }
    .map_err(|error| error.to_string())?;
    if enabled && !status.success() {
        return Err(format!("reg add exited with {status}"));
    }
    ENABLED.store(enabled, Ordering::SeqCst);
    LOADED.store(true, Ordering::SeqCst);
    Ok(())
}

/// Keep the stored path current after an install or a move.
pub fn refresh() {
    let entry = query_entry();
    LOADED.store(true, Ordering::SeqCst);
    ENABLED.store(entry.is_some(), Ordering::SeqCst);
    if entry.is_some() {
        let _ = set_enabled(true);
    }
}

pub fn start_watcher() {
    if cfg!(not(target_os = "windows")) {
        return;
    }
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let current = query_entry().is_some();
            ENABLED.store(current, Ordering::SeqCst);
            LOADED.store(true, Ordering::SeqCst);
        }
    });
}

/// Release builds opt in once. The marker keeps a later manual disable.
pub fn apply_default(state: &Arc<AppState>) {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(dir) = crate::state::ensure_data_dir() else {
        return;
    };
    let marker = dir.join("startup-defaulted");
    if marker.exists() {
        return;
    }
    if let Err(error) = set_enabled(true) {
        state.log("app", &format!("launch at login: {error}"));
    }
    let _ = std::fs::write(marker, b"1");
}
