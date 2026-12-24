//! **RFC-083 T3, slice A (review 762): writing `[theme] base`.** The picker is a second way to set
//! one key of the user's configuration file, and the file stays the one place the theme is set (D2
//! (a)). This module is the whole of that writing, in `tekstide-core` and with no window: one function,
//! [`ConfigStore::write_theme_base`], refusing at seven steps each with its own reason
//! ([`ThemeBaseRefusal`]), and nothing else in the file can change.
//!
//! **What makes it safe** (V1, and the order's six choices):
//! - **The path is resolved now, by the reader's own rule** ([`ConfigPathResolver`]): a `config.toml`
//!   Tekstide would refuse to read (a symbolic link, not a file) is a file it refuses to write, so the
//!   writer and the reader accept exactly the same file, and nothing is ever written *through* a link.
//! - **"Changed since it was read" means the file differs from the bytes the settings in force came
//!   from** ([`SourceBaseline`]). A file that was invalid at startup never matches.
//! - **The edit is checked before it is made** ([`check_edit`]): the new text must differ from the old in
//!   `[theme] base` alone, whatever `toml_edit` does with an unusual file.
//! - **Whole or not at all** ([`write_whole`]): a new file beside the target, synced, renamed over it;
//!   any failure removes the new file and leaves the old one untouched.
//!
//! The value written is always one of the three names: no user text is written.

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Value};

use super::appearance::ThemeSettings;
use super::builtin_theme::BuiltInTheme;
use super::load::{ConfigStore, SourceBaseline, parse_and_validate, parse_and_validate_resolving};
use super::model::{FallbackReason, SettingFallback};
use super::path::{ConfigPathProvider, ConfigPathResolver};
use super::system_theme::ThemeChoice;

/// Why `base` was not written, in the order the steps run. **Each is the only reason its step has**, so
/// the picker can say which line to fix. None carries a path or a configured value.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ThemeBaseRefusal {
    /// Step 1. The configuration path is one Tekstide does not read: the file is a symbolic link, or not
    /// a file, or the directory escapes the configuration root.
    PathRefused,
    /// Step 2. The file exists and could not be read (or is not text).
    CannotRead,
    /// Step 3. The file is not valid TOML.
    DoesNotParse,
    /// Step 4. The file differs from what the settings in force came from (or they did not come from it).
    ChangedSinceRead,
    /// Step 5. `theme` is something other than a section.
    ThemeNotASection,
    /// Step 6. The edit would change something other than `[theme] base`. Nothing was written.
    EditNotSafe,
    /// Step 7. The new file could not be written whole; the old one is untouched.
    CannotWrite,
}

impl ThemeBaseRefusal {
    /// The word the catalog selects its sentence by.
    pub const fn config_name(self) -> &'static str {
        match self {
            ThemeBaseRefusal::PathRefused => "path-refused",
            ThemeBaseRefusal::CannotRead => "cannot-read",
            ThemeBaseRefusal::DoesNotParse => "does-not-parse",
            ThemeBaseRefusal::ChangedSinceRead => "changed-since-read",
            ThemeBaseRefusal::ThemeNotASection => "theme-not-a-section",
            ThemeBaseRefusal::EditNotSafe => "edit-not-safe",
            ThemeBaseRefusal::CannotWrite => "cannot-write",
        }
    }
}

/// **RFC-083 T3 (review 763): what the window would be under a theme.** The settings the picker shows
/// while a row is selected, and the colors the shown theme's guard would not use.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemePreview {
    /// The `[theme]` settings **as `Enter` would put them in force:** the chosen theme, and your colors
    /// over it that its guard keeps. Fonts and everything else are not part of it.
    pub settings: ThemeSettings,
    /// Your colors that this theme's guard would take back, one per setting, in the order the guard
    /// took them: a low-contrast color under the chosen theme's minimums. Not a color that is
    /// refused under every theme (a bad spelling): the Project Board names those already.
    pub not_used: Vec<SettingFallback>,
}

impl ConfigStore {
    /// What the `[theme]` settings would be under `theme`: **the same answer `Enter` would give**,
    /// because it is the same text. It takes the bytes the settings in force came from, makes the
    /// edit [`write_theme_base`](Self::write_theme_base) would make, and validates the result with the
    /// loader. Nothing is read from the disk and nothing is written.
    ///
    /// When the settings in force did not come from the file (it was unreadable or invalid at
    /// startup), the defaults are in force and there are no colors to lay over a theme.
    pub fn preview_theme(&self, theme: BuiltInTheme) -> ThemePreview {
        self.preview_choice(ThemeChoice::Fixed(theme), self.system_theme())
    }

