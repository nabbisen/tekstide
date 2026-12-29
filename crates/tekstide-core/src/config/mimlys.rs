//! **RFC-082 slice A.** `[mimlys]`: the one program Tekstide runs as mimlys, and the configuration
//! file it is given.
//!
//! ```toml
//! [mimlys]
//! command = "/home/you/.local/bin/mimlys"            # absolute, or a bare name
//! config  = "/home/you/.config/mimlys/config.toml"   # optional, absolute; passed as --config
//! ```
//!
//! **Without the section nothing of mimlys runs.** The section is security-sensitive
//! ([`super::SecuritySensitiveField::Mimlys`]): the program it names is run by Tekstide.
//!
//! **What the file refuses, at load** (a refusal is a whole-file diagnostic, as for every other
//! bad value in this file, never a warning):
//! - an unknown key in the section (a key that does nothing is a lie the user reads);
//! - a `command` that is empty, or contains a NUL, or has a path separator and is not absolute: a
//!   relative path is resolved against the working directory, and a mimlys command runs with the
//!   project as its working directory, so `./mimlys` would be a program the project supplied. A
//!   bare name is looked for only in the reviewed system directories (see
//!   `runtime::mimlys::resolve_program`), never along `PATH`;
//! - a `config` that is not an absolute path, or contains a NUL.

use std::path::Path;

use super::load::{ConfigDiagnostic, bound_key_segment, section_table};

/// `[mimlys]`, as the file gave it. No path is resolved or checked here: whether the program
/// exists is asked when the user presses *Start a task…*, not when the file loads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MimlysSettings {
    /// An absolute path, or a bare name. Never a relative path with a separator.
    pub command: String,
    /// An absolute path, passed to every command as `--config <file>`.
    pub config: Option<String>,
}

fn refuse(key: &str, message: &'static str) -> ConfigDiagnostic {
    ConfigDiagnostic {
        path: None,
        key: key.to_owned(),
        location: None,
        message,
    }
}

fn take_string(
    table: &mut toml::Table,
    field: &str,
    key: &str,
) -> Result<Option<String>, ConfigDiagnostic> {
    match table.remove(field) {
        None => Ok(None),
        Some(toml::Value::String(value)) => Ok(Some(value)),
        Some(_) => Err(refuse(key, "expected a string")),
    }
}

/// `[mimlys]` from the document's root table; `None` when the section is absent.
pub(super) fn extract_mimlys(
    root: &mut toml::Table,
) -> Result<Option<MimlysSettings>, ConfigDiagnostic> {
    let Some(mut table) = section_table(root, "mimlys")? else {
        return Ok(None);
    };
    let command = take_string(&mut table, "command", "mimlys.command")?
        .ok_or_else(|| refuse("mimlys.command", "this key is required"))?;
    if command.is_empty() {
        return Err(refuse(
            "mimlys.command",
            "a program name or an absolute path is required",
        ));
    }
    if command.contains('\0') {
        return Err(refuse("mimlys.command", "must not contain a NUL character"));
    }
    if command.contains('/') && !Path::new(&command).is_absolute() {
        return Err(refuse(
            "mimlys.command",
            "an absolute path, or a bare program name; a relative path would be resolved against the project",
        ));
    }
    let config = take_string(&mut table, "config", "mimlys.config")?;
    if let Some(config) = &config {
        if config.contains('\0') {
            return Err(refuse("mimlys.config", "must not contain a NUL character"));
        }
        if !Path::new(config).is_absolute() {
            return Err(refuse("mimlys.config", "expected an absolute path"));
        }
    }
    if let Some(unknown) = table.keys().next() {
        return Err(ConfigDiagnostic {
            path: None,
            key: format!("mimlys.{}", bound_key_segment(unknown)),
            location: None,
            message: "unknown key: the [mimlys] section has `command` and `config` only",
        });
    }
    Ok(Some(MimlysSettings { command, config }))
}
