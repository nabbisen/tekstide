use std::ffi::OsStr;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::{RecentProject, RecentProjectState};
use crate::bounded_read::read_to_string_bounded;

/// 745 round 2: the most `recent-projects.json`, or its backup, may hold and
/// still be read. One entry is an id, a name, two paths, two timestamps and two
/// flags: about 500 bytes with ordinary paths, and under 9 KiB with two
/// 4096-byte paths. This holds tens of thousands of ordinary entries, or well
/// over a thousand of the longest, in a list that grows by one per project the
/// user has ever opened. A larger file is treated as an unreadable one.
pub(super) const RECENT_STATE_MAX_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppStatePathProvider {
    state_dir: PathBuf,
}

impl AppStatePathProvider {
    /// RFC-028 D3: the single host-dispatch point every caller outside a
    /// test should use instead of naming `linux_default`/`macos_default`
    /// directly -- this is the convention stated once, here, and on
    /// [`crate::config::ConfigPathProvider::default_for_host`]: a
    /// whole-function `#[cfg(target_os = "...")]` split per platform,
    /// never a blanket `#[cfg(unix)]` (which would silently claim the
    /// BSDs and Solaris too), and a hard compile error for anything this
    /// split does not name -- a future port must add its own arm
    /// deliberately, not fall through to a Unix-shaped default that may
    /// not hold. Adding a future path provider without a matching
    /// `default_for_host` is a review-gate failure, not a style
    /// preference.
    #[cfg(target_os = "linux")]
    pub fn default_for_host() -> Result<Self, RecentProjectStoreError> {
        Self::linux_default()
    }

    /// See [`Self::default_for_host`] above for the convention this
    /// implements.
    #[cfg(target_os = "macos")]
    pub fn default_for_host() -> Result<Self, RecentProjectStoreError> {
        Self::macos_default()
    }

