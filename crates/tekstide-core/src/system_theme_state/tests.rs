use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

fn scratch_dir(label: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "system-theme-{label}-{}-{sequence}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    root
}

fn write(dir: &Path, bytes: &[u8]) {
    fs::create_dir_all(dir).unwrap();
    fs::write(system_theme_file(dir), bytes).unwrap();
}

/// A round trip for both words, and the file is the documented shape.
#[test]
fn a_saved_theme_is_loaded_back_for_both_words() {
    for (theme, word) in [(BuiltInTheme::Light, "light"), (BuiltInTheme::Dark, "dark")] {
        let dir = scratch_dir("round-trip");
        save_system_theme(&dir, theme).unwrap();
        assert_eq!(load_remembered_system_theme(&dir), Some(theme));
        let text = fs::read_to_string(system_theme_file(&dir)).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["state_version"], 1);
        assert_eq!(value["theme"], word);
        assert!(!system_theme_file(&dir).with_extension("json.tmp").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// High contrast is never the system's choice: it is written as dark, and never read back as itself.
#[test]
fn high_contrast_is_never_written() {
    let dir = scratch_dir("high-contrast");
    save_system_theme(&dir, BuiltInTheme::HighContrast).unwrap();
    assert_eq!(load_remembered_system_theme(&dir), Some(BuiltInTheme::Dark));
    let _ = fs::remove_dir_all(&dir);
}

/// **Every way the file gives nothing (so dark), silently.**
#[test]
fn every_problem_gives_nothing() {
    // Missing: no directory at all, and a directory with no file.
    let dir = scratch_dir("missing");
    assert_eq!(load_remembered_system_theme(&dir), None);
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(load_remembered_system_theme(&dir), None);
    let _ = fs::remove_dir_all(&dir);

    let cases: [(&str, Vec<u8>); 9] = [
        ("not parsed", b"not json at all".to_vec()),
        ("empty", Vec::new()),
        (
            "another version",
            br#"{"state_version": 2, "theme": "light"}"#.to_vec(),
        ),
        (
            "version 0",
            br#"{"state_version": 0, "theme": "light"}"#.to_vec(),
        ),
        (
            "another word",
            br#"{"state_version": 1, "theme": "high-contrast"}"#.to_vec(),
        ),
        (
            "another case",
            br#"{"state_version": 1, "theme": "Light"}"#.to_vec(),
        ),
        (
            "not a string",
            br#"{"state_version": 1, "theme": 3}"#.to_vec(),
        ),
        ("no theme", br#"{"state_version": 1}"#.to_vec()),
        // Larger than the 4 KiB bound, though otherwise a good file.
        (
            "too large",
            format!(
                r#"{{"state_version": 1, "theme": "light", "padding": "{}"}}"#,
                "x".repeat(5000)
            )
            .into_bytes(),
        ),
    ];
    for (label, bytes) in cases {
        let dir = scratch_dir("problem");
        write(&dir, &bytes);
        assert_eq!(load_remembered_system_theme(&dir), None, "{label}");
        let _ = fs::remove_dir_all(&dir);
    }

    // Unreadable: the name is a directory.
    let dir = scratch_dir("unreadable");
    fs::create_dir_all(system_theme_file(&dir)).unwrap();
    assert_eq!(load_remembered_system_theme(&dir), None, "unreadable");
    let _ = fs::remove_dir_all(&dir);
}

/// A good file with an unknown extra field is read as the good file it is (the same reader rules as
/// the scale's), and one just under the bound is read.
#[test]
fn a_file_just_under_the_bound_is_read() {
    let dir = scratch_dir("bound");
    let padding = "x".repeat(4000);
    write(
        &dir,
        format!(r#"{{"state_version": 1, "theme": "light", "padding": "{padding}"}}"#).as_bytes(),
    );
    assert_eq!(
        load_remembered_system_theme(&dir),
        Some(BuiltInTheme::Light)
    );
    let _ = fs::remove_dir_all(&dir);
}
