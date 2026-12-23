//! Reads the details out of an AO3 download: the HTML file AO3 gives you, or its EPUB
//! (see `epub`).

use std::sync::LazyLock;

use anyhow::{Context, Result};
use scraper::{ElementRef, Html, Selector};

macro_rules! sel {
    ($css:expr) => {{
        static SEL: LazyLock<Selector> =
            LazyLock::new(|| Selector::parse($css).expect("selectors in this file are valid"));
        &*SEL
    }};
}

/// Stored with each work. Bump it when a change to this file would give a different
/// result for the same HTML, so that `index` reads those files again.
pub const VERSION: i64 = 1;

/// The archive warning of a work that has none.
pub const NO_WARNINGS: &str = "No Archive Warnings Apply";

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

/// One chapter as the reader shows it. The HTML is kept as it is in the file.
#[derive(Debug, Default, PartialEq)]
pub struct Chapter {
    /// Empty when the work has no chapter titles.
    pub title: String,
    pub html: String,
}

#[derive(Debug)]
pub struct ParsedWork {
    pub ao3_id: i64,
    pub source_url: String,
    pub title: String,
    pub authors: Vec<String>,
    pub summary: String,
    /// The work's Notes and End Notes, as HTML.
    pub author_notes: Option<String>,
    pub end_notes: Option<String>,
    /// The chapters in order. Never empty.
    pub chapter_list: Vec<Chapter>,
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
    parse_document(html, false)
}

/// An AO3 EPUB. Its chapter headings are only the chapter's title, so they get the
/// `Chapter N: ` an HTML download has.
pub fn parse_epub(bytes: &[u8]) -> Result<ParsedWork> {
    parse_document(&crate::epub::to_html(bytes)?, true)
}

fn parse_document(html: &str, epub: bool) -> Result<ParsedWork> {
    let doc = Html::parse_document(html);
    let document = doc.root_element();
    let root = first(document, sel!("#preface"));
    // Calibre renames `.meta` in an EPUB, so the preface itself is the block there.
    let meta = root
        .and_then(|root| first(root, sel!(".meta")))
        .or_else(|| first(document, sel!(".meta")))
        .or(root)
        .context("no .meta block")?;
    let root = root.unwrap_or(document);

    let title = first(meta, sel!("h1")).map(text).unwrap_or_default();
    anyhow::ensure!(!title.is_empty(), "no title");
    let source_url = source_url(root).context("no link to an AO3 work page")?;
    let ao3_id = ao3_id(&source_url).context("no work id in the AO3 link")?;

    let mut tags = Vec::new();
    let mut language = None;
    let mut stats = String::new();
    let mut series = Vec::new();
    let mut collections = Vec::new();
    if let Some(dl) = first(meta, sel!("dl.tags")) {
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
        author_notes: labeled_html(meta, "Notes"),
        end_notes: first(document, sel!("#endnotes"))
            .and_then(|end| labeled_html(end, "End Notes")),
        chapter_list: chapters(document, epub),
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

fn first<'a>(element: ElementRef<'a>, selector: &Selector) -> Option<ElementRef<'a>> {
    element.select(selector).next()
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
        .select(sel!("a"))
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
    let Some(byline) = first(meta, sel!(".byline")) else {
        return Vec::new();
    };
    let linked: Vec<String> = byline
        .select(sel!("a[rel~=author]"))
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
    root.select(sel!("a[href]"))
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
fn labeled_block<'a>(scope: ElementRef<'a>, label: &str) -> Option<ElementRef<'a>> {
    let heading = scope.select(sel!("p")).find(|p| text(*p) == label)?;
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

/// The HTML inside `labeled_block`. `None` when there is none, such as a "Notes"
/// label that only points to the end of the work.
fn labeled_html(scope: ElementRef, label: &str) -> Option<String> {
    let html = labeled_block(scope, label)?.inner_html().trim().to_string();
    Some(html).filter(|html| !html.is_empty())
}

