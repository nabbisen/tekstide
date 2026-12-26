//! RFC-083 T4, review 765: `[theme] base = "system"`. The word is parsed; what the system said makes it
//! dark or light through one pure function (the platform a value, so every row of the table runs here);
//! the theme it resolves to is what the colors sit over and what the guard measures; a change of answer
//! recomputes the settings in force from the bytes they came from, and writes nothing.

use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::load::parse_and_validate_resolving;
use crate::config::{
    BuiltInTheme, ConfigStore, FallbackReason, SettingFallback, SystemAnswer, SystemNote,
    SystemPlatform, SystemResolution, ThemeChoice, parse_and_validate, resolve_system_theme,
};

const SYSTEM: &str = "[theme]\nbase = \"system\"\n";

// --- the word ----------------------------------------------------------------------------------

#[test]
fn system_is_parsed_and_the_four_names_are_the_only_ones() {
    let found = parse_and_validate(SYSTEM).unwrap();
    assert_eq!(found.document.theme.choice, ThemeChoice::System);
    assert!(found.fallbacks.is_empty(), "{:?}", found.fallbacks);
    assert!(found.warnings.is_empty(), "base is not an unknown key");
    // Before the system has answered it is dark; resolved to light, it is light.
    assert_eq!(found.document.theme.base, BuiltInTheme::Dark);
    let light = parse_and_validate_resolving(SYSTEM, BuiltInTheme::Light).unwrap();
    assert_eq!(light.document.theme.choice, ThemeChoice::System);
    assert_eq!(light.document.theme.base, BuiltInTheme::Light);

    for choice in ThemeChoice::ALL {
        assert_eq!(
            ThemeChoice::from_config_name(choice.config_name()),
            Some(choice)
        );
    }
    assert_eq!(
        ThemeChoice::ALL.map(ThemeChoice::config_name),
        ["dark", "light", "high-contrast", "system"]
    );
    for refused in ["System", "SYSTEM", "auto", "os", " system", "system ", ""] {
        assert_eq!(ThemeChoice::from_config_name(refused), None, "{refused:?}");
        let source = format!("[theme]\nbase = \"{refused}\"\n");
        let found = parse_and_validate(&source).unwrap();
        assert_eq!(
            found.fallbacks,
            vec![SettingFallback {
                theme: None,
                setting: "theme.base".to_owned(),
                reason: FallbackReason::ThemeBaseUnknown,
            }],
            "{refused:?}"
        );
        assert_eq!(found.document.theme.choice, ThemeChoice::default());
    }
    // A theme by name ignores what the system said.
    for theme in BuiltInTheme::ALL {
        let source = format!("[theme]\nbase = \"{}\"\n", theme.config_name());
        let found = parse_and_validate_resolving(&source, BuiltInTheme::Light).unwrap();
        assert_eq!(found.document.theme.base, theme);
        assert_eq!(found.document.theme.choice, ThemeChoice::Fixed(theme));
    }
}

/// `system` is not a theme name: the built-in themes' own parser stays three words.
#[test]
fn system_is_not_a_built_in_theme_name() {
    assert_eq!(BuiltInTheme::from_config_name("system"), None);
}

// --- the one resolution ------------------------------------------------------------------------

#[test]
fn the_resolution_gives_every_row_of_the_table_on_both_platforms() {
    use SystemAnswer::{Dark, Light, NotSaid};
    use SystemPlatform::{Linux, MacOs};
    let resolution = |theme, note| SystemResolution { theme, note };
    assert_eq!(
        resolve_system_theme(Linux, Light),
        resolution(BuiltInTheme::Light, None)
    );
    assert_eq!(
        resolve_system_theme(Linux, Dark),
        resolution(BuiltInTheme::Dark, None)
    );
    assert_eq!(
        resolve_system_theme(Linux, NotSaid),
        resolution(BuiltInTheme::Dark, Some(SystemNote::NotSaid))
    );
    // RFC-083 T4 slice D (review 768): macOS reads the setting when Tekstide starts, so it says what the
    // system said, with the *at start* line; and when the system said nothing it is *not said*, as on Linux.
    assert_eq!(
        resolve_system_theme(MacOs, Light),
        resolution(BuiltInTheme::Light, Some(SystemNote::AtStart))
    );
    assert_eq!(
        resolve_system_theme(MacOs, Dark),
        resolution(BuiltInTheme::Dark, Some(SystemNote::AtStart))
    );
    assert_eq!(
        resolve_system_theme(MacOs, NotSaid),
        resolution(BuiltInTheme::Dark, Some(SystemNote::NotSaid))
    );
}

