//! The dependency policy in `deny.toml`, checked in the ordinary test gate.
//! Specification: `rfcs/handoffs/dependency-licence-gate.md`.
//!
//! `cargo deny` enforces `deny.toml`. Nothing in `cargo deny` stops `deny.toml` itself from being
//! loosened, so these tests do:
//!
//! - When CI goes red on a GPL crate, the cheapest fix is to add that licence to the allow-list.
//! - Some `cargo deny` settings default permissively, so deleting a line weakens the check without
//!   turning anything red (`rfcs/handoffs/dependency-advisories.md`).
//! - Other settings, when added, drop crates from the check, and the run stays green over the rest.
//!
//! The published crate packages neither `rfcs/` nor `deny.toml`, so these skip, and say so, when
//! `rfcs/` is absent. In the repository a missing `deny.toml` is a failure, not a skip.

use std::path::{Path, PathBuf};

const OWNER_POLICY: &str = "The owner's licence policy, decided 2026-12-02: \"Our app stays at \
Apache-2.0. MPL-2.0 can be accepted. However, GPL and LGPL never.\"";

/// The start of the public claim (`rfcs/handoffs/dependency-licence-gate.md`, corrected in review
/// 727). A setting that drops crates from the check makes it false.
const PUBLIC_SENTENCE: &str = "\"The licence of every Rust crate Tekstide can be built with is \
checked in CI with `cargo-deny`\"";

fn repo_root() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    root.join("rfcs").is_dir().then_some(root)
}

fn deny_toml() -> Option<toml::Table> {
    let Some(root) = repo_root() else {
        eprintln!("skipped: no rfcs/ beside this crate, so this is not the repository");
        return None;
    };
    let path = root.join("deny.toml");
    let source = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    Some(
        source
            .parse()
            .unwrap_or_else(|error| panic!("{}: {error}", path.display())),
    )
}

fn section<'a>(config: &'a toml::Table, name: &str) -> &'a toml::Table {
    config
        .get(name)
        .and_then(toml::Value::as_table)
        .unwrap_or_else(|| panic!("deny.toml has no [{name}] table"))
}

fn strings<'a>(value: &'a toml::Value, key: &str) -> Vec<&'a str> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("deny.toml: `{key}` is not an array"))
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .unwrap_or_else(|| panic!("deny.toml: `{key}` holds a non-string: {entry}"))
        })
        .collect()
}

/// Both places `cargo deny` takes an allowed licence from: `[licenses] allow`, and the per-crate
/// `[[licenses.exceptions]]`. Guarding only the first would leave the second as the easy fix.
#[test]
fn the_licence_allow_list_names_no_gpl_family_licence() {
    let Some(config) = deny_toml() else { return };
    let licenses = section(&config, "licenses");

    let allow = licenses
        .get("allow")
        .map(|value| strings(value, "licenses.allow"))
        .unwrap_or_default();
    assert!(
        !allow.is_empty(),
        "deny.toml: `licenses.allow` is missing or empty, so this test would check nothing"
    );
    let mut allowed: Vec<(&str, &str)> = allow
        .into_iter()
        .map(|licence| ("licenses.allow", licence))
        .collect();

    if let Some(exceptions) = licenses.get("exceptions") {
        let exceptions = exceptions
            .as_array()
            .expect("deny.toml: `licenses.exceptions` is not an array");
        for exception in exceptions {
            let allow = exception
                .get("allow")
                .expect("deny.toml: a licence exception has no `allow`");
            allowed.extend(
                strings(allow, "licenses.exceptions.allow")
                    .into_iter()
                    .map(|licence| ("licenses.exceptions", licence)),
            );
        }
    }

    let refused: Vec<_> = allowed
        .iter()
        .filter(|(_, licence)| licence.to_ascii_uppercase().contains("GPL"))
        .collect();
    assert!(
        refused.is_empty(),
        "deny.toml allows a GPL-family licence: {refused:?}. {OWNER_POLICY} That covers every GPL, \
         LGPL and AGPL version. A crate that offers a permissive alternative already passes under \
         it; a crate that offers none is not used."
    );
}

/// An absent key must not decide what is checked. `unsound` is the one that has already bitten
/// another project: it is a scope, and its default leaves out transitive crates.
#[test]
fn every_setting_with_a_permissive_default_is_set_explicitly() {
    let Some(config) = deny_toml() else { return };

    for (table, key, expected) in [
        ("licenses", "include-dev", toml::Value::Boolean(true)),
        ("licenses", "include-build", toml::Value::Boolean(true)),
        ("advisories", "unmaintained", "all".into()),
        ("advisories", "unsound", "all".into()),
        ("advisories", "yanked", "deny".into()),
        ("advisories", "unused-ignored-advisory", "deny".into()),
    ] {
        assert_eq!(
            section(&config, table).get(key),
            Some(&expected),
            "deny.toml: `{table}.{key}` must be set to {expected}; see \
             rfcs/handoffs/dependency-advisories.md"
        );
    }

    assert_eq!(
        section(&config, "advisories").get("disable-yank-checking"),
        None,
        "deny.toml: yanked crates must be checked"
    );
}

/// Keys that shrink the set of crates `cargo deny` looks at (read in `cargo-deny` 0.20.2's
/// `root_cfg.rs` and `licenses.rs`). None of them turns a run red; it just checks less.
///
/// The `[graph]` keys are refused at the top level too: 0.20.2 still reads the old spelling there,
/// and a top-level value overrides `[graph]`, `all-features` included.
#[test]
fn nothing_narrows_the_set_of_crates_that_is_checked() {
    let Some(config) = deny_toml() else { return };
    let graph = section(&config, "graph");
    let falsifies = |key: &str| {
        format!("deny.toml: `{key}` narrows what is checked, which would falsify {PUBLIC_SENTENCE}")
    };

    assert_eq!(
        graph.get("all-features"),
        Some(&toml::Value::Boolean(true)),
        "{}",
        falsifies("graph.all-features other than true")
    );
    assert_eq!(
        config.get("all-features"),
        None,
        "{}",
        falsifies("all-features (top level)")
    );

    for key in [
        "targets",
        "exclude",
        "exclude-dev",
        "exclude-unpublished",
        "no-default-features",
        "features",
    ] {
        assert_eq!(
            graph.get(key),
            None,
            "{}",
            falsifies(&format!("graph.{key}"))
        );
        assert_eq!(
            config.get(key),
            None,
            "{}",
            falsifies(&format!("{key} (top level)"))
        );
    }

    // `ignore-sources` and `registries` act only when this is on.
    assert_eq!(
        section(&config, "licenses")
            .get("private")
            .and_then(|private| private.get("ignore")),
        None,
        "{}",
        falsifies("licenses.private.ignore")
    );
}
