//! Supervise `meshlinkd.exe` and turn its output into UI state.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::parse::{self, Event, Source};
use crate::state::{
    self, ActivityView, AppState, CONTROL_PORT, LogLine, MacView, PAIRING_PORT, PairKind,
    PairPhase, PairingView, PeerView, Status,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy)]
enum StdinMode {
    Pipe,
    Null,
}

pub fn resolve_engine() -> Option<PathBuf> {
    if let Ok(value) = std::env::var("MESHLINKD_BIN") {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }

    let file_name = if cfg!(windows) {
        "meshlinkd.exe"
    } else {
        "meshlinkd"
    };
    let mut candidates = Vec::new();

    if let Ok(current) = std::env::current_exe() {
        if let Some(dir) = current.parent() {
            candidates.push(dir.join(file_name));
            candidates.push(dir.join("bin").join(file_name));
        }
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(manifest.join("bin").join(file_name));
    if cfg!(windows) {
        candidates.push(
            manifest
                .join("bin")
                .join("meshlinkd-x86_64-pc-windows-msvc.exe"),
        );
    }
    if let Some(root) = manifest.parent().and_then(|path| path.parent()) {
        candidates.push(root.join("target").join("release").join(file_name));
        candidates.push(root.join("target").join("debug").join(file_name));
    }
    candidates.into_iter().find(|path| path.is_file())
}

fn spawn(args: &[String], stdin: StdinMode) -> Result<Child, String> {
    let path = resolve_engine().ok_or_else(|| {
        "meshlinkd.exe was not found. Build it with `cargo build --release -p meshlinkd`, then place it next to meshlink.exe.".to_owned()
    })?;
    let mut command = Command::new(&path);
    command
        .args(args)
        .env("NO_COLOR", "1")
        .env(
            "RUST_LOG",
            std::env::var("MESHLINK_LOG").unwrap_or_else(|_| "info".to_owned()),
        )
        .stdin(match stdin {
            StdinMode::Pipe => Stdio::piped(),
            StdinMode::Null => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .spawn()
        .map_err(|error| format!("start {}: {error}", path.display()))
}

fn attach(state: &Arc<AppState>, child: &mut Child, source: Source, generation: u64) {
    if let Some(stdout) = child.stdout.take() {
        let state = state.clone();
        thread::spawn(move || pump(&state, stdout, source, generation));
    }
    if let Some(stderr) = child.stderr.take() {
        let state = state.clone();
        thread::spawn(move || pump(&state, stderr, source, generation));
    }
}

fn pump<R: Read + Send + 'static>(
    state: &Arc<AppState>,
    reader: R,
    source: Source,
    generation: u64,
) {
    for line in BufReader::new(reader).lines().map_while(Result::ok) {
        let trimmed = line.trim();
        if trimmed.starts_with("video-frame ") {
            // Screen frames are not rendered in the GPUI shell yet; skip the
            // large base64 payload instead of putting it in the activity log.
            continue;
        }
        let Some(text) = parse::clean(&line) else {
            continue;
        };
        handle_line(state, source, generation, &text);
    }
}

fn generation_for(state: &AppState, source: Source) -> u64 {
    match source {
        Source::Target => state.target_generation.load(Ordering::SeqCst),
        Source::Pairing | Source::PairClient => state.pairing_generation.load(Ordering::SeqCst),
        Source::Edge => state.edge_generation.load(Ordering::SeqCst),
    }
}

fn handle_line(state: &Arc<AppState>, source: Source, generation: u64, text: &str) {
    if generation != generation_for(state, source) {
        return;
    }
    if source == Source::Edge && text.starts_with("file sent:") {
        if let Ok(mut pending) = state.pending_file.lock() {
            *pending = None;
        }
    }
    state.log(source.label(), text);

    let Some(event) = parse::classify(source, text) else {
        return;
    };

    match event {
        Event::Link(link) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                if runtime.kind == Some(PairKind::Target) {
                    runtime.phase = PairPhase::Waiting;
                    runtime.link = Some(link);
                    runtime.last_output = Instant::now();
                }
            }
        }
        Event::Sas(sas) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                runtime.phase = PairPhase::Confirming;
                runtime.sas = Some(sas);
                runtime.message = None;
                runtime.last_output = Instant::now();
            }
        }
        Event::Paired(name) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                runtime.phase = PairPhase::Paired;
                runtime.message = Some(match name {
                    Some(name) if !name.is_empty() => format!("Paired with {name}."),
                    _ => "Paired.".to_owned(),
                });
                runtime.last_output = Instant::now();
            }
            if source == Source::Pairing {
                state.log("app", "Pairing complete. Pairing listener stopped.");
                kill_slot(&state.pairing_child);
            }
        }
        Event::PairFailed(message) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                runtime.phase = PairPhase::Failed;
                runtime.message = Some(message);
                runtime.last_output = Instant::now();
            }
        }
        Event::PeerOnline(id) => {
            if !id.is_empty() {
                if let Ok(mut peers) = state.online_peers.lock() {
                    peers.insert(id);
                }
            }
        }
        Event::PeerOffline => {
            if let Ok(mut peers) = state.online_peers.lock() {
                peers.clear();
            }
        }
    }
}