/// **No *unavailable* state remains.** The match has no wildcard, so a variant of that meaning coming back
/// fails to compile here until it is dealt with; the words are the two the board and the row know.
#[test]
fn no_unavailable_state_remains() {
    for note in [SystemNote::NotSaid, SystemNote::AtStart] {
        let word = match note {
            SystemNote::NotSaid => "not-said",
            SystemNote::AtStart => "at-start",
        };
        assert_eq!(note.config_name(), word);
    }
    for platform in [SystemPlatform::Linux, SystemPlatform::MacOs] {
        for answer in [
            SystemAnswer::Light,
            SystemAnswer::Dark,
            SystemAnswer::NotSaid,
        ] {
            assert_ne!(
                resolve_system_theme(platform, answer).state_name(),
                "unavailable"
            );
        }
    }
}

#[test]
fn the_resolution_never_chooses_high_contrast() {
    for platform in [SystemPlatform::Linux, SystemPlatform::MacOs] {
        for answer in [
            SystemAnswer::Light,
            SystemAnswer::Dark,
            SystemAnswer::NotSaid,
        ] {
            assert_ne!(
                resolve_system_theme(platform, answer).theme,
                BuiltInTheme::HighContrast
            );
        }
    }
    // Nor does the parser or the store, whatever they are told the system's theme is.
    let found = parse_and_validate_resolving(SYSTEM, BuiltInTheme::HighContrast).unwrap();
    assert_eq!(found.document.theme.base, BuiltInTheme::Dark);
}

#[test]
fn the_startup_resolution_is_dark_with_no_line_and_the_row_states_are_light_dark_and_not_said() {
    assert_eq!(SystemResolution::STARTUP.theme, BuiltInTheme::Dark);
    assert_eq!(SystemResolution::STARTUP.note, None);
    let state = |platform, answer| resolve_system_theme(platform, answer).state_name();
    assert_eq!(state(SystemPlatform::Linux, SystemAnswer::Light), "light");
    assert_eq!(state(SystemPlatform::Linux, SystemAnswer::Dark), "dark");
    assert_eq!(
        state(SystemPlatform::Linux, SystemAnswer::NotSaid),
        "not-said"
    );
    // macOS says what was said, with a line on the board; the row says what is in force.
    assert_eq!(state(SystemPlatform::MacOs, SystemAnswer::Light), "light");
    assert_eq!(state(SystemPlatform::MacOs, SystemAnswer::Dark), "dark");
    assert_eq!(
        state(SystemPlatform::MacOs, SystemAnswer::NotSaid),
        "not-said"
    );
}

// --- what everything uses ----------------------------------------------------------------------

/// Under `"system"` resolved to light, a white `foreground` is taken back to **light's** foreground, and
/// the fallback names `light`.
#[test]
fn under_system_resolved_to_light_the_guard_measures_at_light_and_the_line_names_light() {
    let source = "[theme]\nbase = \"system\"\nforeground = \"#FFFFFF\"\n";
    let found = parse_and_validate_resolving(source, BuiltInTheme::Light).unwrap();
    let named: Vec<_> = found
        .fallbacks
        .iter()
        .map(|fallback| (fallback.setting.as_str(), fallback.theme))
        .collect();
    assert_eq!(named, [("theme.foreground", Some(BuiltInTheme::Light))]);
    let palette = crate::config::Palette::with_overrides(
        found.document.theme.base,
        &found.document.theme.overrides,
    );
    assert_eq!(palette.foreground, BuiltInTheme::Light.palette().foreground);
    // Under dark the same white is fine.
    let dark = parse_and_validate_resolving(source, BuiltInTheme::Dark).unwrap();
    assert!(dark.fallbacks.is_empty(), "{:?}", dark.fallbacks);
}

// --- the store ---------------------------------------------------------------------------------

struct TestDir(PathBuf);

impl TestDir {
    fn new(label: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "tekstide-system-theme-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&base).unwrap();
        Self(base)
    }

