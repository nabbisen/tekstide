use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::audit::AuditReference;
use crate::config::ConfigurationDocument;
use crate::config::builtin_theme::BuiltInTheme;
use crate::config::model::{
    AgentSettings, ConfiguredAiCliAdapter, ConfiguredAiCliProfile, FallbackReason,
    KeybindingSettings, ResourceSettings, SettingFallback,
};
use crate::config::sensitive::{self, SecuritySensitiveField};
use crate::config::system_theme::ThemeChoice;

/// RFC-023 PR-023-C: a bounded, content-free diagnostic. `message` is
/// `&'static str` -- a compile-time-fixed string, never `String` --
/// specifically so there is no code path by which a runtime value from
/// the file (a raw setting, a rejected value, a secret-shaped string)
/// could ever flow into it. The same "inert by construction" shape
/// response 266 used for `RestrictedDefaultTrust`, applied to a
/// different property: not "cannot express a dangerous value" but
/// "cannot leak file content," because the type simply has no
/// constructor that accepts one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigDiagnostic {
    /// The resolved configuration file's own path -- not file
    /// *contents*, just the well-known location RFC-023 §Format and
    /// Location already resolves. `None` from [`parse_and_validate`]
    /// itself, which validates source text with no path of its own;
    /// [`ConfigStore`] fills this in (via `ConfigDiagnostic::with_path`)
    /// on every diagnostic it returns, since it is the one thing in
    /// this module that actually knows a path.
    pub path: Option<PathBuf>,
    /// `"section.field"`, or a fixed sentinel (`"<toml>"`, `"<file>"`)
    /// for a failure that precedes knowing which key was responsible.
    pub key: String,
    /// A byte-offset span into the source, when the underlying parser
    /// provides one (TOML syntax errors only) -- never source text.
    pub location: Option<String>,
    pub message: &'static str,
}

impl ConfigDiagnostic {
    fn with_path(mut self, path: &Path) -> Self {
        self.path = Some(path.to_path_buf());
        self
    }
}

/// Response 268: a *known* `key` (`"core.recent_projects_limit"`, and
/// so on) is a fixed literal this module wrote, already bounded by
/// being source code. An **unknown** key -- the TOML table key a warn
/// or error path names -- is whatever the file said, unfiltered. RFC-023
/// requires "a bounded diagnostic," and workspace configuration is
/// untrusted by this RFC's own design: a cloned repository's
/// `.tekstide/config.toml` can carry a key of arbitrary length or one
/// containing a bidi override, control characters, or other text shaped
/// to mislead. `AuditReference::new()` bounds its own untrusted segment
/// the same way -- capped length -- and this reuses that number rather
/// than inventing a second one.
///
/// Response 269: length is bounded here; **character shape is bounded
/// by [`crate::text_safety::escape_untrusted_chars`]**, not a second,
/// ad-hoc character filter. An earlier draft replaced every non-ASCII
/// character with `?`, which is a second escaping primitive next to the
/// one this project already reviewed, and a lossy one: it destroyed
/// legitimate non-Latin text along with the hostile characters, so a
/// Polish `ł`/`ą` or a profile named in Japanese or Cyrillic became an
/// unreadable row of `?`, defeating the diagnostic for exactly the
/// users the i18n work exists to serve. `escape_untrusted_chars` turns
/// only control and bidi-override characters into a visible `<U+XXXX>`
/// marker and passes every other character through unchanged. Truncate
/// first, escape second -- escaping expands (a marker is several
/// characters), so truncating the *raw* input to the cap keeps the
/// escaped result bounded without ever risking cutting a `<U+XXXX>`
/// marker in half.
const MAX_UNTRUSTED_KEY_SEGMENT_CHARS: usize = 128;

pub(super) fn bound_key_segment(raw: &str) -> String {
    let truncated_raw: String = raw.chars().take(MAX_UNTRUSTED_KEY_SEGMENT_CHARS).collect();
    let was_truncated = raw.chars().count() > MAX_UNTRUSTED_KEY_SEGMENT_CHARS;
    let mut bounded = crate::text_safety::escape_untrusted_chars(&truncated_raw);
    if was_truncated {
        bounded.push('\u{2026}');
    }
    bounded
}

/// An unrecognized key: not fatal, per RFC-023's own rule ("unknown
/// keys warn; they do not fail") -- forward compatibility for a file
/// users hand-edit matters more than strictness here.
///
/// **RFC-045 D3' narrowed what reaches this type, and the distinction is
/// the point.** A key this parser has never heard of -- a typo, or a key
/// from a newer Tekstide -- still warns. A key RFC-023 really did define
/// and this build has no consumer for is a [`ConfigDiagnostic`] instead:
/// the user wrote something the schema documents, and telling them
/// "unknown key" would be false while telling them nothing at all is the
/// failure §1 of the risk document names. See `WITHDRAWN_KEYS`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfigWarning {
    pub key: String,
}

/// RFC-045 D3': the withdrawn keys **of the two sections that still
/// exist**. Each is refused by name rather than warned (it is real
/// schema, not a typo) and rather than parsed into a field nothing reads
/// (§1: *a key that does nothing is a lie the user reads*).
///
/// `(section, field)`. Only `agent` and `resources` appear, and the
/// reason is worth stating: a section that survives has live keys, so
/// this table is what separates a withdrawn key (refuse) from one this
/// build has never heard of (warn). The six sections that lost *every*
/// key -- `core`, `ui`, `keybindings`, `terminal`, `projects`,
/// `security` -- need no rows, because nothing in them is accepted at
/// all: [`refuse_withdrawn_free_form_section`] refuses every key they
/// contain, known or not. Listing them here as well would be data no
/// behaviour depends on, which a test cannot hold to account.
///
/// **Adding a consumer removes its row from this table in the same
/// change** -- RFC-036 D2's named-consumer rule. Do not remove a row to
/// make a file load.
const WITHDRAWN_KEYS: &[(&str, &str)] = &[
    ("agent", "max_concurrent_global"),
    ("agent", "max_concurrent_per_project"),
    ("agent", "default_environment_policy"),
    ("agent", "capture_changed_files"),
    ("resources", "max_terminal_output_mb_per_session"),
    ("resources", "max_agent_transcript_mb_per_run"),
    ("resources", "max_file_watch_events_per_batch"),
];

