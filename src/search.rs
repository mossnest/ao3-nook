//! The search box, in the style of AO3's search tips: plain words, `"a phrase"`,
//! fields such as `fandom:sherlock`, `complete:1`, and `words:>1000`, and `-` in
//! front of any of them to leave matches out. Every term must match. A field that
//! is not understood, or a value that does not fit it, is searched as plain text.

use crate::database::Rating;
use crate::parser::{NO_WARNINGS, TagKind};

#[derive(Debug, PartialEq)]
pub struct Term {
    /// Written with a `-` in front: the work must not match.
    pub negate: bool,
    pub kind: TermKind,
}

#[derive(Debug, PartialEq)]
pub enum TermKind {
    /// In the title, author, summary, or any tag.
    Text(String),
    Title(String),
    Summary(String),
    Author(String),
    /// A tag of this kind whose name contains the text.
    Tag(TagKind, String),
    /// A tag of this kind with exactly this name.
    TagIs(TagKind, &'static str),
    Rating(Rating),
    Complete(bool),
    Words(Range),
    Chapters(Range),
}

/// Inclusive bounds: `words:>1000` is from 1001.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Range {
    pub min: Option<i64>,
    pub max: Option<i64>,
}

pub fn parse(query: &str) -> Vec<Term> {
    tokens(query)
        .into_iter()
        .filter_map(|(negate, token)| {
            Some(Term {
                negate,
                kind: term(&token)?,
            })
        })
        .collect()
}

/// Splits on spaces outside quotes. A leading `-` is taken off and returned.
fn tokens(query: &str) -> Vec<(bool, String)> {
    let mut tokens = Vec::new();
    let mut chars = query.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return tokens;
        }
        let negate = chars.next_if_eq(&'-').is_some();
        let mut token = String::new();
        let mut quoted = false;
        while let Some(c) = chars.next_if(|c| quoted || !c.is_whitespace()) {
            if c == '"' {
                quoted = !quoted;
            }
            token.push(c);
        }
        tokens.push((negate, token));
    }
}

fn term(token: &str) -> Option<TermKind> {
    let text = token.replace('"', "");
    if text.is_empty() {
        return None;
    }
    if !token.starts_with('"')
        && let Some(kind) = field(token)
    {
        return Some(kind);
    }
    Some(TermKind::Text(text))
}

fn field(token: &str) -> Option<TermKind> {
    let (key, value) = match token.split_once(':') {
        Some((key, value)) => (key, value.replace('"', "")),
        // AO3 also takes `words>1000` without the colon.
        None => {
            let at = token.find(['>', '<'])?;
            (&token[..at], token[at..].to_string())
        }
    };
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
    let lower = value.to_lowercase();
    let text = || value.to_string();
    Some(match key.to_lowercase().as_str() {
        "title" => TermKind::Title(text()),
        "summary" => TermKind::Summary(text()),
        "author" | "creators" => TermKind::Author(text()),
        "fandom" => TermKind::Tag(TagKind::Fandom, text()),
        "relationship" => TermKind::Tag(TagKind::Relationship, text()),
        "character" => TermKind::Tag(TagKind::Character, text()),
        "tag" => TermKind::Tag(TagKind::Additional, text()),
        "warning" if lower == "none" => TermKind::TagIs(TagKind::Warning, NO_WARNINGS),
        "warning" => TermKind::Tag(TagKind::Warning, text()),
        "category" => TermKind::TagIs(
            TagKind::Category,
            match lower.as_str() {
                "ff" | "f/f" => "F/F",
                "fm" | "f/m" => "F/M",
                "mm" | "m/m" => "M/M",
                "gen" => "Gen",
                "multi" => "Multi",
                "other" => "Other",
                _ => return None,
            },
        ),
        "rating" => TermKind::Rating(match lower.as_str() {
            "g" | "general" => Rating::General,
            "t" | "teen" => Rating::Teen,
            "m" | "mature" => Rating::Mature,
            "e" | "explicit" => Rating::Explicit,
            "notrated" | "not rated" => Rating::NotRated,
            _ => return None,
        }),
        "complete" => TermKind::Complete(match lower.as_str() {
            "1" | "true" | "yes" => true,
            "0" | "false" | "no" => false,
            _ => return None,
        }),
        "words" => TermKind::Words(range(value)?),
        "chapters" => TermKind::Chapters(range(value)?),
        _ => return None,
    })
}

