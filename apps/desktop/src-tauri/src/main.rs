//! meshlink desktop shell.
//!
//! The target and pairing servers live in the `meshlinkd` process. This app
//! starts them, forwards their output, and gives the user a window. Input
//! timing never touches the webview.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

const CONTROL_PORT: &str = "47800";
const PAIRING_PORT: &str = "47802";

struct AppState {
    name: String,
    target: Mutex<Option<Child>>,
    pairing: Mutex<Option<Child>>,
}

#[derive(Serialize)]
struct Status {
    name: String,
    device_id: String,
    accessibility: bool,
    displays: usize,
    peers: Vec<PeerInfo>,
}

#[derive(Serialize, Clone)]
struct PeerInfo {
    device_id: String,
    name: String,
    paired_at: u64,
}

#[derive(Deserialize, Serialize)]
struct PeerFile {
    peers: Vec<PeerEntry>,
}

#[derive(Deserialize, Serialize)]
struct PeerEntry {
    device_id: String,
    name: String,
    signing: String,
    agreement: String,
    paired_at: u64,
}

#[tauri::command]
fn status(state: State<'_, AppState>) -> Status {
    let peers = load_peers()
        .peers
        .into_iter()
        .map(|peer| PeerInfo {
            device_id: peer.device_id,
            name: peer.name,
            paired_at: peer.paired_at,
        })
        .collect();

    #[cfg(target_os = "macos")]
    let (accessibility, displays) = (
        meshlink_input::accessibility_trusted(),
        meshlink_input::displays().len(),
    );
    #[cfg(not(target_os = "macos"))]
    let (accessibility, displays) = (true, 0);

    Status {
        name: state.name.clone(),
        device_id: device_id(),
        accessibility,
        displays,
        peers,
    }
}

#[tauri::command]
fn start_pairing(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    cancel_pairing(state.clone())?;

    let mut child = Command::new(daemon_path())
        .args([
            "pair",
            "--name",
            &state.name,
            "--port",
            PAIRING_PORT,
            "--target-port",
            CONTROL_PORT,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("start meshlinkd pair: {error}"))?;

    if let Some(stdout) = child.stdout.take() {
        let handle = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                route_pairing_line(&handle, &line);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let handle = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = handle.emit("pairing-error", line);
            }
        });
    }

    *state
        .pairing
        .lock()
        .map_err(|_| "pairing lock poisoned".to_owned())? = Some(child);
    Ok(())
}

#[tauri::command]
fn confirm_pairing(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .pairing
        .lock()
        .map_err(|_| "pairing lock poisoned".to_owned())?;
    let Some(child) = guard.as_mut() else {
        return Err("no pairing in progress".into());
    };
    let Some(stdin) = child.stdin.as_mut() else {
        return Err("pairing process has no stdin".into());
    };
    stdin
        .write_all(b"\n")
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("confirm pairing: {error}"))
}

#[tauri::command]
fn cancel_pairing(state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state
        .pairing
        .lock()
        .map_err(|_| "pairing lock poisoned".to_owned())?;
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(())
}

#[tauri::command]
fn unpair(device_id: String) -> Result<(), String> {
    let mut file = load_peers();
    file.peers.retain(|peer| peer.device_id != device_id);
    save_peers(&file)
}

#[tauri::command]
fn open_accessibility() {
    #[cfg(target_os = "macos")]
    meshlink_input::open_accessibility_settings();
}

fn route_pairing_line(app: &AppHandle, line: &str) {
    let trimmed = line.trim();
    if let Some(link) = trimmed.strip_prefix("link:") {
        let _ = app.emit("pairing-link", link.trim().to_owned());
    } else if let Some(sas) = trimmed.split("SAS:").nth(1) {
        let digits = sas.split_whitespace().next().unwrap_or_default();
        let _ = app.emit("pairing-sas", digits.to_owned());
    } else if trimmed.starts_with("paired with ") {
        let _ = app.emit("paired", trimmed.to_owned());
    } else if trimmed.starts_with("pairing failed") {
        let _ = app.emit("pairing-error", trimmed.to_owned());
    } else {
        let _ = app.emit("pairing-log", trimmed.to_owned());
    }
}

fn spawn_target(app: &AppHandle, name: &str) -> std::io::Result<Child> {
    let mut child = Command::new(daemon_path())
        .args(["target", "--name", name, "--port", CONTROL_PORT])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    if let Some(stdout) = child.stdout.take() {
        let handle = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = handle.emit("target-log", line);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let handle = app.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = handle.emit("target-log", line);
            }
        });
    }
    Ok(child)
}

fn daemon_path() -> PathBuf {
    if let Ok(path) = std::env::var("MESHLINKD_BIN") {
        return PathBuf::from(path);
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/debug/meshlinkd");
    if dev.exists() {
        return dev;
    }
    PathBuf::from("meshlinkd")
}

fn data_dir() -> PathBuf {
    directories::ProjectDirs::from("com", "meshlink", "meshlink")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_default()
}

fn load_peers() -> PeerFile {
    let path = data_dir().join("peers.json");
    std::fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or(PeerFile { peers: Vec::new() })
}

fn save_peers(file: &PeerFile) -> Result<(), String> {
    let path = data_dir().join("peers.json");
    let bytes = serde_json::to_vec_pretty(file).map_err(|error| error.to_string())?;
    std::fs::write(path, bytes).map_err(|error| error.to_string())
}

fn device_id() -> String {
    let seed = std::fs::read(data_dir().join("identity.seed")).ok();
    let Some(seed) = seed.and_then(|bytes| <[u8; 32]>::try_from(bytes.as_slice()).ok()) else {
        return String::new();
    };
    hex::encode(meshlink_crypto::Identity::from_seed(&seed).public().fingerprint())
}

fn main() {
    let name = hostname::get()
        .map(|value| value.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "meshlink".to_owned());

    tauri::Builder::default()
        .manage(AppState {
            name,
            target: Mutex::new(None),
            pairing: Mutex::new(None),
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let state = app.state::<AppState>();
            match spawn_target(&handle, &state.name) {
                Ok(child) => {
                    if let Ok(mut guard) = state.target.lock() {
                        *guard = Some(child);
                    }
                }
                Err(error) => {
                    let _ = handle.emit("target-error", format!("start meshlinkd: {error}"));
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            start_pairing,
            confirm_pairing,
            cancel_pairing,
            unpair,
            open_accessibility
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                if let Ok(mut guard) = app_handle.state::<AppState>().pairing.lock() {
                    if let Some(mut child) = guard.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
                if let Ok(mut guard) = app_handle.state::<AppState>().target.lock() {
                    if let Some(mut child) = guard.take() {
                        let _ = child.kill();
                        let _ = child.wait();
                    }
                }
            }
        });
}
