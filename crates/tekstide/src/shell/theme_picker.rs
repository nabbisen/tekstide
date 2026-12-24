//! **RFC-083 T3, slice B (review 763): the theme picker.** A modal of the three built-in themes (and, from
//! T4, a fourth row that follows the system: `base = "system"`), opened
//! by `open_theme_picker` (`Ctrl+Alt+E`). It is a second way to set one line of the configuration file,
//! and the file stays the one place the theme is set (D2 (a)): `Enter` writes `[theme] base` through
//! [`tekstide_core::config::ConfigStore::write_theme_base`] and the window reloads through the
//! `Ctrl+Alt+C` path, so what is shown afterwards is what the file says.
//!
//! - **`Up`/`Down` (and a row click) show a theme at once:** `state.theme` is replaced by the theme
//!   with *your* `[theme]` colors over it, through the guard ([`tekstide_core::config::ConfigStore::preview_theme`]), which is
//!   exactly what `Enter` would give. Fonts and everything else are as they were.
//! - **A security-sensitive change held back stays held back, unasked** (review 763, round 2). The picker's
//!   write changes `base` alone, and anything the reload holds back was held back, asked about and
//!   declined by the reload the file's bytes came from. Asking again would read as the theme change
//!   weakening a security setting. `Ctrl+Alt+C` still asks.
//! - **`Escape` puts the `Theme` in force back, as the value it was:** the modal holds it
//!   ([`ThemePickerModal::in_use`]) and restores it whole, it does not rebuild one.
//! - **`Enter` keeps the one shown.** The theme in use is not written (the file's bytes and
//!   modification time are untouched). Otherwise it is written and reloaded, and the picker stays open
//!   to say what happened: *written*, naming the file (`Enter` or `Escape` then closes it, nothing is
//!   reverted), or *refused*, with the reason and the line to add by hand (the theme in use is back in
//!   force, and `Up`/`Down` can choose again).
//!
//! **Not here:** a write when there is no configuration path at all (`ConfigurationState::store` is
//! `None`: no `$XDG_CONFIG_HOME` and no `$HOME`). There is no file to name, so the action does nothing.

use super::*;

use iced::widget::{column, row};

use tekstide_core::config::{BuiltInTheme, ThemeBaseRefusal, ThemeChoice};

