//! The HTML of every page.

use maud::{DOCTYPE, Markup, PreEscaped, html};

use super::{SECTIONS, Section, TagListQuery, WorkListQuery};
use crate::database::{Dir, Rating, TagCount, TagRef, Work, WorkItem, WorkSort};
use crate::parser::{NO_WARNINGS, TagKind};
use crate::theme::{self, Theme};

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

/// The themes to pick from in the Appearance panel, and the name of the one in use.
pub struct Look<'a> {
    pub themes: Vec<&'a Theme>,
    pub current: &'a str,
}

/// `look` is `None` on a page shown before the config is read.
fn layout(look: Option<&Look>, title: &str, content: Markup) -> Markup {
    layout_in(Some("en"), look, title, content)
}

/// A page in `lang`. Without one, the browser detects the language from the text.
fn layout_in(lang: Option<&str>, look: Option<&Look>, title: &str, content: Markup) -> Markup {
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
                    (appearance(look))
                }
                main { (content) }
            }
        }
    }
}

/// Picking a theme saves it for every page. The script switches without a reload.
fn appearance(look: Option<&Look>) -> Markup {
    let built_in = Look {
        themes: theme::BUILT_IN.iter().collect(),
        current: "",
    };
    let look = look.unwrap_or(&built_in);
    html! {
        details class="appearance" {
            summary title="Appearance" { "Aa" }
            div class="panel" {
                (theme_choices(look))
                a class="edit-themes" href="/themes" { "Edit themes" }
            }
        }
    }
}

/// A button per theme, each saving that theme as the one in use.
fn theme_choices(look: &Look) -> Markup {
    html! {
        form class="themes" method="post" action="/theme" {
            @for theme in &look.themes {
                button type="submit" name="name" value=(theme.name)
                    aria-pressed=(if theme.name == look.current { "true" } else { "false" }) {
                    (swatch(theme))
                    (theme.name)
                }
            }
        }
    }
}

fn swatch(theme: &Theme) -> Markup {
    html! {
        span class="swatch" style={
            "background: linear-gradient(135deg, " (theme.bg) " 50%, " (theme.accent) " 50%)"
        } {}
    }
}

/// A page shown from anywhere, even before the theme is known.
pub fn message(text: &str) -> Markup {
    layout(None, "Message", html! { p class="empty" { (text) } })
}

