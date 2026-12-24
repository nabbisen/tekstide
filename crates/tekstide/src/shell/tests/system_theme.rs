//! RFC-083 T4, review 765: `[theme] base = "system"` in the real `update`. The window starts dark with
//! no line; the reply to `system::theme()` is the answer; a `theme_changes()` that comes before it is
//! ignored; a change applies without writing the file; the theme picker holds a change back until it
//! closes; and `Ctrl+Alt+C` reads the file with the latest answer.

use super::*;

use iced::theme::Mode;
use tekstide_core::config::{BuiltInTheme, SystemPlatform, ThemeChoice};

const SYSTEM: &str = "[theme]\nbase = \"system\"\n";

const NOT_SAID_LINE: &str = "Configuration: theme.base is \"system\", and the system has not said whether it prefers light or dark, so the dark theme is in force.";
const UNAVAILABLE_LINE: &str = "Configuration: theme.base is \"system\", but Tekstide cannot follow the system's setting on macOS yet, so the dark theme is in force.";

/// A state from a configuration file whose system platform is **Linux**, whatever the tests run on:
/// the platform is a value (RFC-083 T4), and the macOS job runs these tests too. The macOS tests set
/// `MacOs` themselves.
fn linux_state(label: &str, contents: &str) -> (State, PathBuf) {
    let (mut state, home) = state_from_config(label, contents);
    state.configuration.system_theme.platform = SystemPlatform::Linux;
    (state, home)
}

fn reply(state: &mut State, mode: Mode) {
    let _ = super::super::update(state, Message::SystemThemeReply(mode));
}

fn changed(state: &mut State, mode: Mode) {
    let _ = super::super::update(state, Message::SystemThemeChanged(mode));
}

fn board(state: &State) -> Vec<String> {
    project_board_configuration_lines(state)
}

fn config_text(home: &Path) -> String {
    std::fs::read_to_string(config_file_of(home)).unwrap()
}

/// What the window, the `iced` theme and the terminals' palette are, for one built-in theme (no colors
/// of the user's over it).
fn assert_in_force(state: &State, theme: BuiltInTheme, context: &str) {
    assert_eq!(
        state.theme.background().r,
        theme.palette().background.r,
        "{context}: the window"
    );
    assert_eq!(
        state.iced_theme().palette().background,
        state.theme.background(),
        "{context}: the iced theme"
    );
    assert_eq!(
        *state.theme.terminal_palette(),
        theme.terminal_palette(),
        "{context}: the terminal palette"
    );
    assert_eq!(
        state.configuration.theme, state.theme,
        "{context}: the configuration's own copy"
    );
    assert_eq!(
        state
            .configuration
            .store
            .as_ref()
            .unwrap()
            .current()
            .theme
            .base,
        theme,
        "{context}: the settings in force"
    );
}

// --- startup -----------------------------------------------------------------------------------

/// Before the reply: dark, no line. **A `theme_changes()` before the reply is ignored** (the spike saw a
/// transient `None` ahead of the real mode). The reply is the answer.
#[test]
fn startup_is_dark_with_no_line_until_the_reply_and_a_change_before_it_is_ignored() {
    let (mut state, _home) = linux_state("sys-start", SYSTEM);
    assert_in_force(&state, BuiltInTheme::Dark, "before the reply");
    assert_eq!(
        board(&state),
        Vec::<String>::new(),
        "no line before the reply"
    );

    // The transient `None`, and even a real-looking mode: neither is the answer yet.
    changed(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "a None before the reply");
    assert_eq!(board(&state), Vec::<String>::new());
    changed(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Dark, "a Light before the reply");
    assert!(state.configuration.system_theme.latest.is_none());

    reply(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "after the reply Light");
    assert_eq!(
        board(&state),
        Vec::<String>::new(),
        "the system said: no line"
    );
}

/// A file that does not say `"system"` is not touched by any of it.
#[test]
fn a_theme_by_name_ignores_the_system_and_says_nothing() {
    let (mut state, _home) = linux_state("sys-fixed", "[theme]\nbase = \"high-contrast\"\n");
    reply(&mut state, Mode::Light);
    changed(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::HighContrast, "named by name");
    assert_eq!(board(&state), Vec::<String>::new());
}

// --- a change while running --------------------------------------------------------------------

/// Light to dark is applied to the window, the `iced` theme and the terminals' palette, and **the file's
/// bytes and modification time are exactly as they were.**
#[test]
fn a_change_while_running_is_applied_and_writes_nothing() {
    let (mut state, home) = linux_state("sys-change", SYSTEM);
    reply(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "light");
    let file = config_file_of(&home);
    let bytes = std::fs::read(&file).unwrap();
    let modified = std::fs::metadata(&file).unwrap().modified().unwrap();

    changed(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "light to dark");
    changed(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "dark to light");
    changed(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "light to dark again");

    assert_eq!(
        std::fs::read(&file).unwrap(),
        bytes,
        "the file is not written"
    );
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        modified,
        "nor touched"
    );
}

