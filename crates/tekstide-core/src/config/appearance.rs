//! **RFC-054 PR-054-B.** What the window looks like, as a user may set it: seven
//! colour roles, a font family, three font sizes.
//!
//! This is the *pure* half. It owns the shipped palette and sizes (so
//! `Theme::default` and the validator can never disagree about what "the
//! default" is), the colour grammar, the contrast arithmetic, and the rule that
//! a configured pair below its minimum ([`MIN_TEXT_CONTRAST`] for text,
//! [`MIN_FOCUS_CONTRAST`] for the focus border) does not get used. It knows
//! nothing about `iced` and nothing about fonts on disk: whether a family is
//! *installed* is asked of the renderer's own font database by the shell, and a
//! family here is only ever a **name** (RFC-054 D6, §3 -- never a path).

use std::collections::BTreeMap;
use std::fmt;

use super::builtin_theme::BuiltInTheme;
use super::model::{FallbackReason, SettingFallback};
use super::system_theme::ThemeChoice;

/// WCAG AA for body text. RFC-054 D5.
pub const MIN_TEXT_CONTRAST: f32 = 4.5;

/// **RFC-054 PR-054-C, review 428 R1.** The focus border is the one unmeasured
/// role whose loss removes a property the product claims (visible focus,
/// `NFR-UX-002`), so it is held to WCAG's non-text minimum against the two
/// surfaces it is drawn on -- the threshold `derived_contrast_pairs` already
/// holds the shipped palette to.
pub const MIN_FOCUS_CONTRAST: f32 = 3.0;

/// **RFC-083 T0 slice B.** A scrollbar's handle is the only sign that a list goes on, so it is held
/// to WCAG's non-text minimum against the two surfaces it is drawn on (`background` for the Project
/// Board, `surface_elevated` inside a dialog).
pub const MIN_SCROLLBAR_CONTRAST: f32 = 3.0;

/// **RFC-083 T0 slice B.** A dialog's border (`accent`) is what separates the dialog from the window
/// behind it, and that window is drawn **under the scrim**. So `accent` is measured against
/// `background` *as the scrim dims it*, at WCAG's non-text minimum.
pub const MIN_DIALOG_BORDER_CONTRAST: f32 = 3.0;

/// **RFC-054 PR-054-C, review 428 R2.** The scrim exists so a dialog is drawn
/// over content that is still faintly visible; a fully opaque one is
/// indistinguishable from a rectangle the application did not draw. A configured
/// alpha above this is reduced to it, with a diagnostic.
pub const MAX_SCRIM_ALPHA: f32 = 0.90;

/// RFC-054 D6: a font size outside this range falls back to the default.
pub const MIN_FONT_SIZE_PX: f32 = 8.0;
pub const MAX_FONT_SIZE_PX: f32 = 32.0;

/// A family name longer than this is not a family name. Bounds what the shell
/// has to keep for the life of the process (see `UiFont` there) as much as
/// what a diagnostic has to say.
pub const MAX_FONT_FAMILY_CHARS: usize = 64;

/// One colour, straight (non-premultiplied) alpha, components in `0.0..=1.0`.
///
/// `f32` rather than the `u8` a hex spelling carries, because the *shipped*
/// palette is defined in `f32` (`0.08`, `0.90`, ...) and re-expressing it in
/// bytes would move it by up to half a step per channel -- a change to the
/// default look that no one asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colour {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Colour {
    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// `#RRGGBB`, or `#RRGGBBAA` when `allow_alpha`. Nothing else: no names, no
    /// `rgb()`, no shorthand -- one spelling, so there is one thing to learn and
    /// nothing to guess at.
    pub fn parse_hex(spelling: &str, allow_alpha: bool) -> Result<Self, ColourError> {
        let digits = spelling.strip_prefix('#').ok_or(ColourError::Malformed)?;
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(ColourError::Malformed);
        }
        let byte = |index: usize| -> f32 {
            let pair = &digits[index * 2..index * 2 + 2];
            f32::from(u8::from_str_radix(pair, 16).unwrap_or(0)) / 255.0
        };
        match digits.len() {
            6 => Ok(Self::rgb(byte(0), byte(1), byte(2))),
            8 if allow_alpha => Ok(Self::rgba(byte(0), byte(1), byte(2), byte(3))),
            8 => Err(ColourError::AlphaNotAllowed),
            _ => Err(ColourError::Malformed),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ColourError {
    /// Not `#` and six hex digits (or eight, where alpha is allowed).
    Malformed,
    /// Eight digits, on a role that is opaque by definition.
    AlphaNotAllowed,
}

/// The roles `Theme` names: the seven of RFC-054 §7, and (RFC-083 T0) `scrollbar_handle`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum ThemeRole {
    Background,
    Foreground,
    Accent,
    BorderDefault,
    BorderFocused,
    SurfaceElevated,
    Scrim,
    ScrollbarHandle,
}