/// `>N`, `<N`, `N-M`, or `N`. Commas in numbers are ignored.
fn range(value: &str) -> Option<Range> {
    let value = value.replace(',', "");
    let number = |text: &str| text.trim().parse::<i64>().ok();
    Some(if let Some(n) = value.strip_prefix('>') {
        Range {
            min: Some(number(n)?.checked_add(1)?),
            max: None,
        }
    } else if let Some(n) = value.strip_prefix('<') {
        Range {
            min: None,
            max: Some(number(n)?.checked_sub(1)?),
        }
    } else if let Some((from, to)) = value.split_once('-') {
        Range {
            min: Some(number(from)?),
            max: Some(number(to)?),
        }
    } else {
        let n = number(&value)?;
        Range {
            min: Some(n),
            max: Some(n),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn term(negate: bool, kind: TermKind) -> Term {
        Term { negate, kind }
    }

    fn text(s: &str) -> TermKind {
        TermKind::Text(s.to_string())
    }

    #[test]
    fn words_phrases_and_exclusions() {
        assert_eq!(
            parse(r#"  slow  "burn here" -angst -"major death" - "" "#),
            [
                term(false, text("slow")),
                term(false, text("burn here")),
                term(true, text("angst")),
                term(true, text("major death")),
            ]
        );
    }

    #[test]
    fn fields_take_names_with_quotes_for_spaces() {
        assert_eq!(
            parse(r#"Fandom:sherlock tag:"Hurt/Comfort" -creators:someone title:x summary:y"#),
            [
                term(false, TermKind::Tag(TagKind::Fandom, "sherlock".into())),
                term(
                    false,
                    TermKind::Tag(TagKind::Additional, "Hurt/Comfort".into())
                ),
                term(true, TermKind::Author("someone".into())),
                term(false, TermKind::Title("x".into())),
                term(false, TermKind::Summary("y".into())),
            ]
        );
    }

    #[test]
    fn fixed_values_for_rating_category_warning_and_complete() {
        let kinds: Vec<TermKind> = parse(
            "rating:t rating:explicit category:MM category:f/f warning:none warning:death complete:1 complete:no",
        )
        .into_iter()
        .map(|term| term.kind)
        .collect();
        assert_eq!(
            kinds,
            [
                TermKind::Rating(Rating::Teen),
                TermKind::Rating(Rating::Explicit),
                TermKind::TagIs(TagKind::Category, "M/M"),
                TermKind::TagIs(TagKind::Category, "F/F"),
                TermKind::TagIs(TagKind::Warning, NO_WARNINGS),
                TermKind::Tag(TagKind::Warning, "death".into()),
                TermKind::Complete(true),
                TermKind::Complete(false),
            ]
        );
    }

    #[test]
    fn counts_as_on_ao3() {
        let range = |min, max| Range { min, max };
        let kinds: Vec<TermKind> =
            parse("words:>1000 words<5,000 words:1000-2000 chapters:3 words>9")
                .into_iter()
                .map(|term| term.kind)
                .collect();
        assert_eq!(
            kinds,
            [
                TermKind::Words(range(Some(1001), None)),
                TermKind::Words(range(None, Some(4999))),
                TermKind::Words(range(Some(1000), Some(2000))),
                TermKind::Chapters(range(Some(3), Some(3))),
                TermKind::Words(range(Some(10), None)),
            ]
        );
    }

    #[test]
    fn anything_else_is_plain_text() {
        assert_eq!(
            parse(r#"foo:bar rating:x words:lots complete:maybe a<b "fandom:x" fandom:"#),
            [
                term(false, text("foo:bar")),
                term(false, text("rating:x")),
                term(false, text("words:lots")),
                term(false, text("complete:maybe")),
                term(false, text("a<b")),
                term(false, text("fandom:x")),
                term(false, text("fandom:")),
            ]
        );
    }
}