fn next_generation(counter: &std::sync::atomic::AtomicU64) -> u64 {
    counter.fetch_add(1, Ordering::SeqCst) + 1
}

fn child_alive(slot: &Mutex<Option<Child>>) -> bool {
    let mut guard = match slot.lock() {
        Ok(guard) => guard,
        Err(error) => error.into_inner(),
    };
    let Some(child) = guard.as_mut() else {
        return false;
    };
    match child.try_wait() {
        Ok(None) => true,
        Ok(Some(_)) | Err(_) => {
            *guard = None;
            false
        }
    }
}

fn kill_slot(slot: &Mutex<Option<Child>>) {
    let mut guard = match slot.lock() {
        Ok(guard) => guard,
        Err(error) => error.into_inner(),
    };
    if let Some(mut child) = guard.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Ask the edge controller to release held keys and buttons before it exits.
fn stop_edge_child(child: &mut Child, grace: Duration) -> Option<String> {
    if child.try_wait().ok().flatten().is_some() {
        return None;
    }
    let mut write_error = None;
    if let Some(mut stdin) = child.stdin.take() {
        if let Err(error) = stdin.write_all(b"stop\n").and_then(|()| stdin.flush()) {
            write_error = Some(format!("edge stop request failed: {error}"));
        }
    }
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return write_error,
            Ok(None) => {}
            Err(_) => break,
        }
        if Instant::now() >= deadline {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = child.wait();
    write_error
}

pub fn refresh_process_state(state: &Arc<AppState>) {
    let target_running = child_alive(&state.target);
    let _ = child_alive(&state.edge);
    let pairing_running = child_alive(&state.pairing_child);

    if !target_running {
        if let Ok(mut peers) = state.online_peers.lock() {
            peers.clear();
        }
    }

    if !pairing_running {
        if let Ok(mut runtime) = state.pairing.lock() {
            if runtime.phase.is_active() && runtime.last_output.elapsed() >= Duration::from_secs(2)
            {
                runtime.phase = PairPhase::Failed;
                runtime.message =
                    Some("The pairing process ended before a device was confirmed.".to_owned());
            }
        }
    }
}

pub fn running(state: &Arc<AppState>) -> (bool, bool) {
    refresh_process_state(state);
    (child_alive(&state.target), child_alive(&state.edge))
}

pub fn start_target(state: &Arc<AppState>) -> Result<(), String> {
    let mut slot = state
        .target
        .lock()
        .map_err(|_| "target state is locked".to_owned())?;
    if let Some(child) = slot.as_mut() {
        if child.try_wait().ok().flatten().is_none() {
            return Ok(());
        }
        *slot = None;
    }

    let generation = next_generation(&state.target_generation);
    let args = vec![
        "target".to_owned(),
        "--name".to_owned(),
        state.name.clone(),
        "--port".to_owned(),
        CONTROL_PORT.to_string(),
    ];
    let mut child = spawn(&args, StdinMode::Null)?;
    attach(state, &mut child, Source::Target, generation);
    *slot = Some(child);
    state.log("app", "Target started.");
    Ok(())
}

pub fn stop_target(state: &Arc<AppState>) {
    let pairing_active = state
        .pairing
        .lock()
        .map(|runtime| runtime.phase.is_active())
        .unwrap_or(false);
    if pairing_active {
        cancel_pairing(state);
    }
    next_generation(&state.target_generation);
    kill_slot(&state.target);
    if let Ok(mut peers) = state.online_peers.lock() {
        peers.clear();
    }
    state.log("app", "Target stopped.");
}

pub fn start_pairing(state: &Arc<AppState>, host: Option<String>) -> Result<(), String> {
    cancel_pairing(state);
    start_target(state)?;

    {
        let mut runtime = state
            .pairing
            .lock()
            .map_err(|_| "pairing state is locked".to_owned())?;
        runtime.reset();
        runtime.kind = Some(PairKind::Target);
        runtime.phase = PairPhase::Waiting;
        runtime.last_output = Instant::now();
    }
    let generation = next_generation(&state.pairing_generation);

    let mut args = vec![
        "pair".to_owned(),
        "--name".to_owned(),
        state.name.clone(),
        "--port".to_owned(),
        PAIRING_PORT.to_string(),
        "--target-port".to_owned(),
        CONTROL_PORT.to_string(),
    ];
    if let Some(host) = host.map(|value| value.trim().to_owned()) {
        if !host.is_empty() {
            args.push("--host".to_owned());
            args.push(host);
        }
    }

    match spawn(&args, StdinMode::Pipe) {
        Ok(mut child) => {
            attach(state, &mut child, Source::Pairing, generation);
            if let Ok(mut slot) = state.pairing_child.lock() {
                *slot = Some(child);
            }
            state.log("app", "Pairing code requested.");
            Ok(())
        }
        Err(error) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                runtime.phase = PairPhase::Failed;
                runtime.message = Some(error.clone());
            }
            Err(error)
        }
    }
}

