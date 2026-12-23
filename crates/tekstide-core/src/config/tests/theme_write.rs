//! RFC-083 T3, slice A (review 762): writing `[theme] base`. Every case is a real file in a temporary
//! directory, read by a real [`ConfigStore`]; the refusals are each reached from a file, in the order the
//! steps run.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::load::SourceBaseline;
use crate::config::theme_write::{WriteStage, check_edit, write_whole};
use crate::config::{BuiltInTheme, ConfigStore, ThemeBaseRefusal};

struct TestDir {
    base: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Self {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!(
            "tekstide-theme-write-{label}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&base).unwrap();
        Self { base }
    }

    fn config_file(&self) -> PathBuf {
        self.base.join("config.toml")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        // A test that made the directory read-only must not leave it undeletable.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = fs::set_permissions(&self.base, fs::Permissions::from_mode(0o755));
        }
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// A directory holding `config.toml` with `text`, and the store that read it.
fn store_with(label: &str, text: &str) -> (TestDir, ConfigStore) {
    let dir = TestDir::new(label);
    fs::write(dir.config_file(), text).unwrap();
    let (store, _report) = ConfigStore::load(dir.config_file());
    (dir, store)
}

/// Writes `theme` and returns the file's new text.
fn wrote(dir: &TestDir, store: &ConfigStore, theme: BuiltInTheme) -> String {
    let path = store
        .write_theme_base(theme)
        .unwrap_or_else(|refusal| panic!("refused: {}", refusal.config_name()));
    assert_eq!(path, dir.config_file(), "it returns the path it wrote");
    fs::read_to_string(dir.config_file()).unwrap()
}

/// The directory's entries, to prove a refusal or a failure left nothing behind.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// --- the edit: every byte but the `base` line is as it was ------------------------------------------

#[test]
fn no_theme_section_adds_one_at_the_end_and_the_old_bytes_are_the_start_of_the_new() {
    let old = "# my configuration\n[agent]\ntranscript_retention_days = 30   # keep a month\n\n\
               [font]\nbody_size = 18\n";
    let (dir, store) = store_with("no-theme", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(new, format!("{old}\n[theme]\nbase = \"light\"\n"));
    assert!(new.starts_with(old), "the old file is the start of the new");
}

#[test]
fn a_file_with_no_final_newline_or_an_ending_blank_line_or_nothing_in_it_gets_a_clean_section() {
    for (label, old, expected) in [
        (
            "no-newline",
            "[font]\nbody_size = 18",
            "[font]\nbody_size = 18\n\n[theme]\nbase = \"light\"\n",
        ),
        (
            "blank-already",
            "[font]\nbody_size = 18\n\n",
            "[font]\nbody_size = 18\n\n[theme]\nbase = \"light\"\n",
        ),
        ("empty", "", "[theme]\nbase = \"light\"\n"),
        (
            "crlf",
            "[font]\r\nbody_size = 18\r\n",
            "[font]\r\nbody_size = 18\r\n\r\n[theme]\r\nbase = \"light\"\r\n",
        ),
    ] {
        let (dir, store) = store_with(label, old);
        assert_eq!(
            wrote(&dir, &store, BuiltInTheme::Light),
            expected,
            "{label}"
        );
    }
}

#[test]
fn a_theme_section_without_base_gets_one_line_and_nothing_else_moves() {
    let old = "# top of the file\n\n[theme]\nbackground = \"#101010\"   # dark gray\n\
               foreground = \"#EEEEEE\"\n\n# fonts, below\n[font]\nbody_size = 18\n";
    let (dir, store) = store_with("theme-no-base", old);
    let new = wrote(&dir, &store, BuiltInTheme::HighContrast);
    assert_eq!(
        new,
        old.replace(
            "foreground = \"#EEEEEE\"\n",
            "foreground = \"#EEEEEE\"\nbase = \"high-contrast\"\n"
        ),
        "one line, at the end of the section; the comments and the blank lines are as they were"
    );
}

#[test]
fn an_existing_base_changes_only_its_value_and_keeps_its_comment() {
    let old = "# before\n[font]\nbody_size = 18\n\n[theme]\nbase    =   \"dark\"   # mine, on purpose\n\
               background = \"#101010\"\n\n# after\n[agent]\ntranscript_retention_days = 30\n";
    let (dir, store) = store_with("base-comment", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(
        new,
        old.replace(
            "base    =   \"dark\"   # mine, on purpose",
            "base    =   \"light\"   # mine, on purpose"
        ),
        "the spacing, the comment and everything else are as they were"
    );
}

#[test]
fn an_inline_table_theme_gets_base_inside_it() {
    let old = "theme = { background = \"#000000\" }   # an inline table\n[font]\nbody_size = 18\n";
    let (dir, store) = store_with("inline", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(
        new,
        "theme = { background = \"#000000\", base = \"light\" }   # an inline table\n\
         [font]\nbody_size = 18\n"
    );
    // And an inline `base` that is there changes in place.
    let old = "theme = { base = \"dark\", background = \"#000000\" }  # c\n";
    let (dir, store) = store_with("inline-base", old);
    assert_eq!(
        wrote(&dir, &store, BuiltInTheme::HighContrast),
        "theme = { base = \"high-contrast\", background = \"#000000\" }  # c\n"
    );
}

#[test]
fn dotted_keys_for_theme_get_a_dotted_base_after_the_others() {
    let old = "# c\ntheme.background = \"#000000\"\ntheme.foreground = \"#FFFFFF\"  # white\nother_note = 1\n";
    // `other_note` is not a key this build knows: it is a warning, not a refusal.
    let (dir, store) = store_with("dotted", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(
        new,
        "# c\ntheme.background = \"#000000\"\ntheme.foreground = \"#FFFFFF\"  # white\n\
         theme.base = \"light\"\nother_note = 1\n"
    );
    let (reloaded, _) = ConfigStore::load(dir.config_file());
    assert_eq!(reloaded.current().theme.base, BuiltInTheme::Light);
}

#[test]
fn comments_and_blank_lines_throughout_and_sections_before_and_after_are_kept() {
    let old = "\n\n# ---- agent ----\n[agent]\n# how long\ntranscript_retention_days = 7\n\n\n\
               [terminal]\nscrollback_lines = 2000  # plenty\n\n# the look\n[theme]\n\n# the window\n\
               background = \"#FFFFFF\"\nforeground = \"#1A1A1A\"\nsurface_elevated = \"#F0F0F0\"\n\
               border_focused = \"#0050B0\"\n\n\n[font]\n# size\nbody_size = 15\n\n# end of file\n";
    let (dir, store) = store_with("everywhere", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(
        new,
        old.replace(
            "border_focused = \"#0050B0\"\n",
            "border_focused = \"#0050B0\"\nbase = \"light\"\n"
        )
    );
    // The same file, written to each of the three names and back, ends where it began.
    let (dir, mut store) = store_with("round-trip", "[theme]\nbase = \"dark\"  # mine\n");
    for theme in BuiltInTheme::ALL {
        let text = wrote(&dir, &store, theme);
        assert_eq!(
            text,
            format!("[theme]\nbase = \"{}\"  # mine\n", theme.config_name()),
            "the value written is always one of the three names"
        );
        // The store reads the file again before the next write, as the picker's reload does.
        store.reload().unwrap();
    }
}

#[test]
fn a_theme_that_is_only_an_implicit_table_gets_its_section_in_front_of_the_subtable() {
    // `[theme.sub]` makes `theme` a table nobody wrote a header for. The editor writes the `[theme]`
    // header with the one line in front of it (review 762 asked for the one outcome to be stated), and the
    // net passes it: the data equals the old data but for `base`.
    let old = "[theme.sub]\nx = 1\n";
    let (dir, store) = store_with("implicit", old);
    let new = wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(new, "[theme]\nbase = \"light\"\n[theme.sub]\nx = 1\n");
    assert_eq!(check_edit(old, &new, BuiltInTheme::Light), Ok(()));
}

// --- every refusal, from a real file ----------------------------------------------------------------

#[test]
fn theme_that_is_not_a_section_is_refused_and_nothing_is_written() {
    // The loader refuses `theme = 3` and `[[theme]]`, so a store that really read them started from the
    // defaults and `ChangedSinceRead` would come first. This is the writer's guard for a loader that one day
    // accepts one, so the baseline is set to the file's own bytes to reach step 5.
    for text in [
        "theme = 3\n",
        "[[theme]]\nbackground = \"#000000\"\n",
        "theme = \"dark\"\n",
    ] {
        let (dir, mut store) = store_with("not-a-section", text);
        store.set_baseline_for_test(SourceBaseline::Bytes(text.to_owned()));
        assert_eq!(
            store.write_theme_base(BuiltInTheme::Light),
            Err(ThemeBaseRefusal::ThemeNotASection),
            "{text:?}"
        );
        assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), text);
        assert_eq!(entries(&dir.base), ["config.toml"]);
    }
}

#[test]
fn a_file_that_is_not_toml_is_not_edited() {
    let text = "[theme\nbase = \n";
    let (dir, store) = store_with("does-not-parse", text);
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::DoesNotParse)
    );
    assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), text);
}

#[test]
fn a_file_that_cannot_be_read_is_refused() {
    let dir = TestDir::new("cannot-read");
    fs::write(dir.config_file(), [0xFF, 0xFE, 0x00, 0x80]).unwrap();
    let (store, report) = ConfigStore::load(dir.config_file());
    assert!(
        report.diagnostic.is_some(),
        "the loader could not read it either"
    );
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::CannotRead)
    );
    assert_eq!(
        fs::read(dir.config_file()).unwrap(),
        [0xFF, 0xFE, 0x00, 0x80]
    );
}

