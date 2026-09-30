//! Picks the part of an AO3 download that the reader shows.

use scraper::{Html, Selector};

/// The inside of `#chapters`, or of `body` if there is no `#chapters`.
/// The HTML is returned unchanged; the server's Content-Security-Policy keeps it from running scripts.
pub fn extract(html: &str) -> String {
    let doc = Html::parse_document(html);
    ["#chapters", "body"]
        .into_iter()
        .find_map(|css| doc.select(&Selector::parse(css).unwrap()).next())
        .map(|element| element.inner_html().trim().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASIC: &str = include_str!("../tests/fixtures/html/basic.html");
    const ANONYMOUS: &str = include_str!("../tests/fixtures/html/anonymous.html");

    #[test]
    fn takes_the_chapters_and_leaves_out_the_preface() {
        let content = extract(BASIC);
        assert!(content.contains("Character A made tea"));
        assert!(content.contains(r#"<h2 class="heading">Chapter 1</h2>"#));
        assert!(!content.contains("Example One-Shot"));
        assert!(!content.contains("Posted originally"));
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
    fn nothing_readable_gives_an_empty_string() {
        assert_eq!(extract(""), "");
    }
}
