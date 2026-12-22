//! Themes: the colors of every page, and how the reading text is set.
//! The built-in themes live here. Your own themes and the name of the one in use
//! are in `config.toml`. `/theme.css` turns the theme in use into the CSS
//! variables that `style.css` uses.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// Every value is a color (`#rrggbb`), a number within its [`Range`], or a font.
/// A missing value is the default theme's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub bg: String,
    /// Bars and fields set on the page, such as buttons.
    pub surface: String,
    pub text: String,
    /// Less important text, such as counts and dates.
    pub muted: String,
    pub border: String,
    /// Links and the chosen control.
    pub accent: String,
    pub header_bg: String,
    pub header_text: String,
    /// The links in the header.
    pub header_muted: String,
    pub header_border: String,
    /// The reading text, as a percentage of the browser's text size.
    pub text_size: f64,
    /// `sans`, `serif`, `mono`, or the name of a font on this computer.
    pub font: String,
    /// The width of the reading text, in rem.
    pub width: f64,
    pub line_height: f64,
    /// The space after a paragraph, in em.
    pub paragraph_spacing: f64,
    /// The first line of a paragraph, in em.
    pub indent: f64,
    pub justify: bool,
}

/// The values a number may take. `step` is for the form.
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

pub const TEXT_SIZE: Range = Range {
    min: 75.0,
    max: 200.0,
    step: 5.0,
};
pub const WIDTH: Range = Range {
    min: 30.0,
    max: 90.0,
    step: 0.5,
};
pub const LINE_HEIGHT: Range = Range {
    min: 1.0,
    max: 2.5,
    step: 0.05,
};
pub const PARAGRAPH_SPACING: Range = Range {
    min: 0.0,
    max: 3.0,
    step: 0.1,
};
pub const INDENT: Range = Range {
    min: 0.0,
    max: 4.0,
    step: 0.5,
};

/// The longest name of a theme or a font.
const MAX_NAME: usize = 40;