#[cfg(unix)]
#[test]
fn a_symbolic_link_at_config_toml_is_refused_and_never_written_through() {
    let dir = TestDir::new("symlink");
    let real = dir.base.join("real.toml");
    fs::write(&real, "[font]\nbody_size = 18\n").unwrap();
    std::os::unix::fs::symlink(&real, dir.config_file()).unwrap();
    let (store, _) = ConfigStore::load(dir.config_file());
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::PathRefused)
    );
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "[font]\nbody_size = 18\n",
        "the link's target was not written"
    );
    assert!(
        fs::symlink_metadata(dir.config_file())
            .unwrap()
            .file_type()
            .is_symlink(),
        "and the link is still a link"
    );
}

#[test]
fn a_config_toml_that_is_not_a_file_is_refused() {
    let dir = TestDir::new("not-a-file");
    fs::create_dir(dir.config_file()).unwrap();
    let (store, _) = ConfigStore::load(dir.config_file());
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::PathRefused)
    );
}

/// **Ablation 1: step 4 removed.** The file was edited after the store read it; writing would overwrite
/// an edit the window has not seen.
#[test]
fn a_file_edited_after_the_store_read_it_is_refused_and_the_edit_survives() {
    let (dir, store) = store_with("changed", "[font]\nbody_size = 18\n");
    let edited = "[font]\nbody_size = 20\n# edited by hand after start\n";
    fs::write(dir.config_file(), edited).unwrap();
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::ChangedSinceRead)
    );
    assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), edited);

    // A file that appeared since, when there was none; and one that vanished since.
    let dir = TestDir::new("appeared");
    let (store, _) = ConfigStore::load(dir.config_file());
    fs::write(dir.config_file(), "[font]\nbody_size = 18\n").unwrap();
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::ChangedSinceRead)
    );
    let (dir, store) = store_with("vanished", "[font]\nbody_size = 18\n");
    fs::remove_file(dir.config_file()).unwrap();
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::ChangedSinceRead)
    );
}