    /// **RFC-083 T4.** [`preview_theme`](Self::preview_theme) for any choice. `system_theme` is the theme
    /// `"system"` would resolve to (the caller's latest answer, which the store may not have been told
    /// yet while a system change is held); a choice of one theme by name ignores it.
    pub fn preview_choice(&self, choice: ThemeChoice, system_theme: BuiltInTheme) -> ThemePreview {
        let resolved = resolved_theme(choice, system_theme);
        let bare = || bare_theme(choice, resolved);
        let source = match self.baseline() {
            SourceBaseline::Bytes(text) => text.as_str(),
            SourceBaseline::NoFile => "",
            SourceBaseline::NotFromFile => return bare(),
        };
        let Ok(mut document) = source.parse::<DocumentMut>() else {
            return bare();
        };
        let Ok(edited) = edit_theme_base(&mut document, source, choice.config_name()) else {
            return bare();
        };
        match parse_and_validate_resolving(&edited, system_theme) {
            Ok(outcome) => ThemePreview {
                settings: outcome.document.theme,
                not_used: outcome
                    .fallbacks
                    .into_iter()
                    .filter(|fallback| {
                        fallback.setting.starts_with("theme.")
                            && matches!(fallback.reason, FallbackReason::LowContrast { .. })
                    })
                    .collect(),
            },
            Err(_) => bare(),
        }
    }

    /// **RFC-083 T4, slice C.** Every setting the settings in force did not use, **in the order a fresh
    /// load reports them**, with `"system"` resolved as it is now (see [`Self::theme_fallbacks`], which is
    /// this, filtered to `theme.*`). A change of the system's answer changes some of them (the guard
    /// measures at the theme in force), and they must come back where a fresh load puts them, not first.
    /// What only the window can know (a font family that is not installed) is not in it. Empty when the
    /// settings in force did not come from a file.
    pub fn fallbacks_as_loaded(&self) -> Vec<SettingFallback> {
        let source = match self.baseline() {
            SourceBaseline::Bytes(text) => text.as_str(),
            SourceBaseline::NoFile | SourceBaseline::NotFromFile => return Vec::new(),
        };
        parse_and_validate_resolving(source, self.system_theme())
            .map(|outcome| outcome.fallbacks)
            .unwrap_or_default()
    }

