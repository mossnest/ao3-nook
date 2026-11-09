//! The HTML of every page.

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::{SECTIONS, Section, WorkListQuery};
use crate::database::{
    Dir, RatingFilter, StatusFilter, TagCount, TagRef, TagSort, Work, WorkItem, WorkSort,
};
use crate::parser::TagKind;

const THEMES: [(&str, &str); 5] = [
    ("paper", "Paper"),
    ("white", "White"),
    ("sepia", "Sepia"),
    ("ao3", "AO3"),
    ("night", "Night"),
];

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

fn layout(title: &str, body_class: &str, content: Markup) -> Markup {
    html! {
        (DOCTYPE)
        html lang="en" {
            head {
                meta charset="utf-8";
                meta name="viewport" content="width=device-width, initial-scale=1";
                title { (title) " · AO3-Nook" }
                link rel="stylesheet" href="/static/style.css";
                // Loaded before the page is drawn so the saved theme does not flash.
                script src="/static/settings.js" {}
            }
            body class=(body_class) {
                header class="site-header" {
                    a class="brand" href="/" { "AO3-Nook" }
                    nav {
                        a href="/works" { "Works" }
                        @for section in SECTIONS {
                            a href={ "/" (section.plural) } { (section.title) }
                        }
                        a href="/random" { "Random" }
                        a href="/manage" { "Manage" }
                    }
                    (appearance())
                }
                main { (content) }
            }
        }
    }
}

fn appearance() -> Markup {
    html! {
        details class="appearance" {
            summary title="Appearance" { "Aa" }
            div class="panel" {
                div class="row" {
                    span { "Theme" }
                    div class="themes" {
                        @for (id, name) in THEMES {
                            button type="button" class="swatch" data-theme-choice=(id)
                                aria-label=(name) title=(name) {}
                        }
                    }
                }
                div class="reading-controls" {
                    (slider("Text size", "size"))
                    (slider("Width", "width"))
                    (slider("Spacing", "spacing"))
                }
                button type="button" class="reset" { "Reset" }
            }
        }
    }
}

fn slider(label: &str, setting: &str) -> Markup {
    html! {
        label class="row" {
            span { (label) }
            input type="range" min="0" max="2" step="1" data-setting=(setting);
        }
    }
}

pub fn message(text: &str) -> Markup {
    layout("Message", "", html! { p class="empty" { (text) } })
}

pub fn no_works() -> Markup {
    layout(
        "Message",
        "",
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

/// The library folders, an index button, and the paths and counts from `info`.
pub fn manage(
    folders: &[ListedFolder],
    facts: &[(String, String)],
    notice: Option<&str>,
    indexing: bool,
) -> Markup {
    layout(
        "Manage",
        "",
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
                    h2 { "Info" }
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
            }
        },
    )
}

pub fn home(count: i64, recent: &[WorkItem]) -> Markup {
    layout(
        "Home",
        "",
        html! {
            section class="hero" {
                p class="count" { (plural(count, "work")) " on the shelf" }
                @if count == 0 {
                    p class="empty" {
                        "Add folders from "
                        a href="/manage" { "Manage" }
                        "."
                    }
                }
                (search_form(""))
                p { a class="button" href="/random" { "Random work" } }
            }
            @if !recent.is_empty() {
                h2 { "Recently added" }
                (work_list(recent))
            }
        },
    )
}

pub fn works(works: &[WorkItem], query: &WorkListQuery) -> Markup {
    layout(
        "Works",
        "",
        html! {
            h1 { "Works" }
            (work_sort_form(query, &[]))
            (work_list(works))
            @if works.is_empty()
                && query.rating == RatingFilter::All
                && query.status == StatusFilter::All
            {
                p class="empty" {
                    "Add folders from "
                    a href="/manage" { "Manage" }
                    "."
                }
            }
        },
    )
}