#[test]
fn startup_with_an_invalid_file_then_the_file_fixed_is_refused_until_a_reload() {
    // `[ui]` is a section this build refuses by name, so the defaults are in force.
    let (dir, mut store) = store_with("invalid-then-fixed", "[ui]\nx = 1\n");
    assert_eq!(*store.baseline(), SourceBaseline::NotFromFile);
    let fixed = "[font]\nbody_size = 18\n";
    fs::write(dir.config_file(), fixed).unwrap();
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::ChangedSinceRead),
        "the window has not seen this file"
    );
    assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), fixed);
    store.reload().expect("the fixed file reloads");
    assert_eq!(
        wrote(&dir, &store, BuiltInTheme::Light),
        format!("{fixed}\n[theme]\nbase = \"light\"\n"),
        "after a reload it is written"
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_written_is_refused_and_leaves_no_new_file() {
    use std::os::unix::fs::PermissionsExt as _;
    let old = "[font]\nbody_size = 18\n";
    let (dir, store) = store_with("read-only-dir", old);
    fs::set_permissions(&dir.base, fs::Permissions::from_mode(0o500)).unwrap();
    // Running as root would write anyway; that proves nothing here.
    if fs::write(dir.base.join(".probe"), "x").is_ok() {
        eprintln!("skipped: this user can write into a read-only directory");
        return;
    }
    assert_eq!(
        store.write_theme_base(BuiltInTheme::Light),
        Err(ThemeBaseRefusal::CannotWrite)
    );
    fs::set_permissions(&dir.base, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        entries(&dir.base),
        ["config.toml"],
        "no new file is left behind"
    );
    assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), old);
}

