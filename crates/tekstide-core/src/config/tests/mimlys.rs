//! RFC-082 slice A: `[mimlys]` is read, refused when it names what a project could supply, and is
//! security-sensitive in the direction that makes it ask first.

use std::fs;

use crate::config::{
    ConfigStore, ConfigurationDocument, MimlysSettings, SecuritySensitiveDirection,
    SecuritySensitiveField, apply_safe_fields, direction, parse_and_validate,
    security_sensitive_diff,
};

fn settings(command: &str, config: Option<&str>) -> MimlysSettings {
    MimlysSettings {
        command: command.to_owned(),
        config: config.map(str::to_owned),
    }
}

#[test]
fn no_section_is_no_mimlys() {
    assert_eq!(parse_and_validate("").unwrap().document.mimlys, None);
}

#[test]
fn a_program_and_a_configuration_are_read() {
    let outcome = parse_and_validate(
        "[mimlys]\ncommand = \"/home/u/.local/bin/mimlys\"\nconfig = \"/home/u/m.toml\"\n",
    )
    .unwrap();
    assert_eq!(
        outcome.document.mimlys,
        Some(settings(
            "/home/u/.local/bin/mimlys",
            Some("/home/u/m.toml")
        ))
    );
    let bare = parse_and_validate("[mimlys]\ncommand = \"mimlys\"\n").unwrap();
    assert_eq!(bare.document.mimlys, Some(settings("mimlys", None)));
}

#[test]
fn what_a_project_could_supply_or_nothing_could_run_is_refused_at_load() {
    for (source, key) in [
        // A relative configuration path would be read from the project.
        (
            "[mimlys]\ncommand = \"mimlys\"\nconfig = \"m.toml\"\n",
            "mimlys.config",
        ),
        (
            "[mimlys]\ncommand = \"mimlys\"\nconfig = \"./m.toml\"\n",
            "mimlys.config",
        ),
        (
            "[mimlys]\ncommand = \"mimlys\"\nconfig = 3\n",
            "mimlys.config",
        ),
        (
            "[mimlys]\ncommand = \"mimlys\"\nconfig = \"/a\\u0000b\"\n",
            "mimlys.config",
        ),
        // A relative program with a separator is resolved against the project.
        ("[mimlys]\ncommand = \"./mimlys\"\n", "mimlys.command"),
        ("[mimlys]\ncommand = \"bin/mimlys\"\n", "mimlys.command"),
        ("[mimlys]\ncommand = \"../mimlys\"\n", "mimlys.command"),
        ("[mimlys]\ncommand = \"\"\n", "mimlys.command"),
        ("[mimlys]\ncommand = \"a\\u0000b\"\n", "mimlys.command"),
        ("[mimlys]\ncommand = 7\n", "mimlys.command"),
        ("[mimlys]\nconfig = \"/a\"\n", "mimlys.command"),
        // A key that does nothing is a lie.
        (
            "[mimlys]\ncommand = \"mimlys\"\nenv = \"x\"\n",
            "mimlys.env",
        ),
        (
            "[mimlys]\ncommand = \"mimlys\"\nMIMLYS_HOME = \"/x\"\n",
            "mimlys.MIMLYS_HOME",
        ),
    ] {
        let error = parse_and_validate(source).expect_err(source);
        assert_eq!(error.key, key, "{source}: {}", error.message);
    }
    // A hostile key name is bounded, never echoed whole.
    let long = "k".repeat(500);
    let error =
        parse_and_validate(&format!("[mimlys]\ncommand = \"mimlys\"\n{long} = 1\n")).unwrap_err();
    assert!(
        error.key.chars().count() <= "mimlys.".len() + 128 + 1,
        "{}",
        error.key.len()
    );
    // The section must be a table.
    assert!(parse_and_validate("mimlys = \"x\"\n").is_err());
}

#[test]
fn adding_or_changing_the_section_asks_first_and_removing_it_applies_at_once() {
    let none = ConfigurationDocument::default();
    let mut one = none.clone();
    one.mimlys = Some(settings("mimlys", None));
    let mut other = none.clone();
    other.mimlys = Some(settings("/usr/bin/mimlys", Some("/c.toml")));

    assert_eq!(security_sensitive_diff(&none, &none), vec![]);
    assert_eq!(
        security_sensitive_diff(&none, &one),
        vec![SecuritySensitiveField::Mimlys]
    );
    assert_eq!(
        security_sensitive_diff(&one, &other),
        vec![SecuritySensitiveField::Mimlys]
    );
    assert_eq!(security_sensitive_diff(&one, &one), vec![]);

    assert_eq!(
        direction(SecuritySensitiveField::Mimlys, &none, &one),
        SecuritySensitiveDirection::Increase,
        "adding the program Tekstide runs weakens"
    );
    assert_eq!(
        direction(SecuritySensitiveField::Mimlys, &one, &other),
        SecuritySensitiveDirection::Increase,
        "changing it weakens: it is another program or another configuration"
    );
    assert_eq!(
        direction(SecuritySensitiveField::Mimlys, &one, &none),
        SecuritySensitiveDirection::Reduce,
        "removing it tightens"
    );
}

#[test]
fn a_reload_does_not_apply_a_mimlys_change_until_it_is_confirmed() {
    let current = ConfigurationDocument::default();
    let mut candidate = current.clone();
    candidate.mimlys = Some(settings("mimlys", None));
    assert_eq!(
        apply_safe_fields(&current, &candidate).mimlys,
        None,
        "the safe fields keep what was confirmed"
    );

    let mut with = current.clone();
    with.mimlys = Some(settings("mimlys", None));
    let removed = ConfigurationDocument::default();
    assert_eq!(apply_safe_fields(&with, &removed).mimlys, with.mimlys);
}

#[test]
fn a_confirmed_mimlys_field_is_applied_through_the_store_and_nothing_else_with_it() {
    let dir = std::env::temp_dir().join(format!("tekstide-mimlys-config-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("config.toml");
    fs::write(&file, "").unwrap();
    let (mut store, _) = ConfigStore::load(file.clone());
    fs::write(&file, "[mimlys]\ncommand = \"/usr/bin/mimlys\"\n").unwrap();
    let outcome = store.reload().unwrap();
    assert_eq!(
        outcome.pending_security_sensitive_changes,
        vec![SecuritySensitiveField::Mimlys]
    );
    assert_eq!(
        store.current().mimlys,
        None,
        "the reload itself applies nothing"
    );
    store.apply_security_sensitive_field(SecuritySensitiveField::Mimlys, &outcome.candidate);
    assert_eq!(
        store.current().mimlys,
        Some(settings("/usr/bin/mimlys", None))
    );
    let _ = fs::remove_dir_all(&dir);
}
