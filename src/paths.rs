//! Where ao3-nook keeps its files. Follows the XDG dirs (`XDG_DATA_HOME`, `XDG_CONFIG_HOME`).

use std::path::PathBuf;

use anyhow::{Context, Result};
use directories::ProjectDirs;

fn project_dirs() -> Result<ProjectDirs> {
    ProjectDirs::from("", "", "ao3-nook").context("cannot find the home directory")
}

/// `~/.local/share/ao3-nook/nook.sqlite`
pub fn db_path() -> Result<PathBuf> {
    Ok(project_dirs()?.data_dir().join("nook.sqlite"))
}

/// `~/.config/ao3-nook/config.toml`
pub fn config_path() -> Result<PathBuf> {
    Ok(project_dirs()?.config_dir().join("config.toml"))
}
