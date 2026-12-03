//! The SQLite database. It is a cache of what is in the HTML files.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use anyhow::{Result, bail};
use rusqlite::{Connection, OptionalExtension, Row, named_params};
use serde::{Deserialize, Serialize};

use crate::parser::{Chapter, ParsedWork, TagKind};

/// Bump when `SCHEMA` changes. There are no migrations: the user runs `reset`
/// and then `index` again.
const SCHEMA_VERSION: i64 = 4;

const SCHEMA: &str = "
CREATE TABLE works (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ao3_id INTEGER NOT NULL UNIQUE,
    path TEXT NOT NULL UNIQUE,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL,
    parser_version INTEGER NOT NULL,
    title TEXT NOT NULL,
    author TEXT NOT NULL DEFAULT '',
    summary TEXT NOT NULL DEFAULT '',
    source_url TEXT NOT NULL,
    published TEXT,
    updated TEXT,
    rating TEXT,
    language TEXT,
    words INTEGER,
    chapters TEXT,
    series TEXT NOT NULL DEFAULT '',
    collections TEXT NOT NULL DEFAULT '',
    author_notes TEXT,
    end_notes TEXT,
    added_at TEXT NOT NULL DEFAULT (datetime('now'))
);

-- The text of each work, from 1. The reader never opens the original file.
CREATE TABLE chapters (
    work_id INTEGER NOT NULL REFERENCES works(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    title TEXT NOT NULL,
    html TEXT NOT NULL,
    PRIMARY KEY (work_id, position)
);

CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    type TEXT NOT NULL,
    name TEXT NOT NULL,
    UNIQUE (type, name)
);

CREATE TABLE work_tags (
    work_id INTEGER NOT NULL REFERENCES works(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id),
    PRIMARY KEY (work_id, tag_id)
);

-- Finds the works of a tag (the primary key covers the other direction).
CREATE INDEX work_tags_by_tag ON work_tags (tag_id);
";

/// Opens the database, creating it if it is missing.
pub fn open(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "foreign_keys", true)?;

    let version: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => {
            let tx = conn.transaction()?;
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            tx.commit()?;
        }
        SCHEMA_VERSION => {}
        _ => bail!(
            "{} has schema version {version}, but this program expects {SCHEMA_VERSION}. \
             Run `ao3-nook reset`, then `ao3-nook index`.",
            path.display(),
        ),
    }
    Ok(conn)
}

/// The file a work was read from, and the parser that read it. If all three are the
/// same, reading the file again would give the same work. `mtime` is in nanoseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stamp {
    pub mtime: i64,
    pub size: i64,
    pub parser_version: i64,
}

/// What the database remembers about the file at a path.
pub struct StoredWork {
    pub ao3_id: i64,
    pub stamp: Stamp,
}

pub fn stored_work_at_path(conn: &Connection, path: &str) -> Result<Option<StoredWork>> {
    let stored = conn
        .query_row(
            "SELECT ao3_id, mtime, size, parser_version FROM works WHERE path = ?1",
            [path],
            |row| {
                Ok(StoredWork {
                    ao3_id: row.get(0)?,
                    stamp: Stamp {
                        mtime: row.get(1)?,
                        size: row.get(2)?,
                        parser_version: row.get(3)?,
                    },
                })
            },
        )
        .optional()?;
    Ok(stored)
}

/// A file that now holds a different work than the one stored for its path
/// replaces that work.
pub fn delete_other_work_at_path(conn: &Connection, path: &str, ao3_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM works WHERE path = ?1 AND ao3_id != ?2",
        (path, ao3_id),
    )?;
    Ok(())
}

/// Adds the work, or updates the one with the same `ao3_id`, with its tags and chapters.
/// Returns `true` if it is new.
pub fn upsert_work(conn: &Connection, path: &str, stamp: Stamp, work: &ParsedWork) -> Result<bool> {
    let existed: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM works WHERE ao3_id = ?1)",
        [work.ao3_id],
        |row| row.get(0),
    )?;
    let work_id: i64 = conn.query_row(
        "INSERT INTO works (
             ao3_id, path, mtime, size, parser_version, title, author, summary, source_url,
             published, updated, rating, language, words, chapters,
             series, collections, author_notes, end_notes
         ) VALUES (
             :ao3_id, :path, :mtime, :size, :parser_version, :title, :author, :summary, :source_url,
             :published, :updated, :rating, :language, :words, :chapters,
             :series, :collections, :author_notes, :end_notes
         )
         ON CONFLICT (ao3_id) DO UPDATE SET
             path = excluded.path,
             mtime = excluded.mtime,
             size = excluded.size,
             parser_version = excluded.parser_version,
             title = excluded.title,
             author = excluded.author,
             summary = excluded.summary,
             source_url = excluded.source_url,
             published = excluded.published,
             updated = excluded.updated,
             rating = excluded.rating,
             language = excluded.language,
             words = excluded.words,
             chapters = excluded.chapters,
             series = excluded.series,
             collections = excluded.collections,
             author_notes = excluded.author_notes,
             end_notes = excluded.end_notes
         RETURNING id",
        named_params! {
            ":ao3_id": work.ao3_id,
            ":path": path,
            ":mtime": stamp.mtime,
            ":size": stamp.size,
            ":parser_version": stamp.parser_version,
            ":title": work.title,
            ":author": work.authors.join(", "),
            ":summary": work.summary,
            ":source_url": work.source_url,
            ":published": work.published,
            ":updated": work.updated,
            ":rating": work.rating,
            ":language": work.language,
            ":words": work.words,
            ":chapters": work.chapters,
            ":series": work.series.join(" | "),
            ":collections": work.collections.join(" | "),
            ":author_notes": work.author_notes,
            ":end_notes": work.end_notes,
        },
        |row| row.get(0),
    )?;
    replace_tags(conn, work_id, work)?;
    replace_chapters(conn, work_id, &work.chapter_list)?;
    Ok(!existed)
}

