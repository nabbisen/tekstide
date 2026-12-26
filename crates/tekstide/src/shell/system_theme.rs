//! **RFC-083 T4 (review 765): following the system's light or dark setting** for `[theme] base = "system"`.
//!
//! What `iced` gives (the T4 spike, `rfcs/handoffs/083-t4-spike.md`): [`iced::system::theme`], one
//! question asked at startup whose reply is the answer, and [`iced::system::theme_changes`], which says
//! when it changes. The pure part, which theme an answer is, is
//! [`tekstide_core::config::resolve_system_theme`] (the platform is a value, so the tests run either).
//!
//! - **Before the reply the window is dark, with no line.** The first view is built before the system
//!   has answered; the reply comes about 55 ms later.
//! - **`theme_changes()` is ignored until the reply has come.** The spike saw it carry a transient
//!   `None` ahead of the real mode at startup, in the same instant; the reply is the one that is right.
//! - **A change is applied without writing the file.** The theme and the board's line are recomputed
//!   from the bytes the settings in force came from, as `Enter` in the picker would compute them.
//! - **The first frame is the remembered theme** (slice C, review 767): under `base = "system"` the
//!   theme the system last gave is kept in `system-theme.json` in the state directory
//!   ([`tekstide_core::system_theme_state`]), read at startup and written when the resolved theme
//!   differs from the file's. Under a named theme the file is neither read nor written.
//! - **While the theme picker is open a change is held** and applied when it closes (the picker shows a
//!   preview and holds the theme to put back); `Enter`'s own reload already uses the latest answer.

use super::*;

use tekstide_core::config::{
    BuiltInTheme, SystemAnswer, SystemPlatform, SystemResolution, ThemeChoice, resolve_system_theme,
};

/// What the shell knows of the system's answer.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SystemThemeState {
    /// The platform, as a value: a test makes either.
    pub(crate) platform: SystemPlatform,
    /// The latest answer; `None` until `system::theme()` has replied.
    pub(crate) latest: Option<SystemAnswer>,
    /// The answer the theme in force was resolved with; `None` before the reply.
    pub(crate) applied: Option<SystemAnswer>,
    /// **Slice C.** What `system-theme.json` says (dark or light), when it was read and was good, or
    /// was last written; `None` when `base` is not `"system"` at startup, or the file gave nothing.
    pub(crate) remembered: Option<BuiltInTheme>,
}

impl SystemThemeState {
    pub(crate) fn new(platform: SystemPlatform) -> Self {
        Self {
            platform,
            latest: None,
            applied: None,
            remembered: None,
        }
    }

    /// What `"system"` is now: before the reply, the remembered theme (dark when there is none) with no
    /// line; otherwise the resolution of the latest answer.
    pub(crate) fn resolution(&self) -> SystemResolution {
        self.latest.map_or(
            SystemResolution {
                theme: self.remembered.unwrap_or(SystemResolution::STARTUP.theme),
                note: None,
            },
            |answer| resolve_system_theme(self.platform, answer),
        )
    }
}

impl Default for SystemThemeState {
    fn default() -> Self {
        Self::new(SystemPlatform::current())
    }
}

/// What the system said, from `iced`'s mode.
pub(super) fn answer_of(mode: iced::theme::Mode) -> SystemAnswer {
    match mode {
        iced::theme::Mode::Light => SystemAnswer::Light,
        iced::theme::Mode::Dark => SystemAnswer::Dark,
        iced::theme::Mode::None => SystemAnswer::NotSaid,
    }
}

/// The startup question, asked once.
pub(crate) fn ask() -> Task<Message> {
    iced::system::theme().map(Message::SystemThemeReply)
}

/// The subscription to changes.
pub(crate) fn changes() -> Subscription<Message> {
    iced::system::theme_changes().map(Message::SystemThemeChanged)
}

/// `Message::SystemThemeReply`: the answer. Recorded, and applied by [`apply_latest`] once nothing holds
/// it back.
pub(super) fn reply(state: &mut State, mode: iced::theme::Mode) {
    record(state, mode);
}

