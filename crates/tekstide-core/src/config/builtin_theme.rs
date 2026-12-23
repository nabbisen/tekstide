//! **RFC-083 T1 and T2 (review 760).** The three built-in themes, as values with their rules: dark,
//! light and high contrast. Each gives its window palette (the eight roles), its terminal palette,
//! its minimums (one per [`ContrastFor`]) and its name in the configuration file.
//!
//! **`[theme] base` (slice B) connects it:** the guard measures at the chosen theme's minimums, the
//! eight color keys sit over its palette, and the terminal draws in its terminal palette (and only
//! that: the color keys never reach the terminal). Dark **is** [`Palette::default`] and
//! [`TerminalPalette::default`], so the default look cannot drift from the dark theme's.
//!
//! The rules each theme meets are held by tests (`config/tests/builtin_themes.rs` and
//! `terminal_palette.rs`), one function over every theme: the window's [`CONTRAST_RULES`] at the
//! theme's minimums, the dialog border's termination property, the terminal's named colors at the
//! theme's text minimum, and D8's twin rule. A color is not a value to tune here without those.

use super::appearance::{Colour, ContrastFor, Palette, TerminalPalette};

/// A built-in theme. The names in the configuration file are [`Self::config_name`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum BuiltInTheme {
    /// The default: `[theme] base` absent means this.
    #[default]
    Dark,
    Light,
    HighContrast,
}

const fn grey(level: f32) -> Colour {
    Colour::rgb(level, level, level)
}

impl BuiltInTheme {
    pub const ALL: [BuiltInTheme; 3] = [
        BuiltInTheme::Dark,
        BuiltInTheme::Light,
        BuiltInTheme::HighContrast,
    ];

    /// The word `[theme] base` takes: `"dark"`, `"light"`, `"high-contrast"`, and no other.
    pub const fn config_name(self) -> &'static str {
        match self {
            BuiltInTheme::Dark => "dark",
            BuiltInTheme::Light => "light",
            BuiltInTheme::HighContrast => "high-contrast",
        }
    }

    /// Exactly the three names, case-sensitive. `"system"` is not one (RFC-083 T4).
    pub fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|theme| theme.config_name() == name)
    }

    /// The window's eight roles. Dark's are [`Palette::default`].
    pub fn palette(self) -> Palette {
        match self {
            BuiltInTheme::Dark => Palette::default(),
            BuiltInTheme::Light => Palette {
                background: grey(0.98),
                foreground: grey(0.10),
                // Dark's accent: 3.62:1 on the dimmed window whatever the background is, so the
                // dialog border's rule always holds (the take-back loop relies on it).
                accent: Colour::rgb(0.30, 0.60, 1.0),
                border_default: grey(0.62),
                border_focused: Colour::rgb(0.0, 0.31, 0.69),
                surface_elevated: Colour::rgb(0.93, 0.93, 0.94),
                scrim: Colour::rgba(0.0, 0.0, 0.0, 0.75),
                scrollbar_handle: grey(0.45),
            },
            BuiltInTheme::HighContrast => Palette {
                background: grey(0.0),
                foreground: grey(1.0),
                accent: Colour::rgb(1.0, 0.85, 0.0),
                border_default: grey(0.75),
                border_focused: Colour::rgb(1.0, 0.85, 0.0),
                surface_elevated: grey(0.10),
                scrim: Colour::rgba(0.0, 0.0, 0.0, 0.75),
                scrollbar_handle: grey(0.70),
            },
        }
    }

    /// The terminal's colors. Each background is the theme's window `background`, so the terminal
    /// and the window are one ground. Dark's is [`TerminalPalette::default`].
    pub fn terminal_palette(self) -> TerminalPalette {
        match self {
            BuiltInTheme::Dark => TerminalPalette::default(),
            BuiltInTheme::Light => TerminalPalette {
                background: grey(0.98),
                foreground: grey(0.10),
                named: [
                    Colour::rgb(0.0, 0.0, 0.0),    // Black
                    Colour::rgb(0.60, 0.0, 0.0),   // Red
                    Colour::rgb(0.0, 0.40, 0.0),   // Green
                    Colour::rgb(0.45, 0.35, 0.0),  // Yellow
                    Colour::rgb(0.0, 0.20, 0.80),  // Blue
                    Colour::rgb(0.55, 0.0, 0.55),  // Magenta
                    Colour::rgb(0.0, 0.38, 0.42),  // Cyan
                    grey(0.98),                    // White
                    grey(0.40),                    // Bright Black
                    Colour::rgb(0.88, 0.12, 0.12), // Bright Red
                    Colour::rgb(0.0, 0.50, 0.25),  // Bright Green
                    Colour::rgb(0.62, 0.33, 0.0),  // Bright Yellow
                    Colour::rgb(0.25, 0.38, 1.0),  // Bright Blue
                    Colour::rgb(0.75, 0.15, 0.75), // Bright Magenta
                    Colour::rgb(0.0, 0.45, 0.62),  // Bright Cyan
                    grey(1.0),                     // Bright White
                ],
            },
            BuiltInTheme::HighContrast => TerminalPalette {
                background: grey(0.0),
                foreground: grey(1.0),
                named: [
                    Colour::rgb(0.0, 0.0, 0.0),    // Black
                    Colour::rgb(1.0, 0.42, 0.42),  // Red
                    Colour::rgb(0.25, 0.85, 0.25), // Green
                    Colour::rgb(0.85, 0.85, 0.0),  // Yellow
                    Colour::rgb(0.45, 0.60, 1.0),  // Blue
                    Colour::rgb(0.95, 0.45, 0.95), // Magenta
                    Colour::rgb(0.0, 0.85, 0.85),  // Cyan
                    grey(0.80),                    // White
                    grey(0.60),                    // Bright Black
                    Colour::rgb(1.0, 0.65, 0.65),  // Bright Red
                    Colour::rgb(0.62, 1.0, 0.62),  // Bright Green
                    Colour::rgb(1.0, 1.0, 0.55),   // Bright Yellow
                    Colour::rgb(0.68, 0.80, 1.0),  // Bright Blue
                    Colour::rgb(1.0, 0.72, 1.0),   // Bright Magenta
                    Colour::rgb(0.60, 1.0, 1.0),   // Bright Cyan
                    grey(1.0),                     // Bright White
                ],
            },
        }
    }

    /// The theme's minimum for one kind of rule. **Dark and light** hold the ordinary ones
    /// ([`ContrastFor::minimum`]: 4.5:1 for text, 3:1 for the rest). **High contrast holds 7:1 for
    /// text and 4.5:1 for the focus border, a scrollbar's handle and a dialog's border:** its name
    /// is earned by these numbers.
    ///
    /// **High contrast names each of the four purposes, with no wildcard** (review 760): a new
    /// [`ContrastFor`] does not compile until someone gives it this theme's number, instead of
    /// silently getting 4.5 where a text rule needs 7.
    pub fn minimum(self, purpose: ContrastFor) -> f32 {
        match self {
            BuiltInTheme::Dark | BuiltInTheme::Light => purpose.minimum(),
            BuiltInTheme::HighContrast => match purpose {
                ContrastFor::Text => 7.0,
                ContrastFor::FocusIndicator => 4.5,
                ContrastFor::ScrollbarHandle => 4.5,
                ContrastFor::DialogBorder => 4.5,
            },
        }
    }
}
