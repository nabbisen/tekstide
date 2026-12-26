//! RFC-015 PR-015-B: the theme seam; RFC-054 supplies its values from the user's
//! configuration, and [`Theme::default`] is the shipped look when it supplies
//! none. `NFR-UX-004` requires colours and font sizes to be configurable, which
//! is only true if no widget hardcodes one -- every colour and every font size
//! the shell draws comes from a `Theme` value, never a literal
//! `Color::from_rgb(...)` or `.size(13)` written at a call site.
//!
//! **What "every" covers, exactly** (review 428 found it had stopped being true):
//! ordinary text takes its face from [`text`], and every button takes its fill,
//! text and border from [`button`] -- iced's own of each draws from
//! `iced::Theme`, which no configuration reaches, and
//! `no_shipped_view_builds_text_or_buttons_outside_the_theme` fails if a view
//! imports either. **Two things are deliberately not themed:** the colours a
//! terminal program asks for (`grid_colors` draws that data, not chrome), and
//! `Color::TRANSPARENT` where a widget must draw *no* box.
//!
//! **RFC-083 T4, slice E (review 769): `iced::Theme` is not used.** The application's theme -- the type
//! `iced` is parameterised over -- is [`AppTheme`]: these roles and a [`Mode`](iced::theme::Mode). It
//! implements `iced`'s `theme::Base` and the `Catalog` of every widget Tekstide draws (`text`,
//! `button`, `container`, `scrollable`, `text_input`), each default drawn from the roles, so no `iced`
//! palette is reachable. This module's [`Theme`] is the roles; the one the views take is referenced by
//! its full path, `crate::theme::Theme`, at every call site.
//!
//! **Why a type of our own, and what its mode is.** `iced` pins the window's appearance to the mode of
//! the program's theme, and `iced::Theme` always has one, so the system's change was never heard
//! (`rfcs/handoffs/083-t4-spike.md`, macOS). [`AppTheme::mode`] is `Light` or `Dark` under a theme by
//! name **on Linux** (as today: from the luminance of its background) and `Mode::None` under
//! `base = "system"` and **on macOS under every theme** (round 2: a window pinned there is deaf to a
//! change to its own mode, and `iced`'s answer is stale after the unpin), which leaves the window unpinned.

use std::collections::HashMap;
use std::sync::{Mutex, RwLock};

use iced::{Color, Font};
use tekstide_core::config::{Colour, FontSettings, Palette, TerminalPalette, ThemeSettings};

// theme-contrast-verification handoff: exists to verify `Theme::default`'s
// palette against real WCAG thresholds, not to be drawn with -- no
// production render path needs a contrast ratio, so this is test-only
// rather than a dead-code-suppressed always-compiled module.
#[cfg(test)]
pub(crate) mod contrast;

// "GUI evidence prerequisites" (PR-076-D3 follow-up): a real text-extent
// harness, matching what `text`/`ui_font` actually render -- no production
// render path needs it either, for the same reason `contrast` above does
// not.
#[cfg(test)]
pub(crate) mod text_extent;

