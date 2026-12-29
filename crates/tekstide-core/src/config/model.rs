use std::collections::BTreeMap;

use super::appearance::{
    ColourError, ContrastFor, ContrastRatio, FamilyError, FontSettings, ThemeRole, ThemeSettings,
};
use crate::navigation::{Chord, ChordError, KeybindingStatus, NavigationAction};

/// RFC-023 PR-023-B, narrowed by **RFC-045 D3'**: the typed configuration
/// document is now exactly the set of settings that have a consumer.
///
/// RFC-023 modelled all eight `REQ-CONFIG-007` sections as typed storage
/// awaiting readers, and every one of them was still unread when RFC-045
/// measured it. D3' decided the parser must not accept what it cannot
/// deliver -- **a key the file accepts and the product ignores is a lie
/// the user reads** -- so the unreached fields are gone from this model
/// rather than parsed into fields nothing reads, and
/// [`super::parse_and_validate`] refuses each of them by name.
///
/// Each future RFC that wires a setting adds its key back **in the same
/// change as the consumer** (RFC-036 D2's named-consumer rule, applied to
/// configuration keys). Nothing here is a judgement that the withdrawn
/// settings are unwanted -- `ui`, `terminal`, `keybindings`, `core`,
/// `projects` and `security` were all real schema, and each returns with
/// the code that reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigurationDocument {
    pub agent: AgentSettings,
    pub resources: ResourceSettings,
    pub keybindings: KeybindingSettings,
    pub theme: ThemeSettings,
    pub font: FontSettings,
    pub terminal: super::terminal::TerminalSettings,
    pub explorer: super::explorer::ExplorerSettings,
    pub recovery: super::recovery::RecoverySettings,
    /// **RFC-082 slice A.** `[mimlys]`: absent means nothing of mimlys ever runs.
    pub mimlys: Option<super::mimlys::MimlysSettings>,
}

/// **RFC-054 PR-054-A.** The rebinds that survived validation: only rebinds
/// the policy accepts, so [`crate::navigation::KeybindingPolicy::with_overrides`]
/// over them refuses nothing. A rebind that was refused is a
/// [`SettingFallback`], not an entry here -- the default stands.
///
/// Not a [`super::SecuritySensitiveField`]: which chord reaches an action is
/// not a permission. The one keybinding property that *is* security-shaped --
/// `Reserved` stays reserved -- is enforced by the policy on every parse, so
/// a reload cannot weaken it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct KeybindingSettings {
    pub overrides: Vec<(NavigationAction, Chord)>,
}

/// A setting whose configured value was **not used**, and why. RFC-054 D4: a
/// bad value falls back per setting -- the rest of the file still applies --
/// and the Project Board names which setting and why.
///
/// Deliberately not a [`super::ConfigDiagnostic`]: that type is content-free by
/// construction (`message: &'static str`) and whole-file, which is right for a
/// file that could not be trusted at all. A fallback needs a *number* (B: the
/// measured contrast ratio) and an *action name*, and must still carry nothing
/// the user wrote -- so it is a closed set of typed reasons, each rendered
/// through the catalog.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SettingFallback {
    /// `"keybindings.open_help"`: a section and a name this crate defines. For
    /// a setting whose *name* is user-controlled this would need bounding and
    /// escaping; none is, today, because an unknown name is a warning instead.
    pub setting: String,
    pub reason: FallbackReason,
    /// **RFC-083 T2.** For one of the eight `[theme]` color keys that was refused or taken back: the
    /// built-in theme whose color stands in its place, so the board says *"so the light theme's color
    /// stands"*, not "its default", which would read as dark's under another `base`. It is also the
    /// theme whose minimums measured it. `None` for every other setting (their default stands).
    pub theme: Option<super::BuiltInTheme>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FallbackReason {
    NotAString,
    BadChord(ChordError),
    NotRebindable(KeybindingStatus),
    ReservedChord {
        held_by: NavigationAction,
    },
    Collision {
        with: NavigationAction,
    },
    /// RFC-054 PR-054-B. A colour that is not `#RRGGBB` (`#RRGGBBAA` on the scrim).
    BadColour(ColourError),
    /// **D5.** The measured ratio, floored -- a number the user can act on -- and
    /// the role this one was measured against. The default stands.
    LowContrast {
        ratio: ContrastRatio,
        against: ThemeRole,
        purpose: ContrastFor,
    },
    /// **Reduced, not refused** (review 428 R2): the scrim was more opaque than
    /// [`super::MAX_SCRIM_ALPHA`], and is in force at that limit.
    ScrimTooOpaque,
    /// **Reduced, not refused** (D7): `scrollback_lines` was above
    /// [`super::MAX_SCROLLBACK_LINES`], and is in force at that limit.
    ScrollbackAboveCap,
    /// A scrollback that is not a whole number of lines, or is negative.
    NotAWholeNumber,
    /// **RFC-055.** A setting that is `true` or `false` and was neither.
    NotABoolean,
    NotANumber,
    /// Outside [`super::MIN_FONT_SIZE_PX`]..=[`super::MAX_FONT_SIZE_PX`].
    SizeOutOfRange,
    BadFamily(FamilyError),
    /// **RFC-083 T2, T4.** `[theme] base` was not one of `"dark"`, `"light"`, `"high-contrast"` or
    /// `"system"`: another word, another case, or not a string. Dark is in force. **The word is not
    /// kept**, so it cannot be echoed.
    ThemeBaseUnknown,
    /// A well-formed name that no installed font family answers to. Decided by
    /// the shell, which holds the renderer's font database -- the core cannot
    /// know what is installed, and must not go and look.
    FamilyUnavailable,
}