fn replace_chapters(conn: &Connection, work_id: i64, chapters: &[Chapter]) -> Result<()> {
    conn.execute("DELETE FROM chapters WHERE work_id = ?1", [work_id])?;
    let mut insert = conn.prepare_cached(
        "INSERT INTO chapters (work_id, position, title, html) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (index, chapter) in chapters.iter().enumerate() {
        insert.execute((work_id, index as i64 + 1, &chapter.title, &chapter.html))?;
    }
    Ok(())
}

/// Authors are stored as tags of type `author`, so they can be browsed.
fn replace_tags(conn: &Connection, work_id: i64, work: &ParsedWork) -> Result<()> {
    conn.execute("DELETE FROM work_tags WHERE work_id = ?1", [work_id])?;
    let authors = work
        .authors
        .iter()
        .map(|name| (TagKind::Author.as_str(), name.as_str()));
    let others = work
        .tags
        .iter()
        .map(|tag| (tag.kind.as_str(), tag.name.as_str()));
    for (kind, name) in authors.chain(others) {
        conn.execute(
            "INSERT OR IGNORE INTO tags (type, name) VALUES (?1, ?2)",
            (kind, name),
        )?;
        let tag_id: i64 = conn.query_row(
            "SELECT id FROM tags WHERE type = ?1 AND name = ?2",
            (kind, name),
            |row| row.get(0),
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO work_tags (work_id, tag_id) VALUES (?1, ?2)",
            (work_id, tag_id),
        )?;
    }
    Ok(())
}

/// Deletes the works whose path is not in `present`. Returns the removed `(title, path)` pairs.
pub fn delete_works_not_in(
    conn: &Connection,
    present: &HashSet<String>,
) -> Result<Vec<(String, String)>> {
    let mut stmt = conn.prepare("SELECT id, title, path FROM works")?;
    let all = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get(1)?, row.get::<_, String>(2)?))
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut removed = Vec::new();
    for (id, title, path) in all {
        if !present.contains(&path) {
            conn.execute("DELETE FROM works WHERE id = ?1", [id])?;
            removed.push((title, path));
        }
    }
    Ok(removed)
}

/// Authors, fandoms, relationships, and the rest share the `tags` table,
/// so this cleans up all of them.
pub fn delete_unused_tags(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM tags WHERE id NOT IN (SELECT tag_id FROM work_tags)",
        [],
    )?;
    Ok(())
}

// Everything below is for the web UI.

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkSort {
    Title,
    /// Most recently added to the shelf.
    Recent,
    /// Last updated on AO3 (the publish date if it was never updated).
    #[default]
    Updated,
    Words,
}

impl WorkSort {
    pub const ALL: [Self; 4] = [Self::Title, Self::Recent, Self::Updated, Self::Words];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Recent => "recent",
            Self::Updated => "updated",
            Self::Words => "words",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Recent => "Added",
            Self::Updated => "Updated",
            Self::Words => "Words",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RatingFilter {
    #[default]
    All,
    General,
    Teen,
    Mature,
    Explicit,
    NotRated,
}

impl RatingFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::General,
        Self::Teen,
        Self::Mature,
        Self::Explicit,
        Self::NotRated,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::General => "general",
            Self::Teen => "teen",
            Self::Mature => "mature",
            Self::Explicit => "explicit",
            Self::NotRated => "notrated",
        }
    }

    /// Short name for the filter menu.
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Any rating",
            Self::General => "General",
            Self::Teen => "Teen",
            Self::Mature => "Mature",
            Self::Explicit => "Explicit",
            Self::NotRated => "Not Rated",
        }
    }

    /// The rating for a `works.rating` value. `None` for a rating AO3 does not have.
    fn from_stored(stored: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|rating| rating.stored() == Some(stored))
    }

    /// The rating as AO3 writes it, which is what `works.rating` holds.
    fn stored(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::General => Some("General Audiences"),
            Self::Teen => Some("Teen And Up Audiences"),
            Self::Mature => Some("Mature"),
            Self::Explicit => Some("Explicit"),
            Self::NotRated => Some("Not Rated"),
        }
    }
}