/// A colour role. Naming roles instead of exposing raw RGB fields keeps
/// call sites like `theme.accent()` self-describing, and keeps this
/// struct's shape stable if RFC-023 later needs to add a role without
/// touching every existing call site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    background: Color,
    foreground: Color,
    accent: Color,
    border_default: Color,
    border_focused: Color,
    surface_elevated: Color,
    scrim: Color,
    /// RFC-083 T0 slice B: a scrollbar's handle, the same color in every state.
    scrollbar_handle: Color,
    /// **RFC-083 T2.** The terminal's colors: the chosen built-in theme's own, and **only** its. The
    /// `[theme]` color keys never reach the terminal, so `base = "dark"` with a white `background`
    /// keeps a dark terminal, as before.
    terminal_palette: TerminalPalette,
    font_size_body: f32,
    font_size_heading: f32,
    font_size_status: f32,
    /// **RFC-054 PR-054-B.** The family the interface's own text is set in.
    /// `Font::DEFAULT` unless the user named an installed family. The
    /// terminal and the file tree keep their monospace face either way
    /// (`explorer::TREE_FONT` and `MONOSPACE` in the terminal set it explicitly): a family
    /// chosen for reading prose must not undo what makes a column of code line
    /// up.
    font: Font,
    /// **RFC-057, the owner's font ruling (review 443/444, 2026-09-29).**
    /// The editor body's own face -- **not** locked to monospace the way
    /// the tree and terminal are, and **not** simply [`Self::font`]
    /// either: a user's configured `family` still reaches the editor body
    /// if they set one (`Some(name)`, same resolution as `font`), but the
    /// *default* with nothing configured is [`Font::MONOSPACE`], not
    /// `Font::DEFAULT`. This is what makes `CHAR_WIDTH_FACTOR`'s
    /// approximation right by construction for anyone who never touches
    /// `font.family` -- review 444's measured ~51-column caret loss was a
    /// property of the *proportional* default, which no longer ships.
    editor_font: Font,
}

fn colour(colour: Colour) -> Color {
    Color::from_rgba(colour.r, colour.g, colour.b, colour.a)
}

impl Theme {
    /// **RFC-054.** The theme a configuration puts in force. `family` is what
    /// [`installed_family`] answered for the configured name -- already
    /// resolved against the renderer's own font database, so a name that got
    /// here is one the renderer will find. Nothing in `settings` is validated
    /// again: `parse_and_validate` only hands over overrides that met D5 and D6.
    pub fn from_settings(
        theme: &ThemeSettings,
        font: &FontSettings,
        family: Option<&'static str>,
    ) -> Self {
        let palette = Palette::with_overrides(theme.base, &theme.overrides);
        let sizes = font.sizes();
        Self {
            background: colour(palette.background),
            foreground: colour(palette.foreground),
            accent: colour(palette.accent),
            border_default: colour(palette.border_default),
            border_focused: colour(palette.border_focused),
            surface_elevated: colour(palette.surface_elevated),
            scrim: colour(palette.scrim),
            scrollbar_handle: colour(palette.scrollbar_handle),
            terminal_palette: theme.base.terminal_palette(),
            font_size_body: sizes.body,
            font_size_heading: sizes.heading,
            font_size_status: sizes.status,
            font: family.map_or(Font::DEFAULT, Font::with_name),
            editor_font: family.map_or(Font::MONOSPACE, Font::with_name),
        }
    }

    pub fn font(&self) -> Font {
        self.font
    }

    /// **RFC-083 T2.** The colors every terminal draws in: the chosen built-in theme's terminal
    /// palette. `Ctrl+Alt+C` replaces the `Theme`, so open terminals, scrollback included, draw in the
    /// new palette on the next frame (the grid keeps the program's color *choices*, not resolved RGB).
    pub fn terminal_palette(&self) -> &TerminalPalette {
        &self.terminal_palette
    }

    /// **RFC-057, the owner's font ruling.** The editor body's own face --
    /// see the field's own doc for what makes this different from
    /// [`Self::font`].
    ///
    /// **The rule for which text takes this instead of [`Self::font`]**
    /// (review 448, generalising the four call sites `surface::editor`
    /// gives it): anything that takes part in the body's own column
    /// arithmetic shares the body's face; anything that does not is
    /// interface text and follows the user's configured family. The
    /// gutter is not a judgement call under this rule -- its width is
    /// digit-count × column pitch, the same approximation the rows use,
    /// so a gutter on a different face than the rows it numbers would
    /// make that width wrong and shift the text column as the digit
    /// count grows (R5, captured crossing 9999 → 10000 in PR-057-C).
    /// `chrome_line`/`cursor_line`/the Save button/the empty state take
    /// no part in the column arithmetic, so they stay on [`Self::font`]
    /// -- keeping the user's choice reaching the interface, which is
    /// what the setting is for.
    pub fn editor_font(&self) -> Font {
        self.editor_font
    }

