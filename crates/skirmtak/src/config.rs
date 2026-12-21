//! Instellingen: de types staan in `skirmtak-api` (gedeeld met de webapp); hier laden en opslaan.

use anyhow::Context;
pub use skirmtak_api::{enabled, Config};
use std::path::{Path, PathBuf};

pub fn load(path: &Path) -> anyhow::Result<Config> {
    if !path.exists() {
        tracing::warn!("{} does not exist, using default settings", path.display());
        return Ok(Config::default());
    }
    let tekst = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    toml::from_str(&tekst).with_context(|| format!("invalid config {}", path.display()))
}

/// Opslaan (vorige versie als `.vorig`).
pub fn save(path: &Path, cfg: &Config) -> anyhow::Result<()> {
    let tekst = format!("# SkirmTAK settings (can also be changed in the web app under Settings)\n{}", toml::to_string_pretty(cfg)?);
    if path.exists() {
        let _ = std::fs::copy(path, path.with_extension("toml.vorig"));
    }
    std::fs::write(path, tekst).with_context(|| format!("writing {}", path.display()))
}

pub trait Paths {
    fn db_path(&self) -> PathBuf;
    fn ca_dir(&self) -> PathBuf;
    fn files_dir(&self) -> PathBuf;
}

impl Paths for Config {
    fn db_path(&self) -> PathBuf {
        let nieuw = self.data_dir.join("skirmtak.db");
        // installaties van vóór de naam SkirmTAK (PewPatrol) houden hun database
        let oud = self.data_dir.join("pewpatrol.db");
        if !nieuw.exists() && oud.exists() {
            return oud;
        }
        nieuw
    }
    fn ca_dir(&self) -> PathBuf {
        self.data_dir.join("ca")
    }
    fn files_dir(&self) -> PathBuf {
        self.data_dir.join("bestanden")
    }
}
