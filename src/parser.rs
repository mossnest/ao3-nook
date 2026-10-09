//! Reads the details out of an AO3 download (the HTML file AO3 gives you).

use anyhow::{Context, Result};
use scraper::{ElementRef, Html, Selector};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TagKind {
    Author,
    Rating,
    Warning,
    Category,
    Fandom,
    Relationship,
    Character,
    Additional,
}

impl TagKind {
    /// The value stored in `tags.type`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Author => "author",
            Self::Rating => "rating",
            Self::Warning => "warning",
            Self::Category => "category",
            Self::Fandom => "fandom",
            Self::Relationship => "relationship",
            Self::Character => "character",
            Self::Additional => "additional",
        }
    }

    /// AO3 writes some labels in singular or plural: `Fandom` / `Fandoms`.
    fn from_label(label: &str) -> Option<Self> {
        Some(match label {
            "rating" => Self::Rating,
            "archive warning" | "archive warnings" => Self::Warning,
            "category" | "categories" => Self::Category,
            "fandom" | "fandoms" => Self::Fandom,
            "relationship" | "relationships" => Self::Relationship,
            "character" | "characters" => Self::Character,
            "additional tag" | "additional tags" => Self::Additional,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
pub struct Tag {
    pub kind: TagKind,
    pub name: String,
}

#[derive(Debug)]
pub struct ParsedWork {
    pub ao3_id: i64,
    pub source_url: String,
    pub title: String,
    pub authors: Vec<String>,
    pub summary: String,
    pub author_notes: Option<String>,
    /// Everything except authors: rating, warnings, categories, fandoms, and so on.
    pub tags: Vec<Tag>,
    pub rating: Option<String>,
    pub language: Option<String>,
    pub published: Option<String>,
    pub updated: Option<String>,
    pub words: Option<i64>,
    /// Text such as `3/?`.
    pub chapters: Option<String>,
    pub series: Vec<String>,
    pub collections: Vec<String>,
}

pub fn parse(html: &str) -> Result<ParsedWork> {
    let doc = Html::parse_document(html);
    let document = doc.root_element();
    let root = first(document, "#preface").unwrap_or(document);
    let meta = first(root, ".meta")
        .or_else(|| first(document, ".meta"))
        .context("no .meta block")?;

    let title = first(meta, "h1").map(text).unwrap_or_default();
    anyhow::ensure!(!title.is_empty(), "no title");
    let source_url = source_url(root).context("no link to an AO3 work page")?;
    let ao3_id = ao3_id(&source_url).context("no work id in the AO3 link")?;

    let mut tags = Vec::new();
    let mut language = None;
    let mut stats = String::new();
    let mut series = Vec::new();
    let mut collections = Vec::new();
    if let Some(dl) = first(meta, "dl.tags") {
        for dt in dl.children().filter_map(ElementRef::wrap) {
            if dt.value().name() != "dt" {
                continue;
            }
            let label = text(dt).trim_end_matches(':').to_lowercase();
            let Some(dd) = next_sibling(dt, "dd") else {
                continue;
            };
            match label.as_str() {
                "language" => language = Some(text(dd)).filter(|s| !s.is_empty()),
                "stats" => stats = text(dd),
                "series" => series = dd_values(dd),
                "collections" => collections = dd_values(dd),
                _ => {
                    if let Some(kind) = TagKind::from_label(&label) {
                        tags.extend(dd_values(dd).into_iter().map(|name| Tag { kind, name }));
                    }
                }
            }
        }
    }

    let rating = tags
        .iter()
        .find(|tag| tag.kind == TagKind::Rating)
        .map(|tag| tag.name.clone());

    Ok(ParsedWork {
        ao3_id,
        source_url,
        title,
        authors: authors(meta),
        summary: labeled_blockquote(meta, "Summary").unwrap_or_default(),
        author_notes: labeled_blockquote(meta, "Notes").filter(|s| !s.is_empty()),
        tags,
        rating,
        language,
        published: stat(&stats, "Published:").map(str::to_string),
        // A finished multi-chapter work shows "Completed:" where it showed "Updated:".
        updated: stat(&stats, "Updated:")
            .or_else(|| stat(&stats, "Completed:"))
            .map(str::to_string),
        words: stat(&stats, "Words:").and_then(|words| words.replace(',', "").parse().ok()),
        chapters: stat(&stats, "Chapters:").map(str::to_string),
        series,
        collections,
    })
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("selectors in this file are valid")
}

fn first<'a>(element: ElementRef<'a>, css: &str) -> Option<ElementRef<'a>> {
    element.select(&selector(css)).next()
}

/// The next sibling that is an element with this tag name.
fn next_sibling<'a>(element: ElementRef<'a>, name: &str) -> Option<ElementRef<'a>> {
    element
        .next_siblings()
        .filter_map(ElementRef::wrap)
        .find(|sibling| sibling.value().name() == name)
}

