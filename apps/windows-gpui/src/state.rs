//! Shared application state: engine children, pairing, layout, and logs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::process::Child;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

pub const CONTROL_PORT: u16 = 47800;
pub const PAIRING_PORT: u16 = 47802;
pub const MAX_LOG_LINES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairKind {
    Target,
    Controller,
}

impl PairKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Target => "target",
            Self::Controller => "controller",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairPhase {
    Idle,
    Waiting,
    Confirming,
    Paired,
    Failed,
}

impl PairPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Waiting => "waiting",
            Self::Confirming => "confirming",
            Self::Paired => "paired",
            Self::Failed => "failed",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Waiting | Self::Confirming)
    }
}

pub struct PairingRuntime {
    pub kind: Option<PairKind>,
    pub phase: PairPhase,
    pub link: Option<String>,
    pub sas: Option<String>,
    pub message: Option<String>,
    pub last_output: Instant,
}

impl Default for PairingRuntime {
    fn default() -> Self {
        Self {
            kind: None,
            phase: PairPhase::Idle,
            link: None,
            sas: None,
            message: None,
            last_output: Instant::now(),
        }
    }
}

impl PairingRuntime {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn view(&self) -> PairingView {
        PairingView {
            kind: self.kind.map(PairKind::as_str),
            phase: self.phase.as_str(),
            link: self.link.clone(),
            sas: self.sas.clone(),
            message: self.message.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingView {
    pub kind: Option<&'static str>,
    pub phase: &'static str,
    pub link: Option<String>,
    pub sas: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub seq: u64,
    pub source: String,
    pub text: String,
}

pub struct LogBuffer {
    next_seq: u64,
    pub lines: VecDeque<LogLine>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self {
            next_seq: 1,
            lines: VecDeque::new(),
        }
    }
}

impl LogBuffer {
    pub fn push(&mut self, source: &str, text: &str) {
        let line = LogLine {
            seq: self.next_seq,
            source: source.to_owned(),
            text: text.to_owned(),
        };
        self.next_seq += 1;
        self.lines.push_back(line);
        while self.lines.len() > MAX_LOG_LINES {
            self.lines.pop_front();
        }
    }