    pub fn background(&self) -> Color {
        self.background
    }

    pub fn foreground(&self) -> Color {
        self.foreground
    }

    pub fn accent(&self) -> Color {
        self.accent
    }

    pub fn border_default(&self) -> Color {
        self.border_default
    }

    /// RFC-015 PR-015-E: reinstated -- cut in PR-015-B for having no
    /// caller (there was no focus concept to render with one
    /// `FocusZone` variant), correctly. `FocusZone::Sidebar` gives Tab
    /// somewhere to go, and `NFR-UX-002` requires the indicator not rely
    /// on colour alone, so callers pair this with a second channel
    /// (border width, a marker glyph) rather than colour by itself.
    pub fn border_focused(&self) -> Color {
        self.border_focused
    }

    pub fn surface_elevated(&self) -> Color {
        self.surface_elevated
    }

    /// RFC-018 PR-018-G: the full-window dimming layer behind a modal.
    /// Translucent (`a < 1.0`), not opaque black -- the argument for
    /// building this at all is that it dims chrome no terminal pane can
    /// draw into, which only reads as a change if what was already there
    /// remains faintly visible underneath. An opaque scrim would look
    /// identical to any solid full-window rectangle a spoofing attempt
    /// could also draw, undermining the property this exists to add.
    pub fn scrim(&self) -> Color {
        self.scrim
    }

    /// RFC-083 T0 slice B: a scrollbar's handle. One color in every state (still, hovered, dragged):
    /// a hover carries no fact the handle's place does not.
    pub fn scrollbar_handle(&self) -> Color {
        self.scrollbar_handle
    }

    /// RFC-083 T0 slice B, since slice E (review 769) **[`AppTheme`], the theme the application runs
    /// under**, built from Tekstide's own roles and a mode, so no color `iced` draws by default depends
    /// on the system's light or dark setting or on `ICED_THEME`. The palette `iced`'s debug overlay
    /// reads ([`AppTheme::palette`]) takes a role for each of its fields:
    ///
    /// | `iced::theme::Palette` | role |
    /// |---|---|
    /// | `background` | `background` |
    /// | `text` | `foreground` |
    /// | `primary` | `accent` |
    /// | `success`, `warning`, `danger` | `foreground` |
    ///
    /// The last three take `foreground` because **nothing Tekstide draws asks for them**: every button
    /// ([`button_style`]) and every scrollable ([`scrollable_style`]) is styled from the roles, and
    /// the text is colored by the roles. They are given a role so that no `iced` default can be
    /// reached by a widget that is added without one; the text-color policy test and the scans name
    /// the places that would have to change.
    pub fn iced_theme(&self, mode: iced::theme::Mode) -> AppTheme {
        AppTheme { roles: *self, mode }
    }

    /// **The mode a theme by name has:** `Light` or `Dark` from the luminance of the background in
    /// force, which is the rule `iced::Theme::custom` applied (`is_dark`), so the window is pinned as
    /// before. Under `base = "system"`, and on macOS under every theme, the caller passes `Mode::None`
    /// instead (`State::iced_theme`).
    pub fn named_mode(&self) -> iced::theme::Mode {
        if iced::theme::palette::is_dark(self.background) {
            iced::theme::Mode::Dark
        } else {
            iced::theme::Mode::Light
        }
    }

    pub fn font_size_body(&self) -> f32 {
        self.font_size_body
    }

    pub fn font_size_heading(&self) -> f32 {
        self.font_size_heading
    }

    pub fn font_size_status(&self) -> f32 {
        self.font_size_status
    }
}