/// The text inside an element, with all whitespace collapsed to single spaces.
fn text(element: ElementRef) -> String {
    element
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The links in a `dd`, or its plain text if it has no links.
fn dd_values(dd: ElementRef) -> Vec<String> {
    let links: Vec<String> = dd
        .select(&selector("a"))
        .map(text)
        .filter(|name| !name.is_empty())
        .collect();
    if !links.is_empty() {
        return links;
    }
    Some(text(dd))
        .filter(|s| !s.is_empty())
        .into_iter()
        .collect()
}

/// Author links when there are any; otherwise the plain "by ..." text (Anonymous).
fn authors(meta: ElementRef) -> Vec<String> {
    let Some(byline) = first(meta, ".byline") else {
        return Vec::new();
    };
    let linked: Vec<String> = byline
        .select(&selector("a[rel~=author]"))
        .map(text)
        .filter(|name| !name.is_empty())
        .collect();
    if !linked.is_empty() {
        return linked;
    }
    let text = text(byline);
    let name = match text.get(..3) {
        Some(prefix) if prefix.eq_ignore_ascii_case("by ") => text[3..].trim(),
        _ => &text,
    };
    if name.is_empty() {
        Vec::new()
    } else {
        vec![name.to_string()]
    }
}

/// The first link to an AO3 work page (not its comments), without the query string.
fn source_url(root: ElementRef) -> Option<String> {
    root.select(&selector("a[href]"))
        .filter_map(|a| a.value().attr("href"))
        .find(|href| {
            href.contains("archiveofourown.org")
                && href.contains("/works/")
                && !href.contains("/comments")
        })
        .map(|href| {
            let href = href.split_once('?').map_or(href, |(url, _)| url);
            href.trim_end_matches('/').to_string()
        })
}

/// The number after `/works/`.
fn ao3_id(source_url: &str) -> Option<i64> {
    let (_, after) = source_url.split_once("/works/")?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The blockquote after a `<p>` that says `label` (`Summary`, `Notes`, `End Notes`).
pub fn labeled_block<'a>(scope: ElementRef<'a>, label: &str) -> Option<ElementRef<'a>> {
    let heading = scope.select(&selector("p")).find(|p| text(*p) == label)?;
    next_sibling(heading, "blockquote")
}

/// The text of `labeled_block`, one line per paragraph.
fn labeled_blockquote(meta: ElementRef, label: &str) -> Option<String> {
    let block = labeled_block(meta, label)?;
    let lines: Vec<&str> = block
        .text()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    Some(lines.join("\n"))
}

