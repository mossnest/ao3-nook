//! The SQLite database. It is a cache of what is in the HTML files.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};
use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, named_params, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::parser::{Chapter, ParsedWork, TagKind};
use crate::search::{self, Range, TermKind};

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
    conn.busy_timeout(Duration::from_secs(5))?;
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
    pub title: String,
    pub stamp: Stamp,
}

/// Every stored work, keyed by its path.
pub fn stored_works(conn: &Connection) -> Result<HashMap<String, StoredWork>> {
    let mut stmt =
        conn.prepare("SELECT path, ao3_id, title, mtime, size, parser_version FROM works")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            StoredWork {
                ao3_id: row.get(1)?,
                title: row.get(2)?,
                stamp: Stamp {
                    mtime: row.get(3)?,
                    size: row.get(4)?,
                    parser_version: row.get(5)?,
                },
            },
        ))
    })?;
    Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
}

/// A file that now holds a different work than the one stored for its path
/// replaces that work. Returns `true` if a row was removed.
pub fn delete_other_work_at_path(conn: &Connection, path: &str, ao3_id: i64) -> Result<bool> {
    let mut stmt = conn.prepare_cached("DELETE FROM works WHERE path = ?1 AND ao3_id != ?2")?;
    Ok(stmt.execute((path, ao3_id))? > 0)
}

/// Adds the work, or updates the one with the same `ao3_id`, with its tags and chapters.
/// Returns `true` if it is new.
pub fn upsert_work(conn: &Connection, path: &str, stamp: Stamp, work: &ParsedWork) -> Result<bool> {
    let existed: bool = conn
        .prepare_cached("SELECT EXISTS (SELECT 1 FROM works WHERE ao3_id = ?1)")?
        .query_row([work.ao3_id], |row| row.get(0))?;
    let work_id: i64 = conn
        .prepare_cached(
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
        )?
        .query_row(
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
    conn.prepare_cached("DELETE FROM chapters WHERE work_id = ?1")?
        .execute([work_id])?;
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
    conn.prepare_cached("DELETE FROM work_tags WHERE work_id = ?1")?
        .execute([work_id])?;
    let mut insert_tag =
        conn.prepare_cached("INSERT OR IGNORE INTO tags (type, name) VALUES (?1, ?2)")?;
    let mut find_tag = conn.prepare_cached("SELECT id FROM tags WHERE type = ?1 AND name = ?2")?;
    let mut link_tag =
        conn.prepare_cached("INSERT OR IGNORE INTO work_tags (work_id, tag_id) VALUES (?1, ?2)")?;
    let authors = work
        .authors
        .iter()
        .map(|name| (TagKind::Author.as_str(), name.as_str()));
    let others = work
        .tags
        .iter()
        .map(|tag| (tag.kind.as_str(), tag.name.as_str()));
    for (kind, name) in authors.chain(others) {
        insert_tag.execute((kind, name))?;
        let tag_id: i64 = find_tag.query_row((kind, name), |row| row.get(0))?;
        link_tag.execute((work_id, tag_id))?;
    }
    Ok(())
}

/// Deletes the work still stored at `path`. Returns `true` if a row was removed
/// (false when the work was moved and already updated to its new path).
pub fn delete_work_by_path(conn: &Connection, path: &str) -> Result<bool> {
    let mut stmt = conn.prepare_cached("DELETE FROM works WHERE path = ?1")?;
    Ok(stmt.execute([path])? > 0)
}

/// Authors, fandoms, relationships, and the rest share the `tags` table,
/// so this cleans up all of them.
pub fn delete_unused_tags(conn: &Connection) -> Result<()> {
    conn.execute(
        "DELETE FROM tags WHERE NOT EXISTS (SELECT 1 FROM work_tags wt WHERE wt.tag_id = tags.id)",
        [],
    )?;
    Ok(())
}

// Everything below is for the web UI.

#[derive(Debug, Default, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkSort {
    Title,
    /// Most recently added to the library.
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rating {
    General,
    Teen,
    Mature,
    Explicit,
    NotRated,
}

impl Rating {
    const ALL: [Self; 5] = [
        Self::General,
        Self::Teen,
        Self::Mature,
        Self::Explicit,
        Self::NotRated,
    ];

    /// The rating for a `works.rating` value. `None` for a rating AO3 does not have.
    fn from_stored(stored: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|rating| rating.stored() == stored)
    }

    /// The rating as AO3 writes it, which is what `works.rating` holds.
    fn stored(self) -> &'static str {
        match self {
            Self::General => "General Audiences",
            Self::Teen => "Teen And Up Audiences",
            Self::Mature => "Mature",
            Self::Explicit => "Explicit",
            Self::NotRated => "Not Rated",
        }
    }
}