/// **The application's theme: the roles, and a mode** (RFC-083 T4, slice E, review 769). This is the
/// `Theme` parameter of every `iced` element, in place of `iced::Theme`.
///
/// - [`Self::mode`] is what `iced` pins the window to: `Light` or `Dark` under a theme by name on Linux,
///   and `Mode::None` under `base = "system"` and on macOS under every theme, which leaves the window
///   unpinned so the system's setting always reaches the program, on macOS as on Linux.
/// - Every widget's default style comes from the roles ([`Catalog`](iced::widget::button::Catalog) for
///   `text`, `button`, `container`, `scrollable` and `text_input`); an `iced` palette is not reachable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AppTheme {
    roles: Theme,
    mode: iced::theme::Mode,
}

impl AppTheme {
    /// The palette `iced`'s debug overlay and devtools read, from the roles (see
    /// [`Theme::iced_theme`]'s table). Inherent, so it answers without the `Option` of the trait's.
    pub fn palette(&self) -> iced::theme::Palette {
        iced::theme::Palette {
            background: self.roles.background,
            text: self.roles.foreground,
            primary: self.roles.accent,
            success: self.roles.foreground,
            warning: self.roles.foreground,
            danger: self.roles.foreground,
        }
    }
}

impl iced::theme::Base for AppTheme {
    /// Tekstide's own dark or light theme for the mode `iced` asks about: light for `Light`, dark for
    /// `Dark` and for `None` (no tone is the shipped dark).
    fn default(preference: iced::theme::Mode) -> Self {
        let light = preference == iced::theme::Mode::Light;
        let settings = ThemeSettings {
            base: if light {
                tekstide_core::config::BuiltInTheme::Light
            } else {
                tekstide_core::config::BuiltInTheme::Dark
            },
            ..ThemeSettings::default()
        };
        Self {
            roles: Theme::from_settings(&settings, &FontSettings::default(), None),
            mode: if light {
                iced::theme::Mode::Light
            } else {
                iced::theme::Mode::Dark
            },
        }
    }

    fn mode(&self) -> iced::theme::Mode {
        self.mode
    }

    fn base(&self) -> iced::theme::Style {
        let theme = &self.roles;
        iced::theme::Style {
            background_color: theme.background(),
            text_color: theme.foreground(),
        }
    }

    fn palette(&self) -> Option<iced::theme::Palette> {
        Some(Self::palette(self))
    }

    fn name(&self) -> &str {
        "Tekstide"
    }
}

impl iced::widget::text::Catalog for AppTheme {
    type Class<'a> = iced::widget::text::StyleFn<'a, Self>;

    /// No color of its own: the text takes the color it is set in, or the theme's base text color
    /// (`foreground`).
    fn default<'a>() -> Self::Class<'a> {
        Box::new(|_theme| iced::widget::text::Style::default())
    }

    fn style(&self, class: &Self::Class<'_>) -> iced::widget::text::Style {
        class(self)
    }
}

impl iced::widget::container::Catalog for AppTheme {
    type Class<'a> = iced::widget::container::StyleFn<'a, Self>;

    /// No box: nothing drawn behind the content.
    fn default<'a>() -> Self::Class<'a> {
        Box::new(|_theme| iced::widget::container::Style::default())
    }

    fn style(&self, class: &Self::Class<'_>) -> iced::widget::container::Style {
        class(self)
    }
}

impl iced::widget::button::Catalog for AppTheme {
    type Class<'a> = iced::widget::button::StyleFn<'a, Self>;

    /// [`button_style`], from the roles of the theme it is asked about.
    fn default<'a>() -> Self::Class<'a> {
        Box::new(|theme, status| button_style(theme.roles)(theme, status))
    }

    fn style(
        &self,
        class: &Self::Class<'_>,
        status: iced::widget::button::Status,
    ) -> iced::widget::button::Style {
        class(self, status)
    }
}

impl iced::widget::scrollable::Catalog for AppTheme {
    type Class<'a> = iced::widget::scrollable::StyleFn<'a, Self>;