/// Narrows a list of works. The default keeps every work.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Filter {
    pub rating: RatingFilter,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TagSort {
    Name,
    #[default]
    Count,
}

impl TagSort {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Count => "count",
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    Asc,
    #[default]
    Desc,
}

impl Dir {
    fn sql(self) -> &'static str {
        match self {
            Self::Asc => "ASC",
            Self::Desc => "DESC",
        }
    }
}

/// A work in a list: enough to remember what it is.
#[derive(Debug, PartialEq)]
pub struct WorkItem {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub summary: String,
    pub rating: Option<RatingFilter>,
    pub words: Option<i64>,
    pub chapters: Option<String>,
    /// The last update, or the publish date if the work was never updated.
    pub updated: Option<String>,
    /// The author, fandom, and relationship tags. An anonymous work has no authors.
    pub authors: Vec<TagRef>,
    pub fandoms: Vec<TagRef>,
    pub relationships: Vec<TagRef>,
}

/// A work on its own page.
#[derive(Debug)]
pub struct Work {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub summary: String,
    pub source_url: String,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub language: Option<String>,
    pub words: Option<i64>,
    /// The stats text, such as `3/?`. The chapters themselves are in the `chapters` table.
    pub chapters: Option<String>,
    /// HTML.
    pub author_notes: Option<String>,
    pub end_notes: Option<String>,
}

#[derive(Debug, PartialEq)]
pub struct TagCount {
    pub id: i64,
    pub name: String,
    pub count: i64,
}

/// `kind` is the value of `tags.type`, such as `fandom`.
#[derive(Debug, PartialEq)]
pub struct TagRef {
    pub id: i64,
    pub kind: String,
    pub name: String,
}

fn query_vec<T>(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
    map: impl FnMut(&Row) -> rusqlite::Result<T>,
) -> Result<Vec<T>> {
    let mut statement = conn.prepare(sql)?;
    let rows = statement.query_map(params, map)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// The columns `work_item` reads.
const WORK_ITEM_COLUMNS: &str =
    "id, title, author, summary, rating, words, chapters, COALESCE(updated, published)";

/// Runs a query that selects `WORK_ITEM_COLUMNS`, then adds each work's authors, fandoms,
/// and relationships.
fn work_items(
    conn: &Connection,
    sql: &str,
    params: impl rusqlite::Params,
) -> Result<Vec<WorkItem>> {
    let mut works = query_vec(conn, sql, params, |row| {
        Ok(WorkItem {
            id: row.get(0)?,
            title: row.get(1)?,
            author: row.get(2)?,
            summary: row.get(3)?,
            rating: row
                .get::<_, Option<String>>(4)?
                .and_then(|rating| RatingFilter::from_stored(&rating)),
            words: row.get(5)?,
            chapters: row.get(6)?,
            updated: row.get(7)?,
            authors: Vec::new(),
            fandoms: Vec::new(),
            relationships: Vec::new(),
        })
    })?;
    let mut tags = conn.prepare_cached(
        "SELECT t.id, t.type, t.name
         FROM tags t JOIN work_tags wt ON wt.tag_id = t.id
         WHERE wt.work_id = ?1 AND t.type IN (?2, ?3, ?4)
         ORDER BY t.name COLLATE NOCASE",
    )?;
    let author = TagKind::Author.as_str();
    let fandom = TagKind::Fandom.as_str();
    let relationship = TagKind::Relationship.as_str();
    for work in &mut works {
        let found = tags
            .query_map(
                rusqlite::params![work.id, author, fandom, relationship],
                tag_ref,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for tag in found {
            let list = match tag.kind.as_str() {
                kind if kind == author => &mut work.authors,
                kind if kind == fandom => &mut work.fandoms,
                _ => &mut work.relationships,
            };
            list.push(tag);
        }
    }
    Ok(works)
}

/// Only fixed words go into the SQL, never user input.
fn work_order(sort: WorkSort, dir: Dir) -> String {
    let column = match sort {
        WorkSort::Title => "title COLLATE NOCASE",
        WorkSort::Recent => "added_at",
        WorkSort::Updated => "COALESCE(updated, published)",
        WorkSort::Words => "words",
    };
    format!("{column} {d}, id {d}", d = dir.sql())
}

/// A condition for a `WHERE` clause, `1` when nothing is filtered.
/// Only fixed words go into the SQL, never user input.
fn filter_sql(filter: Filter) -> String {
    match filter.rating.stored() {
        Some(rating) => format!("rating = '{rating}'"),
        None => "1".to_string(),
    }
}

pub fn count_works(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM works", [], |row| row.get(0))?)
}

pub fn count_works_matching(conn: &Connection, filter: Filter) -> Result<i64> {
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM works WHERE {}", filter_sql(filter)),
        [],
        |row| row.get(0),
    )?)
}