/// `text` is the search text, trimmed.
pub fn search(text: &str, works: &[WorkItem], query: &WorkListQuery) -> Markup {
    layout(
        "Search",
        "",
        html! {
            h1 { "Search" }
            (search_form(text))
            @if !text.is_empty() {
                (work_sort_form(query, &[("q", text)]))
                (work_list(works))
            }
        },
    )
}

pub fn tag_index(section: Section, tags: &[TagCount], sort: TagSort, dir: Dir) -> Markup {
    layout(
        section.title,
        "",
        html! {
            h1 { (section.title) }
            form class="sort" method="get" {
                (sort_controls(&[("name", "Name"), ("count", "Works")], sort.as_str(), dir))
            }
            @if tags.is_empty() {
                p class="empty" { "Nothing here yet." }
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
        },
    )
}

pub fn tag_works(
    section: Section,
    tag: &TagRef,
    works: &[WorkItem],
    query: &WorkListQuery,
) -> Markup {
    layout(
        &tag.name,
        "",
        html! {
            p class="crumb" { a href={ "/" (section.plural) } { "← " (section.title) } }
            h1 { (tag.name) }
            (work_sort_form(query, &[]))
            (work_list(works))
        },
    )
}

/// The reader. `content` is the work's own HTML, put in as it is.
pub fn work(work: &Work, tags: &[TagRef], content: &str) -> Markup {
    let authors: Vec<&TagRef> = tags
        .iter()
        .filter(|tag| tag.kind == TagKind::Author.as_str())
        .collect();
    let facts = [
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

    layout(
        &work.title,
        "",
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
                    @if !work.summary.is_empty() {
                        blockquote class="summary" {
                            @for line in work.summary.lines() { p { (line) } }
                        }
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
                        a href={ "/raw/" (work.id) } { "Original file" }
                        " · "
                        a href=(work.source_url) { "On AO3" }
                    }
                }
                div class="reader-content" { (PreEscaped(content)) }
            }
        },
    )
}

fn work_list(works: &[WorkItem]) -> Markup {
    html! {
        p class="count" { (plural(works.len() as i64, "work")) }
        @if !works.is_empty() {
            ul class="works" {
                @for work in works {
                    li {
                        a href={ "/works/" (work.id) } { (work.title) }
                        @if !work.author.is_empty() {
                            span class="by" { "by " (work.author) }
                        }
                    }
                }
            }
        }
    }
}

fn search_form(query: &str) -> Markup {
    html! {
        form class="search" method="get" action="/search" {
            input type="search" name="q" value=(query)
                placeholder="Search title, author, summary, or tags" autofocus;
            button { "Search" }
        }
    }
}

/// `hidden` keeps the other fields of the page (such as the search text) when sorting.
fn work_sort_form(query: &WorkListQuery, hidden: &[(&str, &str)]) -> Markup {
    let sorts = WorkSort::ALL.map(|sort| (sort.as_str(), sort.label()));
    html! {
        form class="sort" method="get" {
            @for (name, value) in hidden {
                input type="hidden" name=(name) value=(value);
            }
            select name="rating" aria-label="Rating" {
                @for rating in RatingFilter::ALL {
                    option value=(rating.as_str()) selected[rating == query.rating] { (rating.label()) }
                }
            }
            select name="status" aria-label="Status" {
                @for status in StatusFilter::ALL {
                    option value=(status.as_str()) selected[status == query.status] { (status.label()) }
                }
            }
            (sort_controls(&sorts, query.sort.as_str(), query.dir))
        }
    }
}

fn sort_controls(options: &[(&str, &str)], sort: &str, dir: Dir) -> Markup {
    html! {
        label { "Sort by "
            select name="sort" {
                @for (value, label) in options {
                    option value=(value) selected[*value == sort] { (label) }
                }
            }
        }
        select name="dir" aria-label="Direction" {
            option value="asc" selected[dir == Dir::Asc] { "Ascending" }
            option value="desc" selected[dir == Dir::Desc] { "Descending" }
        }
        button { "Apply" }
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
}
