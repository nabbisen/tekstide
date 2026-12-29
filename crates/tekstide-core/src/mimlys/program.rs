//! Which program Tekstide runs as mimlys, resolved by the rule an AI CLI profile's `command` has.
//!
//! **An absolute path, or a bare name looked for only in `/opt/homebrew/bin`, `/usr/local/bin` and
//! `/usr/bin`. Never along `PATH`** (*Settled* 3). A bare name found nowhere in those is refused
//! with the directories named; an absolute path that is missing, or is not an executable file, is
//! refused with the path named. The config file refuses a relative path with a separator at load
//! (`config::mimlys`), so none reaches here.
//!
//! Resolved fresh for each command (a stat), never cached: a program replaced between two
//! commands is the one that runs, and the first-use confirmation named what the file asked for,
//! not a copy of it.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::config::MimlysSettings;

/// The directories a bare name is looked for in, in order.
pub const REVIEWED_DIRECTORIES: [&str; 3] = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"];

/// What `[mimlys] command` asks for, before anything is looked for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProgramRequest {
    Absolute(PathBuf),
    /// A bare name, with the directories it would be looked for in.
    Lookup {
        command: String,
        searched: Vec<PathBuf>,
    },
}

impl ProgramRequest {
    pub fn from_settings(settings: &MimlysSettings) -> Self {
        if Path::new(&settings.command).is_absolute() {
            ProgramRequest::Absolute(PathBuf::from(&settings.command))
        } else {
            ProgramRequest::Lookup {
                command: settings.command.clone(),
                searched: REVIEWED_DIRECTORIES.iter().map(PathBuf::from).collect(),
            }
        }
    }
}

/// Why no program could be named.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProgramError {
    /// A bare name found in none of the reviewed directories (as an executable file).
    NotFoundInDirectories {
        command: String,
        searched: Vec<PathBuf>,
    },
    /// An absolute path that is missing or is not an executable file.
    NotRunnableAt { path: PathBuf },
    /// The program is there, but its resolved path is not valid UTF-8: it could not be given to
    /// the commands the card shows, or named in a notice, without changing it. `lossy` is for
    /// naming it (untrusted text).
    NotUtf8 { lossy: String },
}

/// A path that is not valid UTF-8, named (lossily) so that it can be said.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotUtf8 {
    pub lossy: String,
}

/// `path` as text, or why not. **Every path Tekstide hands to mimlys, or writes into a command it
/// shows, goes through this**: a lossy conversion would give mimlys a different path from the one
/// Tekstide checked, and put a wrong one on the clipboard.
pub fn utf8_path(path: &Path) -> Result<&str, NotUtf8> {
    path.to_str().ok_or_else(|| NotUtf8 {
        lossy: path.to_string_lossy().into_owned(),
    })
}

/// The canonical path of the program, **valid UTF-8**, or why there is none. (A symlink can lead
/// a UTF-8 name to a target that is not.)
pub fn resolve(request: &ProgramRequest) -> Result<PathBuf, ProgramError> {
    let found = match request {
        ProgramRequest::Absolute(path) => {
            runnable(path).ok_or_else(|| ProgramError::NotRunnableAt { path: path.clone() })
        }
        ProgramRequest::Lookup { command, searched } => searched
            .iter()
            .find_map(|directory| runnable(&directory.join(command)))
            .ok_or_else(|| ProgramError::NotFoundInDirectories {
                command: command.clone(),
                searched: searched.clone(),
            }),
    }?;
    match utf8_path(&found) {
        Ok(_) => Ok(found),
        Err(NotUtf8 { lossy }) => Err(ProgramError::NotUtf8 { lossy }),
    }
}

/// Canonicalized (a symlink is followed, so the program that runs is the one that was checked),
/// a regular file, with an execute bit.
fn runnable(path: &Path) -> Option<PathBuf> {
    let canonical = path.canonicalize().ok()?;
    let metadata = std::fs::metadata(&canonical).ok()?;
    (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0).then_some(canonical)
}

#[cfg(test)]
mod tests;