    pub fn linux_default() -> Result<Self, RecentProjectStoreError> {
        Self::linux_from_env(std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
    }

    pub fn linux_from_env(
        xdg_state_home: Option<impl AsRef<OsStr>>,
        home: Option<impl AsRef<OsStr>>,
    ) -> Result<Self, RecentProjectStoreError> {
        if let Some(value) = xdg_state_home.filter(|value| !value.as_ref().is_empty()) {
            return Ok(Self {
                state_dir: PathBuf::from(value.as_ref()).join("tekstide"),
            });
        }

        let Some(home) = home.filter(|value| !value.as_ref().is_empty()) else {
            return Err(RecentProjectStoreError::PathUnavailable(
                "HOME is unavailable; recent-project state will not be persisted".to_owned(),
            ));
        };

        Ok(Self {
            state_dir: PathBuf::from(home.as_ref()).join(".local/state/tekstide"),
        })
    }

    /// RFC-028 D3: written from scratch, mirroring
    /// [`crate::config::ConfigPathProvider::macos_from_env`]'s own
    /// `~/Library/Application Support/tekstide` resolution exactly --
    /// deliberately the *same* directory `ConfigPathProvider` resolves
    /// to on this platform, not a second, state-specific one. Unlike
    /// XDG's own `$XDG_CONFIG_HOME`/`$XDG_STATE_HOME` split, Apple's own
    /// File System Programming Guide draws no such distinction: every
    /// kind of persistent per-app data (settings, saved state, small
    /// databases) is conventionally kept under one `Application Support/
    /// <App>` folder. `config.toml`, `recent-projects.json`, and the
    /// audit store's own subdirectory (`state_dir`'s other consumer, see
    /// [`Self::state_dir`]) would therefore share one directory on
    /// macOS where Linux keeps two -- a platform difference worth
    /// stating plainly rather than leaving to be rediscovered, since
    /// nothing about the filenames involved collides.
    pub fn macos_default() -> Result<Self, RecentProjectStoreError> {
        Self::macos_from_env(std::env::var_os("HOME"))
    }

    /// `~/Library/Application Support/tekstide`. See
    /// [`Self::macos_default`] for why this is the same directory
    /// [`crate::config::ConfigPathProvider::macos_from_env`] resolves to.
    pub fn macos_from_env(
        home: Option<impl AsRef<OsStr>>,
    ) -> Result<Self, RecentProjectStoreError> {
        let Some(home) = home.filter(|value| !value.as_ref().is_empty()) else {
            return Err(RecentProjectStoreError::PathUnavailable(
                "HOME is unavailable; recent-project state will not be persisted".to_owned(),
            ));
        };

        Ok(Self {
            state_dir: PathBuf::from(home.as_ref())
                .join("Library")
                .join("Application Support")
                .join("tekstide"),
        })
    }

    pub fn from_state_dir(state_dir: impl Into<PathBuf>) -> Self {
        Self {
            state_dir: state_dir.into(),
        }
    }

    pub fn recent_projects_file(&self) -> PathBuf {
        self.state_dir.join("recent-projects.json")
    }

    /// RFC-017 PR-017-F: the same Tekstide application state root
    /// `recent_projects_file` is a filename under -- reused as-is for
    /// the audit store's `<tekstide-state-root>` (RFC-013's own
    /// diagram), rather than a second, independently-resolved
    /// `XDG_STATE_HOME`/`HOME` fallback for the audit path. One
    /// resolution, two consumers.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!(
    "AppStatePathProvider::default_for_host() has no arm for this target_os -- RFC-028 D3's own \
     convention requires a dispatch arm added deliberately for a new platform, not a fall-through \
     to a Unix-shaped default that may not hold. Unlike ConfigPathProvider, this type has no \
     windows_default/windows_from_env yet either; that is RFC-071's own job when it does the rest \
     of the Windows port."
);

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecentProjectStoreError {
    PathUnavailable(String),
    Io(String),
}

impl fmt::Display for RecentProjectStoreError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PathUnavailable(message) | Self::Io(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for RecentProjectStoreError {}

/// RFC-051 D6′: **the one typed outcome of trying to load the list.**
///
/// `boot()` must not sequence "load, notice it failed, look for a backup, write
/// one" — two prior slices shipped a correct decision with one call site
/// unguarded, and the way not to have that problem is not to have the call site.
/// The store does the whole sequence §6 fixes — **quarantine, then recover, then
/// allow saving** — and hands back what happened.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecentProjectLoad {
    /// What the session should start with. Empty for a reset.
    pub state: RecentProjectState,
    pub outcome: RecentProjectLoadOutcome,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecentProjectLoadOutcome {
    /// The live file parsed, or did not exist at all (a first start).
    Loaded,
    /// The live file was unusable and **the backup supplied the list**. Ids are
    /// the ones the backup held, which is the whole point: a project's id is
    /// what a trust grant is matched by and what its transcript directory is
    /// named after.
    Recovered {
        /// Where the unusable live file was moved, or `None` if that rename
        /// failed — in which case it is still in place and **nothing may be
        /// saved over it** (§1).
        moved_to: Option<PathBuf>,
        message: String,
    },
    /// The live file was unusable and no usable backup existed. The session
    /// starts empty, and the user is told this rather than the recovered case
    /// (§5, D5).
    Reset {
        moved_to: Option<PathBuf>,
        message: String,
    },
}

impl RecentProjectLoadOutcome {
    pub fn moved_to(&self) -> Option<&Path> {
        match self {
            Self::Loaded => None,
            Self::Recovered { moved_to, .. } | Self::Reset { moved_to, .. } => moved_to.as_deref(),
        }
    }
}

/// What a save did, so a caller can tell "written" from "deliberately not
/// written" without inferring it from an `Ok(())`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecentProjectSave {
    /// Written. `backup` says whether the previous-good copy was updated too —
    /// false whenever this session's list did not come from a real load (§2).
    Written { backup: bool },
    /// **Nothing was written** (§1): the live file could not be read *and* could
    /// not be quarantined, so it is still there. A session runs perfectly well
    /// without persisting a list; a user's unreadable file is worth more than
    /// our empty one.
    Withheld,
}

#[derive(Clone, Debug)]
pub struct RecentProjectStore {
    state_file: PathBuf,
    /// §1: cleared when a quarantine rename failed, and never set again this
    /// session. Saving would overwrite the file recovery would have needed.
    saving_allowed: bool,
    /// §2/D2′: set only by a load that really produced a list — a session that
    /// started empty after a failed load must not make its first save the
    /// backup, which would destroy the only good copy.
    backup_allowed: bool,
}

impl RecentProjectStore {
    pub fn new(path_provider: AppStatePathProvider) -> Self {
        Self {
            state_file: path_provider.recent_projects_file(),
            saving_allowed: true,
            backup_allowed: false,
        }
    }