    /// [`scrollable_style`], from the roles of the theme it is asked about.
    fn default<'a>() -> Self::Class<'a> {
        Box::new(|theme, status| scrollable_style(theme.roles)(theme, status))
    }

    fn style(
        &self,
        class: &Self::Class<'_>,
        status: iced::widget::scrollable::Status,
    ) -> iced::widget::scrollable::Style {
        class(self, status)
    }
}

impl iced::widget::text_input::Catalog for AppTheme {
    type Class<'a> = iced::widget::text_input::StyleFn<'a, Self>;

    /// **From the roles:** `surface_elevated` fill, a `border_default` outline that is `border_focused`
    /// when focused, `foreground` for the value and icon, `accent` for the selection. **No text input is
    /// drawn by this build**; this exists so none can be added with an `iced` palette behind it. The
    /// placeholder is `foreground` too: whoever draws the first one chooses a role for it on purpose.
    fn default<'a>() -> Self::Class<'a> {
        Box::new(|theme, status| {
            use iced::widget::text_input::{Status, Style};
            let roles = theme.roles;
            let focused = matches!(status, Status::Focused { .. });
            Style {
                background: iced::Background::Color(roles.surface_elevated),
                border: iced::Border {
                    color: if focused {
                        roles.border_focused
                    } else {
                        roles.border_default
                    },
                    width: if focused { 2.0 } else { 1.0 },
                    radius: 4.0.into(),
                },
                icon: roles.foreground,
                placeholder: roles.foreground,
                value: roles.foreground,
                selection: roles.accent,
            }
        })
    }

    fn style(
        &self,
        class: &Self::Class<'_>,
        status: iced::widget::text_input::Status,
    ) -> iced::widget::text_input::Style {
        class(self, status)
    }
}

/// An `iced::Element` over the application's theme: what every view returns. Generic over the theme and
/// the renderer as `iced`'s is, with the application's theme and `iced`'s renderer as the defaults.
pub type Element<'a, Message, Theme = AppTheme, Renderer = iced::Renderer> =
    iced::Element<'a, Message, Theme, Renderer>;

impl Default for Theme {
    /// The shipped look. Its values live in `tekstide_core::config::Palette` and
    /// `FontSizes`, so the palette a configured pair is measured against is the
    /// palette drawn when nothing is configured. The rationale for each border
    /// and the scrim (the contrast each was raised to, and why) is held to its
    /// numbers by `theme/tests.rs`, which still measures this.
    fn default() -> Self {
        Self::from_settings(&ThemeSettings::default(), &FontSettings::default(), None)
    }
}

/// The face the interface's own text is set in. Process-global because iced
/// fixes the *default* font when the application is built and offers no way to
/// change it later -- and D8 says the family applies live. So every ordinary
/// text widget takes its font from here ([`text`]), and a reload sets it.
static UI_FONT: RwLock<Font> = RwLock::new(Font::DEFAULT);

pub(crate) fn ui_font() -> Font {
    UI_FONT.read().map_or(Font::DEFAULT, |font| *font)
}

pub(crate) fn set_ui_font(font: Font) {
    if let Ok(mut current) = UI_FONT.write() {
        *current = font;
    }
}

/// `iced::widget::text`, set in the configured family. Every ordinary text
/// widget in the shell is built with this, not with iced's own, which is what
/// makes [`set_ui_font`] reach the screen; a widget that wants a specific face
/// (the terminal, the tree) sets `.font(..)` after it, as before.
pub(crate) fn text<'a, Theme, Renderer>(
    content: impl iced::widget::text::IntoFragment<'a>,
) -> iced::widget::Text<'a, Theme, Renderer>
where
    Theme: iced::widget::text::Catalog + 'a,
    Renderer: iced::advanced::text::Renderer<Font = Font>,
{
    iced::widget::text(content).font(ui_font())
}