/// Keys refused for a reason that is **not** "no consumer yet," and
/// whose message must therefore not say so. All three sit in sections
/// that are otherwise entirely withdrawn, so
/// [`refuse_withdrawn_free_form_section`] would already refuse them --
/// what this table changes is *what the diagnostic says*, which is the
/// whole of the difference between a refusal a user can wait out and one
/// they cannot.
///
/// RFC-023 made each of these unrepresentable in memory -- a field type
/// with exactly one value -- after response 266/270 found that each would
/// bypass a deliberate per-use act another RFC requires
/// (`default_trust` bypasses RFC-032's trust grant; the other two bypass
/// confirmations that are unconditional in the real pipelines today).
/// D3' withdraws the *fields*, which removes the type-level guarantee
/// along with the field it guarded, leaving this refusal as the whole of
/// the protection. **It must keep saying why.** Telling a user that
/// `default_trust = "trusted"` "has no effect yet" would promise a
/// future version in which configuration grants workspace trust, which is
/// the opposite of a settled decision -- §1's own failure shape, pointed
/// at the reader of a security setting.
const PERMANENTLY_REFUSED_KEYS: &[(&str, &str, &str)] = &[
    (
        "projects",
        "default_trust",
        "configuration cannot grant workspace trust, at any value -- a project is trusted by a \
         deliberate per-project act; see RFC-032",
    ),
    (
        "terminal",
        "multiline_paste_protection",
        "configuration cannot disable this protection -- every multiline paste is confirmed in \
         the terminal itself; see RFC-018",
    ),
    (
        "security",
        "require_approval_for_adapter_destructive_commands",
        "configuration cannot disable this protection -- a destructive adapter command is \
         approved per command, in the moment; see RFC-021",
    ),
];

/// The message every ordinary withdrawn key carries. Deliberately says
/// **"no effect yet"** and names the return condition: the key is not
/// wrong, it is early, and it comes back with the code that reads it.
/// **RFC-054 PR-054-B.** `[ui]` was RFC-023's home for `theme` and `font_size`,
/// and stays withdrawn: the settings it named now live in `[theme]` and
/// `[font]`. "No effect yet, returns with the feature" would be false about a
/// key whose feature has shipped under another name, so `[ui]` says where they
/// went.
const UI_MOVED_MESSAGE: &str = "this section is not read -- colors are set in [theme], and the font family and sizes in [font]";

const NO_CONSUMER_MESSAGE: &str = "this key has no consumer in this build, so it would have no effect yet -- it returns to the \
     file in the same change as the feature that reads it";

fn permanently_refused_key_message(section: &str, field: &str) -> Option<&'static str> {
    PERMANENTLY_REFUSED_KEYS
        .iter()
        .find(|(refused_section, refused_field, _)| {
            *refused_section == section && *refused_field == field
        })
        .map(|(_, _, message)| *message)
}

fn is_withdrawn_key(section: &str, field: &str) -> bool {
    WITHDRAWN_KEYS
        .iter()
        .any(|(withdrawn_section, withdrawn_field)| {
            *withdrawn_section == section && *withdrawn_field == field
        })
}

/// Refuses any withdrawn key present in `table`, before the section's
/// own surviving keys are read. Called first in every section extractor
/// so a file mixing a live key with a withdrawn one is refused whole --
/// there is no order of keys in which half a section applies.
///
/// Only one diagnostic can be returned, so when a section carries both
/// kinds, **the permanent refusal is reported in preference to the
/// "no effect yet" one** -- deliberately, rather than by whichever key
/// happens to sort first. A user who asked for something this product
/// will never grant should read that, not a sentence about a different
/// key that is merely early.
fn refuse_withdrawn_keys(table: &toml::Table, section: &str) -> Result<(), ConfigDiagnostic> {
    let refuse = |field: &str, message: &'static str| ConfigDiagnostic {
        path: None,
        key: format!("{section}.{field}"),
        location: None,
        message,
    };
    for field in table.keys() {
        if let Some(message) = permanently_refused_key_message(section, field) {
            return Err(refuse(field, message));
        }
    }
    for field in table.keys() {
        if is_withdrawn_key(section, field) {
            return Err(refuse(field, NO_CONSUMER_MESSAGE));
        }
    }
    Ok(())
}

/// A section whose every key is withdrawn, including the free-form
/// `[keybindings]` map and the sections `ConfigurationDocument` no longer
/// models at all. An **empty** section header configures nothing and
/// says nothing false, so it passes: §1 is about a key that does
/// nothing, and there is no key here.
fn refuse_withdrawn_free_form_section(
    root: &mut toml::Table,
    section: &str,
) -> Result<(), ConfigDiagnostic> {
    let Some(table) = section_table(root, section)? else {
        return Ok(());
    };
    refuse_withdrawn_keys(&table, section)?;
    match table.keys().next() {
        None => Ok(()),
        Some(field) => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{}", bound_key_segment(field)),
            location: None,
            message: if section == "ui" {
                UI_MOVED_MESSAGE
            } else {
                NO_CONSUMER_MESSAGE
            },
        }),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigLoadOutcome {
    pub document: ConfigurationDocument,
    pub warnings: Vec<ConfigWarning>,
    /// RFC-054 D4: settings whose value was not used, one per setting. The
    /// rest of the file applied.
    pub fallbacks: Vec<SettingFallback>,
}

