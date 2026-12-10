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