impl ThemeRole {
    pub const ALL: [ThemeRole; 8] = [
        ThemeRole::Background,
        ThemeRole::Foreground,
        ThemeRole::Accent,
        ThemeRole::BorderDefault,
        ThemeRole::BorderFocused,
        ThemeRole::SurfaceElevated,
        ThemeRole::Scrim,
        ThemeRole::ScrollbarHandle,
    ];

    /// The key in `[theme]`, and the part of the setting name after `theme.`.
    pub const fn config_name(self) -> &'static str {
        match self {
            ThemeRole::Background => "background",
            ThemeRole::Foreground => "foreground",
            ThemeRole::Accent => "accent",
            ThemeRole::BorderDefault => "border_default",
            ThemeRole::BorderFocused => "border_focused",
            ThemeRole::SurfaceElevated => "surface_elevated",
            ThemeRole::Scrim => "scrim",
            ThemeRole::ScrollbarHandle => "scrollbar_handle",
        }
    }

    pub fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|role| role.config_name() == name)
    }

    /// Only the scrim is translucent by design (RFC-018 PR-018-G).
    pub const fn allows_alpha(self) -> bool {
        matches!(self, ThemeRole::Scrim)
    }
}

/// What a contrast rule protects, so the board can say which minimum a colour
/// missed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ContrastFor {
    /// Text on the surface it sits on: [`MIN_TEXT_CONTRAST`].
    Text,
    /// The focus indicator against the surface it is drawn on:
    /// [`MIN_FOCUS_CONTRAST`].
    FocusIndicator,
    /// A scrollbar's handle against the surface it is drawn on:
    /// [`MIN_SCROLLBAR_CONTRAST`].
    ScrollbarHandle,
    /// A dialog's border (`accent`) against the window as the scrim dims it:
    /// [`MIN_DIALOG_BORDER_CONTRAST`]. **The surface is not `background` itself** but
    /// `background` with `scrim` laid over it ([`rule_ratio`]). **Only `accent` and `scrim` are taken
    /// back by it, `accent` first, and never `background`** (see `enforce_contrast`).
    DialogBorder,
}

impl ContrastFor {
    pub const fn minimum(self) -> f32 {
        match self {
            ContrastFor::Text => MIN_TEXT_CONTRAST,
            ContrastFor::FocusIndicator => MIN_FOCUS_CONTRAST,
            ContrastFor::ScrollbarHandle => MIN_SCROLLBAR_CONTRAST,
            ContrastFor::DialogBorder => MIN_DIALOG_BORDER_CONTRAST,
        }
    }
}