/// The atomic pipeline's middle three stages -- parse, validate whole
/// document, construct -- as one pure function. No stage mutates
/// anything outside its own locals, so "no partial application" is
/// structural: either every section validates and a complete
/// [`ConfigurationDocument`] comes back, or the first problem found
/// aborts the whole call and nothing is returned at all. There is no
/// value this function can hand back that represents "half-applied."
///
/// **RFC-045 D3': this function accepts exactly the keys with a
/// consumer.** Four, plus `[agent.profile.<id>]`'s `display_name`,
/// `command`, and (RFC-060 D1/D2) `adapter`. Everything else RFC-023's
/// schema defined is refused by name -- see `WITHDRAWN_KEYS` for why
/// that is a refusal and not a warning, and `PERMANENTLY_REFUSED_KEYS`
/// for the three whose refusal is not waiting on anything.
pub fn parse_and_validate(source: &str) -> Result<ConfigLoadOutcome, ConfigDiagnostic> {
    parse_and_validate_resolving(source, super::BuiltInTheme::Dark)
}

/// [`parse_and_validate`] with `[theme] base = "system"` resolved to `system_theme` (RFC-083 T4): the
/// caller knows what the system said, and the parser only needs the theme it came to. A file that does
/// not say `"system"` is not affected. [`parse_and_validate`] is this with dark, the state before the
/// system has answered.
pub(super) fn parse_and_validate_resolving(
    source: &str,
    system_theme: super::BuiltInTheme,
) -> Result<ConfigLoadOutcome, ConfigDiagnostic> {
    let mut root: toml::Table =
        source
            .parse()
            .map_err(|error: toml::de::Error| ConfigDiagnostic {
                path: None,
                key: "<toml>".to_owned(),
                location: error
                    .span()
                    .map(|span| format!("byte {}..{}", span.start, span.end)),
                message: "malformed TOML syntax",
            })?;

    let mut warnings = Vec::new();

    // RFC-045 D3': the six sections with nothing left in them are
    // refused before the two that survive are read. Only one diagnostic
    // is ever returned, so which problem a user is shown first is this
    // order, not the order they wrote their file in -- a fixed order is
    // the point (the same two documents always produce the same
    // diagnostic), but it is not "the first mistake in the file," and a
    // caller must not describe it as one.
    refuse_withdrawn_free_form_section(&mut root, "core")?;
    refuse_withdrawn_free_form_section(&mut root, "ui")?;
    let mut fallbacks = Vec::new();
    let terminal = extract_terminal(&mut root, &mut fallbacks)?;
    refuse_withdrawn_free_form_section(&mut root, "projects")?;
    refuse_withdrawn_free_form_section(&mut root, "security")?;

    let document = ConfigurationDocument {
        terminal,
        explorer: extract_explorer(&mut root, &mut warnings, &mut fallbacks)?,
        recovery: extract_recovery(&mut root, &mut warnings, &mut fallbacks)?,
        agent: extract_agent(&mut root, &mut warnings)?,
        resources: extract_resources(&mut root, &mut warnings)?,
        mimlys: super::mimlys::extract_mimlys(&mut root)?,
        keybindings: extract_keybindings(&mut root, &mut warnings, &mut fallbacks)?,
        theme: super::appearance::extract_theme(
            &mut root,
            &mut warnings,
            &mut fallbacks,
            system_theme,
        )?,
        font: super::appearance::extract_font(&mut root, &mut warnings, &mut fallbacks)?,
    };

    validate_default_profile(&document)?;

    for key in root.keys() {
        warnings.push(ConfigWarning {
            key: bound_key_segment(key),
        });
    }

    Ok(ConfigLoadOutcome {
        document,
        warnings,
        fallbacks,
    })
}

/// RFC-045 D8: `default_profile` naming an id the file does not define
/// is a diagnostic, not a silent fallback to the built-in profile. A
/// user who misspells their own profile's id would otherwise get
/// `default_for_host()` and no indication that the profile they
/// configured is not the one that launched.
fn validate_default_profile(document: &ConfigurationDocument) -> Result<(), ConfigDiagnostic> {
    let Some(default_profile) = &document.agent.default_profile else {
        return Ok(());
    };
    if document.agent.profiles.contains_key(default_profile) {
        return Ok(());
    }
    Err(ConfigDiagnostic {
        path: None,
        key: "agent.default_profile".to_owned(),
        location: None,
        message: "names a profile this file does not define",
    })
}

pub(super) fn section_table(
    root: &mut toml::Table,
    section: &str,
) -> Result<Option<toml::Table>, ConfigDiagnostic> {
    match root.remove(section) {
        None => Ok(None),
        Some(toml::Value::Table(table)) => Ok(Some(table)),
        Some(_) => Err(ConfigDiagnostic {
            path: None,
            key: section.to_owned(),
            location: None,
            message: "expected a table",
        }),
    }
}

pub(super) fn warn_unconsumed(
    table: toml::Table,
    section: &str,
    warnings: &mut Vec<ConfigWarning>,
) {
    for key in table.keys() {
        warnings.push(ConfigWarning {
            key: format!("{section}.{}", bound_key_segment(key)),
        });
    }
}