    /// RFC-051 D6′/§6: the whole sequence, in the order that makes it safe.
    ///
    /// 1. **Quarantine** an unusable live file by rename — an unreadable one as
    ///    well as an unparseable one, which is §1's defect: today only the
    ///    unparseable case is renamed, and `boot()` then saves an empty list
    ///    over the unreadable one.
    /// 2. **Recover** from `recent-projects.json.bak`, read and parsed **whole**
    ///    (§3). A backup that is itself unusable is a reset, not a partial
    ///    anything: a half-parsed list can resurrect a wrong path-to-id mapping,
    ///    and a wrong id re-attaches somebody's trust grant to the wrong folder.
    /// 3. Only then is saving allowed — and only after a rename that worked.
    ///
    /// **Recovery restores ids and paths; it never restores trust** (§4).
    /// `verify_restored_trust` re-checks every restored trusted project against
    /// the audit store, and that check is unchanged by this RFC.
    pub fn load_or_recover(&mut self) -> RecentProjectLoad {
        let message = match read_to_string_bounded(&self.state_file, RECENT_STATE_MAX_BYTES) {
            Ok(content) => match RecentProjectState::from_json(&content) {
                Ok(state) => {
                    self.backup_allowed = true;
                    return RecentProjectLoad {
                        state,
                        outcome: RecentProjectLoadOutcome::Loaded,
                    };
                }
                Err(error) => format!("recent-project state could not be parsed: {error}"),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // A first start. There is no live file to protect and none to
                // recover; a real list saved later may become the backup.
                self.backup_allowed = true;
                return RecentProjectLoad {
                    state: RecentProjectState::default(),
                    outcome: RecentProjectLoadOutcome::Loaded,
                };
            }
            Err(error) => format!("recent-project state could not be read: {error}"),
        };

        // Quarantine first, before anything else touches the file (§6).
        let moved_to = self.rename_corrupt_state().ok();
        if moved_to.is_none() {
            // §1: the file we could not read is still there. Saving now would
            // destroy it, so this session persists nothing at all.
            self.saving_allowed = false;
        }

        match self.read_backup() {
            Some(state) => {
                self.backup_allowed = true;
                RecentProjectLoad {
                    state,
                    outcome: RecentProjectLoadOutcome::Recovered { moved_to, message },
                }
            }
            None => RecentProjectLoad {
                state: RecentProjectState::default(),
                outcome: RecentProjectLoadOutcome::Reset { moved_to, message },
            },
        }
    }

    /// §3: whole file or nothing. Missing, unreadable and unparseable are the
    /// same answer — there is no backup to recover from.
    fn read_backup(&self) -> Option<RecentProjectState> {
        let content = read_to_string_bounded(&self.backup_file(), RECENT_STATE_MAX_BYTES).ok()?;
        RecentProjectState::from_json(&content).ok()
    }

    pub fn backup_file(&self) -> PathBuf {
        self.state_file.with_extension("json.bak")
    }