/// A change to `None` goes to dark with the *not said* line; a later `Light` takes the line away.
#[test]
fn a_change_to_none_gives_dark_and_the_not_said_line_and_a_later_answer_removes_it() {
    let (mut state, _home) = linux_state("sys-none", SYSTEM);
    reply(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "light");

    changed(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "None");
    assert_eq!(board(&state), [NOT_SAID_LINE]);

    changed(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "Light again");
    assert_eq!(
        board(&state),
        Vec::<String>::new(),
        "the line goes when the system says"
    );

    // Not said from the start, too: the reply itself.
    let (mut state, _home) = linux_state("sys-none-reply", SYSTEM);
    reply(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "reply None");
    assert_eq!(board(&state), [NOT_SAID_LINE]);
}

/// macOS: dark, and the *unavailable* line, whatever the system says.
#[test]
fn on_macos_the_answer_is_not_followed_and_the_board_says_so() {
    for mode in [Mode::Light, Mode::Dark, Mode::None] {
        let (mut state, _home) = linux_state("sys-macos", SYSTEM);
        state.configuration.system_theme.platform = SystemPlatform::MacOs;
        reply(&mut state, mode);
        assert_in_force(&state, BuiltInTheme::Dark, &format!("macOS, {mode:?}"));
        assert_eq!(board(&state), [UNAVAILABLE_LINE], "{mode:?}");
        changed(&mut state, Mode::Light);
        assert_in_force(&state, BuiltInTheme::Dark, "macOS, a change");
    }
}

/// Under `"system"` resolved to light, the guard measures at light: the white `foreground` is taken
/// back, the line names `light`, and it goes when the system turns dark (where white is fine).
#[test]
fn the_guard_and_the_board_follow_the_resolved_theme() {
    let (mut state, _home) = linux_state(
        "sys-guard",
        "[theme]\nbase = \"system\"\nforeground = \"#FFFFFF\"\n",
    );
    reply(&mut state, Mode::Dark);
    assert_eq!(
        board(&state),
        Vec::<String>::new(),
        "white is fine over dark"
    );
    let white_over_dark = state.theme.foreground();

    changed(&mut state, Mode::Light);
    let lines: Vec<String> = board(&state).iter().map(|line| plain_words(line)).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("theme.foreground")
            && lines[0].contains("the light theme's color stands"),
        "{}",
        lines[0]
    );
    assert_eq!(
        state.theme.foreground().r,
        BuiltInTheme::Light.palette().foreground.r,
        "light's own foreground stands"
    );

    changed(&mut state, Mode::Dark);
    assert_eq!(board(&state), Vec::<String>::new());
    assert_eq!(state.theme.foreground(), white_over_dark);
}

// --- Ctrl+Alt+C --------------------------------------------------------------------------------

/// `Ctrl+Alt+C` under `"system"` resolves with the last mode the system gave.
#[test]
fn reload_under_system_keeps_the_last_mode_the_system_gave() {
    let (mut state, home) = linux_state("sys-reload", SYSTEM);
    reply(&mut state, Mode::Light);
    changed(&mut state, Mode::Dark);
    changed(&mut state, Mode::Light);
    rewrite_config(
        &home,
        "[theme]\nbase = \"system\"\n\n[font]\nbody_size = 18\n",
    );
    press_reload_configuration(&mut state);
    assert_in_force(&state, BuiltInTheme::Light, "after the reload");
    assert_eq!(state.theme.font_size_body(), 18.0, "the file was read");
    assert_eq!(board(&state), Vec::<String>::new());

    // And the reload is where `None` is seen too.
    changed(&mut state, Mode::None);
    press_reload_configuration(&mut state);
    assert_in_force(&state, BuiltInTheme::Dark, "reload after None");
    assert_eq!(board(&state), [NOT_SAID_LINE]);
}

// --- the picker --------------------------------------------------------------------------------

/// The fourth row, last, says what it resolves to now, in each of its four states.
#[test]
fn the_fourth_row_says_what_it_resolves_to_in_each_state() {
    let cases = [
        (
            SystemPlatform::Linux,
            Some(Mode::Light),
            "Follow the system: light, now",
        ),
        (
            SystemPlatform::Linux,
            Some(Mode::Dark),
            "Follow the system: dark, now",
        ),
        (
            SystemPlatform::Linux,
            Some(Mode::None),
            "Follow the system: it has not said, so dark",
        ),
        (
            SystemPlatform::MacOs,
            Some(Mode::Light),
            "Follow the system: not available on macOS yet, so dark",
        ),
        // Before the reply nothing is known: dark.
        (SystemPlatform::Linux, None, "Follow the system: dark, now"),
    ];
    for (platform, mode, label) in cases {
        let (mut state, _home) = linux_state("sys-row", "");
        state.configuration.system_theme.platform = platform;
        if let Some(mode) = mode {
            reply(&mut state, mode);
        }
        press_open_theme_picker(&mut state);
        let rows = super::super::theme_picker::row_lines(&state, picker(&state));
        assert_eq!(rows.len(), 4, "{rows:?}");
        assert_eq!(rows[3], format!("  {label}"), "{platform:?} {mode:?}");
    }
}