/// The chapters of a download. Inside `#chapters`, a chapter starts at each
/// `div.meta.group`, or any block with an `h2.heading` (Calibre renames the group in an
/// EPUB). That block holds the heading and the chapter's own summary and notes, and the
/// chapter runs until the next one. Its title is the heading's text, and the heading
/// itself is left out. A work with one chapter has no such group: the `h2.toc-heading`
/// there repeats the work's title and is left out too. Empty blocks, such as Calibre's
/// page breaks, are left out. Without `#chapters`, the whole body is one chapter.
///
/// `epub`: a heading that is only the title gets `Chapter N: ` in front.
fn chapters(document: ElementRef, epub: bool) -> Vec<Chapter> {
    let Some(container) = first(document, sel!("#chapters")) else {
        let html = first(document, sel!("body")).map(|body| body.inner_html().trim().to_string());
        return vec![Chapter {
            title: String::new(),
            html: html.unwrap_or_default(),
        }];
    };

    let mut chapters: Vec<Chapter> = Vec::new();
    for child in container.children().filter_map(ElementRef::wrap) {
        if has_classes(child, &["meta", "group"]) || first(child, sel!("h2.heading")).is_some() {
            let heading = first(child, sel!("h2"));
            let mut html = child.inner_html();
            if let Some(heading) = heading {
                html = html.replacen(&heading.html(), "", 1);
            }
            let mut title = heading.map(text).unwrap_or_default();
            if epub && !title.is_empty() && !is_numbered(&title) {
                title = format!("Chapter {}: {title}", chapters.len() + 1);
            }
            chapters.push(Chapter {
                title,
                html: html.trim().to_string(),
            });
        } else if has_classes(child, &["toc-heading"]) || is_empty(child) {
            continue;
        } else if let Some(chapter) = chapters.last_mut() {
            chapter.html += &child.html();
        } else {
            chapters.push(Chapter {
                title: String::new(),
                html: child.html(),
            });
        }
    }
    if chapters.is_empty() {
        chapters.push(Chapter::default());
    }
    chapters
}

/// `Chapter 2`, or `Chapter 2: Title`.
fn is_numbered(title: &str) -> bool {
    title
        .strip_prefix("Chapter ")
        .and_then(|rest| rest.chars().next())
        .is_some_and(|c| c.is_ascii_digit())
}

/// No text and no picture.
fn is_empty(element: ElementRef) -> bool {
    element.text().all(|text| text.trim().is_empty()) && first(element, sel!("img")).is_none()
}

