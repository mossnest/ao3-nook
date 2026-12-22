//! `config.toml`: the folder list, the port `serve` listens on, the theme in
//! use, and your own themes. The server binds to this computer only.

use std::fs;
use std::path::{self, Path, PathBuf};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::theme::{self, Theme};

/// `serve` listens here and nowhere else.
pub const HOST: &str = "127.0.0.1";

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dirs: Vec<PathBuf>,
    pub port: u16,
    /// The name of the theme in use. An unknown name is the default theme.
    pub theme: String,
    /// Your own themes, after the built-in ones.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub themes: Vec<Theme>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            dirs: Vec::new(),
            port: 7600,
            theme: theme::BUILT_IN[0].name.clone(),
            themes: Vec::new(),
        }
    }
}

impl Config {
    /// A missing file is the default config.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        Ok(toml::from_str(&fs::read_to_string(path)?)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Returns `false` if the folder was already listed.
    pub fn add_dir(&mut self, dir: &Path) -> Result<bool> {
        let dir = path::absolute(dir)?;
        ensure!(dir.is_dir(), "not a folder: {}", dir.display());
        if self.dirs.contains(&dir) {
            return Ok(false);
        }
        self.dirs.push(dir);
        Ok(true)
    }

    /// The folder does not have to exist, so a deleted folder can still be dropped.
    /// Returns `false` if the folder was not listed.
    pub fn remove_dir(&mut self, dir: &Path) -> Result<bool> {
        let dir = path::absolute(dir)?;
        let before = self.dirs.len();
        self.dirs.retain(|listed| *listed != dir);
        Ok(self.dirs.len() < before)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn missing_file_gives_defaults() {
        let tmp = tempdir().unwrap();
        let config = Config::load(&tmp.path().join("config.toml")).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(config.port, 7600);
    }

    #[test]
    fn save_then_load_round_trips() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("nested").join("config.toml");
        let config = Config {
            dirs: vec![PathBuf::from("/some/where")],
            port: 9000,
            theme: "Mine".to_string(),
            themes: vec![Theme {
                name: "Mine".to_string(),
                justify: true,
                ..theme::find(&[], "Night").clone()
            }],
        };
        config.save(&path).unwrap();
        let saved = fs::read_to_string(&path).unwrap();
        assert!(!saved.contains("host"), "{saved}");
        assert_eq!(Config::load(&path).unwrap(), config);
    }

    #[test]
    fn partial_file_fills_in_defaults() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "port = 9000\n").unwrap();
        let config = Config::load(&path).unwrap();
        assert_eq!(config.port, 9000);
        assert!(config.dirs.is_empty());
    }

    #[test]
    fn an_old_host_setting_is_ignored() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("config.toml");
        fs::write(&path, "host = \"0.0.0.0\"\nport = 9000\n").unwrap();
        assert_eq!(Config::load(&path).unwrap().port, 9000);
    }

    #[test]
    fn add_dir_skips_duplicates() {
        let tmp = tempdir().unwrap();
        let mut config = Config::default();
        assert!(config.add_dir(tmp.path()).unwrap());
        assert!(!config.add_dir(tmp.path()).unwrap());
        assert_eq!(config.dirs, vec![tmp.path().to_path_buf()]);
    }

    #[test]
    fn add_dir_requires_an_existing_folder() {
        let tmp = tempdir().unwrap();
        let mut config = Config::default();
        assert!(config.add_dir(&tmp.path().join("nope")).is_err());
        assert!(config.dirs.is_empty());
    }

    #[test]
    fn remove_dir_works_after_the_folder_is_deleted() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("library");
        fs::create_dir(&dir).unwrap();

        let mut config = Config::default();
        config.add_dir(&dir).unwrap();
        fs::remove_dir(&dir).unwrap();

        assert!(config.remove_dir(&dir).unwrap());
        assert!(config.dirs.is_empty());
        assert!(!config.remove_dir(&dir).unwrap());
    }
}