pub fn list_works(
    conn: &Connection,
    filter: Filter,
    sort: WorkSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<WorkItem>> {
    work_items(
        conn,
        &format!(
            "SELECT {WORK_ITEM_COLUMNS} FROM works WHERE {} ORDER BY {} LIMIT ?1 OFFSET ?2",
            filter_sql(filter),
            work_order(sort, dir)
        ),
        [limit, offset],
    )
}

/// `%` and `_` in the query match themselves.
fn like_pattern(query: &str) -> String {
    format!(
        "%{}%",
        query
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}

/// Title, author, summary, or a tag contains `query`. Case does not matter for ASCII letters.
fn search_condition(filter: Filter) -> String {
    format!(
        "(title LIKE ?1 ESCAPE '\\'
            OR author LIKE ?1 ESCAPE '\\'
            OR summary LIKE ?1 ESCAPE '\\'
            OR EXISTS (
                SELECT 1 FROM work_tags wt JOIN tags t ON t.id = wt.tag_id
                WHERE wt.work_id = works.id AND t.name LIKE ?1 ESCAPE '\\'))
           AND {}",
        filter_sql(filter)
    )
}

pub fn count_search_works(conn: &Connection, query: &str, filter: Filter) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM works WHERE {}",
            search_condition(filter)
        ),
        [like_pattern(query)],
        |row| row.get(0),
    )?)
}

/// Works whose title, author, summary, or a tag contains `query`.
/// `%` and `_` in the query match themselves. Case does not matter for ASCII letters.
pub fn search_works(
    conn: &Connection,
    query: &str,
    filter: Filter,
    sort: WorkSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<WorkItem>> {
    work_items(
        conn,
        &format!(
            "SELECT {WORK_ITEM_COLUMNS} FROM works
             WHERE {}
             ORDER BY {}
             LIMIT ?2 OFFSET ?3",
            search_condition(filter),
            work_order(sort, dir)
        ),
        rusqlite::params![like_pattern(query), limit, offset],
    )
}

pub fn count_works_for_tag(conn: &Connection, tag_id: i64, filter: Filter) -> Result<i64> {
    Ok(conn.query_row(
        &format!(
            "SELECT COUNT(*) FROM works
             WHERE id IN (SELECT work_id FROM work_tags WHERE tag_id = ?1)
               AND {}",
            filter_sql(filter)
        ),
        [tag_id],
        |row| row.get(0),
    )?)
}

pub fn works_for_tag(
    conn: &Connection,
    tag_id: i64,
    filter: Filter,
    sort: WorkSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<WorkItem>> {
    work_items(
        conn,
        &format!(
            "SELECT {WORK_ITEM_COLUMNS} FROM works
             WHERE id IN (SELECT work_id FROM work_tags WHERE tag_id = ?1)
               AND {}
             ORDER BY {}
             LIMIT ?2 OFFSET ?3",
            filter_sql(filter),
            work_order(sort, dir)
        ),
        rusqlite::params![tag_id, limit, offset],
    )
}

pub fn count_tags_of_kind(conn: &Connection, kind: TagKind) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM tags t
         WHERE t.type = ?1 AND EXISTS (SELECT 1 FROM work_tags wt WHERE wt.tag_id = t.id)",
        [kind.as_str()],
        |row| row.get(0),
    )?)
}

