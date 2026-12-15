//! Persistent file log and panic hook.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic;
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

static LOCK: Mutex<()> = Mutex::new(());

pub fn log_path() -> std::path::PathBuf {
    crate::state::data_dir().join("meshlink.log")
}

fn timestamp() -> String {
    time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_else(|_| "?".to_owned())
}

pub fn append(source: &str, text: &str) {
    let Ok(_guard) = LOCK.lock() else {
        return;
    };
    let Ok(dir) = crate::state::ensure_data_dir() else {
        return;
    };
    let path = dir.join("meshlink.log");
    if fs::metadata(&path)
        .map(|meta| meta.len() > MAX_LOG_BYTES)
        .unwrap_or(false)
    {
        let rotated = dir.join("meshlink.log.old");
        let _ = fs::remove_file(&rotated);
        let _ = fs::rename(&path, rotated);
    }
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return;
    };
    for line in text.lines().take(20) {
        let _ = writeln!(file, "{} {:<10} {}", timestamp(), source, line);
    }
}

pub fn init() {
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown location".to_owned());
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|text| (*text).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".to_owned());
        append("panic", &format!("{message} at {location}"));
        default_hook(info);
    }));
    append(
        "app",
        &format!(
            "meshlink {} starting on {} ({})",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::current_exe()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|_| "?".to_owned())
        ),
    );
}
