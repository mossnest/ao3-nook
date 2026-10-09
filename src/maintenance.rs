//! `info` shows what ao3-nook uses, and `reset` throws away the database, which
//! `index` can rebuild. Neither touches the config or your HTML files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Result;
use tracing::info;

use crate::config::Config;

/// A table of `label  text` lines. `label` is empty on the lines that continue
/// the one above.
fn row(label: &str, text: &str) -> String {
    format!("{label:<10}{text}\n")
}

/// The paths ao3-nook uses and the folders it reads. Creates nothing.
pub fn info(config_path: &Path, config: &Config, db_path: &Path) -> String {
    let not_created = |path: &Path| {
        if path.exists() {
            ""
        } else {
            " (not created yet)"
        }
    };

    let mut text = row(
        "Config",
        &format!("{}{}", config_path.display(), not_created(config_path)),
    );
    text += &row(
        "Address",
        &format!("http://{}:{}", config.host, config.port),
    );
    if config.dirs.is_empty() {
        text += &row("Folders", "none (add one with `ao3-nook add <folder>`)");
    }
    for (n, dir) in config.dirs.iter().enumerate() {
        let note = if dir.is_dir() { "" } else { " (missing)" };
        let label = if n == 0 { "Folders" } else { "" };
        text += &row(label, &format!("{}{note}", dir.display()));
    }
    text += &row(
        "Database",
        &format!("{}{}", db_path.display(), not_created(db_path)),
    );
    text
}

/// The database file and the two files SQLite keeps beside it.
fn database_files(db_path: &Path) -> [PathBuf; 3] {
    ["", "-wal", "-shm"].map(|suffix| {
        let mut name = db_path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    })
}

/// Deletes the database. `index` fills it again from the HTML files.
pub fn reset(db_path: &Path) -> Result<()> {
    for file in database_files(db_path) {
        match fs::remove_file(&file) {
            Ok(()) => info!("Removed {}", file.display()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;
    use crate::database;

    #[test]
    fn reset_removes_the_database_and_its_side_files() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("nook.sqlite");
        drop(database::open(&db).unwrap());
        fs::write(&database_files(&db)[1], "wal").unwrap();

        reset(&db).unwrap();
        assert!(database_files(&db).iter().all(|file| !file.exists()));
    }

    #[test]
    fn reset_of_nothing_is_fine() {
        let dir = tempdir().unwrap();
        reset(&dir.path().join("nook.sqlite")).unwrap();
    }

    #[test]
    fn reset_fixes_a_database_with_the_wrong_schema_version() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("nook.sqlite");
        let conn = database::open(&db).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        assert!(database::open(&db).is_err());

        reset(&db).unwrap();
        database::open(&db).unwrap();
    }

    #[test]
    fn info_says_what_exists_and_creates_nothing() {
        let dir = tempdir().unwrap();
        let mut config = Config::default();
        config.dirs.push(dir.path().join("gone"));

        let text = info(
            &dir.path().join("config.toml"),
            &config,
            &dir.path().join("nook.sqlite"),
        );
        assert!(text.contains("config.toml (not created yet)"), "{text}");
        assert!(text.contains("http://127.0.0.1:8000"), "{text}");
        assert!(text.contains("gone (missing)"), "{text}");
        assert!(text.contains("nook.sqlite (not created yet)"), "{text}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn info_without_folders_says_how_to_add_one() {
        let dir = tempdir().unwrap();
        let text = info(
            &dir.path().join("config.toml"),
            &Config::default(),
            &dir.path().join("nook.sqlite"),
        );
        assert!(text.contains("ao3-nook add <folder>"), "{text}");
    }
}
