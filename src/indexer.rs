//! `index`: reads the listed folders and brings the database in line with the HTML and EPUB files.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fmt::Display;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Instant, UNIX_EPOCH};

use anyhow::{Context, Result, ensure};
use rusqlite::Connection;
use tracing::{info, warn};

use crate::database::{self, Stamp};
use crate::epub;
use crate::parser::{self, ParsedWork};

/// How many files to read and parse in one parallel batch before writing them
/// to SQLite. Keeps peak memory bounded on large libraries.
const PARSE_BATCH: usize = 64;

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub removed: usize,
    /// Files that could not be read or parsed, or that repeat another file's work.
    pub skipped: usize,
}

enum Candidate {
    Unchanged {
        path_str: String,
        ao3_id: i64,
    },
    NeedsParse {
        path: PathBuf,
        path_str: String,
        stamp: Stamp,
    },
}

/// Everything is written in one transaction, so a run that fails changes nothing.
pub fn index(conn: &mut Connection, dirs: &[PathBuf]) -> Result<Summary> {
    for dir in dirs {
        ensure!(dir.is_dir(), "folder does not exist: {}", dir.display());
    }
    let started = Instant::now();
    let files = work_files(dirs)?;
    let stored = database::stored_works(conn)?;

    let mut summary = Summary::default();
    let mut present = HashSet::with_capacity(files.len());
    let mut candidates = Vec::with_capacity(files.len());
    let mut needs_parse = 0;

    for path in files {
        let path_str = path_str(&path);
        present.insert(path_str.clone());
        // The stamp is taken before the file is read. A file that changes in between is read
        // again by the next run, instead of keeping the stamp of text it does not hold.
        let stamp = match stamp_of(&path) {
            Ok(stamp) => stamp,
            Err(error) => {
                skip(&mut summary, &path_str, error);
                continue;
            }
        };
        if let Some(existing) = stored.get(&path_str)
            && existing.stamp == stamp
        {
            candidates.push(Candidate::Unchanged {
                path_str,
                ao3_id: existing.ao3_id,
            });
        } else {
            needs_parse += 1;
            candidates.push(Candidate::NeedsParse {
                path,
                path_str,
                stamp,
            });
        }
    }

    let mut missing: Vec<(&str, &str)> = stored
        .iter()
        .filter(|(path, _)| !present.contains(*path))
        .map(|(path, work)| (path.as_str(), work.title.as_str()))
        .collect();
    missing.sort_unstable_by_key(|(path, _)| *path);

    if needs_parse == 0 && missing.is_empty() {
        summary.unchanged = candidates.len();
        log_done(&summary, started);
        return Ok(summary);
    }

    let tx = conn.transaction()?;
    let mut seen_ids = HashSet::with_capacity(candidates.len());
    let mut cleanup_tags = false;

    for chunk in candidates.chunks(PARSE_BATCH) {
        let to_parse: Vec<&Path> = chunk
            .iter()
            .filter_map(|candidate| match candidate {
                Candidate::NeedsParse { path, .. } => Some(path.as_path()),
                Candidate::Unchanged { .. } => None,
            })
            .collect();
        let mut parsed = parse_batch(&to_parse).into_iter();

        for candidate in chunk {
            match candidate {
                Candidate::Unchanged { path_str, ao3_id } => {
                    if !seen_ids.insert(*ao3_id) {
                        let reason = format!("work {ao3_id} is already indexed from another file");
                        skip(&mut summary, path_str, reason);
                    } else {
                        summary.unchanged += 1;
                    }
                }
                Candidate::NeedsParse {
                    path_str, stamp, ..
                } => {
                    let work = match parsed.next().expect("one parse result per file") {
                        Ok(work) => work,
                        Err(reason) => {
                            skip(&mut summary, path_str, reason);
                            continue;
                        }
                    };
                    // The earlier file wins (HTML before EPUB, then by path), so the result
                    // is the same on every run.
                    if !seen_ids.insert(work.ao3_id) {
                        let reason =
                            format!("work {} is already indexed from another file", work.ao3_id);
                        skip(&mut summary, path_str, reason);
                        continue;
                    }

                    if database::delete_other_work_at_path(&tx, path_str, work.ao3_id)? {
                        cleanup_tags = true;
                    }
                    if database::upsert_work(&tx, path_str, *stamp, &work)? {
                        info!("Added: {} ({path_str})", work.title);
                        summary.added += 1;
                    } else {
                        info!("Updated: {} ({path_str})", work.title);
                        summary.updated += 1;
                        cleanup_tags = true;
                    }
                }
            }
        }
    }

    for (path, title) in missing {
        if database::delete_work_by_path(&tx, path)? {
            info!("Removed: {title} ({path})");
            summary.removed += 1;
            cleanup_tags = true;
        }
    }
    if cleanup_tags {
        database::delete_unused_tags(&tx)?;
    }
    tx.commit()?;

    log_done(&summary, started);
    Ok(summary)
}