pub fn pair_with_link(state: &Arc<AppState>, link: &str) -> Result<(), String> {
    let link = link.trim();
    if !link.starts_with("meshlink://pair?") {
        return Err("Paste a meshlink://pair link from the Mac.".to_owned());
    }
    cancel_pairing(state);

    {
        let mut runtime = state
            .pairing
            .lock()
            .map_err(|_| "pairing state is locked".to_owned())?;
        runtime.reset();
        runtime.kind = Some(PairKind::Controller);
        runtime.phase = PairPhase::Waiting;
        runtime.last_output = Instant::now();
    }
    let generation = next_generation(&state.pairing_generation);
    let args = vec![
        "pair-client".to_owned(),
        "--link".to_owned(),
        link.to_owned(),
        "--name".to_owned(),
        state.name.clone(),
    ];

    match spawn(&args, StdinMode::Pipe) {
        Ok(mut child) => {
            attach(state, &mut child, Source::PairClient, generation);
            if let Ok(mut slot) = state.pairing_child.lock() {
                *slot = Some(child);
            }
            state.log("app", "Connecting to the Mac pairing code.");
            Ok(())
        }
        Err(error) => {
            if let Ok(mut runtime) = state.pairing.lock() {
                runtime.phase = PairPhase::Failed;
                runtime.message = Some(error.clone());
            }
            Err(error)
        }
    }
}