/// Narrows a list of works. The default keeps every work.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Filter<'a> {
    /// The search box, in the syntax of [`search`]. Empty matches all.
    pub query: &'a str,
    pub tag_id: Option<i64>,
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
    pub rating: Option<Rating>,
    pub words: Option<i64>,
    pub chapters: Option<String>,
    /// The last update, or the publish date if the work was never updated.
    pub updated: Option<String>,
    /// The author, fandom, relationship, character, and additional tags.
    /// An anonymous work has no authors.
    pub authors: Vec<TagRef>,
    pub fandoms: Vec<TagRef>,
    pub relationships: Vec<TagRef>,
    pub characters: Vec<TagRef>,
    pub additional: Vec<TagRef>,
    /// Category names, such as `F/F` and `Gen`.
    pub categories: Vec<String>,
    /// Archive warning names, such as `No Archive Warnings Apply`.
    pub warnings: Vec<String>,
}

/// A work on its own page.
#[derive(Debug)]
pub struct Work {
    pub id: i64,
    pub ao3_id: i64,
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
    /// The file the work was read from.
    pub path: String,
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

/// Runs a query that selects `WORK_ITEM_COLUMNS`, then adds each work's tags for the list.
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
                .and_then(|rating| Rating::from_stored(&rating)),
            words: row.get(5)?,
            chapters: row.get(6)?,
            updated: row.get(7)?,
            authors: Vec::new(),
            fandoms: Vec::new(),
            relationships: Vec::new(),
            characters: Vec::new(),
            additional: Vec::new(),
            categories: Vec::new(),
            warnings: Vec::new(),
        })
    })?;
    let mut tags = conn.prepare_cached(
        "SELECT t.id, t.type, t.name
         FROM tags t JOIN work_tags wt ON wt.tag_id = t.id
         WHERE wt.work_id = ?1 AND t.type IN (?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ORDER BY t.name COLLATE NOCASE",
    )?;
    let author = TagKind::Author.as_str();
    let fandom = TagKind::Fandom.as_str();
    let relationship = TagKind::Relationship.as_str();
    let character = TagKind::Character.as_str();
    let additional = TagKind::Additional.as_str();
    let category = TagKind::Category.as_str();
    let warning = TagKind::Warning.as_str();
    for work in &mut works {
        let found = tags
            .query_map(
                rusqlite::params![
                    work.id,
                    author,
                    fandom,
                    relationship,
                    character,
                    additional,
                    category,
                    warning
                ],
                tag_ref,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for tag in found {
            match tag.kind.as_str() {
                kind if kind == author => work.authors.push(tag),
                kind if kind == fandom => work.fandoms.push(tag),
                kind if kind == relationship => work.relationships.push(tag),
                kind if kind == character => work.characters.push(tag),
                kind if kind == additional => work.additional.push(tag),
                kind if kind == category => work.categories.push(tag.name),
                _ => work.warnings.push(tag.name),
            }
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
    format!("{column} {d} NULLS LAST, id {d}", d = dir.sql())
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

/// Builds a `WHERE` clause and its positional parameters (`?1`, `?2`, ...).
fn filter_where(filter: Filter<'_>) -> (String, Vec<Value>) {
    let mut clauses = Vec::new();
    let mut params = Vec::new();
    if let Some(tag_id) = filter.tag_id {
        params.push(Value::Integer(tag_id));
        clauses.push(format!(
            "EXISTS (SELECT 1 FROM work_tags wt WHERE wt.work_id = works.id AND wt.tag_id = ?{})",
            params.len()
        ));
    }
    for term in search::parse(filter.query) {
        let sql = term_sql(&term.kind, &mut params);
        clauses.push(if term.negate {
            // A missing value does not match, so the work is kept.
            format!("NOT COALESCE({sql}, 0)")
        } else {
            sql
        });
    }
    let sql = if clauses.is_empty() {
        "1".to_string()
    } else {
        clauses.join(" AND ")
    };
    (sql, params)
}

/// One search term as a condition on `works`. Its values go into `params`.
fn term_sql(kind: &TermKind, params: &mut Vec<Value>) -> String {
    let mut param = |value: Value| {
        params.push(value);
        format!("?{}", params.len())
    };
    let tag = |kind: TagKind, name_sql: String, param: &mut dyn FnMut(Value) -> String| {
        let kind = param(Value::Text(kind.as_str().to_string()));
        format!(
            "EXISTS (SELECT 1 FROM work_tags wt JOIN tags t ON t.id = wt.tag_id
                     WHERE wt.work_id = works.id AND t.type = {kind} AND {name_sql})"
        )
    };
    let like = |text: &str| Value::Text(like_pattern(text));
    match kind {
        TermKind::Text(text) => {
            let p = param(like(text));
            format!(
                "(title LIKE {p} ESCAPE '\\'
                  OR author LIKE {p} ESCAPE '\\'
                  OR summary LIKE {p} ESCAPE '\\'
                  OR EXISTS (
                      SELECT 1 FROM work_tags wt JOIN tags t ON t.id = wt.tag_id
                      WHERE wt.work_id = works.id AND t.name LIKE {p} ESCAPE '\\'))"
            )
        }
        TermKind::Title(text) => format!("title LIKE {} ESCAPE '\\'", param(like(text))),
        TermKind::Summary(text) => format!("summary LIKE {} ESCAPE '\\'", param(like(text))),
        TermKind::Author(text) => format!("author LIKE {} ESCAPE '\\'", param(like(text))),
        TermKind::Tag(kind, text) => {
            let p = param(like(text));
            tag(*kind, format!("t.name LIKE {p} ESCAPE '\\'"), &mut param)
        }
        TermKind::TagIs(kind, name) => {
            let p = param(Value::Text(name.to_string()));
            tag(*kind, format!("t.name = {p}"), &mut param)
        }
        TermKind::Rating(rating) => {
            format!(
                "rating = {}",
                param(Value::Text(rating.stored().to_string()))
            )
        }
        // Done when the chapters so far equal the chapters planned, as in `3/3`.
        TermKind::Complete(done) => {
            let sql = "(instr(chapters, '/') > 0
                        AND substr(chapters, 1, instr(chapters, '/') - 1)
                            = substr(chapters, instr(chapters, '/') + 1))";
            if *done {
                sql.to_string()
            } else {
                format!("NOT COALESCE({sql}, 0)")
            }
        }
        TermKind::Words(range) => range_sql("words", *range, &mut param),
        // `3/?` counts as 3.
        TermKind::Chapters(range) => range_sql("CAST(chapters AS INTEGER)", *range, &mut param),
    }
}

fn range_sql(column: &str, range: Range, param: &mut dyn FnMut(Value) -> String) -> String {
    let mut sql = Vec::new();
    if let Some(min) = range.min {
        sql.push(format!("{column} >= {}", param(Value::Integer(min))));
    }
    if let Some(max) = range.max {
        sql.push(format!("{column} <= {}", param(Value::Integer(max))));
    }
    format!("({})", sql.join(" AND "))
}

pub fn count_works(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row("SELECT COUNT(*) FROM works", [], |row| row.get(0))?)
}