fn log_done(summary: &Summary, started: Instant) {
    info!(
        "Done in {:.2}s: {} added, {} updated, {} unchanged, {} removed, {} skipped",
        started.elapsed().as_secs_f64(),
        summary.added,
        summary.updated,
        summary.unchanged,
        summary.removed,
        summary.skipped
    );
}

fn read_and_parse(path: &Path) -> Result<ParsedWork, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    let parsed = if epub::is_epub(path) {
        parser::parse_epub(&bytes)
    } else {
        std::str::from_utf8(&bytes)
            .context("not UTF-8")
            .and_then(parser::parse)
    };
    parsed.map_err(|error| format!("{error:#}"))
}

/// Reads and parses `paths` in parallel, returning results in the same order.
fn parse_batch(paths: &[&Path]) -> Vec<Result<ParsedWork, String>> {
    if paths.len() <= 1 {
        return paths.iter().map(|path| read_and_parse(path)).collect();
    }
    let workers = thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or(1)
        .min(paths.len());
    if workers <= 1 {
        return paths.iter().map(|path| read_and_parse(path)).collect();
    }

    let next = AtomicUsize::new(0);
    let partials: Vec<Vec<(usize, Result<ParsedWork, String>)>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|_| {
                scope.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= paths.len() {
                            break;
                        }
                        out.push((i, read_and_parse(paths[i])));
                    }
                    out
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut ordered: Vec<Option<Result<ParsedWork, String>>> =
        (0..paths.len()).map(|_| None).collect();
    for part in partials {
        for (i, result) in part {
            ordered[i] = Some(result);
        }
    }
    ordered.into_iter().map(Option::unwrap).collect()
}

fn skip(summary: &mut Summary, path: &str, reason: impl Display) {
    warn!("Skipped {path}: {reason}");
    summary.skipped += 1;
}

fn stamp_of(path: &Path) -> io::Result<Stamp> {
    let metadata = fs::metadata(path)?;
    let mtime = metadata
        .modified()?
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as i64);
    Ok(Stamp {
        mtime,
        size: metadata.len() as i64,
        parser_version: parser::VERSION,
    })
}

/// Every `.html` / `.htm` / `.epub` file under the folders, without duplicates.
/// HTML files come first, so a work in both formats is read from its HTML. Each
/// group is sorted by path. Symlinks are not followed.
fn work_files(dirs: &[PathBuf]) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for dir in dirs {
        collect_work_files(dir, &mut files)?;
    }
    files.sort_by(|a, b| (epub::is_epub(a), a).cmp(&(epub::is_epub(b), b)));
    files.dedup();
    Ok(files)
}

fn collect_work_files(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect_work_files(&path, files)?;
        } else if kind.is_file() && (is_html(&path) || epub::is_epub(&path)) {
            files.push(path);
        }
    }
    Ok(())
}