/// The pairs D5 measures -- `(drawn, surface, what for)`. Text on the two
/// surfaces text sits on, at 4.5:1; and the focus border on the same two, at
/// 3:1. **`accent` and the non-focus borders are not here, deliberately:** they
/// decorate, and the word (or the second channel) is always present, so a user
/// may choose them freely. The scrim is bounded separately
/// ([`MAX_SCRIM_ALPHA`]).
///
/// **RFC-083 T0 slice B added three** (so `accent` is no longer entirely free, on one pair only):
/// the scrollbar's handle on the two surfaces it is drawn on, and `accent`, the dialog's border,
/// against the window as the scrim dims it ([`ContrastFor::DialogBorder`]).
pub const CONTRAST_RULES: [(ThemeRole, ThemeRole, ContrastFor); 7] = [
    (
        ThemeRole::Foreground,
        ThemeRole::Background,
        ContrastFor::Text,
    ),
    (
        ThemeRole::Foreground,
        ThemeRole::SurfaceElevated,
        ContrastFor::Text,
    ),
    (
        ThemeRole::BorderFocused,
        ThemeRole::Background,
        ContrastFor::FocusIndicator,
    ),
    (
        ThemeRole::BorderFocused,
        ThemeRole::SurfaceElevated,
        ContrastFor::FocusIndicator,
    ),
    (
        ThemeRole::ScrollbarHandle,
        ThemeRole::Background,
        ContrastFor::ScrollbarHandle,
    ),
    (
        ThemeRole::ScrollbarHandle,
        ThemeRole::SurfaceElevated,
        ContrastFor::ScrollbarHandle,
    ),
    (
        ThemeRole::Accent,
        ThemeRole::Background,
        ContrastFor::DialogBorder,
    ),
];

/// `top` laid over the opaque `under`, straight alpha (what the renderer does with the scrim).
fn composite_over(top: Colour, under: Colour) -> Colour {
    Colour::rgb(
        top.r * top.a + under.r * (1.0 - top.a),
        top.g * top.a + under.g * (1.0 - top.a),
        top.b * top.a + under.b * (1.0 - top.a),
    )
}

/// The ratio one of [`CONTRAST_RULES`] measures in `palette`. **For every rule but
/// [`ContrastFor::DialogBorder`] it is the ratio of the two roles named; for that one the surface is
/// `surface` with the palette's `scrim` laid over it**, because that is where a dialog's border
/// meets the window.
pub fn rule_ratio(
    palette: &Palette,
    drawn: ThemeRole,
    surface: ThemeRole,
    purpose: ContrastFor,
) -> f32 {
    let surface = match purpose {
        ContrastFor::DialogBorder => composite_over(palette.scrim, palette.get(surface)),
        _ => palette.get(surface),
    };
    contrast_ratio(palette.get(drawn), surface)
}

/// Every role's colour. `Default` is the **shipped** palette; `Theme::default`
/// is built from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Colour,
    pub foreground: Colour,
    pub accent: Colour,
    pub border_default: Colour,
    pub border_focused: Colour,
    pub surface_elevated: Colour,
    pub scrim: Colour,
    /// RFC-083 T0: a scrollbar's handle, the same color still, hovered and dragged.
    pub scrollbar_handle: Colour,
}

impl Palette {
    pub fn get(&self, role: ThemeRole) -> Colour {
        match role {
            ThemeRole::Background => self.background,
            ThemeRole::Foreground => self.foreground,
            ThemeRole::Accent => self.accent,
            ThemeRole::BorderDefault => self.border_default,
            ThemeRole::BorderFocused => self.border_focused,
            ThemeRole::SurfaceElevated => self.surface_elevated,
            ThemeRole::Scrim => self.scrim,
            ThemeRole::ScrollbarHandle => self.scrollbar_handle,
        }
    }

    fn set(&mut self, role: ThemeRole, colour: Colour) {
        match role {
            ThemeRole::Background => self.background = colour,
            ThemeRole::Foreground => self.foreground = colour,
            ThemeRole::Accent => self.accent = colour,
            ThemeRole::BorderDefault => self.border_default = colour,
            ThemeRole::BorderFocused => self.border_focused = colour,
            ThemeRole::SurfaceElevated => self.surface_elevated = colour,
            ThemeRole::Scrim => self.scrim = colour,
            ThemeRole::ScrollbarHandle => self.scrollbar_handle = colour,
        }
    }

    /// `base`'s palette with `overrides` laid over it. **A color not set is `base`'s, not dark's**
    /// (RFC-083 T2): this is what the guard measures and what the window draws.
    pub fn with_overrides(base: BuiltInTheme, overrides: &BTreeMap<ThemeRole, Colour>) -> Self {
        let mut palette = base.palette();
        for (role, colour) in overrides {
            palette.set(*role, *colour);
        }
        palette
    }
}