pub fn count_works_matching(conn: &Connection, filter: Filter<'_>) -> Result<i64> {
    let (where_sql, params) = filter_where(filter);
    Ok(conn.query_row(
        &format!("SELECT COUNT(*) FROM works WHERE {where_sql}"),
        params_from_iter(params),
        |row| row.get(0),
    )?)
}

pub fn list_works(
    conn: &Connection,
    filter: Filter<'_>,
    sort: WorkSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<WorkItem>> {
    let (where_sql, mut params) = filter_where(filter);
    let limit_param = params.len() + 1;
    let offset_param = params.len() + 2;
    params.push(Value::Integer(limit));
    params.push(Value::Integer(offset));
    work_items(
        conn,
        &format!(
            "SELECT {WORK_ITEM_COLUMNS} FROM works
             WHERE {where_sql}
             ORDER BY {}
             LIMIT ?{limit_param} OFFSET ?{offset_param}",
            work_order(sort, dir)
        ),
        params_from_iter(params),
    )
}

pub fn count_tags_of_kind(conn: &Connection, kind: TagKind, query: &str) -> Result<i64> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(conn.query_row(
            "SELECT COUNT(*) FROM tags t
             WHERE t.type = ?1 AND EXISTS (SELECT 1 FROM work_tags wt WHERE wt.tag_id = t.id)",
            [kind.as_str()],
            |row| row.get(0),
        )?);
    }
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM tags t
         WHERE t.type = ?1
           AND t.name LIKE ?2 ESCAPE '\\'
           AND EXISTS (SELECT 1 FROM work_tags wt WHERE wt.tag_id = t.id)",
        rusqlite::params![kind.as_str(), like_pattern(query)],
        |row| row.get(0),
    )?)
}