/// **Every button's look**, from the theme's own roles -- `surface_elevated`
/// fill, `foreground` text (the pair D5 already measures at 4.5:1), a
/// `border_default` outline that becomes the `border_focused` colour and a
/// heavier width when the pointer is over it or it is pressed. iced's default
/// button draws its own blue from `iced::Theme`, which no configuration reaches;
/// this is what makes a configured `background` not sit beside two fixed-colour
/// buttons (RFC-054 review 428). A button is still a box with its words inside
/// it: the shape and the label carry the meaning, the colour only styles it.
///
/// **No `Status::Disabled` branch, on purpose -- PR-076-D3, 2026-11-11,
/// corrected under review 669.** One used to dim `text_color` to `a: 0.6`
/// here, which composites to 5.59:1 on `surface_elevated` -- clears WCAG AA,
/// fails the AAA floor `derived-contrast-pairs.md`'s D3 section holds the
/// default theme to, and was measured by nothing: the alpha was applied
/// downstream of `derived_contrast_pairs`'s own exhaustive `Theme`
/// destructure, which sees `foreground` opaque and cannot see a widget
/// dimming it.
///
/// **No `crate::theme::button` call site in `crates/tekstide/src` can
/// produce `Status::Disabled`** -- all 54 of them (counted 2026-12-22, RFC-083 T0
/// slice B, by a script that finds each `crate::theme::button(` outside the test
/// modules and follows its method chain, not by a line-proximity scan; the count was
/// 53 when this was written, and the one site added since reaches `.on_press(..)` too) reach a `.on_press(..)` call whose argument is a
/// concrete `Message`, and `.on_press_maybe`/`.on_press_with` (the only two
/// ways iced lets a caller make a press handler conditional) appear nowhere
/// in either crate's production source. **That is not, by itself, the whole
/// claim** -- iced's own `Button::update` has a *second* route to
/// `Status::Disabled`, independent of `on_press`: a button whose internal
/// `status` field has not yet observed a `RedrawRequested` event is drawn
/// via `self.status.unwrap_or(Status::Disabled)` (`iced_widget 0.14.2`,
/// `button.rs:376`), defaulting to `Disabled` on its very first draw
/// regardless of whether a press handler is set. What keeps that route from
/// firing is a property of the **runtime**, not of this call-site survey:
/// `iced_winit 0.14.0`'s redraw loop updates every widget with a
/// `RedrawRequested` event before each draw, so `status` is always `Some` by
/// the time a button is actually styled. Removed as dead code rather than
/// tuned either way -- had that runtime guarantee ever lapsed, the deleted
/// branch would have dimmed a perfectly *enabled* button's label on its
/// first draw, a rendering defect rather than an accommodation, which makes
/// the deletion more right than the first write-up of this comment claimed,
/// not less. See `theme/tests.rs`'s `every_production_text_colour_is_a_bare_
/// theme_role_or_a_declared_exception` for the guard that now stops a
/// replacement from shipping unmeasured the same way.
pub(crate) fn button_style(
    theme: Theme,
) -> impl Fn(&AppTheme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_base_theme: &AppTheme, status: iced::widget::button::Status| {
        use iced::widget::button::Status;
        let raised = matches!(status, Status::Hovered | Status::Pressed);
        iced::widget::button::Style {
            background: Some(iced::Background::Color(theme.surface_elevated())),
            text_color: theme.foreground(),
            border: iced::Border {
                color: if raised {
                    theme.border_focused()
                } else {
                    theme.border_default()
                },
                width: if raised { 2.0 } else { 1.0 },
                radius: 4.0.into(),
            },
            ..iced::widget::button::Style::default()
        }
    }
}