// --- the net around the editor ----------------------------------------------------------------------

/// **Ablation 2: step 6 always passes.** The check can fire: an edit that also changes `[font] body_size`
/// (and every other kind of wrong edit) is refused, and a right one is not.
#[test]
fn the_net_refuses_an_edit_that_changes_anything_but_base() {
    let old = "[font]\nbody_size = 18\n\n[theme]\nbackground = \"#101010\"\n";
    let right = "[font]\nbody_size = 18\n\n[theme]\nbackground = \"#101010\"\nbase = \"light\"\n";
    assert_eq!(
        check_edit(old, right, BuiltInTheme::Light),
        Ok(()),
        "a right edit passes"
    );

    let refused = Err(ThemeBaseRefusal::EditNotSafe);
    // Also changes `[font] body_size`.
    let font = right.replace("body_size = 18", "body_size = 20");
    assert_eq!(check_edit(old, &font, BuiltInTheme::Light), refused);
    // Loses a color.
    let lost = "[font]\nbody_size = 18\n\n[theme]\nbase = \"light\"\n";
    assert_eq!(check_edit(old, lost, BuiltInTheme::Light), refused);
    // Changes a color.
    let changed = right.replace("#101010", "#202020");
    assert_eq!(check_edit(old, &changed, BuiltInTheme::Light), refused);
    // Adds a section.
    let added = format!("{right}\n[terminal]\nscrollback_lines = 100\n");
    assert_eq!(check_edit(old, &added, BuiltInTheme::Light), refused);
    // Sets a different theme than the one chosen.
    assert_eq!(check_edit(old, right, BuiltInTheme::HighContrast), refused);
    // Does not set one at all.
    assert_eq!(check_edit(old, old, BuiltInTheme::Light), refused);
    // A new file that does not validate.
    assert_eq!(
        check_edit(old, "[ui]\nx = 1\n", BuiltInTheme::Light),
        refused
    );
    // A file absent before compares against the empty document.
    assert_eq!(
        check_edit("", "[theme]\nbase = \"dark\"\n", BuiltInTheme::Dark),
        Ok(())
    );
    assert_eq!(
        check_edit(
            "",
            "[theme]\nbase = \"dark\"\n[font]\nbody_size = 20\n",
            BuiltInTheme::Dark
        ),
        refused
    );
}

#[test]
fn the_net_lets_a_color_the_guard_keeps_or_drops_by_the_theme_differ() {
    // `#8A8A8A` is kept under dark and taken back under high contrast: the validated colors differ with no
    // edit to them. The net compares the TOML data for that part, so this edit is safe.
    let old = "[theme]\nbackground = \"#000000\"\nforeground = \"#8A8A8A\"\n";
    let new =
        "[theme]\nbackground = \"#000000\"\nforeground = \"#8A8A8A\"\nbase = \"high-contrast\"\n";
    assert_eq!(check_edit(old, new, BuiltInTheme::HighContrast), Ok(()));
}

// --- no file, permissions, whole or not at all ------------------------------------------------------