impl Default for Palette {
    /// The values behind `Theme::default`, moved here so that the palette the
    /// validator measures a configured pair against **is** the palette the
    /// window draws when nothing is configured. Their rationale (the contrast
    /// each border and the scrim were raised to) stays with `Theme`'s tests,
    /// which still hold these numbers to it.
    fn default() -> Self {
        Self {
            background: Colour::rgb(0.08, 0.08, 0.09),
            foreground: Colour::rgb(0.90, 0.90, 0.90),
            accent: Colour::rgb(0.30, 0.60, 1.0),
            border_default: Colour::rgb(0.45, 0.45, 0.45),
            border_focused: Colour::rgb(0.30, 0.60, 1.0),
            surface_elevated: Colour::rgb(0.12, 0.12, 0.12),
            scrim: Colour::rgba(0.0, 0.0, 0.0, 0.75),
            scrollbar_handle: Colour::rgb(0.45, 0.45, 0.45),
        }
    }
}

/// The sixteen named terminal colors, in the order a program numbers them: 0 to 7, then 8 to 15 (the
/// bright ones). `TerminalPalette::named` is indexed by it.
pub const TERMINAL_NAMED_COLOUR_NAMES: [&str; 16] = [
    "Black",
    "Red",
    "Green",
    "Yellow",
    "Blue",
    "Magenta",
    "Cyan",
    "White",
    "Bright Black",
    "Bright Red",
    "Bright Green",
    "Bright Yellow",
    "Bright Blue",
    "Bright Magenta",
    "Bright Cyan",
    "Bright White",
];

/// RFC-083 T0: the terminal's own colors -- its background, its default foreground and the sixteen
/// named colors. **They are not `[theme]` roles and have no configuration key:** the terminal
/// paints its own background, so a `[theme]` color leaves it readable on its own ground. The chosen
/// built-in theme (`[theme] base`, RFC-083 T2) sets the window's colors and these together
/// ([`BuiltInTheme::terminal_palette`]), and **only** it does. `Default` is the dark theme's
/// terminal.
///
/// What is held to a number (D3, D8): the default foreground and every named color but Black reach
/// 4.5:1 against `background` (`config/tests.rs`, which names Black as the one exemption: programs
/// use it as a background, where it is meant to be dark); and a named color made readable stays at
/// least ΔE 15 (CIE76) from its bright twin, so a program's two signals stay two. A color a program
/// names exactly (an index above 15, or `#RRGGBB`) is the program's choice and is not measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalPalette {
    pub background: Colour,
    pub foreground: Colour,
    pub named: [Colour; 16],
}

impl Default for TerminalPalette {
    /// Dark. The background is `Palette`'s own default `background`, so the terminal and the window
    /// around it are one ground in the default theme. The default foreground is the `0.85` the
    /// terminal has always drawn its text in. The named colors are the table the terminal has always
    /// used, **except three** that did not reach 4.5:1 on that background (Red 3.11, Magenta 3.47,
    /// Bright Black 3.19) and now do, each kept ΔE 15 or more from its twin (D8), **and White**
    /// (`0.85` -> `0.82`, RFC-083 T1: D8's twin rule holds on every pair, and White was ΔE 13.4 from
    /// Bright White; it is 12.01:1 on the background).
    fn default() -> Self {
        Self {
            background: Palette::default().background,
            foreground: Colour::rgb(0.85, 0.85, 0.85),
            named: [
                Colour::rgb(0.0, 0.0, 0.0),       // Black
                Colour::rgb(0.96, 0.15, 0.15),    // Red (was 0.80, 0, 0)
                Colour::rgb(0.0, 0.75, 0.0),      // Green
                Colour::rgb(0.80, 0.80, 0.0),     // Yellow
                Colour::rgb(0.30, 0.55, 1.0),     // Blue
                Colour::rgb(0.785, 0.275, 0.785), // Magenta (was 0.75, 0, 0.75)
                Colour::rgb(0.0, 0.75, 0.75),     // Cyan
                Colour::rgb(0.82, 0.82, 0.82), // White (was 0.85: ΔE 16.1 from Bright White, was 13.4)
                Colour::rgb(0.495, 0.495, 0.495), // Bright Black (was 0.4)
                Colour::rgb(1.0, 0.3, 0.3),    // Bright Red
                Colour::rgb(0.3, 1.0, 0.3),    // Bright Green
                Colour::rgb(1.0, 1.0, 0.3),    // Bright Yellow
                Colour::rgb(0.5, 0.7, 1.0),    // Bright Blue
                Colour::rgb(1.0, 0.4, 1.0),    // Bright Magenta
                Colour::rgb(0.4, 1.0, 1.0),    // Bright Cyan
                Colour::rgb(1.0, 1.0, 1.0),    // Bright White
            ],
        }
    }
}

