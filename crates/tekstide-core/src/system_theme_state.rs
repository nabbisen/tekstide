//! **RFC-083 T4, slice C (review 767): the remembered mode.** The theme `[theme] base = "system"` last
//! resolved to, kept in `system-theme.json` in the per-user state directory beside
//! `interface-scale.json`, so that the first frame of the next start is the theme the window will show.
//!
//! Without it the window starts dark and the system's answer arrives about 55 ms later (review 765's
//! trace: the first frame committed is dark, and the light one cannot be committed before the
//! compositor's callback for it), so a light-system user sees one dark frame at every start.
//!
//! **The same rules as [`crate::interface_scale`], the one file of its kind:**
//! - `{ "state_version": 1, "theme": "light" }`, where `theme` is `"dark"` or `"light"`: never high
//!   contrast, which the system does not choose;
//! - read through the bounded reader, **at most 4 KiB**;
//! - **any problem at all gives nothing** (so dark, silently): missing, unreadable, too large, not
//!   parsed, another version, or another word. That is the behavior without this file, and it costs one
//!   frame;
//! - written as a write and a rename.
//!
//! **Read and written only under `base = "system"`** (the caller's rule: this module only reads and
//! writes a file). Never a configuration value and never `config.toml`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::bounded_read::read_to_string_bounded;
use crate::config::BuiltInTheme;

pub const SYSTEM_THEME_STATE_VERSION: u32 = 1;

/// The most `system-theme.json` may hold and still be read. What [`save_system_theme`] writes is under
/// 100 bytes; a larger file is an unreadable one.
const SYSTEM_THEME_MAX_BYTES: u64 = 4 * 1024;

/// The persisted record: one word, and a version so a future shape can be told from this one.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct SystemThemeState {
    pub state_version: u32,
    /// `"dark"` or `"light"`.
    pub theme: String,
}

/// `<state_dir>/system-theme.json`.
pub fn system_theme_file(state_dir: &Path) -> PathBuf {
    state_dir.join("system-theme.json")
}

/// The remembered theme, or `None` on **any** problem at all (see the module). `None` and "no file" are
/// the same to every reader: dark, and a write when the system next answers.
pub fn load_remembered_system_theme(state_dir: &Path) -> Option<BuiltInTheme> {
    let contents =
        read_to_string_bounded(&system_theme_file(state_dir), SYSTEM_THEME_MAX_BYTES).ok()?;
    let state = serde_json::from_str::<SystemThemeState>(&contents).ok()?;
    if state.state_version != SYSTEM_THEME_STATE_VERSION {
        return None;
    }
    match state.theme.as_str() {
        "dark" => Some(BuiltInTheme::Dark),
        "light" => Some(BuiltInTheme::Light),
        _ => None,
    }
}

/// Writes the theme, creating the state directory if this is the first file there. A write and a
/// rename, as `interface-scale.json` is (losing the last write costs one frame at the next start).
/// `theme` other than light is written as `"dark"`: high contrast is never the system's choice.
pub fn save_system_theme(state_dir: &Path, theme: BuiltInTheme) -> io::Result<()> {
    fs::create_dir_all(state_dir)?;
    let state = SystemThemeState {
        state_version: SYSTEM_THEME_STATE_VERSION,
        theme: match theme {
            BuiltInTheme::Light => "light",
            BuiltInTheme::Dark | BuiltInTheme::HighContrast => "dark",
        }
        .to_owned(),
    };
    let json = serde_json::to_vec_pretty(&state)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let target = system_theme_file(state_dir);
    let temp = target.with_extension("json.tmp");
    fs::write(&temp, &json)?;
    fs::rename(&temp, &target)?;
    Ok(())
}

#[cfg(test)]
mod tests;