#[test]
fn with_no_file_the_directory_and_the_file_are_created_and_hold_only_the_section() {
    let dir = TestDir::new("no-file");
    let config_dir = dir.base.join("fresh").join("tekstide");
    let file = config_dir.join("config.toml");
    let (store, report) = ConfigStore::load(file.clone());
    assert!(report.diagnostic.is_none());
    assert_eq!(*store.baseline(), SourceBaseline::NoFile);
    assert_eq!(
        store.write_theme_base(BuiltInTheme::HighContrast),
        Ok(file.clone())
    );
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "[theme]\nbase = \"high-contrast\"\n",
        "the file holds only that section"
    );
    assert_eq!(entries(&config_dir), ["config.toml"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = fs::metadata(&config_dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "a directory made for the file is private");
    }
}

#[cfg(unix)]
#[test]
fn the_files_permissions_are_kept() {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in [0o600, 0o640, 0o644] {
        let (dir, store) = store_with("mode", "[font]\nbody_size = 18\n");
        fs::set_permissions(dir.config_file(), fs::Permissions::from_mode(mode)).unwrap();
        wrote(&dir, &store, BuiltInTheme::Light);
        let after = fs::metadata(dir.config_file())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(after, mode, "{mode:o}");
    }
}

#[test]
fn a_successful_write_leaves_only_the_file_and_it_reads_back_through_a_reload() {
    let (dir, mut store) = store_with("clean", "[font]\nbody_size = 18\n");
    wrote(&dir, &store, BuiltInTheme::Light);
    assert_eq!(
        entries(&dir.base),
        ["config.toml"],
        "no temporary file is left"
    );
    store.reload().unwrap();
    assert_eq!(
        store.current().theme.base,
        BuiltInTheme::Light,
        "the window will be what the file says"
    );
}

/// **Ablation 3: the write goes straight to `config.toml`.** A write that fails *partway* (here: after
/// half the bytes, then before the rename) leaves the old file whole and no new file behind. Written
/// directly over the target it would be truncated or half-written.
#[test]
fn a_write_that_fails_partway_leaves_the_old_file_whole_and_no_new_file() {
    let old =
        "[font]\nbody_size = 18\n# a long enough file that half of the new one is not the old\n";
    for failing in [WriteStage::AfterPartialWrite, WriteStage::BeforeRename] {
        let (dir, _store) = store_with("partway", old);
        let new = format!("{old}\n[theme]\nbase = \"light\"\n");
        let mut reached = Vec::new();
        let outcome = write_whole(&dir.config_file(), new.as_bytes(), &mut |stage| {
            reached.push(stage);
            if stage == failing {
                Err(std::io::Error::other("disk full, say"))
            } else {
                Ok(())
            }
        });
        assert!(outcome.is_err(), "{failing:?}");
        assert!(
            reached.contains(&failing),
            "the failure was injected: {reached:?}"
        );
        assert_eq!(
            fs::read_to_string(dir.config_file()).unwrap(),
            old,
            "{failing:?}: the old file is untouched"
        );
        assert_eq!(
            entries(&dir.base),
            ["config.toml"],
            "{failing:?}: the new file is removed"
        );
    }
    // And with nothing failing the same function replaces the file whole.
    let (dir, _store) = store_with("partway-ok", old);
    let new = format!("{old}\n[theme]\nbase = \"light\"\n");
    write_whole(&dir.config_file(), new.as_bytes(), &mut |_| Ok(())).unwrap();
    assert_eq!(fs::read_to_string(dir.config_file()).unwrap(), new);
    assert_eq!(entries(&dir.base), ["config.toml"]);
}

// --- the baseline -----------------------------------------------------------------------------------

#[test]
fn the_baseline_is_the_bytes_read_or_no_file_or_not_from_the_file() {
    let text = "[font]\nbody_size = 18\n";
    let (_dir, store) = store_with("baseline-bytes", text);
    assert_eq!(*store.baseline(), SourceBaseline::Bytes(text.to_owned()));

    let dir = TestDir::new("baseline-none");
    let (store, _) = ConfigStore::load(dir.config_file());
    assert_eq!(*store.baseline(), SourceBaseline::NoFile);

    let (_dir, store) = store_with("baseline-invalid", "[ui]\nx = 1\n");
    assert_eq!(*store.baseline(), SourceBaseline::NotFromFile);

    let dir = TestDir::new("baseline-unreadable");
    fs::write(dir.config_file(), [0xFF, 0xFE]).unwrap();
    let (store, _) = ConfigStore::load(dir.config_file());
    assert_eq!(*store.baseline(), SourceBaseline::NotFromFile);
}