/// The three sizes `Theme` names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontSizes {
    pub body: f32,
    pub heading: f32,
    pub status: f32,
}

/// RFC-076 D2, reasoned twice, not once -- both rounds recorded here
/// rather than only in the review that forced the second. Raised from
/// 14.0/16.0/13.0.
///
/// **Round 1 (PR-076-A's own first pass) set status to 15.0, and that was
/// a real mistake, found by checking the acceptance criterion against the
/// numbers rather than against a screenshot's first impression.** The
/// RFC's own criterion was "the status bar is no longer the smallest
/// text in the product" -- but 13 -> 15 while body goes 14 -> 16
/// preserves the exact ordering (status still 1px under body), so that
/// criterion was never achievable at those numbers. The deeper error it
/// exposed: the RFC's own §Summary named "status ranks below body" as
/// the defect, when the actual defect was that **13px is too small to
/// read comfortably** -- an absolute problem, not a relative one. A
/// status bar one step under body is ordinary typographic hierarchy, not
/// a fault, and chasing the relative claim would have meant inventing a
/// hierarchy signal nobody asked for.
///
/// **Round 2: status is 16.0, equal to body -- not to rescue the
/// sentence, but because a 1px step does no work.** At these sizes a
/// single pixel of difference conveys essentially no hierarchy (round
/// 1's own capture showed exactly that: the gap "read as small"), so a
/// 1px step was pure cost -- one pixel of legibility spent on the line
/// that carries state, the text an older reader most needs, for a
/// distinction nobody can perceive. Status and body now read as one
/// voice, deliberately, which also happens to make the original
/// criterion true -- but the reasoning holds independent of that.
///
/// The heading keeps its own real step over body (20.0 vs 16.0, a 4px
/// gap, was 2px over 14.0 originally) -- that is where the
/// structure-not-emphasis effect actually comes from, and it was never
/// in question. The bounds ([`MIN_FONT_SIZE_PX`], [`MAX_FONT_SIZE_PX`])
/// are unchanged -- a user who prefers the old sizes can still configure
/// them.
impl Default for FontSizes {
    fn default() -> Self {
        Self {
            body: 16.0,
            heading: 20.0,
            status: 16.0,
        }
    }
}

/// `[theme]`: the colour overrides that **survived** validation -- a refused one
/// is a [`SettingFallback`], not an entry here, so the palette
/// [`Palette::with_overrides`] builds from these always satisfies
/// [`CONTRAST_RULES`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThemeSettings {
    /// **RFC-083 T2.** The built-in theme the colors below sit over: `[theme] base`, dark when absent
    /// or refused. The window's palette, the guard's minimums and the terminal's palette all follow it.
    /// **Under `"system"` (T4) this is what the system's answer resolved to** (dark or light, never high
    /// contrast): [`Self::choice`] says it was the system's doing.
    pub base: BuiltInTheme,
    /// **RFC-083 T4.** What `[theme] base` says: a theme by name, or `"system"`. [`Self::base`] is the
    /// theme in force either way.
    pub choice: ThemeChoice,
    pub overrides: BTreeMap<ThemeRole, Colour>,
}

/// `[font]`: what survived. `family` is syntactically a name; whether it is
/// *installed* is the shell's question (it holds the renderer's font database),
/// answered after this and reported as [`FallbackReason::FamilyUnavailable`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FontSettings {
    pub family: Option<String>,
    pub body_size: Option<f32>,
    pub heading_size: Option<f32>,
    pub status_size: Option<f32>,
}