fn take_u32(
    table: &mut toml::Table,
    section: &str,
    field: &str,
    default: u32,
) -> Result<u32, ConfigDiagnostic> {
    match table.remove(field) {
        None => Ok(default),
        Some(toml::Value::Integer(value)) => u32::try_from(value).map_err(|_| ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "expected an integer between 0 and 4294967295",
        }),
        Some(_) => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "expected an integer",
        }),
    }
}

/// RFC-049 PR-049-C: `transcript_retention_days` is a `u32` like any other,
/// **except that `0` is refused**.
///
/// The value had two opposite meanings in one product. `TranscriptRetentionLimits::is_bounded`
/// reads `max_age_days == 0` as *unbounded*, so expiry would enforce **nothing**; response 378
/// had called the same value the tightest possible *reduce*, and RFC-045's sensitive-change
/// machinery still treats lowering it as a tightening. PR-049-A resolved the conflict toward
/// keeping — §1 of `what-deleting-a-transcript-must-not-do.md`, since the other reading deletes
/// every transcript immediately — and that resolution is correct but leaves a value the file
/// accepts and the product ignores, which is RFC-045 D3′'s own failure one level down.
///
/// So the parser refuses it, and **names the control that expresses what the user meant**: a
/// project's transcript capture can be declined, which keeps no transcripts at all. A refusal
/// here costs a user one startup with a diagnostic; silently ignoring the value costs them the
/// retention they believed they had configured.
fn take_retention_days(
    table: &mut toml::Table,
    defaults: &AgentSettings,
) -> Result<u32, ConfigDiagnostic> {
    let days = take_u32(
        table,
        "agent",
        "transcript_retention_days",
        defaults.transcript_retention_days,
    )?;
    if days == 0 {
        return Err(ConfigDiagnostic {
            path: None,
            key: "agent.transcript_retention_days".to_owned(),
            location: None,
            message: "0 is not a retention period; to keep no transcripts, decline transcript \
                      capture for the project in Trust Settings",
        });
    }
    Ok(days)
}

fn take_string(
    table: &mut toml::Table,
    section: &str,
    field: &str,
    default: &str,
) -> Result<String, ConfigDiagnostic> {
    match table.remove(field) {
        None => Ok(default.to_owned()),
        Some(toml::Value::String(value)) => Ok(value),
        Some(_) => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "expected a string",
        }),
    }
}

fn require_string(
    table: &mut toml::Table,
    section: &str,
    field: &str,
) -> Result<String, ConfigDiagnostic> {
    match table.remove(field) {
        Some(toml::Value::String(value)) => Ok(value),
        Some(_) => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "expected a string",
        }),
        None => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "this key is required",
        }),
    }
}

fn take_bool(
    table: &mut toml::Table,
    section: &str,
    field: &str,
    default: bool,
) -> Result<bool, ConfigDiagnostic> {
    match table.remove(field) {
        None => Ok(default),
        Some(toml::Value::Boolean(value)) => Ok(value),
        Some(_) => Err(ConfigDiagnostic {
            path: None,
            key: format!("{section}.{field}"),
            location: None,
            message: "expected a boolean",
        }),
    }
}

fn extract_agent(
    root: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
) -> Result<AgentSettings, ConfigDiagnostic> {
    let defaults = AgentSettings::default();
    let Some(mut table) = section_table(root, "agent")? else {
        return Ok(defaults);
    };
    refuse_withdrawn_keys(&table, "agent")?;
    let profiles = extract_agent_profiles(&mut table, warnings)?;
    let settings = AgentSettings {
        default_profile: match table.remove("default_profile") {
            None => None,
            Some(toml::Value::String(value)) => Some(value),
            Some(_) => {
                return Err(ConfigDiagnostic {
                    path: None,
                    key: "agent.default_profile".to_owned(),
                    location: None,
                    message: "expected a string",
                });
            }
        },
        transcript_retention_days: take_retention_days(&mut table, &defaults)?,
        profiles,
    };
    warn_unconsumed(table, "agent", warnings);
    Ok(settings)
}

fn extract_agent_profiles(
    table: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
) -> Result<BTreeMap<String, ConfiguredAiCliProfile>, ConfigDiagnostic> {
    let Some(value) = table.remove("profile") else {
        return Ok(BTreeMap::new());
    };
    let toml::Value::Table(profiles_table) = value else {
        return Err(ConfigDiagnostic {
            path: None,
            key: "agent.profile".to_owned(),
            location: None,
            message: "expected a table",
        });
    };

    let mut profiles = BTreeMap::new();
    for (name, value) in profiles_table {
        // `section` is used only to build diagnostic/warning `key` text
        // below, so it is built from the bounded segment; `name` itself
        // stays unbounded for the real profile identity (the map key,
        // and `display_name`'s default) -- bounding it too would corrupt
        // data PR-023-E still has to validate on its own terms.
        let bounded_name = bound_key_segment(&name);
        let toml::Value::Table(mut profile_table) = value else {
            return Err(ConfigDiagnostic {
                path: None,
                key: format!("agent.profile.{bounded_name}"),
                location: None,
                message: "expected a table",
            });
        };
        let section = format!("agent.profile.{bounded_name}");

        // RFC-045 D2: the id is validated **by calling
        // `AuditReference::new`**, never by a character class copied
        // from it. RFC-046's `plan_is_auditable` routes a launch whose
        // profile id this function rejects to the *unaudited* fallback
        // rather than crashing -- correct for a launch path, and the
        // wrong outcome for a definition: a user who writes
        // `[agent.profile."my tool"]` would get an executable every
        // launch of which is silently unrecorded. If the two checks ever
        // disagreed, this one would be wrong in the direction of
        // accepting something the trail will not hold, so there is only
        // one check.
        if AuditReference::new(name.as_str()).is_none() {
            return Err(ConfigDiagnostic {
                path: None,
                key: section,
                location: None,
                message: "profile ids must be recordable in the audit trail: 1 to 128 characters \
                          from A-Z, a-z, 0-9, and -_.: only",
            });
        }

        refuse_withdrawn_profile_keys(&profile_table, &section)?;
        let display_name = take_string(&mut profile_table, &section, "display_name", &name)?;
        let command = require_string(&mut profile_table, &section, "command")?;
        // RFC-060 D1/D2: the one key that decides `ConfiguredAiCliAdapter`
        // -- `Managed` and "an adapter was declared" are the same fact,
        // so there is exactly one boolean to read here, not a second key
        // that could disagree with it.
        let adapter = if take_bool(&mut profile_table, &section, "adapter", false)? {
            ConfiguredAiCliAdapter::Managed
        } else {
            ConfiguredAiCliAdapter::None
        };

        warn_unconsumed(profile_table, &section, warnings);

        profiles.insert(
            name,
            ConfiguredAiCliProfile {
                display_name,
                command,
                adapter,
            },
        );
    }
    Ok(profiles)
}