#[test]
fn a_successful_reload_moves_the_baseline_a_failed_one_does_not_and_a_missing_file_is_no_file() {
    let first = "[font]\nbody_size = 18\n";
    let (dir, mut store) = store_with("baseline-reload", first);

    let second = "[font]\nbody_size = 20\n";
    fs::write(dir.config_file(), second).unwrap();
    store.reload().unwrap();
    assert_eq!(
        *store.baseline(),
        SourceBaseline::Bytes(second.to_owned()),
        "a good reload moves it"
    );

    // A reload that fails (invalid, then unreadable) leaves it where it was.
    fs::write(dir.config_file(), "[ui]\nx = 1\n").unwrap();
    assert!(store.reload().is_err());
    assert_eq!(
        *store.baseline(),
        SourceBaseline::Bytes(second.to_owned()),
        "an invalid file does not move it"
    );
    fs::write(dir.config_file(), [0xFF, 0xFE]).unwrap();
    assert!(store.reload().is_err());
    assert_eq!(
        *store.baseline(),
        SourceBaseline::Bytes(second.to_owned()),
        "an unreadable file does not move it"
    );

    // And a missing file at a reload that succeeds is *no file*.
    fs::remove_file(dir.config_file()).unwrap();
    store.reload().unwrap();
    assert_eq!(*store.baseline(), SourceBaseline::NoFile);
    // From *not from the file*, a reload that reads the file makes it bytes.
    let (dir, mut store) = store_with("baseline-recover", "[ui]\nx = 1\n");
    assert_eq!(*store.baseline(), SourceBaseline::NotFromFile);
    fs::write(dir.config_file(), first).unwrap();
    store.reload().unwrap();
    assert_eq!(*store.baseline(), SourceBaseline::Bytes(first.to_owned()));
}

// --- RFC-083 T3, slice B (review 763): what the window would be under a theme -----------------------

#[test]
fn the_preview_is_what_enter_would_put_in_force_for_each_theme() {
    let old = "[theme]\nbackground = \"#101010\"\nforeground = \"#8A8A8A\"\naccent = \"#33CCFF\"\n";
    for theme in BuiltInTheme::ALL {
        let (dir, mut store) = store_with("preview-equals-write", old);
        let preview = store.preview_theme(theme);
        wrote(&dir, &store, theme);
        store.reload().unwrap();
        assert_eq!(
            preview.settings,
            store.current().theme,
            "{}: the preview is the settings a write and a reload give",
            theme.config_name()
        );
    }
}

#[test]
fn under_high_contrast_a_gray_foreground_is_named_as_not_used_and_under_dark_it_is_kept() {
    let (_dir, store) = store_with("preview-gray", "[theme]\nforeground = \"#8A8A8A\"\n");
    let high = store.preview_theme(BuiltInTheme::HighContrast);
    let named: Vec<&str> = high.not_used.iter().map(|f| f.setting.as_str()).collect();
    assert_eq!(named, ["theme.foreground"]);
    assert!(
        !high
            .settings
            .overrides
            .contains_key(&crate::config::ThemeRole::Foreground)
    );
    let dark = store.preview_theme(BuiltInTheme::Dark);
    assert!(dark.not_used.is_empty());
    assert!(
        dark.settings
            .overrides
            .contains_key(&crate::config::ThemeRole::Foreground)
    );
}

#[test]
fn a_preview_with_no_file_or_settings_not_from_the_file_has_no_colors_over_the_theme() {
    let dir = TestDir::new("preview-no-file");
    let (store, _) = ConfigStore::load(dir.config_file());
    for theme in BuiltInTheme::ALL {
        let preview = store.preview_theme(theme);
        assert_eq!(preview.settings.base, theme);
        assert!(preview.settings.overrides.is_empty() && preview.not_used.is_empty());
    }
    let (_dir, store) = store_with("preview-invalid", "[ui]\nx = 1\n");
    let preview = store.preview_theme(BuiltInTheme::Light);
    assert_eq!(preview.settings.base, BuiltInTheme::Light);
    assert!(preview.settings.overrides.is_empty());
}