/// The word after `label` in the stats text: `Words:` gives `500` in `Words: 500 Chapters: 1/1`.
fn stat<'a>(stats: &'a str, label: &str) -> Option<&'a str> {
    stats.split_once(label)?.1.split_whitespace().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = include_str!("../tests/fixtures/html/basic.html");
    const PLURALS_WIP: &str = include_str!("../tests/fixtures/html/plurals_wip.html");
    const ANONYMOUS: &str = include_str!("../tests/fixtures/html/anonymous.html");
    const PSEUD_SERIES: &str = include_str!("../tests/fixtures/html/pseud_series.html");

    fn names(work: &ParsedWork, kind: TagKind) -> Vec<&str> {
        work.tags
            .iter()
            .filter(|tag| tag.kind == kind)
            .map(|tag| tag.name.as_str())
            .collect()
    }

    #[test]
    fn every_fixture_has_the_core_fields() {
        for html in [BASIC, PLURALS_WIP, ANONYMOUS, PSEUD_SERIES] {
            let work = parse(html).unwrap();
            assert!(!work.title.is_empty());
            assert!(work.source_url.contains("/works/"));
            assert!(!work.authors.is_empty());
            assert!(work.rating.is_some());
        }
    }

    #[test]
    fn basic_named_author() {
        let work = parse(BASIC).unwrap();
        assert_eq!(work.title, "Example One-Shot");
        assert_eq!(work.ao3_id, 100001);
        assert_eq!(work.source_url, "https://archiveofourown.org/works/100001");
        assert_eq!(work.authors, ["ExampleAuthor"]);
        assert_eq!(work.rating.as_deref(), Some("General Audiences"));
        assert_eq!(names(&work, TagKind::Fandom), ["Example Fandom"]);
        assert_eq!(
            names(&work, TagKind::Relationship),
            ["Character A & Character B"]
        );
        assert_eq!(
            names(&work, TagKind::Character),
            ["Character A", "Character B"]
        );
        assert!(names(&work, TagKind::Additional).contains(&"Fluff"));
        assert_eq!(work.words, Some(500));
        assert_eq!(work.chapters.as_deref(), Some("1/1"));
        assert_eq!(work.published.as_deref(), Some("2026-01-01"));
        assert_eq!(work.updated, None);
        assert_eq!(work.language.as_deref(), Some("English"));
        assert!(work.summary.to_lowercase().contains("placeholder summary"));
        assert_eq!(work.author_notes, None);
    }

    #[test]
    fn plural_labels_and_unfinished_stats() {
        let work = parse(PLURALS_WIP).unwrap();
        assert_eq!(work.ao3_id, 100002);
        assert_eq!(
            names(&work, TagKind::Fandom),
            ["Example Fandom A", "Example Fandom B"]
        );
        assert_eq!(names(&work, TagKind::Relationship).len(), 2);
        assert_eq!(work.chapters.as_deref(), Some("3/?"));
        assert_eq!(work.updated.as_deref(), Some("2026-03-15"));
        assert_eq!(work.words, Some(2660));
    }

    #[test]
    fn the_completed_date_of_a_finished_work_is_its_updated_date() {
        let html = r#"<div id="preface"><a href="https://archiveofourown.org/works/9">w</a>
            <div class="meta"><h1>T</h1><dl class="tags"><dt>Stats:</dt>
            <dd>Published: 2026-01-01 Completed: 2026-02-02 Words: 10 Chapters: 2/2</dd></dl></div></div>"#;
        let work = parse(html).unwrap();
        assert_eq!(work.published.as_deref(), Some("2026-01-01"));
        assert_eq!(work.updated.as_deref(), Some("2026-02-02"));
    }

    #[test]
    fn anonymous_byline_is_plain_text() {
        let work = parse(ANONYMOUS).unwrap();
        assert_eq!(work.authors, ["Anonymous"]);
        assert_eq!(work.collections, ["Anonymous"]);
        assert_eq!(work.ao3_id, 100003);
        assert_eq!(work.words, Some(1200));
    }

    #[test]
    fn pseud_series_collection_and_notes() {
        let work = parse(PSEUD_SERIES).unwrap();
        assert_eq!(work.authors, ["PseudName (AccountName)"]);
        assert_eq!(work.series, ["Example Series"]);
        assert_eq!(work.collections, ["Example Collection"]);
        let notes = work.author_notes.unwrap();
        assert!(notes.to_lowercase().contains("placeholder author notes"));
    }

    #[test]
    fn a_file_without_an_ao3_link_is_an_error() {
        let html = r#"<div id="preface"><div class="meta"><h1>T</h1></div></div>"#;
        let error = parse(html).unwrap_err().to_string();
        assert!(error.contains("AO3 work page"), "{error}");
    }

    #[test]
    fn comment_links_and_query_strings_are_not_the_source_url() {
        let html = r#"<div id="preface">
            <a href="https://archiveofourown.org/works/7/comments">c</a>
            <a href="https://archiveofourown.org/works/8/?view_adult=true">w</a>
            <div class="meta"><h1>T</h1></div></div>"#;
        let work = parse(html).unwrap();
        assert_eq!(work.ao3_id, 8);
        assert_eq!(work.source_url, "https://archiveofourown.org/works/8");
    }

    #[test]
    fn a_file_that_is_not_an_ao3_download_is_an_error() {
        assert!(parse("<html><body><p>hello</p></body></html>").is_err());
    }
}