fn has_classes(element: ElementRef, classes: &[&str]) -> bool {
    classes
        .iter()
        .all(|class| element.value().classes().any(|c| c == *class))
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
            assert!(!work.chapter_list.is_empty());
        }
    }

    /// A minimal download: `notes` inside the preface, then `after` the preface.
    fn download(notes: &str, after: &str) -> String {
        format!(
            r#"<div id="preface"><a href="https://archiveofourown.org/works/9">w</a>
            <div class="meta"><h1>T</h1>{notes}</div></div>{after}"#
        )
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
        assert_eq!(work.end_notes, None);
    }

    #[test]
    fn a_one_chapter_work_has_one_untitled_chapter() {
        let work = parse(BASIC).unwrap();
        let [chapter] = &work.chapter_list[..] else {
            panic!("{:?}", work.chapter_list);
        };
        assert_eq!(chapter.title, "");
        assert!(chapter.html.contains("Character A made tea"));
        // The title that AO3 repeats above the text is left out.
        assert!(!chapter.html.contains("toc-heading"));
        assert!(!chapter.html.contains("Example One-Shot"));
    }

    #[test]
    fn chapters_start_at_each_heading_and_keep_their_own_notes() {
        let work = parse(PLURALS_WIP).unwrap();
        let titles: Vec<&str> = work.chapter_list.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Chapter 1: Example Beginning",
                "Chapter 2: Example Middle",
                "Chapter 3"
            ]
        );

        let [first, second, third] = &work.chapter_list[..] else {
            panic!("{:?}", work.chapter_list);
        };
        assert!(first.html.contains("The first placeholder chapter."));
        assert!(!first.html.contains("second placeholder"));
        // The heading is the title, not part of the text. Notes stay before the text.
        assert!(!second.html.contains("Example Middle"));
        let position = |text: &str| second.html.find(text).unwrap();
        assert!(position("Placeholder chapter summary.") < position("Placeholder chapter notes."));
        assert!(
            position("Placeholder chapter notes.") < position("The second placeholder chapter.")
        );
        assert!(third.html.contains("The third placeholder chapter."));
    }

    #[test]
    fn without_chapters_the_body_is_one_chapter() {
        let work = parse(ANONYMOUS).unwrap();
        let [chapter] = &work.chapter_list[..] else {
            panic!("{:?}", work.chapter_list);
        };
        assert!(chapter.html.contains("Posted originally"));
    }

    #[test]
    fn chapter_html_is_kept_as_it_is() {
        let html = download(
            "",
            r#"<div id="chapters"><div class="userstuff"><p onclick="x()">Hi <script>1</script></p></div></div>"#,
        );
        let work = parse(&html).unwrap();
        assert_eq!(
            work.chapter_list[0].html,
            r#"<div class="userstuff"><p onclick="x()">Hi <script>1</script></p></div>"#
        );
    }

    #[test]
    fn notes_and_end_notes_are_kept_as_html() {
        let html = download(
            r#"<p>Notes</p><blockquote class="userstuff"><p>Top <b>note</b></p></blockquote>"#,
            r#"<div id="chapters"><div class="userstuff"><p>Story</p></div></div>
            <div id="afterword"><div class="meta"><div id="endnotes">
              <p>End Notes</p><blockquote class="userstuff"><p>Bottom note</p></blockquote>
            </div></div></div>"#,
        );
        let work = parse(&html).unwrap();
        assert_eq!(work.author_notes.as_deref(), Some("<p>Top <b>note</b></p>"));
        assert_eq!(work.end_notes.as_deref(), Some("<p>Bottom note</p>"));
    }

    #[test]
    fn a_notes_label_that_only_points_to_the_end_notes_has_no_notes() {
        let html = download(
            r##"<p>Notes</p><div class="endnote-link">See the end of the work for <a href="#endnotes">notes</a></div>"##,
            r#"<div id="chapters"><div class="userstuff"><p>Story</p></div></div>
            <div id="endnotes"><p>End Notes</p><blockquote><p>Bottom note</p></blockquote></div>"#,
        );
        let work = parse(&html).unwrap();
        assert_eq!(work.author_notes, None);
        assert_eq!(work.end_notes.as_deref(), Some("<p>Bottom note</p>"));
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

    #[test]
    fn an_epub_reads_like_the_download() {
        let work = parse_epub(&crate::epub::fixture()).unwrap();
        assert_eq!(work.title, "Example EPUB");
        assert_eq!(work.ao3_id, 100005);
        assert_eq!(work.authors, ["ExampleAuthor"]);
        assert_eq!(work.rating.as_deref(), Some("General Audiences"));
        assert_eq!(
            names(&work, TagKind::Character),
            ["Character A", "Character B"]
        );
        assert_eq!(work.summary, "A placeholder summary for the EPUB fixture.");
        assert_eq!(work.words, Some(1200));
        assert_eq!(work.chapters.as_deref(), Some("3/3"));
        assert_eq!(work.published.as_deref(), Some("2026-04-01"));
        assert!(
            work.author_notes
                .unwrap()
                .contains("Placeholder work notes.")
        );
        assert!(work.end_notes.unwrap().contains("Placeholder end notes."));
    }

    #[test]
    fn epub_chapters_are_numbered_and_may_span_files() {
        let work = parse_epub(&crate::epub::fixture()).unwrap();
        let titles: Vec<&str> = work.chapter_list.iter().map(|c| c.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Chapter 1: Example Beginning",
                "Chapter 2",
                "Chapter 3: Example End"
            ]
        );
        let first = &work.chapter_list[0].html;
        assert!(first.contains("Placeholder chapter notes."), "{first}");
        assert!(first.contains("Placeholder chapter end notes."), "{first}");
        assert!(!first.contains("calibre_pb"), "{first}");
        let third = &work.chapter_list[2].html;
        assert!(third.contains("starts here"), "{third}");
        assert!(third.contains("goes on in the next file"), "{third}");
    }
}