/// `Message::SystemThemeChanged`: **ignored until the reply has come.**
pub(super) fn changed(state: &mut State, mode: iced::theme::Mode) {
    if state.configuration.system_theme.latest.is_none() {
        return;
    }
    record(state, mode);
}

fn record(state: &mut State, mode: iced::theme::Mode) {
    let answer = answer_of(mode);
    state.configuration.system_theme.latest = Some(answer);
    let resolved = state.configuration.system_theme.resolution().theme;
    if let Some(store) = state.configuration.store.as_mut() {
        store.note_system_theme(resolved);
    }
}

/// Applies the latest answer to the theme in force, **when nothing holds it back**: the picker open
/// holds it. Nothing is read from the disk and nothing is written.
pub(super) fn apply_latest(state: &mut State) {
    if matches!(state.modal, Some(ModalContent::ThemePicker(_))) {
        return;
    }
    let system = state.configuration.system_theme;
    let Some(latest) = system.latest else {
        return;
    };
    if system.applied == Some(latest) {
        return;
    }
    state.configuration.system_theme.applied = Some(latest);
    let resolved = system.resolution().theme;
    let Some(store) = state.configuration.store.as_mut() else {
        return;
    };
    store.set_system_theme(resolved);
    if store.current().theme.choice != ThemeChoice::System {
        return;
    }
    // The `theme.*` lines name the theme in force, so the guard measures again, and **the lines come
    // back where a fresh load puts them** (slice C): the file's own, in the parser's order, then what
    // only the window knows (a font family that is not installed), as `appearance_in_force` adds it.
    let mut rebuilt = store.fallbacks_as_loaded();
    rebuilt.extend(
        state
            .configuration
            .fallbacks
            .iter()
            .filter(|fallback| {
                fallback.reason == tekstide_core::config::FallbackReason::FamilyUnavailable
            })
            .cloned(),
    );
    state.configuration.fallbacks = rebuilt;
    let document = store.current();
    let family = document
        .font
        .family
        .as_deref()
        .and_then(crate::theme::installed_family);
    let theme = Theme::from_settings(&document.theme, &document.font, family);
    state.configuration.theme = theme;
    state.theme = theme;
    remember(state);
}

/// **Slice C: writes the remembered theme** when `base` is `"system"`, the system has answered and the
/// answer is what is in force, and the theme it resolves to is not what the file says (or there is no
/// good file). **Never on a start that changes nothing, and never under a named theme.** A failed write
/// is silent: it costs one frame at the next start.
pub(super) fn remember(state: &mut State) {
    let Some(store) = state.configuration.store.as_ref() else {
        return;
    };
    if store.current().theme.choice != ThemeChoice::System {
        return;
    }
    let system = state.configuration.system_theme;
    let Some(latest) = system.latest else {
        return;
    };
    if system.applied != Some(latest) {
        return;
    }
    let resolved = system.resolution().theme;
    if system.remembered == Some(resolved) {
        return;
    }
    let Some(directory) = super::resolve_agent_run_state_dir() else {
        return;
    };
    if tekstide_core::system_theme_state::save_system_theme(&directory, resolved).is_ok() {
        state.configuration.system_theme.remembered = Some(resolved);
    }
}

/// The board's line about what `"system"` resolved to: *not said* (the system gave nothing, so dark) or, on
/// macOS, *at start* (a change takes effect the next time Tekstide starts); `None` when the choice is a theme
/// by name, before the reply, or on Linux when the system said.
pub(super) fn board_line(state: &State) -> Option<String> {
    let store = state.configuration.store.as_ref()?;
    if store.current().theme.choice != ThemeChoice::System {
        return None;
    }
    let system = state.configuration.system_theme;
    let applied = system.applied?;
    let note = resolve_system_theme(system.platform, applied).note?;
    Some(state.catalog.get(match note {
        tekstide_core::config::SystemNote::NotSaid => "project-board-configuration-system-not-said",
        tekstide_core::config::SystemNote::AtStart => "project-board-configuration-system-at-start",
    }))
}