/// RFC-045 D3' inside a `[agent.profile.<id>]` table. `args` is §1's own
/// opening example -- the key RFC-023 parsed, `to_ai_cli_profile`
/// dropped, and nothing reported. `environment_policy` is the same
/// shape. Each returns with the field on `AiCliProfile` that would carry
/// it (an argv template is an RFC-010 amendment, reserved).
///
/// **`adapter` is no longer withdrawn.** RFC-045 D3' refused it because
/// RFC-023 parsed it into an unconsumed, freestanding string. RFC-060
/// D1/D2 reintroduces it as a real boolean with a real consumer
/// (`extract_agent_profiles`, just above) -- a different key in shape,
/// not a reinstatement of the old one.
///
/// Not in [`WITHDRAWN_KEYS`] because a profile's section name contains
/// the user's own profile id, so these two cannot be matched by a fixed
/// `(section, field)` pair.
const WITHDRAWN_PROFILE_KEYS: &[&str] = &["args", "environment_policy"];

fn refuse_withdrawn_profile_keys(
    profile_table: &toml::Table,
    section: &str,
) -> Result<(), ConfigDiagnostic> {
    for field in profile_table.keys() {
        if WITHDRAWN_PROFILE_KEYS.contains(&field.as_str()) {
            return Err(ConfigDiagnostic {
                path: None,
                key: format!("{section}.{field}"),
                location: None,
                message: NO_CONSUMER_MESSAGE,
            });
        }
    }
    Ok(())
}

/// RFC-045 D6. **Absent and zero are different answers, so this cannot
/// be `take_u32` with a default**: absent means *unlimited*, matching
/// `ProjectResourceLimits`' own `Option<u32>`, while `0` is refused --
/// a limit of zero refuses every launch, and a file that quietly turned
/// the launch button off would be indistinguishable from one that never
/// set a limit at all. Far more likely a typo than an intent.
fn take_agent_run_limit(table: &mut toml::Table) -> Result<Option<u32>, ConfigDiagnostic> {
    let limit = match table.remove("agent_run_limit") {
        None => return Ok(None),
        Some(toml::Value::Integer(value)) => {
            u32::try_from(value).map_err(|_| ConfigDiagnostic {
                path: None,
                key: "resources.agent_run_limit".to_owned(),
                location: None,
                message: "expected an integer between 1 and 4294967295",
            })?
        }
        Some(_) => {
            return Err(ConfigDiagnostic {
                path: None,
                key: "resources.agent_run_limit".to_owned(),
                location: None,
                message: "expected an integer",
            });
        }
    };
    if limit == 0 {
        return Err(ConfigDiagnostic {
            path: None,
            key: "resources.agent_run_limit".to_owned(),
            location: None,
            message: "a limit of zero would refuse every agent run -- omit the key entirely for \
                      no limit",
        });
    }
    Ok(Some(limit))
}

/// **RFC-055 PR-055-C.** `[explorer]`: `show_ignored`. An unknown key warns,
/// like every live section's.
fn extract_explorer(
    root: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
    fallbacks: &mut Vec<SettingFallback>,
) -> Result<super::explorer::ExplorerSettings, ConfigDiagnostic> {
    let Some(mut table) = section_table(root, "explorer")? else {
        return Ok(super::explorer::ExplorerSettings::default());
    };
    let settings = super::explorer::take_show_ignored(&mut table, fallbacks);
    warn_unconsumed(table, "explorer", warnings);
    Ok(settings)
}

/// **RFC-027 D15.** `[recovery]`: `persist_unsaved_buffers`. The same shape
/// `extract_explorer` already uses; an unknown key warns.
fn extract_recovery(
    root: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
    fallbacks: &mut Vec<SettingFallback>,
) -> Result<super::recovery::RecoverySettings, ConfigDiagnostic> {
    let Some(mut table) = section_table(root, "recovery")? else {
        return Ok(super::recovery::RecoverySettings::default());
    };
    let settings = super::recovery::take_persist_unsaved_buffers(&mut table, fallbacks);
    warn_unconsumed(table, "recovery", warnings);
    Ok(settings)
}

