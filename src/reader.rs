//! Picks the parts of an AO3 download that the reader shows.

use scraper::{Html, Selector};

use crate::parser::labeled_block;

/// The work's notes, then the inside of `#chapters`, then its end notes. Or the
/// inside of `body` if there is no `#chapters`.
/// The HTML is returned unchanged; the server's Content-Security-Policy keeps it from running scripts.
pub fn extract(html: &str) -> String {
    let doc = Html::parse_document(html);
    let Some(chapters) = find(&doc, "#chapters") else {
        return find(&doc, "body")
            .map(|body| body.inner_html().trim().to_string())
            .unwrap_or_default();
    };

    // The top "Notes" may only say "See the end of the work"; then there is no block to show.
    let notes = find(&doc, "#preface").and_then(|preface| labeled_block(preface, "Notes"));
    let end_notes = find(&doc, "#endnotes").and_then(|end| labeled_block(end, "End Notes"));

    let mut content = String::new();
    if let Some(notes) = notes {
        content += &notes_section("Notes", &notes.inner_html());
    }
    content += chapters.inner_html().trim();
    if let Some(end_notes) = end_notes {
        content += &notes_section("End Notes", &end_notes.inner_html());
    }
    content
}

fn find<'a>(doc: &'a Html, css: &str) -> Option<scraper::ElementRef<'a>> {
    doc.select(&Selector::parse(css).unwrap()).next()
}

fn notes_section(title: &str, html: &str) -> String {
    format!(r#"<div class="work-notes"><h3>{title}</h3>{html}</div>"#)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = include_str!("../tests/fixtures/html/basic.html");
    const ANONYMOUS: &str = include_str!("../tests/fixtures/html/anonymous.html");

    /// A work with a note at the top and one at the end.
    const WITH_NOTES: &str = r#"
        <div id="preface"><div class="meta">
          <p>Notes</p><blockquote class="userstuff"><p>Top note</p></blockquote>
        </div></div>
        <div id="chapters"><p>Story</p></div>
        <div id="afterword"><div class="meta"><div id="endnotes">
          <p>End Notes</p><blockquote class="userstuff"><p>Bottom note</p></blockquote>
        </div></div></div>"#;

    #[test]
    fn takes_the_chapters_and_leaves_out_the_preface() {
        let content = extract(BASIC);
        assert!(content.contains("Character A made tea"));
        assert!(content.contains(r#"<h2 class="heading">Chapter 1</h2>"#));
        assert!(!content.contains("Example One-Shot"));
        assert!(!content.contains("Posted originally"));
        assert!(!content.contains("work-notes"));
    }

    #[test]
    fn falls_back_to_the_body() {
        let content = extract(ANONYMOUS);
        assert!(content.contains("Posted originally"));
    }

    #[test]
    fn leaves_the_html_unchanged() {
        let html = r#"<div id="chapters"><p onclick="x()">Hi <script>1</script></p></div>"#;
        assert_eq!(
            extract(html),
            r#"<p onclick="x()">Hi <script>1</script></p>"#
        );
    }

    #[test]
    fn shows_the_notes_before_the_chapters_and_the_end_notes_after() {
        let content = extract(WITH_NOTES);
        let position = |text: &str| content.find(text).unwrap();
        assert!(position("Top note") < position("Story"));
        assert!(position("Story") < position("Bottom note"));
        assert!(content.contains("<h3>Notes</h3>"));
        assert!(content.contains("<h3>End Notes</h3>"));
    }

    #[test]
    fn a_notes_label_that_only_points_to_the_end_notes_shows_no_top_notes() {
        let html = r##"
            <div id="preface"><div class="meta"><p>Notes</p>
              <div class="endnote-link">See the end of the work for <a href="#endnotes">notes</a></div>
            </div></div>
            <div id="chapters"><p>Story</p></div>
            <div id="endnotes"><p>End Notes</p><blockquote><p>Bottom note</p></blockquote></div>"##;
        let content = extract(html);
        assert!(!content.contains("<h3>Notes</h3>"));
        assert!(!content.contains("See the end"));
        assert!(content.contains("Bottom note"));
    }

    #[test]
    fn nothing_readable_gives_an_empty_string() {
        assert_eq!(extract(""), "");
    }
}
