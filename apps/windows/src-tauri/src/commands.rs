//! Commands called by the webview and the shared status snapshot.

use std::collections::HashSet;
use std::process::Command;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::engine;
use crate::monitors;
use crate::startup;
use crate::state::{self, ActivityView, AppState, LayoutSettings, MacView, PeerView, Status};

#[tauri::command]
pub fn status(app: AppHandle, state: State<'_, AppState>) -> Status {
    let (target_running, edge_running) = engine::running(&state);
    let layout = state::load_layout();
    let peers_file = state::load_peers();
    let target = state::load_target();
    let online: HashSet<String> = state
        .online_peers
        .lock()
        .map(|peers| peers.clone())
        .unwrap_or_default();
    let device_id = state::fingerprint();
    let engine = engine::resolve_engine(&app);

    let mac = if let Some(target) = target {
        let address = state::display_host(&target.url);
        Some(MacView {
            device_id: target.device_id,
            name: target.name,
            kind: "target".to_owned(),
            online: edge_running,
            address: Some(address),
        })
    } else {
        peers_file
            .peers
            .iter()
            .find(|peer| state::infer_platform(&peer.name) == "mac")
            .map(|peer| MacView {
                device_id: peer.device_id.clone(),
                name: peer.name.clone(),
                kind: "controller".to_owned(),
                online: online.contains(&peer.device_id),
                address: None,
            })
    };

    let peers: Vec<PeerView> = peers_file
        .peers
        .into_iter()
        .map(|peer| PeerView {
            online: online.contains(&peer.device_id),
            platform: state::infer_platform(&peer.name),
            device_id: peer.device_id,
            name: peer.name,
            paired_at: peer.paired_at,
        })
        .collect();

    let pairing = state
        .pairing
        .lock()
        .map(|runtime| runtime.view())
        .unwrap_or(crate::state::PairingView {
            kind: None,
            phase: "idle",
            link: None,
            sas: None,
            message: None,
        });

    let last_line = state.log.lock().ok().and_then(|log| {
        log.last()
            .map(|line| format!("{}: {}", line.source, line.text))
    });

    Status {
        name: state.name.clone(),
        platform: std::env::consts::OS.to_owned(),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        device_id,
        data_dir: state::data_dir().display().to_string(),
        engine_path: engine
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default(),
        engine_present: engine.is_some(),
        target_running,
        edge_running,
        edge_side: layout.resolved_side.clone(),
        edge_override: layout.edge_override.clone(),
        monitors: monitors::list(&app),
        peers,
        mac,
        pairing,
        last_line,
        launch_at_login: startup::enabled(),
    }
}

#[tauri::command]
pub fn start_target(app: AppHandle) -> Result<(), String> {
    engine::start_target(&app)
}

#[tauri::command]
pub fn stop_target(app: AppHandle) {
    engine::stop_target(&app);
}

#[tauri::command]
pub fn start_pairing(app: AppHandle, host: Option<String>) -> Result<(), String> {
    engine::start_pairing(&app, host)
}

#[tauri::command]
pub fn pair_with_link(app: AppHandle, link: String) -> Result<(), String> {
    engine::pair_with_link(&app, &link)
}

#[tauri::command]
pub fn confirm_pairing(app: AppHandle) -> Result<(), String> {
    engine::confirm_pairing(&app)
}

#[tauri::command]
pub fn cancel_pairing(app: AppHandle) {
    engine::cancel_pairing(&app);
}

#[tauri::command]
pub fn start_edge(app: AppHandle, side: String, at_x: Option<i32>) -> Result<(), String> {
    engine::start_edge(&app, &side, at_x)
}

#[tauri::command]
pub fn stop_edge(app: AppHandle) {
    engine::stop_edge(&app);
}

#[tauri::command]
pub fn send_clipboard(app: AppHandle) -> Result<(), String> {
    engine::edge_command(&app, "clipboard-send")
}

#[tauri::command]
pub fn fetch_clipboard(app: AppHandle) -> Result<(), String> {
    engine::edge_command(&app, "clipboard-get")
}

#[tauri::command]
pub fn start_screen(app: AppHandle) -> Result<(), String> {
    engine::edge_command(&app, "video-start")
}

#[tauri::command]
pub fn stop_screen(app: AppHandle) -> Result<(), String> {
    engine::edge_command(&app, "video-stop")
}

#[tauri::command]
pub fn send_file(app: AppHandle, path: String) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() || path.contains('\n') || path.contains('\r') {
        return Err("Choose a file path first.".to_owned());
    }
    {
        let state = app.state::<crate::state::AppState>();
        if let Ok(mut pending) = state.pending_file.lock() {
            *pending = Some(path.to_owned());
        };
    }
    if let Err(error) = engine::edge_command(&app, &format!("file-send {path}")) {
        let state = app.state::<crate::state::AppState>();
        if let Ok(mut pending) = state.pending_file.lock() {
            *pending = None;
        };
        return Err(error);
    }
    Ok(())
}

#[tauri::command]
pub fn save_layout(settings: LayoutSettings) -> Result<(), String> {
    state::save_layout(&settings.sanitized())
}

#[tauri::command]
pub fn load_layout() -> LayoutSettings {
    state::load_layout()
}

#[tauri::command]
pub fn activity(state: State<'_, AppState>, since: u64) -> ActivityView {
    match state.log.lock() {
        Ok(log) => ActivityView {
            lines: log
                .lines
                .iter()
                .filter(|line| line.seq > since)
                .cloned()
                .collect(),
            next: log.lines.back().map_or(since, |line| line.seq),
        },
        Err(_) => ActivityView {
            lines: Vec::new(),
            next: since,
        },
    }
}

#[tauri::command]
pub fn unpair(app: AppHandle, device_id: String) -> Result<(), String> {
    let mut peers = state::load_peers();
    peers.peers.retain(|peer| peer.device_id != device_id);
    state::save_peers(&peers)?;

    if state::load_target()
        .as_ref()
        .is_some_and(|target| target.device_id == device_id)
    {
        state::delete_target()?;
        engine::stop_edge(&app);
    }

    let state = app.state::<AppState>();
    state.log("app", "Device removed.");
    let _ = app.emit("state-changed", ());
    Ok(())
}

#[tauri::command]
pub fn open_data_dir() -> Result<(), String> {
    let dir = state::ensure_data_dir()?;
    #[cfg(windows)]
    let mut command = Command::new("explorer");
    #[cfg(not(windows))]
    let mut command = Command::new("open");
    command
        .arg(&dir)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("open {}: {error}", dir.display()))
}

#[tauri::command]
pub fn set_launch_at_login(enabled: bool) -> Result<bool, String> {
    startup::set_enabled(enabled)?;
    Ok(startup::enabled())
}