/// The font stacks behind `sans`, `serif`, and `mono`. A font named by hand
/// falls back to sans.
pub const FONTS: [(&str, &str); 3] = [
    (
        "sans",
        r#"system-ui, -apple-system, "Segoe UI", sans-serif"#,
    ),
    (
        "serif",
        r#"Georgia, "Noto Serif", "Times New Roman", serif"#,
    ),
    ("mono", r#"ui-monospace, "Cascadia Mono", Menlo, monospace"#),
];

/// A theme whose header is the surface color, with the page's own text colors,
/// and AO3's text: sans, about 105 characters per line, and a line height of 1.5.
fn plain(name: &str, [bg, surface, text, muted, border, accent]: [&str; 6]) -> Theme {
    Theme {
        name: name.to_string(),
        bg: bg.to_string(),
        surface: surface.to_string(),
        text: text.to_string(),
        muted: muted.to_string(),
        border: border.to_string(),
        accent: accent.to_string(),
        header_bg: surface.to_string(),
        header_text: text.to_string(),
        header_muted: muted.to_string(),
        header_border: border.to_string(),
        text_size: 100.0,
        font: "sans".to_string(),
        width: 52.5,
        line_height: 1.5,
        paragraph_spacing: 1.0,
        indent: 0.0,
        justify: false,
    }
}

/// The default: a cool white page, blue links, and a soft blue header bar.
fn snow(name: &str) -> Theme {
    Theme {
        header_bg: "#4a78a8".to_string(),
        header_text: "#ffffff".to_string(),
        header_muted: "#dce7f3".to_string(),
        header_border: "#3d6893".to_string(),
        ..plain(
            name,
            [
                "#f9fbfd", "#edf2f8", "#1f2933", "#66727f", "#d6dee8", "#2a62a8",
            ],
        )
    }
}

impl Default for Theme {
    fn default() -> Self {
        snow("")
    }
}

/// The first is the default. They cannot be changed, only copied.
pub static BUILT_IN: LazyLock<[Theme; 7]> = LazyLock::new(|| {
    [
        snow("Snow"),
        // White page, dark red links, and the red header bar.
        Theme {
            header_bg: "#990000".to_string(),
            header_text: "#ffffff".to_string(),
            header_muted: "#ffffff".to_string(),
            header_border: "#770000".to_string(),
            ..plain(
                "AO3",
                [
                    "#ffffff", "#f2f2f2", "#222222", "#555555", "#cccccc", "#990000",
                ],
            )
        },
        // A pale lichen page, moss-green links, and a deep moss header bar.
        Theme {
            header_bg: "#2f4a2b".to_string(),
            header_text: "#f1f4ec".to_string(),
            header_muted: "#c3cfba".to_string(),
            header_border: "#243a21".to_string(),
            ..plain(
                "Moss",
                [
                    "#f5f6f0", "#eaede3", "#252a23", "#687062", "#d5dacb", "#4a7536",
                ],
            )
        },
        plain(
            "Paper",
            [
                "#fbf8f1", "#f3eee3", "#2b2a27", "#7a756b", "#ddd6c6", "#8a3b2f",
            ],
        ),
        plain(
            "Sepia",
            [
                "#f4ecd8", "#ebe1c7", "#5b4636", "#8d7a66", "#d9cba9", "#96512a",
            ],
        ),
        plain(
            "Night",
            [
                "#111316", "#1a1d21", "#c5c9cf", "#858b94", "#2a2e34", "#7fa8d8",
            ],
        ),
        // Warm and dark: a brown-black page, off-white text, and straw links.
        plain(
            "Nest",
            [
                "#1b1814", "#24201b", "#ddd3c4", "#9a8f80", "#3a342c", "#d4a85a",
            ],
        ),
    ]
});

pub fn is_built_in(name: &str) -> bool {
    BUILT_IN.iter().any(|theme| same_name(&theme.name, name))
}

/// Names are compared without case, so "night" is taken by Night.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The built-in themes, then your own. One of yours is left out if something
/// in it is wrong, or if an earlier theme has its name.
pub fn all(custom: &[Theme]) -> Vec<&Theme> {
    let mut themes: Vec<&Theme> = BUILT_IN.iter().collect();
    for theme in custom {
        if theme.check().is_ok() && !themes.iter().any(|t| same_name(&t.name, &theme.name)) {
            themes.push(theme);
        }
    }
    themes
}

/// Themes as `[[themes]]` tables, the way `config.toml` keeps them.
#[derive(Serialize, Deserialize)]
struct Tables {
    #[serde(default)]
    themes: Vec<Theme>,
}

/// Themes pasted as TOML, each one checked. A missing value is the default theme's.
pub fn parse(text: &str) -> Result<Vec<Theme>, String> {
    let tables: Tables = toml::from_str(text)
        .map_err(|error| format!("This is not a theme in TOML: {}", error.message()))?;
    if tables.themes.is_empty() {
        return Err("Paste a theme that starts with [[themes]].".to_string());
    }
    for theme in &tables.themes {
        theme.check().map_err(|problem| match theme.name.as_str() {
            "" => problem,
            name => format!("{name}: {problem}"),
        })?;
    }
    Ok(tables.themes)
}

/// The theme with this name. An unknown name is the default theme.
pub fn find<'a>(custom: &'a [Theme], name: &str) -> &'a Theme {
    all(custom)
        .into_iter()
        .find(|theme| theme.name == name)
        .unwrap_or(&BUILT_IN[0])
}

