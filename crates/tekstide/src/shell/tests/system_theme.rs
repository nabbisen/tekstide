//! RFC-083 T4, review 765: `[theme] base = "system"` in the real `update`. The window starts dark with
//! no line; the reply to `system::theme()` is the answer; a `theme_changes()` that comes before it is
//! ignored; a change applies without writing the file; the theme picker holds a change back until it
//! closes; and `Ctrl+Alt+C` reads the file with the latest answer.

use super::*;

use iced::theme::Mode;
use tekstide_core::config::{BuiltInTheme, SystemPlatform, ThemeChoice};

const SYSTEM: &str = "[theme]\nbase = \"system\"\n";

const NOT_SAID_LINE: &str = "Configuration: theme.base is \"system\", and the system has not said whether it prefers light or dark, so the dark theme is in force.";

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

/// A state from a configuration file whose system platform is **macOS**, whatever the tests run on.
fn macos_state(label: &str, contents: &str) -> (State, PathBuf) {
    let (mut state, home) = state_from_config(label, contents);
    state.configuration.system_theme.platform = SystemPlatform::MacOs;
    (state, home)
}

/// RFC-083 T4 slice D (review 768), changed by slice E (review 769). **macOS, a reply of `Light`:** light
/// is in force, and **no line** (the *at start* line of slice D is gone: the window is no longer pinned, so
/// a change is heard); `Dark` likewise.
#[test]
fn on_macos_a_reply_of_light_or_dark_is_followed_with_no_line() {
    for (mode, theme) in [
        (Mode::Light, BuiltInTheme::Light),
        (Mode::Dark, BuiltInTheme::Dark),
    ] {
        let (mut state, _home) = macos_state("sys-macos-said", SYSTEM);
        assert_eq!(
            board(&state),
            Vec::<String>::new(),
            "no line before the reply"
        );
        reply(&mut state, mode);
        assert_in_force(&state, theme, &format!("macOS, {mode:?}"));
        assert_eq!(board(&state), Vec::<String>::new(), "{mode:?}");
    }
}

/// **macOS, a reply of `None`:** dark, with the *not said* line (the same as Linux).
#[test]
fn on_macos_a_reply_of_none_is_dark_with_the_not_said_line() {
    let (mut state, _home) = macos_state("sys-macos-none", SYSTEM);
    reply(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "macOS, None");
    assert_eq!(board(&state), [NOT_SAID_LINE]);
}

