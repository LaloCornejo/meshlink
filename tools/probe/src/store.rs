//! Probe identity and last paired target.

use std::fs;
use std::path::PathBuf;

use anyhow::{anyhow, Context, Result};
use directories::ProjectDirs;
use meshlink_crypto::Identity;
use serde::{Deserialize, Serialize};

pub fn dir() -> Result<PathBuf> {
    let dirs = ProjectDirs::from("com", "meshlink", "probe")
        .context("no home directory for probe data")?;
    let dir = dirs.data_dir().to_path_buf();
    fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    Ok(dir)
}

/// Load or create the probe's long-term identity.
pub fn load_or_create_identity() -> Result<Identity> {
    let path = dir()?.join("identity.seed");
    if path.exists() {
        let bytes = fs::read(&path)?;
        let seed: [u8; 32] = bytes
            .as_slice()
            .try_into()
            .map_err(|_| anyhow!("bad seed"))?;
        return Ok(Identity::from_seed(&seed));
    }
    let seed = Identity::random_seed();
    fs::write(&path, seed)?;
    Ok(Identity::from_seed(&seed))
}

/// The target this probe paired with.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRecord {
    pub device_id: String,
    pub name: String,
    pub signing: String,
    pub agreement: String,
    pub url: String,
}

pub fn save_target(target: &TargetRecord) -> Result<()> {
    let path = dir()?.join("target.json");
    let bytes = serde_json::to_vec_pretty(target)?;
    fs::write(&path, bytes).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub fn load_target() -> Result<TargetRecord> {
    let path = dir()?.join("target.json");
    let bytes =
        fs::read(&path).with_context(|| format!("read {}; run `pair` first", path.display()))?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn path_display() -> String {
    dir().map_or_else(|_| "-".into(), |dir| dir.display().to_string())
}
