//! The HTML of every page.

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::{SECTIONS, Section, TagListQuery, WorkListQuery};
use crate::database::{Dir, RatingFilter, TagCount, TagRef, Work, WorkItem, WorkSort};
use crate::parser::TagKind;
use crate::theme;

/// The tag lists shown above a work, in order.
const WORK_TAG_GROUPS: [(&str, TagKind); 7] = [
    ("Rating", TagKind::Rating),
    ("Warnings", TagKind::Warning),
    ("Categories", TagKind::Category),
    ("Fandoms", TagKind::Fandom),
    ("Relationships", TagKind::Relationship),
    ("Characters", TagKind::Character),
    ("Additional Tags", TagKind::Additional),
];

/// `theme` is the theme in use, marked in the Appearance panel.
fn layout(theme: Option<&str>, title: &str, content: Markup) -> Markup {
    layout_in(Some("en"), theme, title, content)
}

/// A page in `lang`. Without one, the browser detects the language from the text.
fn layout_in(lang: Option<&str>, theme: Option<&str>, title: &str, content: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang=[lang] {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) " · AO3-Nook" }
                link rel="stylesheet" href="/static/style.css";
                link rel="stylesheet" href="/theme.css";
                script src="/static/settings.js" defer {}
            }
            body {
                header class="site-header" {
                    a class="brand" href="/" { "AO3-Nook" }
                    nav {
                        @for section in SECTIONS {
                            a href={ "/" (section.plural) } { (section.title) }
                        }
                        a href="/random" { "Random" }
                        a href="/manage" { "Manage" }
                    }
                    (appearance(theme))
                }
                main { (content) }
            }
        }
    }
}

/// Picking a theme saves it for every page. The script switches without a reload.
fn appearance(current: Option<&str>) -> Markup {
    html! {
        details class="appearance" {
            summary title="Appearance" { "Aa" }
            form class="panel themes" method="post" action="/theme" {
                @for theme in &theme::BUILT_IN {
                    @let colors = &theme.colors;
                    button type="submit" name="name" value=(theme.name)
                        aria-pressed=(if current == Some(theme.name) { "true" } else { "false" }) {
                        span class="swatch" style={
                            "background: linear-gradient(135deg, " (colors.bg) " 50%, "
                            (colors.accent) " 50%)"
                        } {}
                        (theme.name)
                    }
                }
            }
        }
    }
}

/// A page shown from anywhere, even before the theme is known.
pub fn message(text: &str) -> Markup {
    layout(None, "Message", html! { p class="empty" { (text) } })
}

pub fn no_works(theme: &str) -> Markup {
    layout(
        Some(theme),
        "Message",
        html! {
            p class="empty" {
                "No works yet. Add folders from "
                a href="/manage" { "Manage" }
                "."
            }
        },
    )
}

pub struct ListedFolder {
    pub path: String,
    pub missing: bool,
}