pub fn tags_of_kind(
    conn: &Connection,
    kind: TagKind,
    query: &str,
    sort: TagSort,
    dir: Dir,
    limit: i64,
    offset: i64,
) -> Result<Vec<TagCount>> {
    let order = match sort {
        TagSort::Name => format!("t.name COLLATE NOCASE {}", dir.sql()),
        TagSort::Count => format!("count {}, t.name COLLATE NOCASE ASC", dir.sql()),
    };
    let query = query.trim();
    let (filter, params) = if query.is_empty() {
        (
            "",
            vec![
                Value::Text(kind.as_str().to_string()),
                Value::Integer(limit),
                Value::Integer(offset),
            ],
        )
    } else {
        (
            "AND t.name LIKE ?4 ESCAPE '\\'",
            vec![
                Value::Text(kind.as_str().to_string()),
                Value::Integer(limit),
                Value::Integer(offset),
                Value::Text(like_pattern(query)),
            ],
        )
    };
    query_vec(
        conn,
        &format!(
            "SELECT t.id, t.name, COUNT(*) AS count
             FROM tags t JOIN work_tags wt ON wt.tag_id = t.id
             WHERE t.type = ?1 {filter}
             GROUP BY t.id
             ORDER BY {order}
             LIMIT ?2 OFFSET ?3"
        ),
        params_from_iter(params),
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
            "SELECT id, ao3_id, title, author, summary, source_url,
                    published, updated, language, words, chapters, author_notes, end_notes, path
             FROM works WHERE id = ?1",
            [work_id],
            |row| {
                Ok(Work {
                    id: row.get(0)?,
                    ao3_id: row.get(1)?,
                    title: row.get(2)?,
                    author: row.get(3)?,
                    summary: row.get(4)?,
                    source_url: row.get(5)?,
                    published: row.get(6)?,
                    updated: row.get(7)?,
                    language: row.get(8)?,
                    words: row.get(9)?,
                    chapters: row.get(10)?,
                    author_notes: row.get(11)?,
                    end_notes: row.get(12)?,
                    path: row.get(13)?,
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
    use crate::parser::NO_WARNINGS;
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
        let filter = Filter {
            query,
            ..Filter::default()
        };
        let works = list_works(conn, filter, WorkSort::Title, Dir::Asc, i64::MAX, 0).unwrap();
        titles(works)
    }

    fn all_works(conn: &Connection, filter: Filter<'_>, sort: WorkSort, dir: Dir) -> Vec<WorkItem> {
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
        assert_eq!(work.rating, Some(Rating::Teen));
        assert_eq!(work.words, Some(900));
        assert_eq!(work.chapters.as_deref(), Some("3/?"));
        // Never updated: the publish date.
        assert_eq!(work.updated.as_deref(), Some("2026-01-01"));
        let names = |tags: &[TagRef]| tags.iter().map(|tag| tag.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&work.authors), ["Someone"]);
        assert_eq!(names(&work.fandoms), ["Alpha", "Beta"]);
        assert_eq!(names(&work.relationships), ["A & B"]);
        assert_eq!(names(&work.characters), ["A"]);
        assert_eq!(work.fandoms[0].kind, "fandom");
    }

    #[test]
    fn search_by_rating_in_every_list() {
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
        let filtered = |query: &str| {
            let (sort, dir) = (WorkSort::Title, Dir::Asc);
            let filter = Filter {
                query,
                ..Filter::default()
            };
            let listed = titles(all_works(&conn, filter, sort, dir));
            let with_text = format!("{query} someone");
            let searched = titles(all_works(
                &conn,
                Filter {
                    query: &with_text,
                    ..filter
                },
                sort,
                dir,
            ));
            let of_tag = titles(all_works(
                &conn,
                Filter {
                    tag_id: Some(tag_id),
                    ..filter
                },
                sort,
                dir,
            ));
            assert_eq!(listed, searched);
            assert_eq!(listed, of_tag);
            listed
        };
        assert_eq!(filtered("").len(), 4);
        assert_eq!(filtered("rating:e"), ["Three", "Two"]);
        assert_eq!(filtered("rating:general"), ["One"]);
    }

    #[test]
    fn sorts_by_word_count_and_by_the_date_of_the_last_update() {
        let (_tmp, conn) = open_temp();
        let one = add_work(&conn, 1, "One", "", &[]);
        let two = add_work(&conn, 2, "Two", "", &[]);
        let three = add_work(&conn, 3, "Three", "", &[]);
        add_work(&conn, 4, "Four", "", &[]); // missing words and dates
        describe(&conn, one, "", "1/1", 300, "2026-01-01", Some("2026-03-01"));
        describe(&conn, two, "", "1/1", 100, "2026-02-01", None);
        describe(&conn, three, "", "1/1", 200, "2026-01-15", None);

        let list = |sort, dir| titles(all_works(&conn, Filter::default(), sort, dir));
        // Works without a word count or date stay at the end in either direction.
        assert_eq!(
            list(WorkSort::Words, Dir::Asc),
            ["Two", "Three", "One", "Four"]
        );
        assert_eq!(
            list(WorkSort::Words, Dir::Desc),
            ["One", "Three", "Two", "Four"]
        );
        // A work that was never updated counts from the day it was published.
        assert_eq!(
            list(WorkSort::Updated, Dir::Asc),
            ["Three", "Two", "One", "Four"]
        );
        assert_eq!(
            list(WorkSort::Updated, Dir::Desc),
            ["One", "Two", "Three", "Four"]
        );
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
    fn search_terms_must_all_match_and_can_be_left_out() {
        let (_tmp, conn) = open_temp();
        add_work(
            &conn,
            1,
            "Tea Time",
            "a slow build",
            &[("fandom", "Sherlock")],
        );
        add_work(&conn, 2, "Coffee", "a slow start", &[("additional", "Tea")]);
        add_work(&conn, 3, "Build", "", &[]);

        let search = |query| search_titles(&conn, query);
        assert_eq!(search("tea build"), ["Tea Time"]);
        assert_eq!(search("build tea"), ["Tea Time"]);
        assert_eq!(search("\"slow build\""), ["Tea Time"]);
        assert_eq!(search("slow -sherlock"), ["Coffee"]);
        assert_eq!(search("-\"slow start\" -build"), Vec::<String>::new());
        assert_eq!(search("title:tea"), ["Tea Time"]);
        assert_eq!(search("summary:start"), ["Coffee"]);
        assert_eq!(search("author:someone").len(), 3);
        assert_eq!(search("tag:tea"), ["Coffee"]);
        assert_eq!(search("fandom:tea"), Vec::<String>::new());
        assert_eq!(search("-fandom:sher"), ["Build", "Coffee"]);
    }

    #[test]
    fn search_fields_for_details() {
        let (_tmp, conn) = open_temp();
        let one = add_work(
            &conn,
            1,
            "One",
            "",
            &[
                ("warning", NO_WARNINGS),
                ("category", "F/F"),
                ("category", "M/M"),
            ],
        );
        let two = add_work(
            &conn,
            2,
            "Two",
            "",
            &[("warning", "Graphic Depictions Of Violence")],
        );
        let three = add_work(&conn, 3, "Three", "", &[("category", "Gen")]);
        describe(
            &conn,
            one,
            "Teen And Up Audiences",
            "3/3",
            1_000,
            "2026-01-01",
            None,
        );
        describe(&conn, two, "Explicit", "2/?", 50_000, "2026-01-01", None);
        describe(
            &conn,
            three,
            "Not Rated",
            "12/20",
            5_000,
            "2026-01-01",
            None,
        );

        let search = |query| search_titles(&conn, query);
        assert_eq!(search("warning:none"), ["One"]);
        assert_eq!(search("warning:violence"), ["Two"]);
        assert_eq!(search("-warning:none"), ["Three", "Two"]);
        assert_eq!(search("category:mm"), ["One"]);
        assert_eq!(search("category:gen"), ["Three"]);
        assert_eq!(search("rating:t"), ["One"]);
        assert_eq!(search("rating:notrated"), ["Three"]);
        assert_eq!(search("-rating:e"), ["One", "Three"]);
        assert_eq!(search("complete:yes"), ["One"]);
        assert_eq!(search("complete:0"), ["Three", "Two"]);
        assert_eq!(search("words:>1000"), ["Three", "Two"]);
        assert_eq!(search("words<5000"), ["One"]);
        assert_eq!(search("words:1,000-5,000"), ["One", "Three"]);
        assert_eq!(search("chapters:2"), ["Two"]);
        assert_eq!(search("chapters:>2 -complete:1"), ["Three"]);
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

        let names = |query, sort, dir| {
            tags_of_kind(&conn, TagKind::Fandom, query, sort, dir, i64::MAX, 0)
                .unwrap()
                .into_iter()
                .map(|t| (t.name, t.count))
                .collect::<Vec<_>>()
        };
        assert_eq!(count_tags_of_kind(&conn, TagKind::Fandom, "").unwrap(), 2);
        assert_eq!(count_tags_of_kind(&conn, TagKind::Fandom, "b").unwrap(), 1);
        assert_eq!(
            names("", TagSort::Name, Dir::Asc),
            [("a".into(), 1), ("B".into(), 2)]
        );
        assert_eq!(
            names("", TagSort::Name, Dir::Desc),
            [("B".into(), 2), ("a".into(), 1)]
        );
        assert_eq!(
            names("", TagSort::Count, Dir::Desc),
            [("B".into(), 2), ("a".into(), 1)]
        );
        assert_eq!(
            names("", TagSort::Count, Dir::Asc),
            [("a".into(), 1), ("B".into(), 2)]
        );
        assert_eq!(names("b", TagSort::Count, Dir::Desc), [("B".into(), 2)]);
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
        let filter = Filter {
            tag_id: Some(fandom.id),
            ..Filter::default()
        };
        let works = list_works(&conn, filter, WorkSort::Title, Dir::Asc, i64::MAX, 0).unwrap();
        assert_eq!(titles(works), ["One", "Two"]);
        assert_eq!(count_works_matching(&conn, filter).unwrap(), 2);

        let narrowed = Filter {
            query: "two",
            ..filter
        };
        assert_eq!(
            titles(list_works(&conn, narrowed, WorkSort::Title, Dir::Asc, i64::MAX, 0).unwrap()),
            ["Two"]
        );
        assert_eq!(count_works_matching(&conn, narrowed).unwrap(), 1);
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