impl Theme {
    /// What is wrong with the theme, said for the person who made it.
    pub fn check(&self) -> Result<(), String> {
        let name = &self.name;
        if name.trim().is_empty() || name.trim() != name {
            return Err("A theme needs a name, without spaces around it.".to_string());
        }
        if name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
            return Err(format!("A name has up to {MAX_NAME} characters."));
        }
        for (label, _, color) in self.colors() {
            if !is_color(color) {
                return Err(format!("{label} is not a color like #12ab34."));
            }
        }
        for (label, value, range) in self.numbers() {
            if !(range.min..=range.max).contains(&value) {
                return Err(format!("{label} goes from {} to {}.", range.min, range.max));
            }
        }
        if !is_font(&self.font) {
            return Err(format!(
                "Font is sans, serif, mono, or a font's name: up to {MAX_NAME} letters, \
                 digits, spaces, and - _ ."
            ));
        }
        Ok(())
    }

    /// The colors, with their labels in the editor and their keys. A key with
    /// `-` for `_` is the name of its CSS variable.
    pub fn colors(&self) -> [(&'static str, &'static str, &str); 10] {
        [
            ("Background", "bg", &self.bg),
            ("Surface", "surface", &self.surface),
            ("Text", "text", &self.text),
            ("Muted text", "muted", &self.muted),
            ("Border", "border", &self.border),
            ("Accent", "accent", &self.accent),
            ("Header", "header_bg", &self.header_bg),
            ("Header text", "header_text", &self.header_text),
            ("Header links", "header_muted", &self.header_muted),
            ("Header border", "header_border", &self.header_border),
        ]
    }

    fn numbers(&self) -> [(&'static str, f64, &'static Range); 5] {
        [
            ("Text size", self.text_size, &TEXT_SIZE),
            ("Width", self.width, &WIDTH),
            ("Line height", self.line_height, &LINE_HEIGHT),
            (
                "Paragraph spacing",
                self.paragraph_spacing,
                &PARAGRAPH_SPACING,
            ),
            ("Indent", self.indent, &INDENT),
        ]
    }

    /// The theme as TOML to copy: a `[[themes]]` table, for the Themes page or `config.toml`.
    pub fn to_toml(&self) -> String {
        toml::to_string(&Tables {
            themes: vec![self.clone()],
        })
        .expect("a theme serializes")
    }

    /// The theme as CSS variables on `:root`. Only for a theme that passes [`Theme::check`].
    pub fn css(&self) -> String {
        let variables: String = self
            .variables()
            .iter()
            .map(|(name, value)| format!("  {name}: {value};\n"))
            .collect();
        format!(":root {{\n{variables}}}\n")
    }

    /// The CSS variables, by name. Also set on the editor's preview.
    pub fn variables(&self) -> [(&'static str, String); 18] {
        let scheme = if is_dark(&self.bg) { "dark" } else { "light" };
        [
            ("color-scheme", scheme.to_string()),
            ("--bg", self.bg.clone()),
            ("--surface", self.surface.clone()),
            ("--text", self.text.clone()),
            ("--muted", self.muted.clone()),
            ("--border", self.border.clone()),
            ("--accent", self.accent.clone()),
            ("--header-bg", self.header_bg.clone()),
            ("--header-text", self.header_text.clone()),
            ("--header-muted", self.header_muted.clone()),
            ("--header-border", self.header_border.clone()),
            ("--text-size", format!("{}rem", self.text_size / 100.0)),
            ("--font", font_stack(&self.font)),
            ("--width", format!("{}rem", self.width)),
            ("--line-height", self.line_height.to_string()),
            (
                "--paragraph-spacing",
                format!("{}em", self.paragraph_spacing),
            ),
            ("--indent", format!("{}em", self.indent)),
            (
                "--align",
                if self.justify { "justify" } else { "start" }.to_string(),
            ),
        ]
    }
}