/// What happened at `Enter`, kept so the picker can say it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ThemePickerOutcome {
    /// `base` is in the file, the window has reloaded, and this theme is in force.
    Written(ThemeChoice),
    /// Nothing was written, and the theme in use is back in force. `attempted` is the theme the line
    /// by hand names.
    Refused {
        attempted: ThemeChoice,
        reason: ThemeBaseRefusal,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct ThemePickerModal {
    /// **The `Theme` in force, kept whole** and put back by `Escape` (and by a refusal). Taken when the
    /// picker opens, and again after a write: a write moves what is in force, and nothing is reverted.
    pub(super) in_use: Theme,
    /// What `[theme] base` says in the settings in force: a theme, or `"system"` (RFC-083 T4).
    pub(super) in_use_base: ThemeChoice,
    /// The row with the `>`: the choice the window is showing.
    pub(super) shown: ThemeChoice,
    /// Your colors the shown theme's guard would not use, by setting name (never a value).
    pub(super) not_used: Vec<String>,
    /// Whether the configuration file exists, for what `Enter` will say it does.
    pub(super) file_exists: bool,
    pub(super) outcome: Option<ThemePickerOutcome>,
}

impl ThemePickerModal {
    fn written(&self) -> bool {
        matches!(self.outcome, Some(ThemePickerOutcome::Written(_)))
    }
}

/// `open_theme_picker`. Does nothing with another modal open (the keys that reach here are the
/// non-modal ones, so that cannot happen from a chord) or with no configuration path.
pub(super) fn open(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let Some(store) = state.configuration.store.as_ref() else {
        return;
    };
    let in_use_base = store.current().theme.choice;
    let mut modal = ThemePickerModal {
        in_use: state.theme,
        in_use_base,
        shown: in_use_base,
        not_used: Vec::new(),
        file_exists: store.config_file().is_file(),
        outcome: None,
    };
    modal.not_used = store
        .preview_choice(in_use_base, system_theme_now(state))
        .not_used
        .into_iter()
        .map(|fallback| fallback.setting)
        .collect();
    state.modal = Some(ModalContent::ThemePicker(Box::new(modal)));
}

/// Shows `theme`: the window takes the theme with your colors over it, and the modal says which of them
/// that theme's guard would not use.
fn show(state: &mut State, theme: ThemeChoice) {
    let system_theme = system_theme_now(state);
    let Some(ModalContent::ThemePicker(modal)) = state.modal.as_mut() else {
        return;
    };
    // After a write the rows are settled: `Enter` or `Escape` closes.
    if modal.written() {
        return;
    }
    let Some(store) = state.configuration.store.as_ref() else {
        return;
    };
    let preview = store.preview_choice(theme, system_theme);
    let document = store.current();
    let family = document
        .font
        .family
        .as_deref()
        .and_then(crate::theme::installed_family);
    state.theme = Theme::from_settings(&preview.settings, &document.font, family);
    modal.shown = theme;
    modal.outcome = None;
    modal.file_exists = store.config_file().is_file();
    modal.not_used = preview
        .not_used
        .into_iter()
        .map(|fallback| fallback.setting)
        .collect();
}

/// The theme `"system"` resolves to now: the latest answer, held back or not.
fn system_theme_now(state: &State) -> BuiltInTheme {
    state.configuration.system_theme.resolution().theme
}

fn position(theme: ThemeChoice) -> usize {
    ThemeChoice::ALL
        .iter()
        .position(|candidate| *candidate == theme)
        .unwrap_or(0)
}

/// `Down`: the next row, clamped (not wrapping), like the other list modals.
pub(super) fn focus_next(state: &mut State) {
    if let Some(ModalContent::ThemePicker(modal)) = state.modal.as_ref() {
        let next = (position(modal.shown) + 1).min(ThemeChoice::ALL.len() - 1);
        show(state, ThemeChoice::ALL[next]);
    }
}

/// `Up`.
pub(super) fn focus_previous(state: &mut State) {
    if let Some(ModalContent::ThemePicker(modal)) = state.modal.as_ref() {
        let previous = position(modal.shown).saturating_sub(1);
        show(state, ThemeChoice::ALL[previous]);
    }
}

/// A row clicked: it is shown, as `Up`/`Down` would show it. Nothing is kept by a click on a row.
pub(super) fn row_pressed(state: &mut State, index: usize) {
    if let Some(theme) = ThemeChoice::ALL.get(index).copied() {
        show(state, theme);
    }
}

/// `Escape`, and `Cancel`: **the `Theme` in force is put back, whole, and the picker closes.** After a
/// write `in_use` is the theme the write put in force, so nothing is reverted.
pub(super) fn dismiss(state: &mut State) {
    if let Some(ModalContent::ThemePicker(modal)) = state.modal.as_ref() {
        state.theme = modal.in_use;
    }
}

/// `Enter`, and `Keep`. `modal` was taken out of `state.modal`; whatever stays open is put back.
pub(super) fn activate(state: &mut State, mut modal: ThemePickerModal) {
    // After a write: close. Nothing is reverted.
    if modal.written() {
        return;
    }
    // The theme in use: nothing to write, and the file is not touched.
    if modal.shown == modal.in_use_base {
        state.theme = modal.in_use;
        return;
    }
    let attempted = modal.shown;
    let Some(store) = state.configuration.store.as_ref() else {
        state.theme = modal.in_use;
        return;
    };
    match store.write_theme_choice(attempted) {
        Ok(_path) => {
            // **The `Ctrl+Alt+C` path**, not a second one: the same reload, so the window is what the
            // file says. It does not ask about a security-sensitive increase the file already had
            // waiting (review 763, round 2): that was asked, and declined, by the reload these bytes
            // came from; it stays held back, and `Ctrl+Alt+C` still asks.
            let reloaded = reload_configuration_now(state, false);
            if reloaded {
                modal.in_use = state.theme;
                modal.in_use_base = attempted;
                modal.shown = attempted;
                modal.outcome = Some(ThemePickerOutcome::Written(attempted));
                refresh_notes(state, &mut modal);
            } else {
                // Written, and then the file could not be read again: the window is not what the file
                // says, so it is not reported as done.
                state.theme = modal.in_use;
                modal.shown = modal.in_use_base;
                modal.outcome = Some(ThemePickerOutcome::Refused {
                    attempted,
                    reason: ThemeBaseRefusal::CannotRead,
                });
                refresh_notes(state, &mut modal);
            }
        }
        Err(reason) => {
            state.theme = modal.in_use;
            modal.shown = modal.in_use_base;
            modal.outcome = Some(ThemePickerOutcome::Refused { attempted, reason });
            refresh_notes(state, &mut modal);
        }
    }
    state.modal = Some(ModalContent::ThemePicker(Box::new(modal)));
}

/// Recomputes what depends on the store: the colors not used, and whether the file exists.
fn refresh_notes(state: &State, modal: &mut ThemePickerModal) {
    if let Some(store) = state.configuration.store.as_ref() {
        modal.file_exists = store.config_file().is_file();
        modal.not_used = store
            .preview_choice(modal.shown, system_theme_now(state))
            .not_used
            .into_iter()
            .map(|fallback| fallback.setting)
            .collect();
    }
}

// --- the sentences ---------------------------------------------------------------------------------

fn quoted_path(path: &std::path::Path) -> tekstide_core::text_safety::DisplayText {
    tekstide_core::text_safety::quote_untrusted(&path.display().to_string())
}

/// One theme's row: its name in the catalog, and `(in use)` if it is the one in force.
pub(super) fn row_text(catalog: &Catalog, theme: BuiltInTheme, in_use: bool) -> String {
    let name = catalog.get_with_args(
        "theme-picker-row",
        &CatalogArgs::new().trusted_symbol("theme", theme.config_name()),
    );
    if in_use {
        format!("{name} {}", catalog.get("theme-picker-in-use"))
    } else {
        name
    }
}

/// **RFC-083 T4: the fourth row**, which follows the system. Its label says what it is now: `light`,
/// `dark`, `not-said` (the system has not said, so dark) or `unavailable` (macOS cannot follow yet, so
/// dark). `(in use)` follows it when `[theme] base` is `"system"`.
pub(super) fn system_row_text(
    catalog: &Catalog,
    system: &system_theme::SystemThemeState,
    in_use: bool,
) -> String {
    let label = catalog.get_with_args(
        "theme-picker-system-row",
        &CatalogArgs::new().trusted_symbol("state", system.resolution().state_name()),
    );
    if in_use {
        format!("{label} {}", catalog.get("theme-picker-in-use"))
    } else {
        label
    }
}

/// The rows, in order (the three themes, then the system): the `>` on the one shown, and `(in use)` on
/// the one in force.
pub(super) fn row_lines(state: &State, modal: &ThemePickerModal) -> Vec<String> {
    let catalog = &state.catalog;
    ThemeChoice::ALL
        .into_iter()
        .map(|choice| {
            let marker = if choice == modal.shown { "> " } else { "  " };
            let in_use = choice == modal.in_use_base;
            let text = match choice {
                ThemeChoice::Fixed(theme) => row_text(catalog, theme, in_use),
                ThemeChoice::System => {
                    system_row_text(catalog, &state.configuration.system_theme, in_use)
                }
            };
            format!("{marker}{text}")
        })
        .collect()
}

/// What `Enter` will do, naming the file (or, once something happened, what did).
pub(super) fn statement(state: &State, modal: &ThemePickerModal) -> Vec<String> {
    let catalog = &state.catalog;
    let Some(store) = state.configuration.store.as_ref() else {
        return Vec::new();
    };
    let path = quoted_path(store.config_file());
    match modal.outcome {
        Some(ThemePickerOutcome::Written(theme)) => vec![
            catalog.get_with_args(
                "theme-picker-written",
                &CatalogArgs::new()
                    .trusted_symbol("name", theme.config_name())
                    .untrusted("path", &path),
            ),
            catalog.get("theme-picker-done-hint"),
        ],
        Some(ThemePickerOutcome::Refused { attempted, reason }) => vec![
            catalog.get_with_args(
                "theme-picker-refused",
                &CatalogArgs::new()
                    .trusted_symbol("reason", reason.config_name())
                    .untrusted("path", &path)
                    .untrusted("reload_chord", &reload_chord(state)),
            ),
            catalog.get_with_args(
                "theme-picker-by-hand",
                &CatalogArgs::new().trusted_symbol("name", attempted.config_name()),
            ),
        ],
        None if modal.shown == modal.in_use_base => {
            vec![catalog.get("theme-picker-will-not-write")]
        }
        None => vec![
            catalog.get_with_args(
                "theme-picker-will-write",
                &CatalogArgs::new()
                    .trusted_symbol("exists", if modal.file_exists { "yes" } else { "no" })
                    .trusted_symbol("name", modal.shown.config_name())
                    .untrusted("path", &path),
            ),
        ],
    }
}

/// `reload_configuration`'s chord as bound, in the policy's spelling.
fn reload_chord(state: &State) -> tekstide_core::text_safety::DisplayText {
    let policy = &state.configuration.keybinding_policy;
    let chord = policy
        .rule_for(NavigationAction::ReloadConfiguration)
        .and_then(|rule| rule.effective_binding())
        .unwrap_or_default();
    // The platform's spelling (`Cmd` for `Ctrl` on macOS), as the keyboard reference spells it.
    tekstide_core::text_safety::quote_untrusted(
        &tekstide_core::navigation::Chord::display_spelling(chord),
    )
}

/// The line naming your colors the shown theme's guard would not use, when there are any.
pub(super) fn falls_back_line(catalog: &Catalog, modal: &ThemePickerModal) -> Option<String> {
    if modal.not_used.is_empty() {
        return None;
    }
    let settings = tekstide_core::text_safety::quote_untrusted(&modal.not_used.join(", "));
    Some(
        catalog.get_with_args(
            "theme-picker-falls-back",
            &CatalogArgs::new()
                .number("count", modal.not_used.len() as u32)
                .untrusted("settings", &settings),
        ),
    )
}

pub(super) fn view<'a>(state: &'a State, modal: &'a ThemePickerModal) -> Element<'a, Message> {
    let catalog = &state.catalog;
    let header = text(catalog.get("theme-picker-title")).size(state.theme.font_size_heading());

    let mut rows = column![].spacing(6);
    for (index, line) in row_lines(state, modal).into_iter().enumerate() {
        rows = rows.push(
            crate::theme::button(state.theme, text(line).size(state.theme.font_size_body()))
                .on_press(Message::ThemePickerRowPressed(index)),
        );
    }
    let mut body = column![rows].spacing(MODAL_SECTION_SPACING_PX);
    if let Some(line) = falls_back_line(catalog, modal) {
        body = body.push(text(line).size(state.theme.font_size_body()));
    }
    for line in statement(state, modal) {
        body = body.push(text(line).size(state.theme.font_size_body()));
    }

    let hint = if modal.written() {
        // The written statement already ends with the done hint.
        None
    } else {
        Some(text(catalog.get("theme-picker-hint")).size(state.theme.font_size_status()))
    };
    let buttons = row![
        crate::theme::button(
            state.theme,
            text(catalog.get("theme-picker-keep")).size(state.theme.font_size_body()),
        )
        .on_press(Message::ThemePickerKeepPressed),
        crate::theme::button(
            state.theme,
            text(catalog.get("theme-picker-cancel")).size(state.theme.font_size_body()),
        )
        .on_press(Message::ModalDismiss),
    ]
    .spacing(MODAL_SECTION_SPACING_PX);
    let mut footer = column![buttons].spacing(MODAL_SECTION_SPACING_PX);
    if let Some(hint) = hint {
        footer = footer.push(hint);
    }
    modal_dialog_box_with_header(state, Some(header.into()), body.into(), footer.into())
}