/// The library folders, an index button, the port, the paths and counts from
/// `stat`, and the version.
pub fn manage(
    theme: &str,
    folders: &[ListedFolder],
    facts: &[(String, String)],
    notice: Option<&str>,
    indexing: bool,
    port: u16,
) -> Markup {
    layout(
        Some(theme),
        "Manage",
        html! {
            div class="manage" {
                h1 { "Manage" }
                @if let Some(notice) = notice {
                    p class="notice" { (notice) }
                }
                section {
                    h2 { "Folders" }
                    p class="note" { "Index reads these folders. Removing one takes its works out of the shelf the next time you index. The files stay where they are." }
                    @if folders.is_empty() {
                        p class="note" { "No folders yet." }
                    } @else {
                        ul class="folders" {
                            @for folder in folders {
                                li {
                                    span class="path" { (folder.path) }
                                    @if folder.missing { span class="muted" { "(missing)" } }
                                    form method="post" action="/manage/remove" {
                                        input type="hidden" name="dir" value=(folder.path);
                                        button type="submit" { "Remove" }
                                    }
                                }
                            }
                        }
                    }
                    form class="add" method="post" action="/manage/add" {
                        input type="text" name="dir" required placeholder="Full path to a folder" autocomplete="off" spellcheck="false" aria-label="Folder path";
                        button type="submit" { "Add" }
                    }
                }
                section {
                    h2 { "Index" }
                    p class="note" { "Read the folders and update the shelf. With no folders, this clears the shelf." }
                    form class="index" method="post" action="/manage/index" {
                        button type="submit" disabled[indexing] {
                            @if indexing { "Indexing…" } @else { "Index" }
                        }
                    }
                }
                section {
                    h2 { "Port" }
                    form class="port" method="post" action="/manage/port" {
                        input type="number" name="port" required min="1" max="65535"
                            value=(port) inputmode="numeric" aria-label="Port";
                        button type="submit" { "Save" }
                    }
                    p class="note" { "Restart to apply." }
                }
                section {
                    h2 { "Stat" }
                    dl class="facts" {
                        @for (label, value) in facts {
                            dt { (label) }
                            dd { (value) }
                        }
                    }
                    p class="note" {
                        "To clear the database, stop this server and run "
                        code { "ao3-nook reset" }
                        "."
                    }
                }
                section {
                    h2 { "About" }
                    dl class="facts" {
                        dt { "Version" }
                        dd { (env!("CARGO_PKG_VERSION")) }
                        dt { "Source" }
                        dd { a href=(env!("CARGO_PKG_REPOSITORY")) { (env!("CARGO_PKG_REPOSITORY")) } }
                        dt { "License" }
                        dd { (env!("CARGO_PKG_LICENSE")) }
                    }
                }
            }
        },
    )
}

/// The shelf: search, filters, and a page of works.
pub fn home(
    theme: &str,
    works: &[WorkItem],
    total: i64,
    query: &WorkListQuery,
    page_size: i64,
) -> Markup {
    let text = query.q.trim();
    layout(
        Some(theme),
        "Home",
        html! {
            (work_filters("/", query))
            p class="count" { (plural(total, "work")) }
            @if works.is_empty() {
                p class="empty" {
                    @if total == 0 && text.is_empty() && query.rating == RatingFilter::All {
                        "Add folders from "
                        a href="/manage" { "Manage" }
                        "."
                    } @else {
                        "Nothing here."
                    }
                }
            } @else {
                (work_list(works))
            }
            (pager("/", &query.params(), query.page(), page_count(total, page_size)))
        },
    )
}

pub fn tag_index(
    theme: &str,
    section: Section,
    tags: &[TagCount],
    total: i64,
    query: &TagListQuery,
    page_size: i64,
) -> Markup {
    let path = format!("/{}", section.plural);
    let text = query.q.trim();
    layout(
        Some(theme),
        section.title,
        html! {
            h1 { (section.title) }
            form class="filters" method="get" action=(path) {
                input type="search" name="q" value=(text)
                    placeholder=(format!("Filter {}", section.plural));
                (sort_controls(&[("name", "Name"), ("count", "Works")], query.sort.as_str(), query.dir))
            }
            p class="count" { (total) " in total" }
            @if tags.is_empty() {
                p class="empty" {
                    @if text.is_empty() { "Nothing here yet." } @else { "Nothing here." }
                }
            } @else {
                ul class="tag-list" {
                    @for tag in tags {
                        li {
                            a href={ "/" (section.singular) "/" (tag.id) } { (tag.name) }
                            span class="count" { (tag.count) }
                        }
                    }
                }
            }
            (pager(&path, &query.params(), query.page(), page_count(total, page_size)))
        },
    )
}

pub fn tag_works(
    theme: &str,
    section: Section,
    tag: &TagRef,
    works: &[WorkItem],
    total: i64,
    query: &WorkListQuery,
    page_size: i64,
) -> Markup {
    let path = format!("/{}/{}", section.singular, tag.id);
    let heading = format!("{}: {}", section_label(&section), tag.name);
    layout(
        Some(theme),
        &heading,
        html! {
            h1 { (heading) }
            (work_filters(&path, query))
            p class="count" { (plural(total, "work")) }
            @if works.is_empty() {
                p class="empty" { "Nothing here." }
            } @else {
                (work_list(works))
            }
            (pager(&path, &query.params(), query.page(), page_count(total, page_size)))
        },
    )
}