fn is_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// A font name goes into the CSS in quotes, so it may not hold quotes or other punctuation.
fn is_font(value: &str) -> bool {
    value.trim() == value
        && !value.is_empty()
        && value.chars().count() <= MAX_NAME
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

pub fn font_stack(font: &str) -> String {
    match FONTS.iter().find(|(name, _)| *name == font) {
        Some((_, stack)) => stack.to_string(),
        None => format!("\"{font}\", {}", FONTS[0].1),
    }
}

/// Whether text on this background should be light, so the browser draws its
/// own controls and scrollbars dark.
fn is_dark(color: &str) -> bool {
    let channel = |at: usize| {
        let value = u8::from_str_radix(&color[at..at + 2], 16).expect("a #rrggbb color");
        f64::from(value) / 255.0
    };
    let luma = 0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5);
    luma < 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Theme {
        Theme {
            name: name.to_string(),
            ..Theme::default()
        }
    }

    fn names<'a>(themes: &[&'a Theme]) -> Vec<&'a str> {
        themes.iter().map(|theme| theme.name.as_str()).collect()
    }

    #[test]
    fn moss_is_the_default_and_unknown_names_fall_back_to_it() {
        assert_eq!(find(&[], "Night").name, "Night");
        assert_eq!(find(&[], "Nope").name, "Snow");
        assert_eq!(find(&[], "").name, "Snow");
    }

    #[test]
    fn the_built_in_themes_pass_their_own_checks() {
        for theme in BUILT_IN.iter() {
            assert_eq!(theme.check(), Ok(()), "{}", theme.name);
        }
    }

    #[test]
    fn your_own_themes_come_after_the_built_in_ones() {
        let custom = [named("Mine")];
        assert_eq!(
            names(&all(&custom)),
            [
                "Snow", "AO3", "Moss", "Paper", "Sepia", "Night", "Nest", "Mine"
            ]
        );
        assert_eq!(find(&custom, "Mine").name, "Mine");
    }

    #[test]
    fn a_broken_or_repeated_theme_is_left_out() {
        let broken = Theme {
            bg: "red".to_string(),
            ..named("Broken")
        };
        let custom = [broken, named("night"), named("Mine"), named("MINE")];
        assert_eq!(
            names(&all(&custom)),
            [
                "Snow", "AO3", "Moss", "Paper", "Sepia", "Night", "Nest", "Mine"
            ]
        );
        assert_eq!(find(&custom, "Broken").name, "Snow");
    }

    #[test]
    fn check_says_what_is_wrong() {
        let wrong = |theme: Theme| theme.check().unwrap_err();
        assert!(wrong(named("")).contains("name"));
        assert!(wrong(named(" Mine")).contains("name"));
        assert!(wrong(named(&"x".repeat(41))).contains("40"));
        for accent in ["#12345", "#12345g", "red", "#1234567"] {
            let theme = Theme {
                accent: accent.to_string(),
                ..named("A")
            };
            assert!(wrong(theme).contains("Accent"), "{accent}");
        }
        let narrow = Theme {
            width: 10.0,
            ..named("A")
        };
        assert!(wrong(narrow).contains("Width goes from 30 to 90"));
        let unset = Theme {
            line_height: f64::NAN,
            ..named("A")
        };
        assert!(wrong(unset).contains("Line height"));
        for font in ["", " serif", "Evil\"; } body { x", "a{b}", "A<b>"] {
            let theme = Theme {
                font: font.to_string(),
                ..named("A")
            };
            assert!(wrong(theme).contains("Font"), "{font}");
        }
        for font in ["serif", "Noto Serif CJK SC", "思源宋体", "Iosevka-Term"] {
            let theme = Theme {
                font: font.to_string(),
                ..named("A")
            };
            assert_eq!(theme.check(), Ok(()), "{font}");
        }
    }

    #[test]
    fn css_sets_every_variable() {
        let theme = Theme {
            text_size: 125.0,
            font: "Noto Serif CJK SC".to_string(),
            justify: true,
            indent: 2.0,
            ..find(&[], "AO3").clone()
        };
        let css = theme.css();
        for line in [
            "color-scheme: light;",
            "--bg: #ffffff;",
            "--accent: #990000;",
            "--header-bg: #990000;",
            "--header-text: #ffffff;",
            "--text-size: 1.25rem;",
            r#"--font: "Noto Serif CJK SC", system-ui"#,
            "--width: 52.5rem;",
            "--line-height: 1.5;",
            "--paragraph-spacing: 1em;",
            "--indent: 2em;",
            "--align: justify;",
        ] {
            assert!(css.contains(line), "{line} in {css}");
        }
        let snow = find(&[], "Snow").css();
        assert!(snow.contains("--align: start;"), "{snow}");
        assert!(snow.contains("--font: system-ui"), "{snow}");
        assert!(snow.contains("--header-bg: #4a78a8;"), "{snow}");
    }

    #[test]
    fn only_night_and_nest_are_dark() {
        for theme in BUILT_IN.iter() {
            let dark = matches!(theme.name.as_str(), "Night" | "Nest");
            assert_eq!(is_dark(&theme.bg), dark, "{}", theme.name);
        }
    }

    #[test]
    fn a_saved_theme_reads_back_and_missing_values_are_the_defaults() {
        let theme = Theme {
            justify: true,
            ..find(&[], "Night").clone()
        };
        let text = toml::to_string(&theme).unwrap();
        assert_eq!(toml::from_str::<Theme>(&text).unwrap(), theme);

        let partial: Theme = toml::from_str("name = \"Mine\"\nbg = \"#000000\"\n").unwrap();
        assert_eq!(partial.bg, "#000000");
        assert_eq!(partial.text, BUILT_IN[0].text);
        assert_eq!(partial.width, 52.5);
    }

    #[test]
    fn a_copied_theme_pastes_back() {
        let theme = Theme {
            indent: 1.5,
            ..named("Example")
        };
        let text = theme.to_toml();
        assert!(
            text.starts_with("[[themes]]\nname = \"Example\"\n"),
            "{text}"
        );
        assert_eq!(parse(&text), Ok(vec![theme.clone()]));
        let two = format!("{text}\n{}", find(&[], "Night").to_toml());
        assert_eq!(parse(&two), Ok(vec![theme, find(&[], "Night").clone()]));

        let partial = parse("[[themes]]\nname = \"Mine\"\naccent = \"#123456\"\n").unwrap();
        assert_eq!(partial[0].accent, "#123456");
        assert_eq!(partial[0].bg, BUILT_IN[0].bg);
    }

    #[test]
    fn a_pasted_mistake_is_explained() {
        for (text, problem) in [
            ("[[themes]\n", "This is not a theme in TOML: "),
            (
                "name = \"Mine\"\n",
                "Paste a theme that starts with [[themes]].",
            ),
            ("", "Paste a theme that starts with [[themes]]."),
            (
                "[[themes]]\nname = \"Mine\"\nwidth = 9\n",
                "Mine: Width goes from 30 to 90.",
            ),
            (
                "[[themes]]\nname = \"Mine\"\nwidth = \"wide\"\n",
                "This is not a theme in TOML: ",
            ),
            ("[[themes]]\nbg = \"#000000\"\n", "A theme needs a name"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.starts_with(problem), "{text:?}: {error}");
        }
    }
}