fn is_html(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

fn path_str(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Duration;

    use super::*;
    use tempfile::{TempDir, tempdir};

    const BASIC: &str = include_str!("../tests/fixtures/html/basic.html");
    const PLURALS_WIP: &str = include_str!("../tests/fixtures/html/plurals_wip.html");
    const ANONYMOUS: &str = include_str!("../tests/fixtures/html/anonymous.html");

    /// The file time of the first `write` of a test.
    const FIRST_WRITE: u64 = 1_000_000;

    /// A temp folder with a `library` folder to index and a database.
    struct Setup {
        _tmp: TempDir,
        library: PathBuf,
        conn: Connection,
        /// The file time, in seconds, of the next `write`.
        clock: Cell<u64>,
    }

    fn setup() -> Setup {
        let tmp = tempdir().unwrap();
        let library = tmp.path().join("library");
        fs::create_dir(&library).unwrap();
        let conn = database::open(&tmp.path().join("nook.sqlite")).unwrap();
        Setup {
            _tmp: tmp,
            library,
            conn,
            clock: Cell::new(FIRST_WRITE),
        }
    }

    impl Setup {
        /// Writes a file with a file time of its own, since two writes in a row can
        /// get the same one.
        fn write(&self, name: &str, contents: impl AsRef<[u8]>) {
            let path = self.library.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, contents).unwrap();
            self.set_mtime(name, self.clock.replace(self.clock.get() + 1));
        }

        fn set_mtime(&self, name: &str, seconds: u64) {
            let file = fs::File::options()
                .write(true)
                .open(self.library.join(name))
                .unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
                .unwrap();
        }

        fn index(&mut self) -> Summary {
            index(&mut self.conn, std::slice::from_ref(&self.library)).unwrap()
        }

        fn count(&self, table: &str) -> i64 {
            self.conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                    row.get(0)
                })
                .unwrap()
        }

        fn tag_names(&self, kind: &str) -> Vec<String> {
            let mut stmt = self
                .conn
                .prepare("SELECT name FROM tags WHERE type = ?1 ORDER BY name")
                .unwrap();
            stmt.query_map([kind], |row| row.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        }

        fn path_of(&self, ao3_id: i64) -> String {
            self.conn
                .query_row(
                    "SELECT path FROM works WHERE ao3_id = ?1",
                    [ao3_id],
                    |row| row.get(0),
                )
                .unwrap()
        }
    }

    #[test]
    fn imports_then_finds_nothing_new() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.write("anonymous.html", ANONYMOUS);

        let first = s.index();
        assert_eq!((first.added, first.unchanged), (2, 0));
        assert_eq!(s.count("works"), 2);

        let again = s.index();
        assert_eq!(
            again,
            Summary {
                unchanged: 2,
                ..Summary::default()
            }
        );
    }

    #[test]
    fn indexes_an_epub() {
        let mut s = setup();
        s.write("example.epub", crate::epub::fixture());
        assert_eq!(s.index().added, 1);
        assert_eq!(s.count("chapters"), 3);
        assert_eq!(s.tag_names("fandom"), ["Example Fandom"]);
        assert_eq!(s.index().unchanged, 1);
    }

    #[test]
    fn a_work_in_both_formats_is_read_from_its_html() {
        let mut s = setup();
        s.write("a.epub", crate::epub::fixture());
        s.write("z.html", BASIC.replace("100001", "100005"));
        let summary = s.index();
        assert_eq!((summary.added, summary.skipped), (1, 1));
        assert!(s.path_of(100005).ends_with("z.html"));
    }

    #[test]
    fn stores_the_details_and_tags() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.index();

        let (title, author, words): (String, String, i64) = s
            .conn
            .query_row("SELECT title, author, words FROM works", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .unwrap();
        assert_eq!(title, "Example One-Shot");
        assert_eq!(author, "ExampleAuthor");
        assert_eq!(words, 500);
        assert_eq!(s.tag_names("author"), ["ExampleAuthor"]);
        assert_eq!(s.tag_names("fandom"), ["Example Fandom"]);
        assert_eq!(s.tag_names("character"), ["Character A", "Character B"]);
    }

    #[test]
    fn a_moved_file_keeps_its_work_id() {
        let mut s = setup();
        s.write("a.html", BASIC);
        s.index();
        let id_before: i64 = s
            .conn
            .query_row("SELECT id FROM works", [], |row| row.get(0))
            .unwrap();

        fs::rename(s.library.join("a.html"), s.library.join("b.html")).unwrap();
        let summary = s.index();

        assert_eq!((summary.updated, summary.removed), (1, 0));
        assert_eq!(s.count("works"), 1);
        let id_after: i64 = s
            .conn
            .query_row("SELECT id FROM works", [], |row| row.get(0))
            .unwrap();
        assert_eq!(id_after, id_before);
        assert!(s.path_of(100001).ends_with("b.html"));
    }

    #[test]
    fn a_changed_file_is_read_again() {
        let mut s = setup();
        s.write("a.html", BASIC);
        s.index();

        s.write(
            "a.html",
            BASIC.replace("Example One-Shot", "Renamed One-Shot"),
        );
        let summary = s.index();

        assert_eq!((summary.updated, summary.unchanged), (1, 0));
        let title: String = s
            .conn
            .query_row("SELECT title FROM works", [], |row| row.get(0))
            .unwrap();
        assert_eq!(title, "Renamed One-Shot");
    }

    #[test]
    fn a_file_with_the_same_time_and_size_is_not_read_again() {
        let mut s = setup();
        s.write("a.html", BASIC);
        s.index();

        // Same length, and the file time of the first write.
        s.write(
            "a.html",
            BASIC.replace("Example One-Shot", "Renamed One-Shot"),
        );
        s.set_mtime("a.html", FIRST_WRITE);
        let summary = s.index();

        assert_eq!((summary.updated, summary.unchanged), (0, 1));
        let title: String = s
            .conn
            .query_row("SELECT title FROM works", [], |row| row.get(0))
            .unwrap();
        assert_eq!(title, "Example One-Shot");
    }

    #[test]
    fn a_new_parser_version_reads_the_files_again() {
        let mut s = setup();
        s.write("a.html", BASIC);
        s.index();

        s.conn
            .execute("UPDATE works SET parser_version = parser_version - 1", [])
            .unwrap();
        let summary = s.index();
        assert_eq!((summary.updated, summary.unchanged), (1, 0));
        assert_eq!(s.index().unchanged, 1);
    }

    #[test]
    fn stores_the_chapters_and_replaces_them_when_the_file_changes() {
        let mut s = setup();
        s.write("wip.html", PLURALS_WIP);
        s.index();
        assert_eq!(s.count("chapters"), 3);

        s.write(
            "wip.html",
            PLURALS_WIP.replace("The second placeholder chapter.", "Changed text."),
        );
        s.index();

        assert_eq!(s.count("chapters"), 3);
        let html: String = s
            .conn
            .query_row("SELECT html FROM chapters WHERE position = 2", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert!(html.contains("Changed text."), "{html}");
    }

    #[test]
    fn a_removed_file_removes_its_work_and_unused_tags() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.write("wip.html", PLURALS_WIP);
        s.index();
        assert_eq!(s.tag_names("fandom").len(), 3);

        fs::remove_file(s.library.join("wip.html")).unwrap();
        let summary = s.index();

        assert_eq!(summary.removed, 1);
        assert_eq!(s.count("works"), 1);
        assert_eq!(s.tag_names("fandom"), ["Example Fandom"]);
        assert_eq!(s.tag_names("author"), ["ExampleAuthor"]);
        // Nothing points at the deleted work any more.
        let orphans: i64 = s
            .conn
            .query_row(
                "SELECT COUNT(*) FROM work_tags WHERE work_id NOT IN (SELECT id FROM works)",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(orphans, 0);
        assert_eq!(s.count("chapters"), 1);
    }

    #[test]
    fn removing_a_folder_from_the_list_removes_its_works() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.index();

        let summary = index(&mut s.conn, &[]).unwrap();
        assert_eq!(summary.removed, 1);
        assert_eq!(s.count("works"), 0);
        assert_eq!(s.count("tags"), 0);
    }

    #[test]
    fn a_different_work_saved_over_a_path_replaces_the_old_one() {
        let mut s = setup();
        s.write("a.html", BASIC);
        s.index();

        s.write("a.html", ANONYMOUS);
        let summary = s.index();

        assert_eq!(summary.added, 1);
        assert_eq!(s.count("works"), 1);
        assert!(s.path_of(100003).ends_with("a.html"));
        // Tags that belonged only to the replaced work are cleaned up.
        assert_eq!(s.tag_names("author"), ["Anonymous"]);
    }

    #[test]
    fn of_two_files_for_one_work_the_first_path_wins_every_time() {
        let mut s = setup();
        s.write("b.html", BASIC);
        s.index();
        // Even when b.html is already indexed and unchanged, a new earlier path wins.
        s.write("a.html", BASIC);

        for _ in 0..3 {
            let summary = s.index();
            assert_eq!(s.count("works"), 1);
            assert!(s.path_of(100001).ends_with("a.html"));
            assert_eq!(summary.skipped, 1);
        }
    }

    #[test]
    fn a_file_that_cannot_be_parsed_is_skipped_and_kept() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.index();

        // Same path, now broken: the old work stays, and the run carries on.
        s.write(
            "basic.html",
            "<html><body>not an AO3 download</body></html>",
        );
        s.write("anonymous.html", ANONYMOUS);
        let summary = s.index();

        assert_eq!((summary.added, summary.skipped, summary.removed), (1, 1, 0));
        assert_eq!(s.count("works"), 2);
    }

    #[test]
    fn finds_files_in_subfolders_and_ignores_other_files() {
        let mut s = setup();
        s.write("deep/er/basic.HTML", BASIC);
        s.write("wip.htm", PLURALS_WIP);
        s.write("notes.txt", ANONYMOUS);

        assert_eq!(s.index().added, 2);
    }

    #[test]
    fn symlinks_are_not_followed() {
        let mut s = setup();
        let outside = s._tmp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("basic.html"), BASIC).unwrap();
        std::os::unix::fs::symlink(&outside, s.library.join("linked-folder")).unwrap();
        std::os::unix::fs::symlink(outside.join("basic.html"), s.library.join("linked.html"))
            .unwrap();

        assert_eq!(s.index(), Summary::default());
    }

    #[test]
    fn overlapping_folders_index_each_file_once() {
        let mut s = setup();
        s.write("sub/basic.html", BASIC);

        let dirs = [s.library.clone(), s.library.join("sub")];
        let summary = index(&mut s.conn, &dirs).unwrap();
        assert_eq!((summary.added, summary.skipped), (1, 0));
    }

    #[test]
    fn a_missing_folder_stops_the_run_before_changing_anything() {
        let mut s = setup();
        s.write("basic.html", BASIC);
        s.index();

        let dirs = [s.library.clone(), s.library.join("gone")];
        assert!(index(&mut s.conn, &dirs).is_err());
        assert_eq!(s.count("works"), 1);
    }
}