impl FontSettings {
    pub fn sizes(&self) -> FontSizes {
        let defaults = FontSizes::default();
        FontSizes {
            body: self.body_size.unwrap_or(defaults.body),
            heading: self.heading_size.unwrap_or(defaults.heading),
            status: self.status_size.unwrap_or(defaults.status),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FamilyError {
    Empty,
    TooLong,
    /// A control character, or a path separator. **The second is the point:** a
    /// font is a name, and the one thing that must never happen is a string a
    /// user wrote reaching a file open (§3). The name is only ever *compared*
    /// with family names the font database already holds, so it could not; this
    /// makes a path-shaped one a mistake the user is told about instead of an
    /// "unavailable" they might chase.
    ForbiddenCharacter,
}

/// A family name, or why it is not one. Trimmed; nothing else is normalised.
pub fn parse_family(spelling: &str) -> Result<String, FamilyError> {
    let name = spelling.trim();
    if name.is_empty() {
        return Err(FamilyError::Empty);
    }
    if name.chars().count() > MAX_FONT_FAMILY_CHARS {
        return Err(FamilyError::TooLong);
    }
    if name
        .chars()
        .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Err(FamilyError::ForbiddenCharacter);
    }
    Ok(name.to_owned())
}

/// A contrast ratio as the diagnostic states it: **floored** to hundredths, so a
/// pair that misses the minimum can never be printed as meeting it (`4.499`
/// reads `4.49`, never `4.50`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ContrastRatio {
    hundredths: u32,
}

impl ContrastRatio {
    pub fn from_ratio(ratio: f32) -> Self {
        Self {
            hundredths: (ratio * 100.0).floor().max(0.0) as u32,
        }
    }

    pub fn hundredths(self) -> u32 {
        self.hundredths
    }

    /// The three digits of `W.TH`, for a catalog that must not let a locale
    /// reformat a number it is only *quoting* (`4.49` is a measurement, not a
    /// quantity to be grouped or localised).
    pub fn digits(self) -> (u32, u32, u32) {
        (
            self.hundredths / 100,
            self.hundredths / 10 % 10,
            self.hundredths % 10,
        )
    }
}

impl fmt::Display for ContrastRatio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02}", self.hundredths / 100, self.hundredths % 100)
    }
}