    fn config_file(&self) -> PathBuf {
        self.0.join("config.toml")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn store_with(label: &str, text: &str) -> (TestDir, ConfigStore) {
    let dir = TestDir::new(label);
    fs::write(dir.config_file(), text).unwrap();
    let (store, _) = ConfigStore::load(dir.config_file());
    (dir, store)
}

#[test]
fn a_change_of_answer_recomputes_the_theme_in_force_and_touches_no_file() {
    let source = "[theme]\nbase = \"system\"\nforeground = \"#FFFFFF\"\n";
    let (dir, mut store) = store_with("recompute", source);
    assert_eq!(store.current().theme.base, BuiltInTheme::Dark);
    assert!(store.theme_fallbacks().is_empty());
    let bytes = fs::read(dir.config_file()).unwrap();
    let modified = fs::metadata(dir.config_file()).unwrap().modified().unwrap();

    store.set_system_theme(BuiltInTheme::Light);
    assert_eq!(store.current().theme.base, BuiltInTheme::Light);
    assert_eq!(store.current().theme.choice, ThemeChoice::System);
    let fallbacks = store.theme_fallbacks();
    assert_eq!(fallbacks.len(), 1, "{fallbacks:?}");
    assert_eq!(fallbacks[0].setting, "theme.foreground");
    assert_eq!(fallbacks[0].theme, Some(BuiltInTheme::Light));

    store.set_system_theme(BuiltInTheme::Dark);
    assert_eq!(store.current().theme.base, BuiltInTheme::Dark);
    assert!(store.theme_fallbacks().is_empty());

    assert_eq!(fs::read(dir.config_file()).unwrap(), bytes, "no write");
    assert_eq!(
        fs::metadata(dir.config_file()).unwrap().modified().unwrap(),
        modified
    );
}

#[test]
fn a_theme_by_name_does_not_follow_the_system() {
    let (_dir, mut store) = store_with("fixed", "[theme]\nbase = \"high-contrast\"\n");
    store.set_system_theme(BuiltInTheme::Light);
    assert_eq!(store.current().theme.base, BuiltInTheme::HighContrast);
    assert_eq!(
        store.current().theme.choice,
        ThemeChoice::Fixed(BuiltInTheme::HighContrast)
    );
    store.set_system_theme(BuiltInTheme::HighContrast);
    assert_eq!(
        store.system_theme(),
        BuiltInTheme::Dark,
        "never high contrast"
    );
}

/// A change noted and not applied (the picker is open) leaves the settings in force as they are, and a
/// reload and a preview see it.
#[test]
fn a_noted_answer_is_seen_by_reload_and_preview_and_changes_nothing_by_itself() {
    let (_dir, mut store) = store_with("noted", SYSTEM);
    store.note_system_theme(BuiltInTheme::Light);
    assert_eq!(store.system_theme(), BuiltInTheme::Light);
    assert_eq!(
        store.current().theme.base,
        BuiltInTheme::Dark,
        "not applied"
    );
    assert_eq!(
        store
            .preview_choice(ThemeChoice::System, store.system_theme())
            .settings
            .base,
        BuiltInTheme::Light
    );
    store.reload().unwrap();
    assert_eq!(store.current().theme.base, BuiltInTheme::Light);
    assert_eq!(store.current().theme.choice, ThemeChoice::System);
}

#[test]
fn system_is_written_as_the_one_word_through_the_same_steps() {
    let (dir, store) = store_with("write", "# mine\n[theme]\nbase = \"light\" # kept\n");
    store.write_theme_choice(ThemeChoice::System).unwrap();
    assert_eq!(
        fs::read_to_string(dir.config_file()).unwrap(),
        "# mine\n[theme]\nbase = \"system\" # kept\n"
    );
    // No file: the section is created, holding the one line.
    let empty = TestDir::new("write-new");
    let (store, _) = ConfigStore::load(empty.config_file());
    store.write_theme_choice(ThemeChoice::System).unwrap();
    assert_eq!(
        fs::read_to_string(empty.config_file()).unwrap(),
        "[theme]\nbase = \"system\"\n"
    );
    // A theme by name still goes through the old call.
    let (dir, store) = store_with("write-old", SYSTEM);
    store.write_theme_base(BuiltInTheme::Light).unwrap();
    assert_eq!(
        fs::read_to_string(dir.config_file()).unwrap(),
        "[theme]\nbase = \"light\"\n"
    );
}
