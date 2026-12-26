//! **RFC-083 T4 (review 765): `[theme] base = "system"`.** What the file says ([`ThemeChoice`]), and how the
//! system's answer turns it into one of the built-in themes ([`resolve_system_theme`]).
//!
//! `"system"` is **not a fourth theme.** It chooses dark or light from what the system says, and the theme
//! it resolves to is what everything else uses: the colors your `[theme]` keys sit over, the guard's
//! minimums, the lines that name a theme, and the terminal's palette. **High contrast is never chosen by
//! the system**: it is chosen by name only, and [`resolve_system_theme`] cannot return it.
//!
//! The resolution is one pure function with the **platform passed in as a value, not a `cfg`**, so a test
//! on any machine runs every row of the table:
//!
//! | Platform, and what the system said | In force | The board's line |
//! | --- | --- | --- |
//! | Linux, `Light` | light | none |
//! | Linux, `Dark` | dark | none |
//! | Linux, `NotSaid` (no portal, no namespace, no preference) | dark | *not said* |
//! | macOS, `Light` | light | none |
//! | macOS, `Dark` | dark | none |
//! | macOS, `NotSaid` | dark | *not said* |
//!
//! **macOS resolves as Linux does** (review 769, RFC-083 T4 slice E). It once read the setting only when
//! Tekstide started and said so (review 766: `iced` pins a window's appearance to the mode of the program's
//! theme, and a pinned window stops hearing the system); the application's own theme type has no mode under
//! `"system"`, so the window is not pinned and a change is heard (`rfcs/handoffs/083-t4-spike.md`, macOS).
//! The platform is still a value, so a test on any machine runs every row.
use super::builtin_theme::BuiltInTheme;

/// What `[theme] base` says: one built-in theme by name, or `"system"`.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ThemeChoice {
    /// `"dark"`, `"light"` or `"high-contrast"`.
    Fixed(BuiltInTheme),
    /// `"system"`: dark or light, as the system says (see [`resolve_system_theme`]).
    System,
}

impl Default for ThemeChoice {
    /// `[theme] base` absent means dark.
    fn default() -> Self {
        ThemeChoice::Fixed(BuiltInTheme::Dark)
    }
}

impl From<BuiltInTheme> for ThemeChoice {
    fn from(theme: BuiltInTheme) -> Self {
        ThemeChoice::Fixed(theme)
    }
}

impl ThemeChoice {
    /// The four choices, in the order the theme picker lists them: the three themes, then the system.
    pub const ALL: [ThemeChoice; 4] = [
        ThemeChoice::Fixed(BuiltInTheme::Dark),
        ThemeChoice::Fixed(BuiltInTheme::Light),
        ThemeChoice::Fixed(BuiltInTheme::HighContrast),
        ThemeChoice::System,
    ];

    /// The word `[theme] base` takes: `"dark"`, `"light"`, `"high-contrast"` or `"system"`.
    pub const fn config_name(self) -> &'static str {
        match self {
            ThemeChoice::Fixed(theme) => theme.config_name(),
            ThemeChoice::System => "system",
        }
    }

    /// Exactly the four names, case-sensitive.
    pub fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|choice| choice.config_name() == name)
    }
}

/// The platforms this resolution tells apart. A value, so a test can pass either.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SystemPlatform {
    /// Every platform but macOS: the desktop portal's answer is the system's.
    Linux,
    /// macOS: resolved as Linux is, since review 769 (it used to be read at startup only).
    MacOs,
}

impl SystemPlatform {
    /// The platform this build runs on.
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            SystemPlatform::MacOs
        } else {
            SystemPlatform::Linux
        }
    }
}

/// What the system said about light or dark, once it has answered.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SystemAnswer {
    Light,
    Dark,
    /// Nothing usable: no portal, no namespace, "no preference", or an answer that has not come. The API
    /// cannot tell these apart, so neither can this.
    NotSaid,
}

/// The status the board states about what `"system"` resolved to: not a refused setting.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SystemNote {
    /// The system did not say light or dark; dark is in force.
    NotSaid,
}

impl SystemNote {
    /// The word the catalog selects its line by.
    pub const fn config_name(self) -> &'static str {
        match self {
            SystemNote::NotSaid => "not-said",
        }
    }
}

/// What `"system"` is in force as.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SystemResolution {
    /// Dark or light, never high contrast.
    pub theme: BuiltInTheme,
    /// Why it is dark when the system did not say it: the board's line. `None` when the system said.
    pub note: Option<SystemNote>,
}

impl SystemResolution {
    /// Before the system's first answer: dark, with no line (the window starts there).
    pub const STARTUP: SystemResolution = SystemResolution {
        theme: BuiltInTheme::Dark,
        note: None,
    };

    /// The word the picker's fourth row selects its label by: `light`, `dark` or `not-said`. The *at start*
    /// note is a line on the board, not a state of the row: the row says what is in force.
    pub const fn state_name(self) -> &'static str {
        match (self.note, self.theme) {
            (Some(SystemNote::NotSaid), _) => "not-said",
            (_, BuiltInTheme::Light) => "light",
            (_, _) => "dark",
        }
    }
}

/// **The one resolution.** See the module's table. Pure, and total: it cannot return high contrast.
pub const fn resolve_system_theme(
    platform: SystemPlatform,
    answer: SystemAnswer,
) -> SystemResolution {
    match (platform, answer) {
        (_, SystemAnswer::NotSaid) => SystemResolution {
            theme: BuiltInTheme::Dark,
            note: Some(SystemNote::NotSaid),
        },
        (SystemPlatform::Linux | SystemPlatform::MacOs, SystemAnswer::Light) => SystemResolution {
            theme: BuiltInTheme::Light,
            note: None,
        },
        (SystemPlatform::Linux | SystemPlatform::MacOs, SystemAnswer::Dark) => SystemResolution {
            theme: BuiltInTheme::Dark,
            note: None,
        },
    }
}