pub fn no_works(look: &Look) -> Markup {
    layout(
        Some(look),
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
    look: &Look,
    folders: &[ListedFolder],
    facts: &[(String, String)],
    notice: Option<&str>,
    indexing: bool,
    port: u16,
) -> Markup {
    layout(
        Some(look),
        "Manage",
        html! {
            div class="manage" {
                h1 { "Manage" }
                @if let Some(notice) = notice {
                    p class="notice" { (notice) }
                }
                section {
                    h2 { "Folders" }
                    p class="note" { "Index reads these folders. Removing one takes its works out of the library the next time you index. The files stay where they are." }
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
                    p class="note" { "Read the folders and update the library. With no folders, this clears the library." }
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

/// A theme in `config.toml` that is left out, and why.
pub struct Unused<'a> {
    pub name: &'a str,
    pub reason: String,
}

/// Your theme being edited: its saved name, and the values in the form.
pub struct Editing<'a> {
    pub original: &'a str,
    pub theme: &'a Theme,
}

fn edit_url(name: &str) -> String {
    let query = serde_urlencoded::to_string([("edit", name)]).expect("query serializes");
    format!("/themes?{query}#editor")
}

/// Every theme, to use or copy, and yours to edit, rename, or delete.
/// `pasted` is text that could not be added, to fix and try again.
pub fn themes(
    look: &Look,
    unused: &[Unused],
    editing: Option<&Editing>,
    pasted: Option<&str>,
    notice: Option<&str>,
) -> Markup {
    layout(
        Some(look),
        "Themes",
        html! {
            div class="themes-page" {
                h1 { "Themes" }
                @if let Some(notice) = notice {
                    p class="notice" { (notice) }
                }
                p class="note" {
                    "Colors are for every page. The text settings are for the text of a work. "
                    "Built-in themes can be copied. Your own are saved in "
                    code { "config.toml" } "."
                }
                ul class="theme-list" {
                    @for theme in &look.themes {
                        @let built_in = theme::is_built_in(&theme.name);
                        li {
                            (swatch(theme))
                            span class="name" { (theme.name) }
                            @if theme.name == look.current {
                                span class="muted" { "In use" }
                            } @else {
                                form method="post" action="/theme" {
                                    button type="submit" name="name" value=(theme.name) { "Use" }
                                }
                            }
                            form method="post" action="/themes/duplicate" {
                                button type="submit" name="name" value=(theme.name) { "Duplicate" }
                            }
                            @if !built_in {
                                a class="button" href=(edit_url(&theme.name)) { "Edit" }
                                form method="post" action="/themes/delete" {
                                    button type="submit" name="name" value=(theme.name) { "Delete" }
                                }
                            }
                        }
                    }
                }
                @for theme in unused {
                    p class="note" {
                        "Not used: " (theme.name) ". " (theme.reason)
                        " Fix it in " code { "config.toml" } "."
                    }
                }
                details class="paste" open[pasted.is_some()] {
                    summary { "Paste a theme" }
                    form method="post" action="/themes/paste" {
                        label class="field" {
                            span { "A theme copied as TOML, from its editor or from " code { "config.toml" } "." }
                            textarea name="toml" rows="8" required spellcheck="false" {
                                (pasted.unwrap_or_default())
                            }
                        }
                        button type="submit" { "Add" }
                    }
                }
                @if let Some(editing) = editing {
                    (editor(editing))
                }
            }
        },
    )
}

fn editor(editing: &Editing) -> Markup {
    let theme = editing.theme;
    let action = format!(
        "/themes/save?{}",
        serde_urlencoded::to_string([("original", editing.original)]).expect("query serializes")
    );
    let preview_style: String = theme
        .variables()
        .iter()
        .map(|(name, value)| format!("{name}: {value}; "))
        .collect();
    html! {
        section id="editor" class="editor" {
            h2 { "Edit " (editing.original) }
            form class="theme-form" method="post" action=(action) {
                label class="field" {
                    span { "Name" }
                    input type="text" name="name" value=(theme.name) required maxlength="40";
                }
                fieldset {
                    legend { "Colors" }
                    div class="colors" {
                        @for (label, field, value) in theme.colors() {
                            label class="field" {
                                input type="color" name=(field) value=(value)
                                    data-var={ "--" (field.replace('_', "-")) };
                                span { (label) }
                            }
                        }
                    }
                }
                fieldset {
                    legend { "Text of a work" }
                    (number("Text size (%)", "text_size", theme.text_size, &theme::TEXT_SIZE, "--text-size", "rem", 0.01))
                    label class="field" {
                        span { "Font" }
                        input type="text" name="font" value=(theme.font) list="fonts" required
                            maxlength="40" data-var="--font" data-fallback=(theme::FONTS[0].1);
                        datalist id="fonts" {
                            @for (name, stack) in theme::FONTS {
                                option value=(name) data-stack=(stack) {}
                            }
                        }
                    }
                    p class="note" { "sans, serif, mono, or the name of a font on this computer." }
                    (number("Width (rem)", "width", theme.width, &theme::WIDTH, "--width", "rem", 1.0))
                    (number("Line height", "line_height", theme.line_height, &theme::LINE_HEIGHT, "--line-height", "", 1.0))
                    (number("Paragraph spacing (em)", "paragraph_spacing", theme.paragraph_spacing, &theme::PARAGRAPH_SPACING, "--paragraph-spacing", "em", 1.0))
                    (number("Indent (em)", "indent", theme.indent, &theme::INDENT, "--indent", "em", 1.0))
                    label class="field" {
                        span { "Justify" }
                        input type="checkbox" name="justify" value="true" checked[theme.justify]
                            data-var="--align";
                    }
                }
                div class="actions" {
                    button type="submit" { "Save" }
                    a href="/themes" { "Cancel" }
                }
                details class="as-toml" {
                    summary { "Copy as TOML" }
                    label class="field" {
                        span { "To share the theme, or to keep it. Save first to copy your changes." }
                        textarea readonly rows="20" spellcheck="false" { (theme.to_toml()) }
                    }
                }
            }
            div class="preview" style=(preview_style) aria-label="Preview" {
                div class="preview-bar" {
                    span class="preview-brand" { "AO3-Nook" }
                    span { "Authors" }
                    span { "Fandoms" }
                }
                div class="preview-page" {
                    p class="muted" { "Published 2026-01-01 · 1,200 words · " a href="#editor" { "A link" } }
                    div class="reader-content" {
                        h2 class="heading" { "Chapter 1: An Example" }
                        p { "The kettle had been singing for a while before anyone noticed. Outside, the rain kept on, steady and unhurried, the way it does when it has nowhere else to be." }
                        p { "She set out two cups, then a third, out of habit. The third stayed empty, and that was fine. Some evenings are for remembering who used to sit there." }
                    }
                }
            }
        }
    }
}

/// A number field. The preview shows `value * scale` with `unit`.
fn number(
    label: &str,
    name: &str,
    value: f64,
    range: &theme::Range,
    var: &str,
    unit: &str,
    scale: f64,
) -> Markup {
    html! {
        label class="field" {
            span { (label) }
            input type="number" name=(name) value=(value) min=(range.min) max=(range.max)
                step=(range.step) required data-var=(var) data-unit=(unit) data-scale=(scale);
        }
    }
}

/// The library: search, filters, and a page of works.
pub fn home(
    look: &Look,
    works: &[WorkItem],
    total: i64,
    query: &WorkListQuery,
    page_size: i64,
) -> Markup {
    let text = query.q.trim();
    layout(
        Some(look),
        "Home",
        html! {
            (work_filters("/", query))
            (work_count(total))
            @if works.is_empty() {
                p class="empty" {
                    @if total == 0 && text.is_empty() {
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
    look: &Look,
    section: Section,
    tags: &[TagCount],
    total: i64,
    query: &TagListQuery,
    page_size: i64,
) -> Markup {
    let path = format!("/{}", section.plural);
    let text = query.q.trim();
    layout(
        Some(look),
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
    look: &Look,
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
        Some(look),
        &heading,
        html! {
            h1 { (heading) }
            (work_filters(&path, query))
            (work_count(total))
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
    look: &Look,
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
        Some(look),
        &work.title,
        html! {
            article class="reader" data-work=(work.ao3_id) data-chapter=(position) {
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

const CHOSE_NOT_TO_WARN: &str = "Creator Chose Not To Use Archive Warnings";

/// One of a work's four symbols: its class, its mark, and what it means.
struct Symbol {
    class: &'static str,
    mark: &'static str,
    meaning: String,
}

impl Symbol {
    fn new(class: &'static str, mark: &'static str, meaning: impl Into<String>) -> Self {
        Self {
            class,
            mark,
            meaning: meaning.into(),
        }
    }
}

/// The rating, warnings, category, and whether the work is complete, in the
/// places and colors AO3 uses. Our own marks, not AO3's images.
fn symbols(work: &WorkItem) -> [Symbol; 4] {
    let rating = match work.rating {
        Some(Rating::General) => Symbol::new("rating-general", "G", "General Audiences"),
        Some(Rating::Teen) => Symbol::new("rating-teen", "T", "Teen And Up Audiences"),
        Some(Rating::Mature) => Symbol::new("rating-mature", "M", "Mature"),
        Some(Rating::Explicit) => Symbol::new("rating-explicit", "E", "Explicit"),
        _ => Symbol::new("rating-none", "", "Not Rated"),
    };
    let warned = work
        .warnings
        .iter()
        .any(|w| w != NO_WARNINGS && w != CHOSE_NOT_TO_WARN);
    let warning = if warned {
        Symbol::new("warning-yes", "!", work.warnings.join(", "))
    } else if work.warnings.iter().any(|w| w == CHOSE_NOT_TO_WARN) {
        Symbol::new("warning-unsure", "?", CHOSE_NOT_TO_WARN)
    } else if work.warnings.is_empty() {
        Symbol::new("warning-none", "", "No warnings listed")
    } else {
        Symbol::new("warning-none", "", NO_WARNINGS)
    };
    let category = match work.categories.as_slice() {
        [] => Symbol::new("category-none", "", "No category"),
        [one] => match one.as_str() {
            "F/F" => Symbol::new("category-ff", "♀\u{fe0e}", "F/F"),
            "M/M" => Symbol::new("category-mm", "♂\u{fe0e}", "M/M"),
            "F/M" => Symbol::new("category-fm", "⚥\u{fe0e}", "F/M"),
            "Gen" => Symbol::new("category-gen", "◯", "Gen"),
            "Multi" => Symbol::new("category-multi", "", "Multi"),
            other => Symbol::new("category-other", "*", other),
        },
        many => Symbol::new("category-multi", "", many.join(", ")),
    };
    let complete = match work.chapters.as_deref().and_then(|c| c.split_once('/')) {
        Some((written, planned)) if written == planned => {
            Symbol::new("complete-yes", "✓", "Complete")
        }
        Some(_) => Symbol::new("complete-no", "…", "Work in progress"),
        None => Symbol::new("complete-none", "", "Chapters unknown"),
    };
    [rating, warning, category, complete]
}

fn work_list(works: &[WorkItem]) -> Markup {
    html! {
        ul class="works" {
            @for work in works {
                @let facts = [
                    work.words.map(|words| plural(words, "word")),
                    work.chapters.as_ref().map(|chapters| format!("Chapters {chapters}")),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                li {
                    div class="symbols" {
                        @for symbol in symbols(work) {
                            span class=(symbol.class) role="img" title=(symbol.meaning)
                                aria-label=(symbol.meaning) { (symbol.mark) }
                        }
                    }
                    div class="header" {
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

/// Search, sort, and direction in one row.
fn work_filters(path: &str, query: &WorkListQuery) -> Markup {
    let sorts = WorkSort::ALL.map(|sort| (sort.as_str(), sort.label()));
    let text = query.q.trim();
    html! {
        form class="filters" method="get" action=(path) {
            input type="search" name="q" value=(text)
                placeholder="Search, e.g. tea fandom:sherlock complete:1";
            (sort_controls(&sorts, query.sort.as_str(), query.dir))
        }
    }
}

/// The examples under "Search tips", inspired by AO3's.
const SEARCH_TIPS: [(&str, &str); 10] = [
    (
        "tea time",
        "Every word somewhere in the title, author, summary, or tags",
    ),
    ("\"slow build\"", "These words together"),
    (
        "-angst",
        "Leave out what matches; put - in front of any term",
    ),
    ("title:tea", "Also summary: and author:"),
    (
        "fandom:sherlock",
        "Also relationship:, character:, and tag: for additional tags",
    ),
    (
        "warning:none",
        "No Archive Warnings Apply; other text matches warnings that contain it",
    ),
    ("category:ff", "ff, fm, mm, gen, multi, or other"),
    ("rating:t", "g, t, m, e, or notrated"),
    ("complete:1", "Or complete:0 for works in progress"),
    (
        "words:>10000",
        "Also words:<1000, words:1000-5000, and chapters:",
    ),
];

/// "N works", followed by the search tips.
fn work_count(total: i64) -> Markup {
    html! {
        div class="count-row" {
            p class="count" { (plural(total, "work")) }
            details class="search-tips" {
                summary { "Search tips" }
                dl {
                    @for (example, meaning) in SEARCH_TIPS {
                        dt { code { (example) } }
                        dd { (meaning) }
                    }
                }
            }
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

    fn classes(
        rating: Option<Rating>,
        warnings: &[&str],
        categories: &[&str],
        chapters: Option<&str>,
    ) -> [&'static str; 4] {
        let work = WorkItem {
            id: 1,
            title: "Example".to_string(),
            author: String::new(),
            summary: String::new(),
            rating,
            words: None,
            chapters: chapters.map(str::to_string),
            updated: None,
            authors: Vec::new(),
            fandoms: Vec::new(),
            relationships: Vec::new(),
            characters: Vec::new(),
            additional: Vec::new(),
            categories: categories.iter().map(|c| c.to_string()).collect(),
            warnings: warnings.iter().map(|w| w.to_string()).collect(),
        };
        symbols(&work).map(|symbol| symbol.class)
    }

    #[test]
    fn symbols_follow_ao3s_rules() {
        assert_eq!(
            classes(
                Some(Rating::Explicit),
                &[CHOSE_NOT_TO_WARN, "Major Character Death"],
                &["F/M", "M/M"],
                Some("12/12")
            ),
            [
                "rating-explicit",
                "warning-yes",
                "category-multi",
                "complete-yes"
            ]
        );
        assert_eq!(
            classes(
                Some(Rating::Mature),
                &[CHOSE_NOT_TO_WARN],
                &["F/F"],
                Some("3/?")
            ),
            [
                "rating-mature",
                "warning-unsure",
                "category-ff",
                "complete-no"
            ]
        );
        assert_eq!(
            classes(
                Some(Rating::NotRated),
                &[NO_WARNINGS],
                &["Other"],
                Some("2/5")
            ),
            [
                "rating-none",
                "warning-none",
                "category-other",
                "complete-no"
            ]
        );
        assert_eq!(
            classes(None, &[], &[], None),
            [
                "rating-none",
                "warning-none",
                "category-none",
                "complete-none"
            ]
        );
    }
}