    /// RFC-051 §1/§2: writes the live file, and the previous-good copy **only**
    /// when this session's list really came from a load.
    ///
    /// Returns [`RecentProjectSave::Withheld`] without touching anything when a
    /// quarantine rename failed earlier this session: the unreadable file is
    /// still in place, and it is worth more than our empty list.
    pub fn save(
        &self,
        state: &RecentProjectState,
    ) -> Result<RecentProjectSave, RecentProjectStoreError> {
        if !self.saving_allowed {
            return Ok(RecentProjectSave::Withheld);
        }

        if let Some(parent) = self.state_file.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                RecentProjectStoreError::Io(format!(
                    "failed to create recent-project state directory: {error}"
                ))
            })?;
        }

        let content = state.to_json();
        let temp_file = self.state_file.with_extension("json.tmp");
        write_state_atomically(&temp_file, &self.state_file, &content)?;

        if !self.backup_allowed {
            // D2′: a session that started empty after a failed load writes no
            // backup at all. Otherwise its first save would overwrite the only
            // good copy with the empty list — the same destruction this RFC
            // exists to stop, one file further along.
            return Ok(RecentProjectSave::Written { backup: false });
        }

        // Best-effort, and deliberately after the live file: a backup that
        // cannot be written must not fail the save the user's action asked for.
        let backup_file = self.backup_file();
        let backup_temp = self.state_file.with_extension("json.bak.tmp");
        let backup = write_state_atomically(&backup_temp, &backup_file, &content).is_ok();
        Ok(RecentProjectSave::Written { backup })
    }

    /// RFC-081 work order, 742: **changes one project's entry and nothing
    /// else.** A trust grant or revoke has to reach the file the next start
    /// restores from, but the session making it holds a list that is only as
    /// fresh as its own start: another running instance may have granted or
    /// opened something since. Writing this session's whole list would silently
    /// undo that, so this reads the file as it is **now**, replaces (or adds)
    /// the one entry for `changed.canonical_root_path`, and writes the result
    /// through [`Self::save`] -- the same writer, the same atomic replace, the
    /// same backup rule.
    ///
    /// **Nothing is written** ([`RecentProjectSave::Withheld`]) when the file
    /// exists and cannot be read or parsed: it was usable when this session
    /// loaded it, so something has damaged it since, and replacing it with one
    /// entry would destroy whatever the next start's recovery could have used.
    /// The consequence is the safe one -- the grant is not remembered and the
    /// project comes back Restricted. A file that does not exist yet is not
    /// damage; the entry becomes the whole list.
    pub fn save_project_entry(
        &self,
        changed: RecentProject,
    ) -> Result<RecentProjectSave, RecentProjectStoreError> {
        if !self.saving_allowed {
            return Ok(RecentProjectSave::Withheld);
        }

        let mut state = match read_to_string_bounded(&self.state_file, RECENT_STATE_MAX_BYTES) {
            Ok(content) => match RecentProjectState::from_json(&content) {
                Ok(state) => state,
                Err(_) => return Ok(RecentProjectSave::Withheld),
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => RecentProjectState::default(),
            Err(_) => return Ok(RecentProjectSave::Withheld),
        };

        match state
            .projects
            .iter_mut()
            .find(|project| project.canonical_root_path == changed.canonical_root_path)
        {
            Some(existing) => *existing = changed,
            None => state.projects.push(changed),
        }
        self.save(&state)
    }

    fn rename_corrupt_state(&self) -> io::Result<PathBuf> {
        let corrupt_path = next_corrupt_path(&self.state_file);
        fs::rename(&self.state_file, &corrupt_path)?;
        Ok(corrupt_path)
    }
}

fn write_state_atomically(
    temp_file: &Path,
    state_file: &Path,
    content: &str,
) -> Result<(), RecentProjectStoreError> {
    {
        let mut file = File::create(temp_file).map_err(|error| {
            RecentProjectStoreError::Io(format!("failed to create temporary state file: {error}"))
        })?;
        file.write_all(content.as_bytes()).map_err(|error| {
            RecentProjectStoreError::Io(format!("failed to write temporary state file: {error}"))
        })?;
        let _ = file.sync_data();
    }

    fs::rename(temp_file, state_file).map_err(|error| {
        let _ = fs::remove_file(temp_file);
        RecentProjectStoreError::Io(format!("failed to replace recent-project state: {error}"))
    })?;

    if let Some(parent) = state_file.parent()
        && let Ok(directory) = File::open(parent)
    {
        let _ = directory.sync_all();
    }

    Ok(())
}

fn next_corrupt_path(state_file: &Path) -> PathBuf {
    let first = state_file.with_extension("json.corrupt");
    if !first.exists() {
        return first;
    }

    for index in 1_u32.. {
        let candidate = state_file.with_extension(format!("json.corrupt-{index}"));
        if !candidate.exists() {
            return candidate;
        }
    }

    unreachable!("unbounded corrupt filename search should always return")
}
