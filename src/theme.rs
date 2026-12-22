//! Themes: the colors of every page, and the width and line spacing of the text.
//! The built-in themes live here. The one in use is named in `config.toml`, and
//! `/theme.css` turns it into the CSS variables that `style.css` uses.

/// A color as `#rrggbb`.
type Color = &'static str;

#[derive(Debug, PartialEq)]
pub struct Theme {
    pub name: &'static str,
    pub colors: Colors,
    /// The width of the text, in rem.
    pub width: f64,
    /// The line height.
    pub spacing: f64,
}

#[derive(Debug, PartialEq)]
pub struct Colors {
    pub bg: Color,
    /// Bars and fields set on the page, such as buttons.
    pub surface: Color,
    pub text: Color,
    /// Less important text, such as counts and dates.
    pub muted: Color,
    pub border: Color,
    /// Links and the chosen control.
    pub accent: Color,
    pub header_bg: Color,
    pub header_text: Color,
    /// The links in the header.
    pub header_muted: Color,
    pub header_border: Color,
}

/// The width and spacing every built-in theme starts with: about 105 characters
/// per line, and AO3's line height.
const WIDTH: f64 = 52.5;
const SPACING: f64 = 1.5;

/// A theme whose header is the surface color, with the page's own text colors.
const fn plain(
    name: &'static str,
    [bg, surface, text, muted, border, accent]: [Color; 6],
) -> Theme {
    Theme {
        name,
        colors: Colors {
            bg,
            surface,
            text,
            muted,
            border,
            accent,
            header_bg: surface,
            header_text: text,
            header_muted: muted,
            header_border: border,
        },
        width: WIDTH,
        spacing: SPACING,
    }
}

/// The first is the default.
pub const BUILT_IN: [Theme; 5] = [
    plain(
        "Paper",
        [
            "#fbf8f1", "#f3eee3", "#2b2a27", "#7a756b", "#ddd6c6", "#8a3b2f",
        ],
    ),
    plain(
        "White",
        [
            "#ffffff", "#f4f5f7", "#1c1c1e", "#6b7078", "#dfe1e5", "#1a5fb4",
        ],
    ),
    plain(
        "Sepia",
        [
            "#f4ecd8", "#ebe1c7", "#5b4636", "#8d7a66", "#d9cba9", "#96512a",
        ],
    ),
    // White page, dark red links, and the red header bar.
    Theme {
        name: "AO3",
        colors: Colors {
            bg: "#ffffff",
            surface: "#f2f2f2",
            text: "#222222",
            muted: "#555555",
            border: "#cccccc",
            accent: "#990000",
            header_bg: "#990000",
            header_text: "#ffffff",
            header_muted: "#ffffff",
            header_border: "#770000",
        },
        width: WIDTH,
        spacing: SPACING,
    },
    plain(
        "Night",
        [
            "#111316", "#1a1d21", "#c5c9cf", "#858b94", "#2a2e34", "#7fa8d8",
        ],
    ),
];

/// The theme with this name. An unknown name is the default theme.
pub fn find(name: &str) -> &'static Theme {
    BUILT_IN
        .iter()
        .find(|theme| theme.name == name)
        .unwrap_or(&BUILT_IN[0])
}

impl Theme {
    /// The theme as CSS variables on `:root`.
    pub fn css(&self) -> String {
        let c = &self.colors;
        let scheme = if is_dark(c.bg) { "dark" } else { "light" };
        format!(
            ":root {{\n  color-scheme: {scheme};\n  --bg: {};\n  --surface: {};\n  --text: {};\n  \
             --muted: {};\n  --border: {};\n  --accent: {};\n  --header-bg: {};\n  \
             --header-text: {};\n  --header-muted: {};\n  --header-border: {};\n  \
             --width: {}rem;\n  --spacing: {};\n}}\n",
            c.bg,
            c.surface,
            c.text,
            c.muted,
            c.border,
            c.accent,
            c.header_bg,
            c.header_text,
            c.header_muted,
            c.header_border,
            self.width,
            self.spacing,
        )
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

    #[test]
    fn paper_is_the_default_and_unknown_names_fall_back_to_it() {
        assert_eq!(find("Night").name, "Night");
        assert_eq!(find("Nope").name, "Paper");
        assert_eq!(find("").name, "Paper");
    }

    #[test]
    fn names_are_unique() {
        for (i, theme) in BUILT_IN.iter().enumerate() {
            assert!(BUILT_IN[..i].iter().all(|other| other.name != theme.name));
        }
    }

    #[test]
    fn css_sets_every_variable() {
        let css = find("AO3").css();
        for line in [
            "color-scheme: light;",
            "--bg: #ffffff;",
            "--accent: #990000;",
            "--header-bg: #990000;",
            "--header-text: #ffffff;",
            "--width: 52.5rem;",
            "--spacing: 1.5;",
        ] {
            assert!(css.contains(line), "{line} in {css}");
        }
    }

    #[test]
    fn only_night_is_dark() {
        for theme in &BUILT_IN {
            assert_eq!(
                is_dark(theme.colors.bg),
                theme.name == "Night",
                "{}",
                theme.name
            );
        }
    }
}