/// WCAG 2.1 relative luminance of an opaque colour. Alpha is ignored.
pub fn relative_luminance(colour: Colour) -> f32 {
    fn linearize(channel: f32) -> f32 {
        // The formula's own boundary: 0.03928, not 0.04045 -- the usual
        // transcription error, which is why `theme/contrast/tests.rs` checks
        // known anchor values through this function.
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linearize(colour.r) + 0.7152 * linearize(colour.g) + 0.0722 * linearize(colour.b)
}

/// `(lighter + 0.05) / (darker + 0.05)`, symmetric.
pub fn contrast_ratio(first: Colour, second: Colour) -> f32 {
    let first = relative_luminance(first);
    let second = relative_luminance(second);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

/// `[theme]`. A bad or unreadable colour falls back **on its own**, and the rest
/// of the file still applies (D4).
///
/// **`base` (RFC-083 T2, T4)** chooses the built-in theme the colours sit over: `"dark"`, `"light"`,
/// `"high-contrast"` or `"system"`, dark when absent. **`"system"` is dark or light as `system_theme`
/// says** (the caller resolved it from what the system said; high contrast is never the system's choice).
/// Anything else (another word, another case, a number) is refused, dark is in force, and the board does
/// not echo what was written.
///
/// The contrast rule is evaluated over the palette the user's colours *make*,
/// against the chosen theme's colours they left alone -- so setting only `background`
/// to white under dark is measured against dark's foreground, and fails. When a text
/// pair is below [`MIN_TEXT_CONTRAST`], **every configured member of it** goes
/// back to its default and says the measured ratio; then the palette is
/// measured again, because reverting one member can fail a pair it had passed
/// (a light `background` and a dark `foreground` that agree with each other can
/// both fail the *default* `surface_elevated`). Each round removes at least one
/// configured colour and the all-default palette passes, so it terminates -- and
/// the palette that comes out **always** meets D5, which the tests state over
/// arbitrary input rather than for the cases anyone thought of.
pub(super) fn extract_theme(
    root: &mut toml::Table,
    warnings: &mut Vec<super::load::ConfigWarning>,
    fallbacks: &mut Vec<SettingFallback>,
    system_theme: BuiltInTheme,
) -> Result<ThemeSettings, super::load::ConfigDiagnostic> {
    let Some(mut table) = super::load::section_table(root, "theme")? else {
        return Ok(ThemeSettings::default());
    };

    let choice = match table.remove("base") {
        None => ThemeChoice::default(),
        Some(value) => match value.as_str().and_then(ThemeChoice::from_config_name) {
            Some(choice) => choice,
            None => {
                fallbacks.push(SettingFallback {
                    theme: None,
                    setting: "theme.base".to_owned(),
                    reason: FallbackReason::ThemeBaseUnknown,
                });
                ThemeChoice::default()
            }
        },
    };
    // `"system"` is dark or light, as resolved by the caller; whatever the caller passes, high contrast
    // is never the system's choice.
    let base = match choice {
        ThemeChoice::Fixed(theme) => theme,
        ThemeChoice::System => match system_theme {
            BuiltInTheme::Light => BuiltInTheme::Light,
            BuiltInTheme::Dark | BuiltInTheme::HighContrast => BuiltInTheme::Dark,
        },
    };

    let mut wanted: BTreeMap<ThemeRole, Colour> = BTreeMap::new();
    for (name, value) in table {
        let Some(role) = ThemeRole::from_config_name(&name) else {
            warnings.push(super::load::ConfigWarning {
                key: format!("theme.{}", super::load::bound_key_segment(&name)),
            });
            continue;
        };
        let setting = format!("theme.{}", role.config_name());
        let toml::Value::String(spelling) = value else {
            fallbacks.push(SettingFallback {
                theme: Some(base),
                setting,
                reason: FallbackReason::NotAString,
            });
            continue;
        };
        match Colour::parse_hex(&spelling, role.allows_alpha()) {
            Ok(mut colour) => {
                // R2: a scrim more opaque than this is not a dimming layer.
                if role == ThemeRole::Scrim && colour.a > MAX_SCRIM_ALPHA {
                    colour.a = MAX_SCRIM_ALPHA;
                    fallbacks.push(SettingFallback {
                        // Reduced, not refused: no theme's color stands in its place.
                        theme: None,
                        setting,
                        reason: FallbackReason::ScrimTooOpaque,
                    });
                }
                wanted.insert(role, colour);
            }
            Err(error) => fallbacks.push(SettingFallback {
                theme: Some(base),
                setting,
                reason: FallbackReason::BadColour(error),
            }),
        }
    }

    let overrides = enforce_contrast(base, wanted, fallbacks);
    Ok(ThemeSettings {
        base,
        choice,
        overrides,
    })
}

/// The contrast half of `extract_theme`, on its own so it can be held to its
/// invariant over generated palettes. **It measures at `base`'s minimums** (RFC-083 T2): under
/// `HighContrast` a configured color is held to 7:1 for text and 4.5:1 for the rest, or taken back to
/// `base`'s own color. A theme called high contrast is high contrast, whatever is added to it.
pub fn enforce_contrast(
    base: BuiltInTheme,
    mut kept: BTreeMap<ThemeRole, Colour>,
    fallbacks: &mut Vec<SettingFallback>,
) -> BTreeMap<ThemeRole, Colour> {
    loop {
        let palette = Palette::with_overrides(base, &kept);
        let failing: Vec<(ThemeRole, ThemeRole, ContrastFor, f32)> = CONTRAST_RULES
            .iter()
            .map(|&(drawn, surface, purpose)| {
                (
                    drawn,
                    surface,
                    purpose,
                    rule_ratio(&palette, drawn, surface, purpose),
                )
            })
            .filter(|&(_, _, purpose, ratio)| ratio < base.minimum(purpose))
            .collect();
        if failing.is_empty() {
            return kept;
        }
        let mut reverted = false;
        // **The dialog-border rule is handled last, and differently** (RFC-083 T0 slice B, review
        // 759 round 2). The pair rules take back both roles they measure, because either can be at
        // fault. This one measures `accent` against `background` under the scrim, and the only
        // settings that can be at fault are `accent` and `scrim`: `background` has its own text
        // rules, which name it when it is wrong, and taking it back for an `accent` is how one dark
        // accent used to cost a whole light theme. So, in order:
        //   1. while any other rule fails, only those are handled (taking back a `background` can
        //      itself fix this rule, so this one is not judged on a palette that is about to change);
        //   2. `accent` is taken back first, and if the rule then holds nothing else goes;
        //   3. `scrim` is taken back only if the rule still fails with `accent` at its default.
        // **It terminates:** with `accent` and `scrim` both at `base`'s own values the rule holds on
        // *any* `background` at `base`'s minimum (dark and light: the worst case is white, which the
        // scrim dims to a 0.25 gray, where their accent measures 3.62:1, over 3:1; high contrast: its
        // yellow accent measures 7.51:1 there, over 4.5:1; `builtin_themes.rs` holds this for each
        // theme over all 256 grays), and each round takes back at least one configured color.
        let others_failing = failing
            .iter()
            .any(|&(_, _, purpose, _)| purpose != ContrastFor::DialogBorder);
        for (drawn, surface, purpose, ratio) in failing {
            let members: Vec<(ThemeRole, ThemeRole)> = if purpose == ContrastFor::DialogBorder {
                if others_failing {
                    continue;
                }
                if kept.contains_key(&ThemeRole::Accent) {
                    vec![(ThemeRole::Accent, surface)]
                } else {
                    vec![(ThemeRole::Scrim, drawn)]
                }
            } else {
                vec![(drawn, surface), (surface, drawn)]
            };
            for (member, against) in members {
                if kept.remove(&member).is_some() {
                    reverted = true;
                    fallbacks.push(SettingFallback {
                        theme: Some(base),
                        setting: format!("theme.{}", member.config_name()),
                        reason: FallbackReason::LowContrast {
                            ratio: ContrastRatio::from_ratio(ratio),
                            against,
                            purpose,
                        },
                    });
                }
            }
        }
        if !reverted {
            // Only reachable if `base`'s own palette failed its own rules, which
            // `builtin_themes.rs` forbids for each built-in theme.
            // Returning keeps a broken build from looping forever.
            return kept;
        }
    }
}

/// `[font]`: `family` (a name) and three sizes, each of which falls back alone.
pub(super) fn extract_font(
    root: &mut toml::Table,
    warnings: &mut Vec<super::load::ConfigWarning>,
    fallbacks: &mut Vec<SettingFallback>,
) -> Result<FontSettings, super::load::ConfigDiagnostic> {
    let Some(mut table) = super::load::section_table(root, "font")? else {
        return Ok(FontSettings::default());
    };
    let mut settings = FontSettings::default();

    if let Some(value) = table.remove("family") {
        let setting = "font.family".to_owned();
        match value {
            toml::Value::String(spelling) => match parse_family(&spelling) {
                Ok(name) => settings.family = Some(name),
                Err(error) => fallbacks.push(SettingFallback {
                    theme: None,
                    setting,
                    reason: FallbackReason::BadFamily(error),
                }),
            },
            _ => fallbacks.push(SettingFallback {
                theme: None,
                setting,
                reason: FallbackReason::NotAString,
            }),
        }
    }

    for (key, slot) in [
        ("body_size", &mut settings.body_size),
        ("heading_size", &mut settings.heading_size),
        ("status_size", &mut settings.status_size),
    ] {
        let Some(value) = table.remove(key) else {
            continue;
        };
        let setting = format!("font.{key}");
        let number = match value {
            toml::Value::Integer(integer) => Some(integer as f32),
            toml::Value::Float(float) => Some(float as f32),
            _ => None,
        };
        match number {
            None => fallbacks.push(SettingFallback {
                theme: None,
                setting,
                reason: FallbackReason::NotANumber,
            }),
            // `contains` is false for NaN and both infinities.
            Some(size) if (MIN_FONT_SIZE_PX..=MAX_FONT_SIZE_PX).contains(&size) => {
                *slot = Some(size);
            }
            Some(_) => fallbacks.push(SettingFallback {
                theme: None,
                setting,
                reason: FallbackReason::SizeOutOfRange,
            }),
        }
    }

    super::load::warn_unconsumed(table, "font", warnings);
    Ok(settings)
}