    /// **RFC-083 T4.** Every `theme.*` setting the settings in force did not use, as the guard measured
    /// them under the theme `"system"` resolves to now: the board's lines for them, which a change of
    /// the system's answer changes (a color's contrast is measured at the theme in force, and the line
    /// names that theme). Empty when the settings in force did not come from a file.
    pub fn theme_fallbacks(&self) -> Vec<SettingFallback> {
        let source = match self.baseline() {
            SourceBaseline::Bytes(text) => text.as_str(),
            SourceBaseline::NoFile | SourceBaseline::NotFromFile => return Vec::new(),
        };
        parse_and_validate_resolving(source, self.system_theme())
            .map(|outcome| {
                outcome
                    .fallbacks
                    .into_iter()
                    .filter(|fallback| fallback.setting.starts_with("theme."))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Sets `[theme] base` in the configuration file to `theme` and returns the path it wrote, or says
    /// why it did not. **Steps 1 to 7, in this order, each refusing with its own reason.** Nothing is
    /// kept in memory: the caller reloads through the `Ctrl+Alt+C` path, so the window is what the
    /// file says, never a second, unsaved source of truth.
    ///
    /// There is no lock between two Tekstide processes: a second process's picker refuses with
    /// [`ThemeBaseRefusal::ChangedSinceRead`] once the first has written (accepted, RFC-083).
    pub fn write_theme_base(&self, theme: BuiltInTheme) -> Result<PathBuf, ThemeBaseRefusal> {
        self.write_theme_choice(ThemeChoice::Fixed(theme))
    }

    /// **RFC-083 T4.** [`write_theme_base`](Self::write_theme_base) for any choice: `"system"` is written
    /// as that one word, like the three names, by the same seven steps.
    pub fn write_theme_choice(&self, choice: ThemeChoice) -> Result<PathBuf, ThemeBaseRefusal> {
        // 1. Resolve the path now, as the loader does, not from memory.
        let directory = self
            .config_file()
            .parent()
            .ok_or(ThemeBaseRefusal::PathRefused)?;
        let resolved = ConfigPathResolver
            .resolve(&ConfigPathProvider::from_config_dir(directory))
            .map_err(|_| ThemeBaseRefusal::PathRefused)?;
        if resolved.config_file() != self.config_file() {
            // The store was not made from `<dir>/config.toml`: not a file this reader accepts.
            return Err(ThemeBaseRefusal::PathRefused);
        }
        let file = resolved.config_file().to_path_buf();

        // 2. Read it; absent is allowed.
        let existing = match fs::read_to_string(&file) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(_) => return Err(ThemeBaseRefusal::CannotRead),
        };
        let source = existing.as_deref().unwrap_or_default();

        // 3. Parse it.
        let mut document: DocumentMut =
            source.parse().map_err(|_| ThemeBaseRefusal::DoesNotParse)?;

        // 4. Compare it with what `current` came from.
        let unchanged = match (self.baseline(), &existing) {
            (SourceBaseline::Bytes(read), Some(now)) => read == now,
            (SourceBaseline::NoFile, None) => true,
            // *Not from the file* never matches, and neither does any other pair.
            _ => false,
        };
        if !unchanged {
            return Err(ThemeBaseRefusal::ChangedSinceRead);
        }

        // 5. Edit.
        let edited = edit_theme_base(&mut document, source, choice.config_name())?;

        // 6. Check the edit.
        check_edit(source, &edited, choice)?;

        // 7. Write it, whole or not at all.
        write_whole(&file, edited.as_bytes(), &mut |_| Ok(()))
            .map_err(|_| ThemeBaseRefusal::CannotWrite)?;
        Ok(file)
    }
}

/// The theme a choice is in force as: itself, or (for `"system"`) the system's, dark or light.
fn resolved_theme(choice: ThemeChoice, system_theme: BuiltInTheme) -> BuiltInTheme {
    match choice {
        ThemeChoice::Fixed(theme) => theme,
        ThemeChoice::System => match system_theme {
            BuiltInTheme::Light => BuiltInTheme::Light,
            BuiltInTheme::Dark | BuiltInTheme::HighContrast => BuiltInTheme::Dark,
        },
    }
}

fn bare_theme(choice: ThemeChoice, resolved: BuiltInTheme) -> ThemePreview {
    ThemePreview {
        settings: ThemeSettings {
            base: resolved,
            choice,
            overrides: Default::default(),
        },
        not_used: Vec::new(),
    }
}

/// Step 5. The text with `[theme] base` set to `theme`'s name, and nothing else different:
/// - **no `theme`:** a `[theme]` section holding that one line, at the end;
/// - **`theme` a section** (`[theme]`, dotted keys, or an inline table): `base`'s value is replaced
///   with its own comment kept, or `base` is added to the section;
/// - **anything else:** refused.
fn edit_theme_base(
    document: &mut DocumentMut,
    source: &str,
    name: &str,
) -> Result<String, ThemeBaseRefusal> {
    let Some(item) = document.get_mut("theme") else {
        return Ok(append_section(source, name));
    };
    // `[theme]` and dotted keys are a table, `theme = { .. }` an inline table: both answer as a table.
    let Some(table) = item.as_table_like() else {
        return Err(ThemeBaseRefusal::ThemeNotASection);
    };
    // An inline table's last value carries the space before `}`; a `base` added after it takes that
    // space, so the line reads `{ a = 1, base = "light" }` and not `{ a = 1 , base = "light" }`.
    let trailing = if table.contains_key("base") {
        None
    } else {
        item.as_inline_table_mut().and_then(|inline| {
            inline.iter_mut().last().and_then(|(_, last)| {
                let space = last.decor().suffix().cloned();
                last.decor_mut().set_suffix("");
                space
            })
        })
    };
    let Some(section) = item.as_table_like_mut() else {
        return Err(ThemeBaseRefusal::ThemeNotASection);
    };
    match section.get_mut("base") {
        Some(Item::Value(value)) => {
            // Only the value changes: its decor (the space after `=`, and the line's comment) is kept.
            let decor = value.decor().clone();
            let mut replacement = Value::from(name);
            *replacement.decor_mut() = decor;
            *value = replacement;
        }
        // `base` is there but is not a plain value (`[theme.base]`): not something to overwrite.
        Some(_) => return Err(ThemeBaseRefusal::EditNotSafe),
        None => {
            section.insert("base", toml_edit::value(name));
            if let Some(space) = trailing
                && let Some(Item::Value(added)) = section.get_mut("base")
            {
                added.decor_mut().set_suffix(space);
            }
        }
    }
    Ok(document.to_string())
}

/// No `theme`: the text, a blank line if it does not already end with one, and the section.
/// Appended as text, not through the editor, so the old bytes are exactly the start of the new.
fn append_section(source: &str, name: &str) -> String {
    let newline = if source.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut text = source.to_owned();
    if !text.is_empty() {
        if !text.ends_with('\n') {
            text.push_str(newline);
        }
        let blank_already = text.ends_with("\n\n") || text.ends_with("\r\n\r\n");
        if !blank_already {
            text.push_str(newline);
        }
    }
    text.push_str("[theme]");
    text.push_str(newline);
    text.push_str(&format!("base = \"{name}\""));
    text.push_str(newline);
    text
}

/// **Step 6, the net around the editor.** `new` must be the same configuration as `old` in everything
/// but `[theme] base`, and `base` must be `theme`:
/// - the TOML data, with `theme.base` set aside from both, is equal (so no key, value, section or array
///   moved, was lost or appeared);
/// - `new` validates, with `[theme] base` the chosen one (a theme by name, or `"system"`);
/// - every other field of the validated document is equal.
///
/// The validated `[theme]` colors are *not* compared as such: the guard keeps or takes back a color by the
/// chosen theme's minimums, so they can differ between two themes with no edit to them. The raw data
/// comparison holds that part.
/// A file absent before compares against the empty document.
pub(super) fn check_edit(
    old: &str,
    new: &str,
    choice: impl Into<ThemeChoice>,
) -> Result<(), ThemeBaseRefusal> {
    let choice = choice.into();
    // Step 6: the net.
    let unsafe_edit = || ThemeBaseRefusal::EditNotSafe;
    let old_document = parse_and_validate(old).map_err(|_| unsafe_edit())?.document;
    let new_document = parse_and_validate(new).map_err(|_| unsafe_edit())?.document;
    // The choice is what the file now says; a theme by name is also what is in force, and `"system"` is
    // resolved by the caller (here, dark, the same for both documents).
    if new_document.theme.choice != choice
        || matches!(choice, ThemeChoice::Fixed(theme) if new_document.theme.base != theme)
    {
        return Err(unsafe_edit());
    }
    let (mut old_raw, mut new_raw): (toml::Table, toml::Table) = (
        old.parse().map_err(|_| unsafe_edit())?,
        new.parse().map_err(|_| unsafe_edit())?,
    );
    for raw in [&mut old_raw, &mut new_raw] {
        set_base_aside(raw);
    }
    if old_raw != new_raw {
        return Err(unsafe_edit());
    }
    let (mut old_rest, mut new_rest) = (old_document, new_document);
    old_rest.theme = Default::default();
    new_rest.theme = Default::default();
    if old_rest != new_rest {
        return Err(unsafe_edit());
    }
    Ok(())
}

/// Removes `[theme] base` from parsed data, and an emptied `[theme]` with it, so "no section" and "a
/// section holding only `base`" compare equal.
fn set_base_aside(raw: &mut toml::Table) {
    if let Some(toml::Value::Table(theme)) = raw.get_mut("theme") {
        theme.remove("base");
        if theme.is_empty() {
            raw.remove("theme");
        }
    }
}

/// The points at which [`write_whole`] can be made to fail, so a test can make it fail *partway*.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum WriteStage {
    /// Half of the bytes are in the new file.
    AfterPartialWrite,
    /// The new file is complete and synced; the rename has not happened.
    BeforeRename,
}

/// **Step 7: whole or not at all.**
/// - a missing configuration directory is created, mode `0700` on Unix;
/// - the bytes go to **a new file in the same directory**, created exclusively (never over an existing
///   name), synced, given the old file's permissions if there was one;
/// - it is **renamed over the target**, which replaces the name and does not follow a link at it
///   (step 1 has refused a link anyway), and the directory is synced on Unix;
/// - **on any failure the new file is removed**, and the old file is exactly as it was.
///
/// `hook` is called at each [`WriteStage`] and may fail it: production passes a no-op.
pub(super) fn write_whole(
    target: &Path,
    bytes: &[u8],
    hook: &mut dyn FnMut(WriteStage) -> io::Result<()>,
) -> io::Result<()> {
    let directory = target
        .parent()
        .ok_or_else(|| io::Error::other("no parent directory"))?;
    if !directory.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder.create(directory)?;
    }
    let old_permissions = fs::metadata(target)
        .ok()
        .map(|metadata| metadata.permissions());

    let temporary = temporary_sibling(directory);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let outcome = (|| -> io::Result<()> {
        let (first, rest) = bytes.split_at(bytes.len() / 2);
        file.write_all(first)?;
        hook(WriteStage::AfterPartialWrite)?;
        file.write_all(rest)?;
        if let Some(permissions) = old_permissions {
            fs::set_permissions(&temporary, permissions)?;
        }
        file.sync_all()?;
        hook(WriteStage::BeforeRename)?;
        fs::rename(&temporary, target)
    })();
    drop(file);
    if outcome.is_err() {
        // Best effort, and the only cleanup there is: the old file was never touched.
        let _ = fs::remove_file(&temporary);
        return outcome;
    }
    // The rename is done and the new content is the file. Flushing the directory entry is best effort:
    // a failure here cannot be undone and must not be reported as "not written".
    #[cfg(unix)]
    if let Ok(handle) = fs::File::open(directory) {
        let _ = handle.sync_all();
    }
    Ok(())
}

/// A name no other file has: this process, and the clock.
fn temporary_sibling(directory: &Path) -> PathBuf {
    let nanoseconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    directory.join(format!(
        ".config.toml.tekstide-{}-{nanoseconds}.tmp",
        std::process::id()
    ))
}