pub fn confirm_pairing(state: &Arc<AppState>) -> Result<(), String> {
    {
        let runtime = state
            .pairing
            .lock()
            .map_err(|_| "pairing state is locked".to_owned())?;
        if runtime.phase != PairPhase::Confirming {
            return Err("The pairing code is not ready to confirm.".to_owned());
        }
    }
    let mut guard = state
        .pairing_child
        .lock()
        .map_err(|_| "pairing process is locked".to_owned())?;
    let Some(child) = guard.as_mut() else {
        return Err("The pairing process is not running.".to_owned());
    };
    let Some(stdin) = child.stdin.as_mut() else {
        return Err("The pairing process has no input pipe.".to_owned());
    };
    stdin
        .write_all(b"\n")
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("confirm pairing: {error}"))?;
    state.log("app", "Pairing code confirmed.");
    Ok(())
}

pub fn cancel_pairing(state: &Arc<AppState>) {
    let active = state
        .pairing
        .lock()
        .map(|runtime| runtime.phase.is_active())
        .unwrap_or(false);
    next_generation(&state.pairing_generation);
    kill_slot(&state.pairing_child);
    if let Ok(mut runtime) = state.pairing.lock() {
        if runtime.phase.is_active() || active {
            state.log("app", "Pairing cancelled.");
        }
        runtime.reset();
    }
}

pub fn start_edge(state: &Arc<AppState>, side: &str, at_x: Option<i32>) -> Result<(), String> {
    if !matches!(side, "left" | "right" | "top" | "bottom") {
        return Err("Edge must be left, right, top, or bottom.".to_owned());
    }
    if state::load_target().is_none() {
        return Err("Pair with the Mac first. The PC needs a stored Mac target.".to_owned());
    }

    state.edge_should_run.store(true, Ordering::SeqCst);
    if let Ok(mut last_side) = state.last_edge_side.lock() {
        *last_side = side.to_owned();
    }
    if let Ok(mut last_at_x) = state.last_edge_at_x.lock() {
        *last_at_x = at_x;
    }
    if child_alive(&state.edge) {
        stop_edge(state);
        state.edge_should_run.store(true, Ordering::SeqCst);
    }
    let generation = next_generation(&state.edge_generation);
    let mut args = vec!["edge".to_owned(), "--edge".to_owned(), side.to_owned()];
    if let Some(at_x) = at_x {
        args.push("--at-x".to_owned());
        args.push(at_x.to_string());
    }
    let mut child = spawn(&args, StdinMode::Pipe)?;
    attach(state, &mut child, Source::Edge, generation);
    if let Ok(mut slot) = state.edge.lock() {
        *slot = Some(child);
    }

    let mut layout = state::load_layout();
    layout.resolved_side = side.to_owned();
    let _ = state::save_layout(&layout);
    state.log("app", &format!("Edge control started on the {side} edge."));
    Ok(())
}

pub fn edge_command(state: &Arc<AppState>, command: &str) -> Result<(), String> {
    let mut edge = state
        .edge
        .lock()
        .map_err(|_| "edge state is locked".to_owned())?;
    let child = edge
        .as_mut()
        .ok_or_else(|| "Start edge control first.".to_owned())?;
    let stdin = child
        .stdin
        .as_mut()
        .ok_or_else(|| "The edge session is not accepting commands.".to_owned())?;
    writeln!(stdin, "{command}")
        .and_then(|()| stdin.flush())
        .map_err(|error| format!("edge command failed: {error}"))
}

pub fn stop_edge(state: &Arc<AppState>) {
    state.edge_should_run.store(false, Ordering::SeqCst);
    if let Ok(mut pending) = state.pending_file.lock() {
        *pending = None;
    }
    next_generation(&state.edge_generation);
    let child = state.edge.lock().ok().and_then(|mut guard| guard.take());
    if let Some(mut child) = child {
        if let Some(error) = stop_edge_child(&mut child, Duration::from_millis(1500)) {
            state.log("app", &error);
        }
    }
    state.log("app", "Edge control stopped.");
}