/// The reader: chapter `position` (counted from 1) of the work. `titles` has every
/// chapter's title. The notes and the chapter's `html` are put in as they are.
pub fn work(
    theme: &str,
    work: &Work,
    tags: &[TagRef],
    titles: &[String],
    position: usize,
    html: &str,
) -> Markup {
    let authors: Vec<&TagRef> = tags
        .iter()
        .filter(|tag| tag.kind == TagKind::Author.as_str())
        .collect();
    let facts = [
        work.published
            .as_ref()
            .map(|date| format!("Published {date}")),
        work.updated.as_ref().map(|date| format!("Updated {date}")),
        work.words.map(|words| plural(words, "word")),
        work.chapters
            .as_ref()
            .map(|chapters| format!("Chapters {chapters}")),
        work.language.clone(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    // AO3 marks every download as English, so only its "Language" name tells.
    let lang = (work.language.as_deref() == Some("English")).then_some("en");

    layout_in(
        lang,
        Some(theme),
        &work.title,
        html! {
            article class="reader" {
                header class="work-header" {
                    h1 { (work.title) }
                    p class="byline" {
                        "by "
                        @if authors.is_empty() {
                            (work.author)
                        } @else {
                            (comma_list(authors.iter().map(|tag| tag_link(tag))))
                        }
                    }
                    @if !facts.is_empty() {
                        p class="facts" { (facts) }
                    }
                    dl class="work-tags" {
                        @for (label, kind) in WORK_TAG_GROUPS {
                            @let group = tags
                                .iter()
                                .filter(|tag| tag.kind == kind.as_str())
                                .collect::<Vec<_>>();
                            @if !group.is_empty() {
                                dt { (label) }
                                dd { (comma_list(group.iter().map(|tag| tag_link(tag)))) }
                            }
                        }
                    }
                    p class="links" {
                        a href={ "/raw/" (work.id) } {
                            @if crate::epub::is_epub(std::path::Path::new(&work.path)) {
                                "Original file (EPUB)"
                            } @else {
                                "Original file"
                            }
                        }
                        " · "
                        a href=(work.source_url) { "On AO3" }
                    }
                }
                (chapter_list(work.id, titles, position))
                div class="reader-content" {
                    @if position == 1 {
                        @if !work.summary.is_empty() {
                            div class="work-notes" {
                                h3 { "Summary" }
                                @for line in work.summary.lines() { p { (line) } }
                            }
                        }
                        @if let Some(notes) = &work.author_notes {
                            (notes_section("Notes", notes))
                        }
                    }
                    @if titles.len() > 1 {
                        h2 class="heading" { (chapter_title(titles, position)) }
                    }
                    (PreEscaped(html))
                    @if position == titles.len() {
                        @if let Some(notes) = &work.end_notes {
                            (notes_section("End Notes", notes))
                        }
                    }
                }
                (chapter_nav(work.id, titles, position))
            }
        },
    )
}

fn notes_section(label: &str, html: &str) -> Markup {
    html! {
        div class="work-notes" { h3 { (label) } (PreEscaped(html)) }
    }
}

/// A chapter without a title is shown by its number.
fn chapter_title(titles: &[String], position: usize) -> String {
    match position.checked_sub(1).and_then(|i| titles.get(i)) {
        Some(title) if !title.is_empty() => title.clone(),
        _ => format!("Chapter {position}"),
    }
}

fn chapter_link(work_id: i64, position: usize) -> String {
    format!("/works/{work_id}/{position}")
}

/// The list of chapters, above the text. Nothing for a one-chapter work.
fn chapter_list(work_id: i64, titles: &[String], position: usize) -> Markup {
    html! {
        @if titles.len() > 1 {
            details class="chapter-list" {
                summary { "Chapters (" (titles.len()) ")" }
                ol {
                    @for n in 1..=titles.len() {
                        li aria-current=[(n == position).then_some("page")] {
                            a href=(chapter_link(work_id, n)) { (chapter_title(titles, n)) }
                        }
                    }
                }
            }
        }
    }
}

/// Previous and Next, below the text. Nothing for a one-chapter work.
fn chapter_nav(work_id: i64, titles: &[String], position: usize) -> Markup {
    html! {
        @if titles.len() > 1 {
            nav class="chapter-nav" {
                @if position > 1 {
                    a rel="prev" href=(chapter_link(work_id, position - 1)) { "← Previous" }
                }
                @if position < titles.len() {
                    a rel="next" href=(chapter_link(work_id, position + 1)) { "Next →" }
                }
            }
        }
    }
}

fn work_list(works: &[WorkItem]) -> Markup {
    html! {
        ul class="works" {
            @for work in works {
                @let categories = work.categories.join(", ");
                @let facts = [
                    work.rating.map(|rating| rating.label().to_string()),
                    (!categories.is_empty()).then_some(categories),
                    work.words.map(|words| plural(words, "word")),
                    work.chapters.as_ref().map(|chapters| format!("Chapters {chapters}")),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                li {
                    div class="top" {
                        div class="heading" {
                            a href={ "/works/" (work.id) } { (work.title) }
                            @if !work.authors.is_empty() {
                                " " span class="by" {
                                    "by " (comma_list(work.authors.iter().map(tag_link)))
                                }
                            } @else if !work.author.is_empty() {
                                " " span class="by" { "by " (work.author) }
                            }
                        }
                        @if let Some(date) = &work.updated {
                            span class="date" title="Last updated" { (date) }
                        }
                    }
                    @if !work.fandoms.is_empty() {
                        div class="fandoms" { (comma_list(work.fandoms.iter().map(tag_link))) }
                    }
                    @if !work.relationships.is_empty()
                        || !work.characters.is_empty()
                        || !work.additional.is_empty()
                    {
                        div class="about" {
                            (comma_list(
                                work.relationships
                                    .iter()
                                    .chain(&work.characters)
                                    .chain(&work.additional)
                                    .map(tag_link),
                            ))
                        }
                    }
                    @if !work.summary.is_empty() {
                        p class="summary" { (work.summary) }
                    }
                    @if !facts.is_empty() {
                        div class="facts" { (facts) }
                    }
                }
            }
        }
    }
}

/// The kind of a tag page, for its heading: `Author`, `Fandom`, and so on.
fn section_label(section: &Section) -> &'static str {
    match section.kind {
        TagKind::Author => "Author",
        TagKind::Fandom => "Fandom",
        TagKind::Relationship => "Relationship",
        TagKind::Character => "Character",
        _ => "Tag",
    }
}

/// Search, rating, sort, and direction in one row.
fn work_filters(path: &str, query: &WorkListQuery) -> Markup {
    let sorts = WorkSort::ALL.map(|sort| (sort.as_str(), sort.label()));
    let text = query.q.trim();
    html! {
        form class="filters" method="get" action=(path) {
            input type="search" name="q" value=(text)
                placeholder="Search title, author, summary, or tags";
            select name="rating" aria-label="Rating" {
                @for rating in RatingFilter::ALL {
                    option value=(rating.as_str()) selected[rating == query.rating] { (rating.label()) }
                }
            }
            (sort_controls(&sorts, query.sort.as_str(), query.dir))
        }
    }
}

fn sort_controls(options: &[(&str, &str)], sort: &str, dir: Dir) -> Markup {
    html! {
        select name="sort" aria-label="Sort" {
            @for (value, label) in options {
                option value=(value) selected[*value == sort] { (label) }
            }
        }
        select name="dir" aria-label="Direction" {
            option value="asc" selected[dir == Dir::Asc] { "Ascending" }
            option value="desc" selected[dir == Dir::Desc] { "Descending" }
        }
        button { "Apply" }
    }
}

/// The link to `page` of `path`. `params` are the filters, kept on every link.
fn page_url(path: &str, params: &[(String, String)], page: i64) -> String {
    let mut query = params.to_vec();
    if page > 1 {
        query.push(("page".to_string(), page.to_string()));
    }
    if query.is_empty() {
        return path.to_string();
    }
    format!(
        "{path}?{}",
        serde_urlencoded::to_string(query).expect("query serializes")
    )
}

/// The page numbers to link to: the first, the last, and the ones around
/// `page`. `None` is a gap.
fn page_window(page: i64, page_count: i64) -> Vec<Option<i64>> {
    let mut window = Vec::new();
    let mut last = 0;
    for number in 1..=page_count {
        if number == 1 || number == page_count || number.abs_diff(page) <= 2 {
            match number - last {
                1 => {}
                2 => window.push(Some(number - 1)),
                _ => window.push(None),
            }
            window.push(Some(number));
            last = number;
        }
    }
    window
}

/// Links to the neighbouring pages, and a box to jump to any page.
fn pager(path: &str, params: &[(String, String)], page: i64, page_count: i64) -> Markup {
    let url = |page| page_url(path, params, page);
    html! {
        @if page_count > 1 {
            nav class="pager" {
                @if page > 1 { a href=(url(page - 1)) rel="prev" { "‹ Previous" } }
                @for entry in page_window(page, page_count) {
                    @match entry {
                        Some(number) if number == page => {
                            span class="current" aria-current="page" { (number) }
                        }
                        Some(number) => a href=(url(number)) { (number) },
                        None => span class="gap" { "…" },
                    }
                }
                @if page < page_count { a href=(url(page + 1)) rel="next" { "Next ›" } }
                form class="jump" method="get" action=(path) {
                    @for (name, value) in params {
                        input type="hidden" name=(name) value=(value);
                    }
                    input type="number" name="page" min="1" max=(page_count)
                        placeholder=(format!("1–{page_count}")) required aria-label="Go to page";
                    button type="submit" { "Go" }
                }
            }
        }
    }
}

fn page_count(total: i64, page_size: i64) -> i64 {
    if total == 0 {
        0
    } else {
        (total + page_size - 1) / page_size
    }
}

fn tag_link(tag: &TagRef) -> Markup {
    let section = SECTIONS
        .iter()
        .find(|section| section.kind.as_str() == tag.kind);
    html! {
        @if let Some(section) = section {
            a href={ "/" (section.singular) "/" (tag.id) } { (tag.name) }
        } @else {
            (tag.name)
        }
    }
}

fn comma_list(items: impl Iterator<Item = Markup>) -> Markup {
    html! {
        @for (i, item) in items.enumerate() {
            @if i > 0 { ", " }
            (item)
        }
    }
}

/// "1 work", "2 works", "12,345 words".
fn plural(count: i64, word: &str) -> String {
    let digits = count.to_string();
    let mut number = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            number.push(',');
        }
        number.push(digit);
    }
    let s = if count == 1 { "" } else { "s" };
    format!("{number} {word}{s}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_with_a_plural_and_thousands_separators() {
        assert_eq!(plural(0, "work"), "0 works");
        assert_eq!(plural(1, "work"), "1 work");
        assert_eq!(plural(999, "word"), "999 words");
        assert_eq!(plural(1_234_567, "word"), "1,234,567 words");
    }

    #[test]
    fn page_window_shows_neighbours_and_ends() {
        assert_eq!(page_window(1, 1), vec![Some(1)]);
        assert_eq!(
            page_window(1, 10),
            vec![Some(1), Some(2), Some(3), None, Some(10)]
        );
        assert_eq!(
            page_window(7, 10),
            vec![
                Some(1),
                None,
                Some(5),
                Some(6),
                Some(7),
                Some(8),
                Some(9),
                Some(10)
            ]
        );
    }
}
