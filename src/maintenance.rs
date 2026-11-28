//! `info` shows what ao3-nook uses, and `reset` throws away the database, which
//! `index` can rebuild. Neither touches the config or your HTML files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::Result;
use tracing::info;

use crate::config::Config;
use crate::database;

/// A table of `label  text` lines. `label` is empty on the lines that continue
/// the one above.
fn row(label: &str, text: &str) -> String {
    format!("{label:<10}{text}\n")
}

fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

pub(crate) fn database_summary(db_path: &Path) -> Result<String> {
    if !db_path.exists() {
        return Ok("not created yet".to_string());
    }
    let conn = match database::open(db_path) {
        Ok(conn) => conn,
        Err(error) => return Ok(format!("unusable: {error:#}")),
    };
    let works = database::count_works(&conn)?;
    let word = if works == 1 { "work" } else { "works" };
    Ok(format!(
        "{works} {word} ({})",
        size(fs::metadata(db_path)?.len()),
    ))
}

/// The paths ao3-nook uses, the folders it reads, and what is stored. Creates nothing.
pub fn info(config_path: &Path, config: &Config, db_path: &Path) -> Result<String> {
    let config_note = if config_path.exists() {
        ""
    } else {
        " (not created yet)"
    };

    let mut text = row("Config", &format!("{}{config_note}", config_path.display()));
    text += &row(
        "Address",
        &format!("http://{}:{}", crate::config::HOST, config.port),
    );
    if config.dirs.is_empty() {
        text += &row("Folders", "none (add one with `ao3-nook add <folder>`)");
    }
    for (n, dir) in config.dirs.iter().enumerate() {
        let note = if dir.is_dir() { "" } else { " (missing)" };
        let label = if n == 0 { "Folders" } else { "" };
        text += &row(label, &format!("{}{note}", dir.display()));
    }
    text += &row("Database", &db_path.display().to_string());
    text += &row("", &database_summary(db_path)?);
    Ok(text)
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
        )
        .unwrap();
        assert!(text.contains("config.toml (not created yet)"), "{text}");
        assert!(text.contains("http://127.0.0.1:7600"), "{text}");
        assert!(text.contains("gone (missing)"), "{text}");
        assert!(text.contains("not created yet"), "{text}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn info_without_folders_says_how_to_add_one() {
        let dir = tempdir().unwrap();
        let text = info(
            &dir.path().join("config.toml"),
            &Config::default(),
            &dir.path().join("nook.sqlite"),
        )
        .unwrap();
        assert!(text.contains("ao3-nook add <folder>"), "{text}");
    }

    #[test]
    fn info_counts_what_is_stored() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("nook.sqlite");
        drop(database::open(&db).unwrap());
        let text = info(&dir.path().join("config.toml"), &Config::default(), &db).unwrap();
        assert!(text.contains("0 works"), "{text}");
    }

    #[test]
    fn info_reports_an_unusable_database_instead_of_failing() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("nook.sqlite");
        let conn = database::open(&db).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        let text = info(&dir.path().join("config.toml"), &Config::default(), &db).unwrap();
        assert!(text.contains("unusable"), "{text}");
        assert!(text.contains("ao3-nook reset"), "{text}");
    }
}
