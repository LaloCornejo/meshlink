//! On-disk state for the M1a daemon.
//!
//! The identity seed lives in a 0600 file for now. M2 moves it to the platform
//! keystore (Keychain on macOS, DPAPI on Windows).

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use meshlink_crypto::Identity;
use serde::{Deserialize, Serialize};

/// Application data directory.
pub fn data_dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "meshlink", "meshlink")
        .context("no home directory for application data")?;
    let dir = dirs.data_dir().to_path_buf();
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    Ok(dir)
}

/// Load the device identity, creating it on first run.
pub fn load_or_create_identity() -> Result<Identity> {
    let path = data_dir()?.join("identity.seed");
    if path.exists() {
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        let seed: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| anyhow!("identity seed must be 32 bytes"))?;
        Ok(Identity::from_seed(&seed))
    } else {
        let seed = Identity::random_seed();
        fs::write(&path, seed).with_context(|| format!("write {}", path.display()))?;
        restrict(&path)?;
        Ok(Identity::from_seed(&seed))
    }
}

/// A paired controller.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPeer {
    pub device_id: String,
    pub name: String,
    /// Base64 of the 32-byte Ed25519 public key.
    pub signing: String,
    /// Base64 of the 32-byte X25519 public key.
    pub agreement: String,
    pub paired_at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PeerStore {
    pub peers: Vec<StoredPeer>,
}

impl PeerStore {
    pub fn load() -> Result<Self> {
        let path = data_dir()?.join("peers.json");
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        Ok(serde_json::from_slice(&bytes).unwrap_or_default())
    }

    pub fn save(&self) -> Result<()> {
        let path = data_dir()?.join("peers.json");
        let bytes = serde_json::to_vec_pretty(self)?;
        fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))?;
        restrict(&path)?;
        Ok(())
    }

    pub fn upsert(&mut self, peer: StoredPeer) {
        self.peers.retain(|known| known.device_id != peer.device_id);
        self.peers.push(peer);
    }
}

/// Current unix time in seconds.
#[must_use]
pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

#[cfg(unix)]
fn restrict(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600))
        .with_context(|| format!("chmod {}", path.display()))
}

#[cfg(not(unix))]
fn restrict(_path: &std::path::Path) -> Result<()> {
    Ok(())
}

/// The target this daemon paired with for edge control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRecord {
    pub device_id: String,
    pub name: String,
    pub signing: String,
    pub agreement: String,
    pub url: String,
}

pub fn save_target(target: &TargetRecord) -> Result<()> {
    let path = data_dir()?.join("target.json");
    let bytes = serde_json::to_vec_pretty(target)?;
    fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))?;
    restrict(&path)?;
    Ok(())
}

#[allow(dead_code)]
pub fn load_target() -> Result<TargetRecord> {
    let path = data_dir()?.join("target.json");
    let bytes = fs::read(&path)
        .with_context(|| format!("read {}; run pair-client first", path.display()))?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// How long a pointer session marker stays valid without a renewal.
const POINTER_TTL_MS: u64 = 2_500;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// Claim the local pointer for `inbound` or `outbound` control.
///
/// The marker is created atomically, so the target and the edge process on
/// the same machine cannot both hold the pointer at the same time.
pub fn try_claim_pointer(role: &str) -> bool {
    use std::io::Write as _;
    let Ok(dir) = data_dir() else {
        return false;
    };
    let path = dir.join("pointer-session");
    let now = now_ms();
    let expiry = now + POINTER_TTL_MS;
    let pid = std::process::id();
    for _ in 0..2 {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                let _ = write!(file, "{role} {pid} {expiry}");
                return true;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let content = fs::read_to_string(&path).unwrap_or_default();
                let mut parts = content.split_whitespace();
                let old_role = parts.next().unwrap_or_default();
                let old_expiry: u64 = parts
                    .nth(1)
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                if old_expiry > now {
                    if old_role == role {
                        return fs::write(&path, format!("{role} {pid} {expiry}")).is_ok();
                    }
                    return false;
                }
                let _ = fs::remove_file(&path);
            }
            Err(_) => return false,
        }
    }
    false
}

/// Release the marker only when this role still owns it.
pub fn release_pointer(role: &str) {
    let Ok(dir) = data_dir() else {
        return;
    };
    let path = dir.join("pointer-session");
    let content = fs::read_to_string(&path).unwrap_or_default();
    if content.split_whitespace().next() == Some(role) {
        let _ = fs::remove_file(&path);
    }
}

/// The Windows GUI layout file, shared with the daemon over the control channel.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct GuiLayout {
    positions: std::collections::HashMap<String, GuiPoint>,
    edge_override: String,
    resolved_side: String,
    mac_width: u32,
    mac_height: u32,
    revision: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct GuiPoint {
    x: f64,
    y: f64,
}

impl Default for GuiLayout {
    fn default() -> Self {
        Self {
            positions: std::collections::HashMap::new(),
            edge_override: "auto".to_owned(),
            resolved_side: "right".to_owned(),
            mac_width: 1512,
            mac_height: 982,
            revision: 0,
        }
    }
}

fn load_gui_layout() -> GuiLayout {
    let Ok(dir) = data_dir() else {
        return GuiLayout::default();
    };
    let path = dir.join("gui-layout.json");
    let mut layout: GuiLayout = fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    if layout.mac_width < 320 || layout.mac_width > 16_384 {
        layout.mac_width = 1512;
    }
    if layout.mac_height < 240 || layout.mac_height > 16_384 {
        layout.mac_height = 982;
    }
    layout
        .positions
        .retain(|_, point| point.x.is_finite() && point.y.is_finite());
    layout
}

pub fn load_shared_layout() -> meshlink_proto::LayoutState {
    let layout = load_gui_layout();
    meshlink_proto::LayoutState {
        revision: layout.revision,
        mac_width: layout.mac_width,
        mac_height: layout.mac_height,
        positions: layout
            .positions
            .into_iter()
            .map(|(key, point)| {
                (
                    key,
                    meshlink_proto::LayoutPoint {
                        x: point.x,
                        y: point.y,
                    },
                )
            })
            .collect(),
        edge_override: layout.edge_override,
    }
}

/// Apply a layout from the other device when it is newer. Returns true when
/// the file changed.
pub fn save_shared_layout(state: &meshlink_proto::LayoutState) -> Result<bool, String> {
    let mut current = load_gui_layout();
    if state.revision <= current.revision {
        return Ok(false);
    }
    current.positions = state
        .positions
        .iter()
        .filter(|(_, point)| point.x.is_finite() && point.y.is_finite())
        .map(|(key, point)| {
            (
                key.clone(),
                GuiPoint {
                    x: point.x,
                    y: point.y,
                },
            )
        })
        .collect();
    current.mac_width = state.mac_width.clamp(320, 16_384);
    current.mac_height = state.mac_height.clamp(240, 16_384);
    current.revision = state.revision;
    if matches!(
        state.edge_override.as_str(),
        "auto" | "left" | "right" | "top" | "bottom"
    ) {
        current.edge_override.clone_from(&state.edge_override);
    }
    let dir = data_dir().map_err(|error| format!("{error:#}"))?;
    let path = dir.join("gui-layout.json");
    let bytes = serde_json::to_vec_pretty(&current).map_err(|error| error.to_string())?;
    fs::write(&path, bytes).map_err(|error| format!("write {}: {error}", path.display()))?;
    Ok(true)
}