/// `Enter` on the fourth row writes `base = "system"`, and the window is what the file says.
#[test]
fn enter_on_the_fourth_row_writes_system_and_the_window_follows_it() {
    let (mut state, home) = linux_state("sys-enter", "");
    reply(&mut state, Mode::Light);
    assert_in_force(
        &state,
        BuiltInTheme::Dark,
        "a theme by default is not the system's",
    );
    press_open_theme_picker(&mut state);
    for _ in 0..3 {
        down(&mut state);
    }
    assert_eq!(picker(&state).shown, ThemeChoice::System);
    assert_eq!(
        state.theme.background().r,
        BuiltInTheme::Light.palette().background.r,
        "the row previews what it resolves to"
    );
    assert_eq!(
        *state.theme.terminal_palette(),
        BuiltInTheme::Light.terminal_palette()
    );
    assert_eq!(
        picker_statement(&state),
        [format!(
            "Enter writes base = \"system\" into {}.",
            config_file_of(&home).display()
        )]
    );
    enter(&mut state);
    assert_eq!(config_text(&home), "[theme]\nbase = \"system\"\n");
    assert_in_force(&state, BuiltInTheme::Light, "written");
    let store = state.configuration.store.as_ref().unwrap();
    assert_eq!(store.current().theme.choice, ThemeChoice::System);
    assert_eq!(
        super::super::theme_picker::row_lines(&state, picker(&state))[3],
        "> Follow the system: light, now (in use)"
    );
    escape(&mut state);
    assert!(state.modal.is_none());
    // And a change after it is followed.
    changed(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "followed after the picker");
}

/// **A change while the picker is open is held**: the preview stays, and when the picker closes
/// (`Escape` restores the theme in use, then the held change is applied) the result is the new mode's
/// theme.
#[test]
fn a_change_while_the_picker_is_open_is_held_and_applied_when_it_closes() {
    let (mut state, home) = linux_state("sys-held", SYSTEM);
    reply(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "dark");
    let bytes = std::fs::read(config_file_of(&home)).unwrap();
    press_open_theme_picker(&mut state);
    // The theme in use is the fourth row; one `Up` shows high contrast, so the preview is neither
    // mode's theme.
    up(&mut state);
    let preview = state.theme;
    assert_eq!(
        state.theme.background().r,
        BuiltInTheme::HighContrast.palette().background.r
    );

    changed(&mut state, Mode::Light);
    assert_eq!(state.theme, preview, "held: the preview is left as it was");
    assert!(state.modal.is_some());
    assert_eq!(
        state
            .configuration
            .store
            .as_ref()
            .unwrap()
            .current()
            .theme
            .base,
        BuiltInTheme::Dark,
        "the settings in force are as they were"
    );

    escape(&mut state);
    assert!(state.modal.is_none());
    assert_in_force(
        &state,
        BuiltInTheme::Light,
        "after Escape: the new mode's theme",
    );
    assert_eq!(
        std::fs::read(config_file_of(&home)).unwrap(),
        bytes,
        "no write"
    );
}

/// The same hold when the picker closes with `Enter` on the theme in use, and `Enter`'s own reload
/// (writing another theme) already uses the latest mode.
#[test]
fn enter_closes_the_picker_and_the_held_change_applies_either_way() {
    // `Enter` on the row in use: closes, then the held change is applied.
    let (mut state, _home) = linux_state("sys-held-enter", SYSTEM);
    reply(&mut state, Mode::Dark);
    press_open_theme_picker(&mut state);
    // The row in use is the fourth (`system`): go to it and back to rest on it.
    for _ in 0..3 {
        down(&mut state);
    }
    changed(&mut state, Mode::Light);
    enter(&mut state);
    assert!(state.modal.is_none(), "Enter on the row in use closes");
    assert_in_force(&state, BuiltInTheme::Light, "Enter on the row in use");

    // `Enter` writing `system` over a named theme while a change is held: the reload uses the latest.
    let (mut state, home) = linux_state("sys-held-write", "[theme]\nbase = \"dark\"\n");
    reply(&mut state, Mode::Dark);
    press_open_theme_picker(&mut state);
    for _ in 0..3 {
        down(&mut state);
    }
    changed(&mut state, Mode::Light);
    enter(&mut state);
    assert_eq!(config_text(&home), "[theme]\nbase = \"system\"\n");
    assert_in_force(
        &state,
        BuiltInTheme::Light,
        "the reload used the latest mode",
    );
    escape(&mut state);
    assert_in_force(
        &state,
        BuiltInTheme::Light,
        "and it stays when the picker closes",
    );
}

// --- the strings -------------------------------------------------------------------------------

/// The refusal sentence for a `base` that is not one of the four words names all four.
#[test]
fn the_refusal_sentence_names_the_four_words() {
    let (state, _home) = linux_state("sys-refusal", "[theme]\nbase = \"auto\"\n");
    let lines = board(&state);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains(
            "It must be \"dark\", \"light\", \"high-contrast\" or \"system\", in quotes; the default is \"dark\"."
        ),
        "{}",
        lines[0]
    );
}