/// A configuration-defined AI CLI profile, as the config document itself
/// represents it -- **not** [`crate::agent::AiCliProfile`] (re-exported
/// from the private `profile` submodule, not `agent::profile::` itself).
/// Translating one into the other is [`super::to_ai_cli_profile`].
///
/// **RFC-045 D3': `args` and `environment_policy` are gone.** `AiCliProfile`
/// has no field an argv template could go into, and `to_ai_cli_profile`
/// read neither -- so a user could write `args = ["--model", "x"]`,
/// watch the file validate, launch the profile, and get no `--model`,
/// with nothing saying so. That is §1 of the risk document in its
/// original form. An argv template is an RFC-010 amendment to
/// `AiCliProfile`, reserved and not written; until then the parser
/// refuses the key rather than storing it.
///
/// **RFC-060 D1/D2 reintroduces `adapter` -- not the field RFC-045 D3'
/// withdrew.** That one was an unconsumed, freestanding string with no
/// agreed shape; this one is [`ConfiguredAiCliAdapter`], a two-variant
/// enum that *is* the declaration `to_ai_cli_profile` reads to produce
/// `AgentCompatibilityLevel::Managed` and
/// `AiCliAdapterCapabilities::structured_action_approval`. There is no
/// third field either of those could disagree with: `adapter` is the
/// only thing a document can set that affects either.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConfiguredAiCliProfile {
    pub display_name: String,
    pub command: String,
    pub adapter: ConfiguredAiCliAdapter,
}

/// RFC-060 D1/D2: whether this profile's `command` speaks Tekstide's own
/// approval protocol (RFC-021) -- declaring `Managed` and declaring an
/// adapter are **the same act**, carried by this one field, so a
/// document cannot set one without the other and cannot set them
/// inconsistently: there is no second field to disagree with it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfiguredAiCliAdapter {
    /// No adapter declared. `to_ai_cli_profile` produces exactly what it
    /// always has for every profile today: `AgentCompatibilityLevel::
    /// Supervised`, `structured_action_approval: false`.
    None,
    /// `command` speaks Tekstide's approval protocol. §2 of
    /// `what-the-configuration-must-not-allow.md`: declaring this does
    /// **not** make it true of the program -- the protocol is
    /// cooperative, and Tekstide cannot verify a claim like this one.
    Managed,
}

/// `transcript_retention_days` reuses the real compiled default
/// ([`crate::transcript::DEFAULT_TRANSCRIPT_MAX_AGE_DAYS`]) rather than
/// repeating the number, so the two cannot drift out of sync silently.
///
/// **`default_profile` is RFC-045 D8**: `profiles` is a map, and RFC-023
/// never said which entry the launch button uses -- without this key,
/// a profile is definable and unlaunchable. `None` means
/// `AiCliProfile::default_for_host()`, unchanged from today; a
/// value naming an id the file does not define is a diagnostic. It is
/// **not** a [`super::SecuritySensitiveField`]: pointing the default at
/// a different profile does not bypass RFC-045 D4's first-use gate,
/// which is keyed by profile id, so switching to a profile this session
/// has not confirmed still requires the confirmation that names its
/// resolved executable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentSettings {
    pub default_profile: Option<String>,
    pub transcript_retention_days: u32,
    pub profiles: BTreeMap<String, ConfiguredAiCliProfile>,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            default_profile: None,
            transcript_retention_days: crate::transcript::DEFAULT_TRANSCRIPT_MAX_AGE_DAYS,
            profiles: BTreeMap::new(),
        }
    }
}

/// **RFC-045 D6.** RFC-023's three `[resources]` keys
/// (`max_terminal_output_mb_per_session`, `max_agent_transcript_mb_per_run`,
/// `max_file_watch_events_per_batch`) share no field with
/// `ProjectResourceLimits`, so `set_resource_limits` -- one of the four
/// rows RFC-036 kept against this RFC -- had nothing in the file to feed
/// it. `agent_run_limit` is the one limit the launch path already
/// enforces (`project.resource_limits().agent_run_limit`), so it is the
/// one whose consumer is not hypothetical.
///
/// `None` means **unlimited**, matching `ProjectResourceLimits`' own
/// `Option<u32>`; `0` is refused at parse, since a limit of zero refuses
/// every launch and is far more likely a typo than an intent. Not a
/// [`super::SecuritySensitiveField`]: RFC-023's classification does not
/// cover it, and widening that vocabulary inside a reachability slice is
/// what D7 refuses to do.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ResourceSettings {
    pub agent_run_limit: Option<u32>,
}