pub fn shutdown(state: &Arc<AppState>) {
    state.quitting.store(true, Ordering::SeqCst);
    state.edge_should_run.store(false, Ordering::SeqCst);
    next_generation(&state.target_generation);
    next_generation(&state.pairing_generation);
    next_generation(&state.edge_generation);
    if let Ok(mut guard) = state.edge.lock() {
        if let Some(mut child) = guard.take() {
            if let Some(error) = stop_edge_child(&mut child, Duration::from_millis(700)) {
                state.log("app", &error);
            }
        }
    }
    kill_slot(&state.target);
    kill_slot(&state.pairing_child);
    if let Ok(mut runtime) = state.pairing.lock() {
        runtime.reset();
    };
}

pub fn auto_start(state: &Arc<AppState>) {
    if let Err(error) = start_target(state) {
        state.log("app", &error);
    }
}

pub fn cleanup(state: &Arc<AppState>) {
    refresh_process_state(state);
    if state.quitting.load(Ordering::SeqCst) || !state.edge_should_run.load(Ordering::SeqCst) {
        return;
    }
    if child_alive(&state.edge) {
        return;
    }
    let now = Instant::now();
    {
        let Ok(mut retry_at) = state.edge_retry_at.lock() else {
            return;
        };
        if retry_at.is_some_and(|last| now.duration_since(last) < Duration::from_secs(3)) {
            return;
        }
        *retry_at = Some(now);
    }
    let side = state
        .last_edge_side
        .lock()
        .map(|value| value.clone())
        .unwrap_or_else(|_| "right".to_owned());
    let at_x = state.last_edge_at_x.lock().ok().and_then(|value| *value);
    if let Err(error) = start_edge(state, &side, at_x) {
        state.log("app", &format!("Edge reconnect failed: {error}"));
        return;
    }
    state.edge_should_run.store(true, Ordering::SeqCst);
    state.log("app", "Edge control reconnecting.");
    if let Ok(pending) = state.pending_file.lock() {
        if let Some(path) = pending.as_ref() {
            let _ = edge_command(state, &format!("file-send {path}"));
            state.log("app", "Resuming the interrupted file.");
        }
    };
}

pub fn send_file(state: &Arc<AppState>, path: &str) -> Result<(), String> {
    let path = path.trim();
    if path.is_empty() || path.contains('\n') || path.contains('\r') {
        return Err("Choose a file path first.".to_owned());
    }
    if let Ok(mut pending) = state.pending_file.lock() {
        *pending = Some(path.to_owned());
    }
    if let Err(error) = edge_command(state, &format!("file-send {path}")) {
        if let Ok(mut pending) = state.pending_file.lock() {
            *pending = None;
        }
        return Err(error);
    }
    Ok(())
}

pub fn unpair(state: &Arc<AppState>, device_id: &str) -> Result<(), String> {
    let mut peers = state::load_peers();
    peers.peers.retain(|peer| peer.device_id != device_id);
    state::save_peers(&peers)?;

    if state::load_target()
        .as_ref()
        .is_some_and(|target| target.device_id == device_id)
    {
        state::delete_target()?;
        stop_edge(state);
    }
    state.log("app", "Device removed.");
    Ok(())
}

pub fn status(state: &Arc<AppState>) -> Status {
    let (target_running, edge_running) = running(state);
    let layout = state::load_layout();
    let peers_file = state::load_peers();
    let target = state::load_target();
    let online: HashSet<String> = state
        .online_peers
        .lock()
        .map(|peers| peers.clone())
        .unwrap_or_default();
    let device_id = state::fingerprint();
    let engine = resolve_engine();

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
        .unwrap_or(PairingView {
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
        monitors: crate::monitors::list(),
        peers,
        mac,
        pairing,
        last_line,
        launch_at_login: crate::startup::enabled(),
    }
}

pub fn activity(state: &Arc<AppState>, since: u64) -> ActivityView {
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

pub fn all_activity(state: &Arc<AppState>) -> Vec<LogLine> {
    state
        .log
        .lock()
        .map(|log| log.lines.iter().cloned().collect())
        .unwrap_or_default()
}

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