/// **RFC-054 PR-054-C.** `[terminal]`. `scrollback_lines` is read; every other key
/// in the section stays exactly what it was -- refused whole-file, the
/// permanently-refused `multiline_paste_protection` first and with its own
/// reason -- because nothing else in `[terminal]` has a consumer, and D1 makes
/// scrollback the only thing that becomes settable here.
fn extract_terminal(
    root: &mut toml::Table,
    fallbacks: &mut Vec<SettingFallback>,
) -> Result<super::terminal::TerminalSettings, ConfigDiagnostic> {
    let Some(mut table) = section_table(root, "terminal")? else {
        return Ok(super::terminal::TerminalSettings::default());
    };
    refuse_withdrawn_keys(&table, "terminal")?;
    let settings = super::terminal::take_scrollback(&mut table, fallbacks);
    match table.keys().next() {
        None => Ok(settings),
        Some(field) => Err(ConfigDiagnostic {
            path: None,
            key: format!("terminal.{}", bound_key_segment(field)),
            location: None,
            message: NO_CONSUMER_MESSAGE,
        }),
    }
}

/// **RFC-054 PR-054-A.** `[keybindings]`: one `action_name = "Chord"` entry per
/// rebind, spelled the way the Help modal prints it.
///
/// **A bad entry falls back on its own** (D4) -- the file's other settings and
/// the other rebinds still apply -- which is the opposite of a bad `[agent]`
/// key, and deliberately so: refusing the whole file for one mistyped chord
/// would throw away a profile the user defined. What is refused, and why:
///
/// * a value that is not a string, or a chord that does not parse
///   ([`FallbackReason::NotAString`], [`FallbackReason::BadChord`]);
/// * an action that is `Reserved` or dead, a `Reserved` chord, or a collision --
///   decided by [`crate::navigation::KeybindingPolicy::with_overrides`], the one
///   place that knows the rules, so this parse and a live reload cannot differ.
///
/// An **unknown action name is a warning**, not a fallback: it is the file
/// naming something this build has never heard of (a typo, or a newer
/// Tekstide), the same forward-compatibility rule every other section follows,
/// and its name is user text, so it goes through `bound_key_segment`.
fn extract_keybindings(
    root: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
    fallbacks: &mut Vec<SettingFallback>,
) -> Result<KeybindingSettings, ConfigDiagnostic> {
    use crate::navigation::{KeybindingPolicy, NavigationAction, RefusalReason};

    let Some(table) = section_table(root, "keybindings")? else {
        return Ok(KeybindingSettings::default());
    };

    let mut wanted = Vec::new();
    for (name, value) in table {
        let Some(action) = NavigationAction::from_config_name(&name) else {
            warnings.push(ConfigWarning {
                key: format!("keybindings.{}", bound_key_segment(&name)),
            });
            continue;
        };
        let setting = format!("keybindings.{}", action.config_name());
        let toml::Value::String(spelling) = value else {
            fallbacks.push(SettingFallback {
                theme: None,
                setting,
                reason: FallbackReason::NotAString,
            });
            continue;
        };
        match crate::navigation::Chord::parse(&spelling) {
            Ok(chord) => wanted.push((action, chord)),
            Err(error) => fallbacks.push(SettingFallback {
                theme: None,
                setting,
                reason: FallbackReason::BadChord(error),
            }),
        }
    }

    let resolution = KeybindingPolicy::linux_mvp().with_overrides(&wanted);
    for refusal in &resolution.refusals {
        fallbacks.push(SettingFallback {
            theme: None,
            setting: format!("keybindings.{}", refusal.action.config_name()),
            reason: match refusal.reason {
                RefusalReason::NotRebindable(status) => FallbackReason::NotRebindable(status),
                RefusalReason::ReservedChord { held_by } => {
                    FallbackReason::ReservedChord { held_by }
                }
                RefusalReason::Collision { with } => FallbackReason::Collision { with },
            },
        });
    }
    let overrides = wanted
        .into_iter()
        .filter(|(action, _)| {
            !resolution
                .refusals
                .iter()
                .any(|refusal| refusal.action == *action)
        })
        .collect();
    Ok(KeybindingSettings { overrides })
}

fn extract_resources(
    root: &mut toml::Table,
    warnings: &mut Vec<ConfigWarning>,
) -> Result<ResourceSettings, ConfigDiagnostic> {
    let defaults = ResourceSettings::default();
    let Some(mut table) = section_table(root, "resources")? else {
        return Ok(defaults);
    };
    refuse_withdrawn_keys(&table, "resources")?;
    let settings = ResourceSettings {
        agent_run_limit: take_agent_run_limit(&mut table)?,
    };
    warn_unconsumed(table, "resources", warnings);
    Ok(settings)
}

/// What a load produced, beyond the document itself: warnings (always
/// non-fatal) and, when the file existed but did not parse or validate,
/// the diagnostic that explains why compiled defaults were used
/// instead.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigLoadReport {
    pub warnings: Vec<ConfigWarning>,
    /// RFC-054 D4: settings that fell back, with the reason. Empty when the
    /// file was refused whole (`diagnostic`) or absent.
    pub fallbacks: Vec<SettingFallback>,
    pub diagnostic: Option<ConfigDiagnostic>,
}

/// PR-023-D: what a successful `reload` produced. `pending_security_sensitive_changes`
/// names every security-sensitive field the new file asked to change --
/// none of them took effect; `ConfigStore::current()` still reflects
/// their old values. Actually confirming and applying one is not built
/// yet (no confirmation surface exists to drive it -- M12 UI work, per
/// this RFC's own Non-Goals); this type exists so the *fact* that a
/// change is pending is observable and testable now, rather than
/// silently dropped on the floor with nothing to show it was ever
/// requested.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigReloadOutcome {
    pub warnings: Vec<ConfigWarning>,
    pub fallbacks: Vec<SettingFallback>,
    pub pending_security_sensitive_changes: Vec<SecuritySensitiveField>,
    /// RFC-045 PR-045-C: the freshly parsed document, **including the
    /// sensitive values that were held back**. `ConfigStore::current()`
    /// does not have them; this is the only place they exist, and
    /// [`ConfigStore::apply_security_sensitive_field`] is what releases
    /// one once its own deliberate act has happened.
    ///
    /// Carried on the outcome rather than retained inside the store so
    /// that "which parse is this value from" stays a visible property of
    /// the caller's own code — a retained candidate would go stale on
    /// the next reload with nothing in the type system to say so.
    pub candidate: ConfigurationDocument,
}