/// **macOS, a change after the reply:** applied, as on Linux, with the file unwritten. (Since slice E the
/// window is unpinned under `"system"`, so `iced` delivers one on macOS.)
#[test]
fn on_macos_a_change_after_the_reply_is_applied_as_on_linux() {
    let (mut state, home) = macos_state("sys-macos-change", SYSTEM);
    reply(&mut state, Mode::Light);
    let before = config_text(&home);
    changed(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "macOS, a change to Dark");
    assert_eq!(board(&state), Vec::<String>::new());
    changed(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "macOS, a change to None");
    assert_eq!(board(&state), [NOT_SAID_LINE]);
    changed(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "macOS, back to Light");
    assert_eq!(board(&state), Vec::<String>::new());
    assert_eq!(config_text(&home), before, "the file is not written");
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
        // macOS says what was said, as Linux does.
        (
            SystemPlatform::MacOs,
            Some(Mode::Light),
            "Follow the system: light, now",
        ),
        (
            SystemPlatform::MacOs,
            Some(Mode::Dark),
            "Follow the system: dark, now",
        ),
        (
            SystemPlatform::MacOs,
            Some(Mode::None),
            "Follow the system: it has not said, so dark",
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

// --- slice C (review 767): the remembered mode --------------------------------------------------

fn state_dir() -> PathBuf {
    super::super::resolve_agent_run_state_dir().expect("a test has a state directory of its own")
}

fn remembered_file() -> PathBuf {
    tekstide_core::system_theme_state::system_theme_file(&state_dir())
}

/// Puts a good `system-theme.json` there with `word`, and gives it a modification time well in the past,
/// so that a write is told from no write by comparing it.
fn seed_remembered(word: &str) -> std::time::SystemTime {
    std::fs::create_dir_all(state_dir()).unwrap();
    std::fs::write(
        remembered_file(),
        format!("{{\"state_version\": 1, \"theme\": \"{word}\"}}"),
    )
    .unwrap();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::options()
        .write(true)
        .open(remembered_file())
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    long_ago
}

fn remembered_word() -> Option<String> {
    tekstide_core::system_theme_state::load_remembered_system_theme(&state_dir())
        .map(|theme| theme.config_name().to_owned())
}

fn remembered_mtime() -> std::time::SystemTime {
    std::fs::metadata(remembered_file())
        .unwrap()
        .modified()
        .unwrap()
}

/// A remembered light: **the first view is light, with no line**, before any reply. The reply `Light`
/// then changes nothing visible, and **the file is not written**: its modification time and bytes are as
/// they were.
#[test]
fn startup_with_a_remembered_light_is_light_from_the_first_view_and_a_light_reply_writes_nothing() {
    let long_ago = seed_remembered("light");
    let bytes = std::fs::read(remembered_file()).unwrap();
    let (mut state, _home) = linux_state("sys-remembered-light", SYSTEM);
    assert!(
        state.configuration.system_theme.latest.is_none(),
        "no reply yet: this is the first view"
    );
    assert_in_force(&state, BuiltInTheme::Light, "the first view");
    assert_eq!(board(&state), Vec::<String>::new(), "with no line");
    // The window's own picker row and preview say the same before the reply.
    press_open_theme_picker(&mut state);
    assert_eq!(
        super::super::theme_picker::row_lines(&state, picker(&state))[3],
        "> Follow the system: light, now (in use)"
    );
    escape(&mut state);

    reply(&mut state, Mode::Light);
    assert_in_force(&state, BuiltInTheme::Light, "after the reply");
    assert_eq!(board(&state), Vec::<String>::new());
    assert_eq!(remembered_mtime(), long_ago, "the file is not written");
    assert_eq!(std::fs::read(remembered_file()).unwrap(), bytes);
}

/// A remembered light and a reply of `Dark`: dark is put in force, and the file says dark.
#[test]
fn a_remembered_light_and_a_dark_reply_puts_dark_in_force_and_the_file_says_dark() {
    seed_remembered("light");
    let (mut state, _home) = linux_state("sys-remembered-dark", SYSTEM);
    assert_in_force(&state, BuiltInTheme::Light, "the first view");
    reply(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "after the reply");
    assert_eq!(remembered_word().as_deref(), Some("dark"));
}

/// A reply of `None`: dark with the *not said* line, and the file says dark.
#[test]
fn a_none_reply_gives_dark_the_not_said_line_and_the_file_says_dark() {
    seed_remembered("light");
    let (mut state, _home) = linux_state("sys-remembered-none", SYSTEM);
    assert_in_force(&state, BuiltInTheme::Light, "the first view");
    reply(&mut state, Mode::None);
    assert_in_force(&state, BuiltInTheme::Dark, "after the reply");
    assert_eq!(board(&state), [NOT_SAID_LINE]);
    assert_eq!(remembered_word().as_deref(), Some("dark"));
}

/// No file: the first answer creates it, whichever it is; a later answer that resolves to what the file
/// says writes nothing.
#[test]
fn with_no_file_the_first_answer_creates_it_and_an_answer_that_changes_nothing_does_not_write() {
    for (mode, word) in [(Mode::Light, "light"), (Mode::Dark, "dark")] {
        let (mut state, _home) = linux_state("sys-remembered-none-file", SYSTEM);
        assert!(
            !remembered_file().exists(),
            "nothing was written at startup"
        );
        reply(&mut state, mode);
        assert_eq!(remembered_word().as_deref(), Some(word));
        // Back-date it, then answer the same again and through a change to the same.
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
        std::fs::File::options()
            .write(true)
            .open(remembered_file())
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        changed(&mut state, mode);
        changed(&mut state, mode);
        assert_eq!(remembered_mtime(), long_ago, "{word}: not written again");
        let _ = std::fs::remove_file(remembered_file());
    }
}

/// A change while running is remembered too, once, and a start where `None` and back again leaves the
/// file as the last resolved theme.
#[test]
fn a_change_while_running_is_remembered() {
    let (mut state, _home) = linux_state("sys-remembered-change", SYSTEM);
    reply(&mut state, Mode::Light);
    assert_eq!(remembered_word().as_deref(), Some("light"));
    changed(&mut state, Mode::Dark);
    assert_eq!(remembered_word().as_deref(), Some("dark"));
    changed(&mut state, Mode::None);
    assert_eq!(remembered_word().as_deref(), Some("dark"));
    changed(&mut state, Mode::Light);
    assert_eq!(remembered_word().as_deref(), Some("light"));
}

/// **Under a named theme the file is neither read nor created.**
#[test]
fn under_a_named_theme_the_file_is_neither_read_nor_created() {
    // Not read: a remembered light changes nothing under `dark`, whose first view is dark.
    let long_ago = seed_remembered("light");
    let (mut state, _home) = linux_state("sys-remembered-named", "[theme]\nbase = \"dark\"\n");
    assert_in_force(&state, BuiltInTheme::Dark, "named: the first view");
    assert_eq!(
        state.configuration.system_theme.remembered, None,
        "not read"
    );
    reply(&mut state, Mode::Light);
    changed(&mut state, Mode::Dark);
    assert_in_force(&state, BuiltInTheme::Dark, "named");
    assert_eq!(remembered_mtime(), long_ago, "not written");
    assert_eq!(remembered_word().as_deref(), Some("light"));

    // Not created: no file stays no file, under every named theme and with no config file at all.
    let _ = std::fs::remove_file(remembered_file());
    for text in [
        "[theme]\nbase = \"dark\"\n",
        "[theme]\nbase = \"light\"\n",
        "[theme]\nbase = \"high-contrast\"\n",
        "",
    ] {
        let (mut state, _home) = linux_state("sys-remembered-named-2", text);
        reply(&mut state, Mode::Light);
        changed(&mut state, Mode::Dark);
        assert!(!remembered_file().exists(), "{text:?}");
    }
}

/// **Every problem with the file is dark, silently**, and the next answer repairs it.
#[test]
fn a_bad_file_is_dark_with_no_line_and_the_next_answer_repairs_it() {
    for (label, bytes) in [
        ("not json", b"nope".to_vec()),
        (
            "another version",
            br#"{"state_version": 9, "theme": "light"}"#.to_vec(),
        ),
        (
            "another word",
            br#"{"state_version": 1, "theme": "high-contrast"}"#.to_vec(),
        ),
        ("too large", vec![b' '; 5000]),
    ] {
        std::fs::create_dir_all(state_dir()).unwrap();
        std::fs::write(remembered_file(), &bytes).unwrap();
        let (mut state, _home) = linux_state("sys-remembered-bad", SYSTEM);
        assert_in_force(&state, BuiltInTheme::Dark, label);
        assert_eq!(board(&state), Vec::<String>::new(), "{label}: silently");
        reply(&mut state, Mode::Light);
        assert_in_force(&state, BuiltInTheme::Light, label);
        assert_eq!(
            remembered_word().as_deref(),
            Some("light"),
            "{label}: repaired"
        );
    }
}

/// `Enter` on the fourth row, over a named theme, remembers what `"system"` resolves to now.
#[test]
fn choosing_the_system_in_the_picker_remembers_what_it_resolves_to() {
    let (mut state, _home) = linux_state("sys-remembered-picker", "[theme]\nbase = \"dark\"\n");
    reply(&mut state, Mode::Light);
    assert!(!remembered_file().exists(), "named: nothing yet");
    press_open_theme_picker(&mut state);
    for _ in 0..3 {
        down(&mut state);
    }
    enter(&mut state);
    assert_in_force(&state, BuiltInTheme::Light, "written");
    assert_eq!(remembered_word().as_deref(), Some("light"));
}

/// The keyboard reference's line names the system, word for word.
#[test]
fn the_keyboard_references_theme_line_names_the_system() {
    let (state, _home) = linux_state("sys-keyboard-line", "");
    assert_eq!(
        state.catalog.get("keyboard-help-open-theme-picker"),
        "Choose the theme: dark, light, high contrast, or follow the system's setting"
    );
}

/// After a system change the recomputed `theme.*` lines take **the place a fresh load gives them**, not
/// first: the file's keybinding line, then the theme's, then the window's own (a font family that is not
/// installed). The proof is a state loaded fresh with the same answer remembered, whose list is the same.
#[test]
fn after_a_change_the_board_lines_are_where_a_fresh_load_puts_them() {
    let config = "[keybindings]\nopen_help = \"nonsense\"\n\n[theme]\nbase = \"system\"\nforeground = \"#FFFFFF\"\n\n[font]\nfamily = \"NoSuchFamilyZZ\"\n";
    let (mut changed_state, _home) = linux_state("sys-order-a", config);
    reply(&mut changed_state, Mode::Dark);
    changed(&mut changed_state, Mode::Light);
    let after_change: Vec<String> = board(&changed_state);
    assert_eq!(after_change.len(), 3, "{after_change:?}");
    assert!(
        after_change[0].contains("keybindings"),
        "{}",
        after_change[0]
    );
    assert!(
        after_change[1].contains("theme.foreground"),
        "{}",
        after_change[1]
    );
    assert!(
        after_change[2].contains("font.family"),
        "{}",
        after_change[2]
    );

    seed_remembered("light");
    let (fresh, _home) = linux_state("sys-order-b", config);
    assert_eq!(
        board(&fresh),
        after_change,
        "a fresh load, light remembered"
    );
    assert_eq!(
        fresh.configuration.fallbacks, changed_state.configuration.fallbacks,
        "the same list, in the same order"
    );
}

/// **The remembered mode on macOS, for both words:** a remembered theme is the first view (no line), a
/// reply that agrees writes nothing (the modification time is compared), a reply that differs puts the
/// other theme in force and the file says it.
#[test]
fn the_remembered_mode_works_on_macos_for_both_words() {
    for (word, remembered, other_mode, other, other_word) in [
        (
            "light",
            BuiltInTheme::Light,
            Mode::Dark,
            BuiltInTheme::Dark,
            "dark",
        ),
        (
            "dark",
            BuiltInTheme::Dark,
            Mode::Light,
            BuiltInTheme::Light,
            "light",
        ),
    ] {
        let long_ago = seed_remembered(word);
        let (mut state, _home) = macos_state("sys-macos-remembered", SYSTEM);
        assert_in_force(&state, remembered, &format!("{word}: the first view"));
        assert_eq!(board(&state), Vec::<String>::new(), "{word}: no line");
        let agrees = if remembered == BuiltInTheme::Light {
            Mode::Light
        } else {
            Mode::Dark
        };
        reply(&mut state, agrees);
        assert_in_force(&state, remembered, word);
        assert_eq!(board(&state), Vec::<String>::new(), "{word}");
        assert_eq!(remembered_mtime(), long_ago, "{word}: not written");

        let (mut state, _home) = macos_state("sys-macos-remembered-2", SYSTEM);
        reply(&mut state, other_mode);
        assert_in_force(&state, other, other_word);
        assert_eq!(remembered_word().as_deref(), Some(other_word));
    }
}

// --- slice E (review 769): the window's mode ---------------------------------------------------------

/// **What `iced` pins the window to** is `theme::Base::mode()` of the theme the application returns:
/// **`Mode::None` under `base = "system"`** (the window is left unpinned, so a change of the system's
/// setting is heard on macOS as on Linux) in every state of the answer; under a theme by name,
/// `Light` or `Dark` from the theme in force, as before (on Linux: on macOS the mode is `None` under every
/// choice, the test below). The colors drawn are the resolved theme's either way. Ablated by returning
/// the resolved mode under `"system"`.
#[test]
fn the_windows_mode_is_none_under_system_and_the_themes_own_under_a_name() {
    let mode = |state: &State| iced::theme::Base::mode(&state.iced_theme());

    let (mut system, _home) = linux_state("mode-system", SYSTEM);
    assert_eq!(mode(&system), Mode::None, "system, before the reply");
    reply(&mut system, Mode::Light);
    assert_eq!(mode(&system), Mode::None, "system, a Light reply");
    assert_in_force(&system, BuiltInTheme::Light, "system, a Light reply");
    changed(&mut system, Mode::Dark);
    assert_eq!(mode(&system), Mode::None, "system, a change to Dark");
    assert_in_force(&system, BuiltInTheme::Dark, "system, a change to Dark");

    for (word, expected) in [
        ("dark", Mode::Dark),
        ("light", Mode::Light),
        ("high-contrast", Mode::Dark),
    ] {
        let (named, _home) = linux_state(
            &format!("mode-named-{word}"),
            &format!("[theme]\nbase = \"{word}\"\n"),
        );
        assert_eq!(mode(&named), expected, "{word}");
    }
}

/// RFC-083 T4, slice E, round 2 (review 769). **On macOS the window's mode is `Mode::None` under every
/// choice**: `dark`, `light`, `high-contrast` and `system` (before the reply, after a `Light` reply, and
/// after a change to `Dark`). The window is never pinned there, so `iced` always hears the system: a pinned
/// window ignores the system's change to the pinned mode, and `winit` sends no event after the unpin
/// (measured: `rfcs/handoffs/083-t4-spike.md`), which would make the picker's *now* line false. The colors
/// drawn are still the resolved theme's. **On Linux** the mode is as before (the test above). Ablated by
/// pinning on macOS again.
#[test]
fn on_macos_the_windows_mode_is_none_under_every_choice() {
    let mode = |state: &State| iced::theme::Base::mode(&state.iced_theme());

    for (word, theme) in [
        ("dark", BuiltInTheme::Dark),
        ("light", BuiltInTheme::Light),
        ("high-contrast", BuiltInTheme::HighContrast),
    ] {
        let (named, _home) = macos_state(
            &format!("mode-macos-{word}"),
            &format!("[theme]\nbase = \"{word}\"\n"),
        );
        assert_eq!(mode(&named), Mode::None, "{word} on macOS");
        assert_in_force(&named, theme, word);
    }

    let (mut system, _home) = macos_state("mode-macos-system", SYSTEM);
    assert_eq!(
        mode(&system),
        Mode::None,
        "system on macOS, before the reply"
    );
    reply(&mut system, Mode::Light);
    assert_eq!(mode(&system), Mode::None, "system on macOS, a Light reply");
    assert_in_force(
        &system,
        BuiltInTheme::Light,
        "system on macOS, a Light reply",
    );
    changed(&mut system, Mode::Dark);
    assert_eq!(
        mode(&system),
        Mode::None,
        "system on macOS, a change to Dark"
    );
    assert_in_force(
        &system,
        BuiltInTheme::Dark,
        "system on macOS, a change to Dark",
    );
}
