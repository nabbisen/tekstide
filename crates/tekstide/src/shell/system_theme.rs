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
//! - **While the theme picker is open a change is held** and applied when it closes (the picker shows a
//!   preview and holds the theme to put back); `Enter`'s own reload already uses the latest answer.

use super::*;

use tekstide_core::config::{
    SystemAnswer, SystemPlatform, SystemResolution, ThemeChoice, resolve_system_theme,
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
}

impl SystemThemeState {
    pub(crate) fn new(platform: SystemPlatform) -> Self {
        Self {
            platform,
            latest: None,
            applied: None,
        }
    }

    /// What `"system"` is now: dark with no line before the reply, otherwise the resolution of the latest
    /// answer.
    pub(crate) fn resolution(&self) -> SystemResolution {
        self.latest.map_or(SystemResolution::STARTUP, |answer| {
            resolve_system_theme(self.platform, answer)
        })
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
    // The `theme.*` lines name the theme in force, so they are measured again; the others stand.
    state
        .configuration
        .fallbacks
        .retain(|fallback| !fallback.setting.starts_with("theme."));
    let mut fresh = store.theme_fallbacks();
    fresh.append(&mut state.configuration.fallbacks);
    state.configuration.fallbacks = fresh;
    let document = store.current();
    let family = document
        .font
        .family
        .as_deref()
        .and_then(crate::theme::installed_family);
    let theme = Theme::from_settings(&document.theme, &document.font, family);
    state.configuration.theme = theme;
    state.theme = theme;
}

/// The board's line when `"system"` is in force without the system having given the theme; `None` when
/// the choice is a theme by name, before the reply, or when the system said.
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
        tekstide_core::config::SystemNote::Unavailable => {
            "project-board-configuration-system-unavailable"
        }
    }))
}