/// **Every scrollable's look** (RFC-083 T0 slice B), from the theme's own roles. `iced`'s own draws a
/// rail (`background.weak`) and a handle (`background.strongest`, `primary.strong` when the pointer is
/// on it, `primary.base` when dragged) from `iced::Theme`, which no `[theme]` reached.
///
/// - **The rail is not drawn.** The handle sits on the surface the list is drawn on, so the surface
///   is what the guard measures it against (`background`, `surface_elevated`).
/// - **The handle is `scrollbar_handle`, the same color still, hovered and dragged:** a hover carries
///   no fact. (The handle's place and size carry the one fact a scrollbar has.)
/// - **The middle-click auto-scroll marker takes existing roles:** `surface_elevated` fill,
///   `border_focused` ring (1 px), `foreground` arrows, and no shadow. The arrows are the pair D5
///   already measures at 4.5:1, and the ring is the pair the focus border is measured at 3:1, on
///   both surfaces.
///
/// Every production `scrollable(` is given this style; `every_production_scrollable_has_the_themes_
/// style` (`theme/tests.rs`) fails otherwise.
pub(crate) fn scrollable_style(
    theme: Theme,
) -> impl Fn(&AppTheme, iced::widget::scrollable::Status) -> iced::widget::scrollable::Style {
    move |_base_theme: &AppTheme, _status: iced::widget::scrollable::Status| {
        use iced::widget::scrollable::{AutoScroll, Rail, Scroller, Style};
        let rail = Rail {
            background: None,
            border: iced::Border::default(),
            scroller: Scroller {
                background: iced::Background::Color(theme.scrollbar_handle()),
                border: iced::Border {
                    radius: 2.0.into(),
                    ..iced::Border::default()
                },
            },
        };
        Style {
            container: iced::widget::container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: AutoScroll {
                background: iced::Background::Color(theme.surface_elevated()),
                border: iced::Border {
                    color: theme.border_focused(),
                    width: 1.0,
                    radius: u32::MAX.into(),
                },
                shadow: iced::Shadow::default(),
                icon: theme.foreground(),
            },
        }
    }
}

/// `iced::widget::button`, drawn from the theme ([`button_style`]). Every button
/// in the shell is built with this, not with iced's own; one that wants another
/// look (the tab strip's) sets `.style(..)` after it, as before.
pub(crate) fn button<'a, Message>(
    theme: Theme,
    content: impl Into<Element<'a, Message>>,
) -> iced::widget::Button<'a, Message, AppTheme>
where
    Message: 'a,
{
    iced::widget::button(content).style(button_style(theme))
}

/// The installed font family whose name is `wanted` (compared without regard to
/// case, as the font database itself does), spelled as the database spells it --
/// or `None` if nothing installed answers to it.
///
/// **This is the whole of how a configured family reaches the renderer, and it
/// is a lookup, not a load** (RFC-054 D6, §3): `wanted` is *compared* with names
/// the database already holds, never opened, and what comes back is one of those
/// names, not the user's string. Nothing a user wrote is parsed as a font.
///
/// The renderer's own database is asked (`iced_graphics`' global font system),
/// so a `Some` here is a family the renderer will find; a second scan of the
/// system's fonts would answer a different question. `Font::with_name` needs a
/// `&'static str`, so the database's spelling is interned -- bounded by the
/// number of installed families, **not** by what anyone types.
pub(crate) fn installed_family(wanted: &str) -> Option<&'static str> {
    static INTERNED: Mutex<Option<HashMap<String, &'static str>>> = Mutex::new(None);

    let canonical: String = {
        let system = iced::advanced::graphics::text::font_system();
        let mut system = system.write().ok()?;
        system
            .raw()
            .db()
            .faces()
            .flat_map(|face| face.families.iter())
            .map(|(name, _language)| name)
            .find(|name| name.eq_ignore_ascii_case(wanted))?
            .clone()
    };
    let mut interned = INTERNED.lock().ok()?;
    let interned = interned.get_or_insert_with(HashMap::new);
    let name: &'static str = interned
        .entry(canonical)
        .or_insert_with_key(|name| Box::leak(name.clone().into_boxed_str()));
    Some(name)
}

#[cfg(test)]
mod tests;