/// RFC-023 PR-023-C: the stateful holder `reload` (this slice) and the
/// M13 file watcher (deferred) both call through. `current` is mutated
/// in exactly one place across this whole type (`reload`'s last line),
/// only after `parse_and_validate` has already returned a complete,
/// valid [`ConfigurationDocument`] -- so "no partial application" is
/// not merely tested, it is the only code path that can run.
#[derive(Clone, Debug)]
pub struct ConfigStore {
    config_file: PathBuf,
    current: ConfigurationDocument,
    /// **RFC-083 T3.** What `current` came from, kept so a write to the file can tell whether the file
    /// is still what the settings in force were read from. It changes exactly where `current` does:
    /// at load, and at a reload that succeeds. A reload that fails leaves it as it was.
    baseline: SourceBaseline,
    /// **RFC-083 T4.** The theme `[theme] base = "system"` resolves to: what the system's answer came to
    /// (dark or light, never high contrast). Dark until the system has answered. The store does not
    /// ask the system; the shell tells it ([`Self::set_system_theme`]).
    system_theme: BuiltInTheme,
}

/// What a [`ConfigStore`]'s `current` came from (RFC-083 T3): one of three things.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum SourceBaseline {
    /// The bytes it read.
    Bytes(String),
    /// No file: it was absent at load, or at a reload that succeeded.
    NoFile,
    /// **Not from the file:** the file was unreadable or invalid at startup, and the defaults are in
    /// force. It matches no file, so nothing is ever written over it until a reload has read it.
    NotFromFile,
}

impl ConfigStore {
    /// Initial load. A missing file and an invalid file both start
    /// Tekstide normally with compiled defaults -- RFC-023 §Format and
    /// Location's "a missing configuration file is not an error"
    /// applies identically to an unreadable or invalid one: refusing to
    /// start would turn a typo into a denial of service. The two cases
    /// are distinguished only by whether `report.diagnostic` is `Some`.
    pub fn load(config_file: PathBuf) -> (Self, ConfigLoadReport) {
        Self::load_resolving(config_file, BuiltInTheme::Dark)
    }

    /// **RFC-083 T4, slice C.** [`Self::load`] with `[theme] base = "system"` resolved to `system_theme`
    /// (dark or light; anything else is dark): the theme the system last gave, as remembered. The
    /// settings in force and the report's `theme.*` fallbacks are measured at it from the first, so the
    /// first view is the theme the window will show. A file that does not say `"system"` is not affected.
    pub fn load_resolving(
        config_file: PathBuf,
        system_theme: BuiltInTheme,
    ) -> (Self, ConfigLoadReport) {
        let system_theme = match system_theme {
            BuiltInTheme::Light => BuiltInTheme::Light,
            BuiltInTheme::Dark | BuiltInTheme::HighContrast => BuiltInTheme::Dark,
        };
        let (current, report, baseline) = load_or_default(&config_file, system_theme);
        (
            Self {
                config_file,
                current,
                baseline,
                system_theme,
            },
            report,
        )
    }

    /// **RFC-083 T4: only remembers** what the system's answer came to, without changing the settings in
    /// force: a reload, a preview and [`Self::theme_fallbacks`] resolve `"system"` with it from now on.
    /// For a change the window holds back (the theme picker is open), which `Enter`'s reload must still
    /// see as the latest. `theme` is taken as dark unless it is light.
    pub fn note_system_theme(&mut self, theme: BuiltInTheme) {
        self.system_theme = match theme {
            BuiltInTheme::Light => BuiltInTheme::Light,
            BuiltInTheme::Dark | BuiltInTheme::HighContrast => BuiltInTheme::Dark,
        };
    }

    /// The theme `"system"` resolves to now: what the shell last told the store ([`Self::set_system_theme`]).
    pub fn system_theme(&self) -> BuiltInTheme {
        self.system_theme
    }

    /// **RFC-083 T4: what the system's answer came to.** `theme` is dark or light (anything else is
    /// taken as dark: high contrast is never the system's choice). A reload resolves `"system"` with it
    /// from now on. **If the settings in force say `"system"`, their `[theme]` part is recomputed** from
    /// the bytes they came from, as `Enter` in the theme picker would compute it: the colors over the
    /// new theme, through its guard. Nothing is read from the disk and nothing is written, and no other
    /// setting changes.
    pub fn set_system_theme(&mut self, theme: BuiltInTheme) {
        self.note_system_theme(theme);
        let theme = self.system_theme;
        if self.current.theme.choice == ThemeChoice::System {
            self.current.theme = self.preview_choice(ThemeChoice::System, theme).settings;
        }
    }

    /// What `current` came from (RFC-083 T3); see [`SourceBaseline`].
    pub(super) fn baseline(&self) -> &SourceBaseline {
        &self.baseline
    }

    /// Test only: makes the store believe `current` came from `baseline`, so a refusal the loader
    /// makes unreachable through a real load (`theme = 3` never validates, so it is never what
    /// `current` came from) can still be reached by the writer's later steps.
    #[cfg(test)]
    pub(super) fn set_baseline_for_test(&mut self, baseline: SourceBaseline) {
        self.baseline = baseline;
    }

