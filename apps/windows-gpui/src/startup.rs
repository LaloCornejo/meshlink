//! Launch at login through the per-user Run key.

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::state::AppState;

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "meshlink";

static ENABLED: AtomicBool = AtomicBool::new(false);
static LOADED: AtomicBool = AtomicBool::new(false);

/// Command stored in the Run key. `--minimized` keeps the window in the tray
/// during sign-in.
pub fn command() -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("meshlink.exe"));
    format!("\"{}\" --minimized", exe.display())
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn query_entry() -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE,
        REG_SZ, REG_VALUE_TYPE,
    };

    let subkey = wide(RUN_SUBKEY);
    let name = wide(VALUE);
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_QUERY_VALUE,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return None;
        }

        let mut kind = REG_VALUE_TYPE::default();
        let mut bytes = 0u32;
        let mut status = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            None,
            Some(&mut bytes),
        );
        if status != ERROR_SUCCESS || kind != REG_SZ || bytes == 0 || bytes > 65_536 {
            let _ = RegCloseKey(key);
            return None;
        }

        let mut buffer = vec![0u8; bytes as usize];
        status = RegQueryValueExW(
            key,
            PCWSTR(name.as_ptr()),
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr()),
            Some(&mut bytes),
        );
        let _ = RegCloseKey(key);
        if status != ERROR_SUCCESS || kind != REG_SZ {
            return None;
        }

        let units: Vec<u16> = buffer[..bytes as usize]
            .chunks_exact(2)
            .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]))
            .collect();
        let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
        let text = String::from_utf16_lossy(&units[..end]);
        let text = text.trim();
        if text.is_empty() {
            None
        } else {
            Some(text.to_owned())
        }
    }
}

#[cfg(not(windows))]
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

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };

    let subkey = wide(RUN_SUBKEY);
    let name = wide(VALUE);
    unsafe {
        let mut key = HKEY::default();
        let open = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            KEY_SET_VALUE,
            &mut key,
        );
        if open != ERROR_SUCCESS {
            return Err(format!("open Run key failed: {}", open.0));
        }

        let status = if enabled {
            let value = command();
            let units: Vec<u16> = value.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(&bytes))
        } else {
            RegDeleteValueW(key, PCWSTR(name.as_ptr()))
        };
        let _ = RegCloseKey(key);

        if status == ERROR_SUCCESS || (!enabled && status == ERROR_FILE_NOT_FOUND) {
            Ok(())
        } else if enabled {
            Err(format!("write Run value failed: {}", status.0))
        } else {
            Err(format!("delete Run value failed: {}", status.0))
        }
    }
}

#[cfg(not(windows))]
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