    pub fn last(&self) -> Option<&LogLine> {
        self.lines.back()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LayoutSettings {
    pub positions: HashMap<String, Point>,
    pub edge_override: String,
    pub resolved_side: String,
    #[serde(default = "default_mac_width")]
    pub mac_width: u32,
    #[serde(default = "default_mac_height")]
    pub mac_height: u32,
    #[serde(default)]
    pub revision: u64,
}

fn default_mac_width() -> u32 {
    1512
}

fn default_mac_height() -> u32 {
    982
}

impl Default for LayoutSettings {
    fn default() -> Self {
        Self {
            positions: HashMap::new(),
            edge_override: "auto".to_owned(),
            resolved_side: "right".to_owned(),
            mac_width: default_mac_width(),
            mac_height: default_mac_height(),
            revision: 0,
        }
    }
}

impl LayoutSettings {
    pub fn sanitized(mut self) -> Self {
        if !matches!(
            self.edge_override.as_str(),
            "auto" | "left" | "right" | "top" | "bottom"
        ) {
            self.edge_override = "auto".to_owned();
        }
        if !matches!(
            self.resolved_side.as_str(),
            "left" | "right" | "top" | "bottom"
        ) {
            self.resolved_side = "right".to_owned();
        }
        if self.mac_width < 320 || self.mac_width > 16_384 {
            self.mac_width = default_mac_width();
        }
        if self.mac_height < 240 || self.mac_height > 16_384 {
            self.mac_height = default_mac_height();
        }
        self.positions
            .retain(|_, point| point.x.is_finite() && point.y.is_finite());
        self
    }
}

pub struct AppState {
    pub name: String,
    pub target: Mutex<Option<Child>>,
    pub pairing_child: Mutex<Option<Child>>,
    pub edge: Mutex<Option<Child>>,
    pub pairing: Mutex<PairingRuntime>,
    pub online_peers: Mutex<HashSet<String>>,
    pub log: Mutex<LogBuffer>,
    pub target_generation: std::sync::atomic::AtomicU64,
    pub pairing_generation: std::sync::atomic::AtomicU64,
    pub edge_generation: std::sync::atomic::AtomicU64,
    pub quitting: AtomicBool,
    pub tray_signature: Mutex<String>,
    pub edge_should_run: AtomicBool,
    pub last_edge_side: Mutex<String>,
    pub last_edge_at_x: Mutex<Option<i32>>,
    pub pending_file: Mutex<Option<String>>,
    pub edge_retry_at: Mutex<Option<Instant>>,
}

impl AppState {
    pub fn new() -> Self {
        let name = hostname::get()
            .map(|value| value.to_string_lossy().trim().to_owned())
            .ok()
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "Windows PC".to_owned());
        Self {
            name,
            target: Mutex::new(None),
            pairing_child: Mutex::new(None),
            edge: Mutex::new(None),
            pairing: Mutex::new(PairingRuntime::default()),
            online_peers: Mutex::new(HashSet::new()),
            log: Mutex::new(LogBuffer::default()),
            target_generation: std::sync::atomic::AtomicU64::new(0),
            pairing_generation: std::sync::atomic::AtomicU64::new(0),
            edge_generation: std::sync::atomic::AtomicU64::new(0),
            quitting: AtomicBool::new(false),
            tray_signature: Mutex::new(String::new()),
            edge_should_run: AtomicBool::new(false),
            last_edge_side: Mutex::new("right".to_owned()),
            last_edge_at_x: Mutex::new(None),
            pending_file: Mutex::new(None),
            edge_retry_at: Mutex::new(None),
        }
    }

    pub fn log(&self, source: &str, text: &str) {
        if let Ok(mut log) = self.log.lock() {
            log.push(source, text);
        }
        crate::logging::append(source, text);
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorView {
    pub id: String,
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub primary: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerView {
    pub device_id: String,
    pub name: String,
    pub paired_at: u64,
    pub online: bool,
    pub platform: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MacView {
    pub device_id: String,
    pub name: String,
    pub kind: String,
    pub online: bool,
    pub address: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub name: String,
    pub platform: String,
    pub version: String,
    pub device_id: String,
    pub data_dir: String,
    pub engine_path: String,
    pub engine_present: bool,
    pub target_running: bool,
    pub edge_running: bool,
    pub edge_side: String,
    pub edge_override: String,
    pub monitors: Vec<MonitorView>,
    pub peers: Vec<PeerView>,
    pub mac: Option<MacView>,
    pub pairing: PairingView,
    pub last_line: Option<String>,
    pub launch_at_login: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityView {
    pub lines: Vec<LogLine>,
    pub next: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StoredPeer {
    pub device_id: String,
    pub name: String,
    #[serde(default)]
    pub signing: String,
    #[serde(default)]
    pub agreement: String,
    #[serde(default)]
    pub paired_at: u64,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PeerFile {
    #[serde(default)]
    pub peers: Vec<StoredPeer>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TargetRecord {
    pub device_id: String,
    pub name: String,
    #[serde(default)]
    pub signing: String,
    #[serde(default)]
    pub agreement: String,
    pub url: String,
}

pub fn data_dir() -> PathBuf {
    ProjectDirs::from("com", "meshlink", "meshlink")
        .map(|dirs| dirs.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn ensure_data_dir() -> Result<PathBuf, String> {
    let dir = data_dir();
    fs::create_dir_all(&dir).map_err(|error| format!("create {}: {error}", dir.display()))?;
    Ok(dir)
}

pub fn load_peers() -> PeerFile {
    let path = data_dir().join("peers.json");
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

pub fn save_peers(file: &PeerFile) -> Result<(), String> {
    let path = data_dir().join("peers.json");
    let bytes = serde_json::to_vec_pretty(file).map_err(|error| error.to_string())?;
    fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))
}

pub fn load_target() -> Option<TargetRecord> {
    let path = data_dir().join("target.json");
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
}

pub fn delete_target() -> Result<(), String> {
    let path = data_dir().join("target.json");
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("remove {}: {error}", path.display())),
    }
}

pub fn load_layout() -> LayoutSettings {
    let path = data_dir().join("gui-layout.json");
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<LayoutSettings>(&bytes).ok())
        .unwrap_or_default()
        .sanitized()
}

pub fn save_layout(settings: &LayoutSettings) -> Result<(), String> {
    let dir = ensure_data_dir()?;
    let path = dir.join("gui-layout.json");
    let bytes = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))
}

pub fn fingerprint() -> String {
    let path = data_dir().join("identity.seed");
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let Ok(seed) = <[u8; 32]>::try_from(bytes.as_slice()) else {
        return String::new();
    };
    let identity = meshlink_crypto::Identity::from_seed(&seed);
    hex::encode(identity.public().fingerprint())
}

pub fn infer_platform(name: &str) -> String {
    let value = name.to_lowercase();
    if value.contains("iphone") {
        "iphone".to_owned()
    } else if value.contains("ipad") {
        "ipad".to_owned()
    } else if value.contains("mac") || value.contains("book") {
        "mac".to_owned()
    } else if value.contains("pc") || value.contains("windows") {
        "windows".to_owned()
    } else {
        "device".to_owned()
    }
}

pub fn display_host(url: &str) -> String {
    url.strip_prefix("ws://")
        .unwrap_or(url)
        .trim_end_matches('/')
        .to_owned()
}