pub fn tags_of_kind(
    conn: &Connection,
    kind: TagKind,
    sort: TagSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<TagCount>> {
    let order = match sort {
        TagSort::Name => format!("t.name COLLATE NOCASE {}", dir.sql()),
        TagSort::Count => format!("count {}, t.name COLLATE NOCASE ASC", dir.sql()),
    };
    query_vec(
        conn,
        &format!(
            "SELECT t.id, t.name, COUNT(*) AS count
             FROM tags t JOIN work_tags wt ON wt.tag_id = t.id
             WHERE t.type = ?1
             GROUP BY t.id
             ORDER BY {order}
             LIMIT ?2 OFFSET ?3"
        ),
        rusqlite::params![kind.as_str(), limit, offset],
        |row| {
            Ok(TagCount {
                id: row.get(0)?,
                name: row.get(1)?,
                count: row.get(2)?,
            })
        },
    )
}

fn tag_ref(row: &Row) -> rusqlite::Result<TagRef> {
    Ok(TagRef {
        id: row.get(0)?,
        kind: row.get(1)?,
        name: row.get(2)?,
    })
}

pub fn get_tag(conn: &Connection, tag_id: i64) -> Result<Option<TagRef>> {
    let tag = conn
        .query_row(
            "SELECT id, type, name FROM tags WHERE id = ?1",
            [tag_id],
            tag_ref,
        )
        .optional()?;
    Ok(tag)
}

pub fn work_tags(conn: &Connection, work_id: i64) -> Result<Vec<TagRef>> {
    query_vec(
        conn,
        "SELECT t.id, t.type, t.name
         FROM tags t JOIN work_tags wt ON wt.tag_id = t.id
         WHERE wt.work_id = ?1
         ORDER BY t.type, t.name COLLATE NOCASE",
        [work_id],
        tag_ref,
    )
}

pub fn get_work(conn: &Connection, work_id: i64) -> Result<Option<Work>> {
    let work = conn
        .query_row(
            "SELECT id, title, author, summary, source_url,
                    published, updated, language, words, chapters, author_notes, end_notes
             FROM works WHERE id = ?1",
            [work_id],
            |row| {
                Ok(Work {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    author: row.get(2)?,
                    summary: row.get(3)?,
                    source_url: row.get(4)?,
                    published: row.get(5)?,
                    updated: row.get(6)?,
                    language: row.get(7)?,
                    words: row.get(8)?,
                    chapters: row.get(9)?,
                    author_notes: row.get(10)?,
                    end_notes: row.get(11)?,
                })
            },
        )
        .optional()?;
    Ok(work)
}

/// The title of each chapter, in order. A title may be empty.
pub fn chapter_titles(conn: &Connection, work_id: i64) -> Result<Vec<String>> {
    query_vec(
        conn,
        "SELECT title FROM chapters WHERE work_id = ?1 ORDER BY position",
        [work_id],
        |row| row.get(0),
    )
}

/// The HTML of chapter `position` (counted from 1).
pub fn chapter_html(conn: &Connection, work_id: i64, position: usize) -> Result<Option<String>> {
    let html = conn
        .query_row(
            "SELECT html FROM chapters WHERE work_id = ?1 AND position = ?2",
            // A number too large for `i64` becomes negative, and finds nothing.
            (work_id, position as i64),
            |row| row.get(0),
        )
        .optional()?;
    Ok(html)
}

pub fn work_path(conn: &Connection, work_id: i64) -> Result<Option<String>> {
    let path = conn
        .query_row("SELECT path FROM works WHERE id = ?1", [work_id], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(path)
}

pub fn random_work_id(conn: &Connection) -> Result<Option<i64>> {
    let id = conn
        .query_row(
            "SELECT id FROM works ORDER BY RANDOM() LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{TempDir, tempdir};

    fn open_temp() -> (TempDir, Connection) {
        let tmp = tempdir().unwrap();
        let conn = open(&tmp.path().join("nook.sqlite")).unwrap();
        (tmp, conn)
    }

    fn insert_work(conn: &Connection, ao3_id: i64, path: &str) -> i64 {
        conn.execute(
            "INSERT INTO works (ao3_id, path, mtime, size, parser_version, title, source_url)
             VALUES (?1, ?2, 0, 0, 0, 'A Title', 'https://archiveofourown.org/works/1')",
            (ao3_id, path),
        )
        .unwrap();
        conn.last_insert_rowid()
    }

    fn count(conn: &Connection, table: &str) -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
            row.get(0)
        })
        .unwrap()
    }

    #[test]
    fn creates_missing_parent_folders_and_schema() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a").join("b").join("nook.sqlite");
        let conn = open(&path).unwrap();
        assert!(path.exists());
        assert_eq!(count(&conn, "works"), 0);
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
    }

    #[test]
    fn reopening_keeps_the_data() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("nook.sqlite");
        insert_work(&open(&path).unwrap(), 1, "/a.html");
        assert_eq!(count(&open(&path).unwrap(), "works"), 1);
    }

    #[test]
    fn wrong_schema_version_tells_the_user_what_to_do() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("nook.sqlite");
        let conn = open(&path).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);

        let message = open(&path).unwrap_err().to_string();
        assert!(message.contains("schema version 99"), "{message}");
        assert!(message.contains("ao3-nook reset"), "{message}");
    }

    #[test]
    fn uses_wal_mode() {
        let (_tmp, conn) = open_temp();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn deleting_a_work_deletes_its_tag_links() {
        let (_tmp, conn) = open_temp();
        let work_id = insert_work(&conn, 1, "/a.html");
        conn.execute("INSERT INTO tags (type, name) VALUES ('fandom', 'F')", [])
            .unwrap();
        let tag_id = conn.last_insert_rowid();
        conn.execute(
            "INSERT INTO work_tags (work_id, tag_id) VALUES (?1, ?2)",
            (work_id, tag_id),
        )
        .unwrap();

        conn.execute("DELETE FROM works WHERE id = ?1", [work_id])
            .unwrap();
        assert_eq!(count(&conn, "work_tags"), 0);
        assert_eq!(count(&conn, "tags"), 1);
    }

    #[test]
    fn deleting_a_work_deletes_its_chapters() {
        let (_tmp, conn) = open_temp();
        let work_id = insert_work(&conn, 1, "/a.html");
        let other_id = insert_work(&conn, 2, "/b.html");
        let chapters = [
            Chapter {
                title: "One".into(),
                html: "<p>First</p>".into(),
            },
            Chapter {
                title: String::new(),
                html: "<p>Second</p>".into(),
            },
        ];
        replace_chapters(&conn, work_id, &chapters).unwrap();
        replace_chapters(&conn, other_id, &chapters[..1]).unwrap();

        assert_eq!(chapter_titles(&conn, work_id).unwrap(), ["One", ""]);
        let second = chapter_html(&conn, work_id, 2).unwrap();
        assert_eq!(second.as_deref(), Some("<p>Second</p>"));
        assert_eq!(chapter_html(&conn, work_id, 3).unwrap(), None);

        // Saving again replaces the old chapters.
        replace_chapters(&conn, work_id, &chapters[..1]).unwrap();
        assert_eq!(chapter_titles(&conn, work_id).unwrap(), ["One"]);

        conn.execute("DELETE FROM works WHERE id = ?1", [work_id])
            .unwrap();
        assert_eq!(count(&conn, "chapters"), 1);
    }

    #[test]
    fn work_ids_are_never_reused() {
        let (_tmp, conn) = open_temp();
        let first = insert_work(&conn, 1, "/a.html");
        conn.execute("DELETE FROM works WHERE id = ?1", [first])
            .unwrap();
        assert!(insert_work(&conn, 2, "/b.html") > first);
    }

    #[test]
    fn ao3_id_path_and_tag_are_unique() {
        let (_tmp, conn) = open_temp();
        insert_work(&conn, 1, "/a.html");
        let insert = |ao3_id: i64, path: &str| {
            conn.execute(
                "INSERT INTO works (ao3_id, path, mtime, size, parser_version, title, source_url)
                 VALUES (?1, ?2, 0, 0, 0, 't', 'u')",
                (ao3_id, path),
            )
        };
        assert!(insert(1, "/other.html").is_err());
        assert!(insert(2, "/a.html").is_err());

        conn.execute("INSERT INTO tags (type, name) VALUES ('fandom', 'F')", [])
            .unwrap();
        assert!(
            conn.execute("INSERT INTO tags (type, name) VALUES ('fandom', 'F')", [])
                .is_err()
        );
        conn.execute(
            "INSERT INTO tags (type, name) VALUES ('character', 'F')",
            [],
        )
        .unwrap();
    }

    /// Inserts a work with the given tags, given as `(type, name)`.
    /// `added_at` is set by hand because `datetime('now')` only has whole seconds.
    fn add_work(
        conn: &Connection,
        n: i64,
        title: &str,
        summary: &str,
        tags: &[(&str, &str)],
    ) -> i64 {
        conn.execute(
            "INSERT INTO works (ao3_id, path, mtime, size, parser_version, title, author, summary, source_url, added_at)
             VALUES (?1, ?2, 0, 0, 0, ?3, 'Someone', ?4, 'u', ?5)",
            (n, format!("/{n}.html"), title, summary, format!("2026-01-0{n} 00:00:00")),
        )
        .unwrap();
        let work_id = conn.last_insert_rowid();
        for (kind, name) in tags {
            conn.execute(
                "INSERT INTO tags (type, name) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                (kind, name),
            )
            .unwrap();
            conn.execute(
                "INSERT INTO work_tags (work_id, tag_id)
                 SELECT ?1, id FROM tags WHERE type = ?2 AND name = ?3",
                (work_id, kind, name),
            )
            .unwrap();
        }
        work_id
    }

    fn titles(works: Vec<WorkItem>) -> Vec<String> {
        works.into_iter().map(|w| w.title).collect()
    }

    fn search_titles(conn: &Connection, query: &str) -> Vec<String> {
        let works = search_works(
            conn,
            query,
            Filter::default(),
            WorkSort::Title,
            Dir::Asc,
            i64::MAX,
            0,
        )
        .unwrap();
        titles(works)
    }

    fn all_works(conn: &Connection, filter: Filter, sort: WorkSort, dir: Dir) -> Vec<WorkItem> {
        list_works(conn, filter, sort, dir, i64::MAX, 0).unwrap()
    }

    /// Sets the details that the filters and sorts look at.
    fn describe(
        conn: &Connection,
        id: i64,
        rating: &str,
        chapters: &str,
        words: i64,
        published: &str,
        updated: Option<&str>,
    ) {
        conn.execute(
            "UPDATE works SET rating = ?2, chapters = ?3, words = ?4, published = ?5, updated = ?6
             WHERE id = ?1",
            (id, rating, chapters, words, published, updated),
        )
        .unwrap();
    }

    #[test]
    fn a_listed_work_has_what_helps_to_recognize_it() {
        let (_tmp, conn) = open_temp();
        let id = add_work(
            &conn,
            1,
            "One",
            "A summary.",
            &[
                ("author", "Someone"),
                ("fandom", "Beta"),
                ("fandom", "Alpha"),
                ("relationship", "A & B"),
                ("character", "A"),
            ],
        );
        describe(
            &conn,
            id,
            "Teen And Up Audiences",
            "3/?",
            900,
            "2026-01-01",
            None,
        );

        let work = &all_works(&conn, Filter::default(), WorkSort::Title, Dir::Asc)[0];
        assert_eq!(work.summary, "A summary.");
        assert_eq!(work.rating, Some(RatingFilter::Teen));
        assert_eq!(work.words, Some(900));
        assert_eq!(work.chapters.as_deref(), Some("3/?"));
        // Never updated: the publish date.
        assert_eq!(work.updated.as_deref(), Some("2026-01-01"));
        let names = |tags: &[TagRef]| tags.iter().map(|tag| tag.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&work.authors), ["Someone"]);
        assert_eq!(names(&work.fandoms), ["Alpha", "Beta"]);
        assert_eq!(names(&work.relationships), ["A & B"]);
        assert_eq!(work.fandoms[0].kind, "fandom");
    }

    #[test]
    fn filters_by_rating_in_every_list() {
        let (_tmp, conn) = open_temp();
        let fandom = [("fandom", "F")];
        let one = add_work(&conn, 1, "One", "", &fandom);
        let two = add_work(&conn, 2, "Two", "", &fandom);
        let three = add_work(&conn, 3, "Three", "", &fandom);
        add_work(&conn, 4, "Four", "", &fandom); // no rating stored
        describe(
            &conn,
            one,
            "General Audiences",
            "1/1",
            100,
            "2026-01-01",
            None,
        );
        describe(&conn, two, "Explicit", "3/?", 300, "2026-01-01", None);
        describe(&conn, three, "Explicit", "2/2", 200, "2026-01-01", None);

        let tag_id = conn
            .query_row("SELECT id FROM tags", [], |row| row.get(0))
            .unwrap();
        let filtered = |rating| {
            let filter = Filter { rating };
            let (sort, dir) = (WorkSort::Title, Dir::Asc);
            let listed = titles(all_works(&conn, filter, sort, dir));
            let searched =
                titles(search_works(&conn, "someone", filter, sort, dir, i64::MAX, 0).unwrap());
            let of_tag =
                titles(works_for_tag(&conn, tag_id, filter, sort, dir, i64::MAX, 0).unwrap());
            assert_eq!(listed, searched);
            assert_eq!(listed, of_tag);
            listed
        };
        use RatingFilter::{All, Explicit, General};
        assert_eq!(filtered(All).len(), 4);
        assert_eq!(filtered(Explicit), ["Three", "Two"]);
        assert_eq!(filtered(General), ["One"]);
    }

    #[test]
    fn sorts_by_word_count_and_by_the_date_of_the_last_update() {
        let (_tmp, conn) = open_temp();
        let one = add_work(&conn, 1, "One", "", &[]);
        let two = add_work(&conn, 2, "Two", "", &[]);
        let three = add_work(&conn, 3, "Three", "", &[]);
        describe(&conn, one, "", "1/1", 300, "2026-01-01", Some("2026-03-01"));
        describe(&conn, two, "", "1/1", 100, "2026-02-01", None);
        describe(&conn, three, "", "1/1", 200, "2026-01-15", None);

        let list = |sort, dir| titles(all_works(&conn, Filter::default(), sort, dir));
        assert_eq!(list(WorkSort::Words, Dir::Asc), ["Two", "Three", "One"]);
        assert_eq!(list(WorkSort::Words, Dir::Desc), ["One", "Three", "Two"]);
        // A work that was never updated counts from the day it was published.
        assert_eq!(list(WorkSort::Updated, Dir::Asc), ["Three", "Two", "One"]);
        assert_eq!(list(WorkSort::Updated, Dir::Desc), ["One", "Two", "Three"]);
    }

    #[test]
    fn lists_works_by_title_or_recent_in_either_direction() {
        let (_tmp, conn) = open_temp();
        add_work(&conn, 1, "banana", "", &[]);
        add_work(&conn, 2, "Cherry", "", &[]);
        add_work(&conn, 3, "apple", "", &[]);

        let list = |sort, dir, limit, offset| {
            titles(list_works(&conn, Filter::default(), sort, dir, limit, offset).unwrap())
        };
        assert_eq!(
            list(WorkSort::Title, Dir::Asc, i64::MAX, 0),
            ["apple", "banana", "Cherry"]
        );
        assert_eq!(
            list(WorkSort::Title, Dir::Desc, i64::MAX, 0),
            ["Cherry", "banana", "apple"]
        );
        assert_eq!(list(WorkSort::Recent, Dir::Desc, 2, 0), ["apple", "Cherry"]);
        assert_eq!(list(WorkSort::Title, Dir::Asc, 1, 1), ["banana"]);
        assert_eq!(count_works(&conn).unwrap(), 3);
        assert_eq!(count_works_matching(&conn, Filter::default()).unwrap(), 3);
    }

    #[test]
    fn search_looks_in_title_author_summary_and_tags() {
        let (_tmp, conn) = open_temp();
        add_work(&conn, 1, "Tea Time", "", &[]);
        add_work(&conn, 2, "Two", "a story about COFFEE", &[]);
        add_work(&conn, 3, "Three", "", &[("fandom", "Sherlock")]);

        let search = |query| search_titles(&conn, query);
        assert_eq!(search("tea"), ["Tea Time"]);
        assert_eq!(search("coffee"), ["Two"]);
        assert_eq!(search("sherlock"), ["Three"]);
        assert_eq!(search("someone").len(), 3);
        assert!(search("nothing").is_empty());
    }

    #[test]
    fn search_treats_like_wildcards_literally() {
        let (_tmp, conn) = open_temp();
        add_work(&conn, 1, "100% sure", "", &[]);
        add_work(&conn, 2, "snake_case", "", &[]);
        add_work(&conn, 3, "snakeXcase", "", &[]);

        let search = |query| search_titles(&conn, query);
        assert_eq!(search("%"), ["100% sure"]);
        assert_eq!(search("e_c"), ["snake_case"]);
        assert_eq!(search("\\"), Vec::<String>::new());
    }

    #[test]
    fn tags_of_a_kind_come_with_work_counts() {
        let (_tmp, conn) = open_temp();
        add_work(
            &conn,
            1,
            "One",
            "",
            &[("fandom", "B"), ("fandom", "a"), ("character", "C")],
        );
        add_work(&conn, 2, "Two", "", &[("fandom", "B")]);

        let names = |sort, dir| {
            tags_of_kind(&conn, TagKind::Fandom, sort, dir, i64::MAX, 0)
                .unwrap()
                .into_iter()
                .map(|t| (t.name, t.count))
                .collect::<Vec<_>>()
        };
        assert_eq!(count_tags_of_kind(&conn, TagKind::Fandom).unwrap(), 2);
        assert_eq!(
            names(TagSort::Name, Dir::Asc),
            [("a".into(), 1), ("B".into(), 2)]
        );
        assert_eq!(
            names(TagSort::Name, Dir::Desc),
            [("B".into(), 2), ("a".into(), 1)]
        );
        assert_eq!(
            names(TagSort::Count, Dir::Desc),
            [("B".into(), 2), ("a".into(), 1)]
        );
        assert_eq!(
            names(TagSort::Count, Dir::Asc),
            [("a".into(), 1), ("B".into(), 2)]
        );
    }

    #[test]
    fn finds_the_works_and_tags_of_a_work_or_tag() {
        let (_tmp, conn) = open_temp();
        let one = add_work(&conn, 1, "One", "", &[("fandom", "F"), ("character", "C")]);
        add_work(&conn, 2, "Two", "", &[("fandom", "F")]);
        add_work(&conn, 3, "Three", "", &[]);

        let tags = work_tags(&conn, one).unwrap();
        let kinds: Vec<_> = tags
            .iter()
            .map(|t| (t.kind.as_str(), t.name.as_str()))
            .collect();
        assert_eq!(kinds, [("character", "C"), ("fandom", "F")]);

        let fandom = get_tag(&conn, tags[1].id).unwrap().unwrap();
        assert_eq!(fandom, tags[1]);
        let works = works_for_tag(
            &conn,
            fandom.id,
            Filter::default(),
            WorkSort::Title,
            Dir::Asc,
            i64::MAX,
            0,
        )
        .unwrap();
        assert_eq!(titles(works), ["One", "Two"]);
        assert_eq!(
            count_works_for_tag(&conn, fandom.id, Filter::default()).unwrap(),
            2
        );
        assert!(get_tag(&conn, 999).unwrap().is_none());
    }

    #[test]
    fn gets_a_work_its_path_and_a_random_one() {
        let (_tmp, conn) = open_temp();
        assert!(random_work_id(&conn).unwrap().is_none());
        let id = add_work(&conn, 1, "One", "", &[]);

        assert_eq!(random_work_id(&conn).unwrap(), Some(id));
        assert_eq!(work_path(&conn, id).unwrap().as_deref(), Some("/1.html"));
        assert_eq!(get_work(&conn, id).unwrap().unwrap().title, "One");
        assert!(get_work(&conn, id + 1).unwrap().is_none());
        assert!(work_path(&conn, id + 1).unwrap().is_none());
    }
}