    pub fn current(&self) -> &ConfigurationDocument {
        &self.current
    }

    pub fn config_file(&self) -> &Path {
        &self.config_file
    }

    /// Explicit reload (RFC-023 §Hot Reload: "a command or API call
    /// re-reads and re-validates"; the M13 watcher calls this same
    /// path with no policy change once it exists). On `Err`,
    /// `self.current` is left completely untouched -- the caller still
    /// has whatever was active before this call, which is the
    /// atomicity guarantee restated as "there is nothing else it could
    /// be," not merely "nothing else was observed."
    pub fn reload(&mut self) -> Result<ConfigReloadOutcome, ConfigDiagnostic> {
        let (source, source_baseline) = match fs::read_to_string(&self.config_file) {
            Ok(source) => {
                let baseline = SourceBaseline::Bytes(source.clone());
                (source, baseline)
            }
            // **Review 754, item 3: a missing file at reload is a reload to the defaults, through
            // the same path as any other document.** It used to set `current` to the defaults
            // directly, which skipped `security_sensitive_diff`: a user who had set
            // `transcript_retention_days = 7` and then deleted the file got the 30-day default at
            // once, with no question asked -- the one reload that weakened a setting silently.
            // An empty document *is* what a missing file means (`load_or_default` starts the same
            // way), so it goes through `parse_and_validate`, the diff and `apply_safe_fields` like
            // every other reload: safe fields apply, a weakening is held and the user is asked.
            // **A missing file at startup is unchanged** (`load_or_default`): nothing to weaken from.
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                (String::new(), SourceBaseline::NoFile)
            }
            Err(_) => {
                return Err(ConfigDiagnostic {
                    path: None,
                    key: "<file>".to_owned(),
                    location: None,
                    message: "failed to read the configuration file",
                }
                .with_path(&self.config_file));
            }
        };
        let outcome = parse_and_validate_resolving(&source, self.system_theme)
            .map_err(|error| error.with_path(&self.config_file))?;
        let pending = sensitive::security_sensitive_diff(&self.current, &outcome.document);
        self.current = sensitive::apply_safe_fields(&self.current, &outcome.document);
        // Where `current` changed, and only there (RFC-083 T3).
        self.baseline = source_baseline;
        Ok(ConfigReloadOutcome {
            warnings: outcome.warnings,
            fallbacks: outcome.fallbacks,
            pending_security_sensitive_changes: pending,
            candidate: outcome.document,
        })
    }

    /// RFC-045 PR-045-C: apply **one** held-back security-sensitive
    /// field, once its own deliberate act has happened.
    ///
    /// `reload` holds every sensitive change back because RFC-023 had no
    /// confirmation surface to release one from; D4 builds that surface,
    /// and this is the only way it can say *this field, now*. One field
    /// per call, never "apply the candidate": a reload can hold two
    /// changes whose directions differ, and RFC-023's asymmetry means
    /// they are released by different acts (a reduce applies directly, an
    /// increase waits for a confirmation) — a whole-document swap would
    /// silently carry the unconfirmed one along with the confirmed one.
    ///
    /// **The caller passes back the `candidate` its own reload
    /// returned**, rather than this type retaining it. A retained
    /// candidate is a second source of truth that goes stale the moment
    /// anything else reloads, and nothing in the type system would say
    /// so; passing it back makes "which parse is this from" the caller's
    /// visible responsibility.
    pub fn apply_security_sensitive_field(
        &mut self,
        field: SecuritySensitiveField,
        candidate: &ConfigurationDocument,
    ) {
        match field {
            SecuritySensitiveField::AgentTranscriptRetentionDays => {
                self.current.agent.transcript_retention_days =
                    candidate.agent.transcript_retention_days;
            }
            SecuritySensitiveField::AgentProfiles => {
                self.current.agent.profiles = candidate.agent.profiles.clone();
            }
            SecuritySensitiveField::Mimlys => {
                self.current.mimlys = candidate.mimlys.clone();
            }
        }
    }
}

fn load_or_default(
    config_file: &Path,
    system_theme: BuiltInTheme,
) -> (ConfigurationDocument, ConfigLoadReport, SourceBaseline) {
    let source = match fs::read_to_string(config_file) {
        Ok(source) => source,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return (
                ConfigurationDocument::default(),
                ConfigLoadReport {
                    warnings: Vec::new(),
                    fallbacks: Vec::new(),
                    diagnostic: None,
                },
                SourceBaseline::NoFile,
            );
        }
        Err(_) => {
            return (
                ConfigurationDocument::default(),
                ConfigLoadReport {
                    warnings: Vec::new(),
                    fallbacks: Vec::new(),
                    diagnostic: Some(
                        ConfigDiagnostic {
                            path: None,
                            key: "<file>".to_owned(),
                            location: None,
                            message: "failed to read the configuration file",
                        }
                        .with_path(config_file),
                    ),
                },
                SourceBaseline::NotFromFile,
            );
        }
    };

    match parse_and_validate_resolving(&source, system_theme) {
        Ok(outcome) => (
            outcome.document,
            ConfigLoadReport {
                warnings: outcome.warnings,
                fallbacks: outcome.fallbacks,
                diagnostic: None,
            },
            SourceBaseline::Bytes(source),
        ),
        Err(diagnostic) => (
            ConfigurationDocument::default(),
            ConfigLoadReport {
                warnings: Vec::new(),
                fallbacks: Vec::new(),
                diagnostic: Some(diagnostic.with_path(config_file)),
            },
            SourceBaseline::NotFromFile,
        ),
    }
}
