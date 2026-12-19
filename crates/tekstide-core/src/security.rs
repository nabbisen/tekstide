use crate::domain::{AgentCompatibilityLevel, TerminalKind, WorkspaceTrust};

/// **The policy a future feature is held to in Restricted Mode, and nothing more.**
///
/// **No feature in Tekstide uses this vocabulary yet.** None of these variants is named by any
/// production code outside this file, `assess_restricted_mode_feature` has no production caller, and
/// none of them has a production trigger. What Restricted Mode refuses today is one thing: an AI
/// CLI run does not start (`agent/launch.rs`).
///
/// So **nothing here is ever shown to a user as what Tekstide refuses.** The Project Board once did
/// (*"9 blocked automations"*, with their names, from `0.1.0` and `0.23.0`), and it was untrue
/// (review 752, item 2); the list, the count and the summary that fed them are gone. When a
/// feature does use this policy, **its own RFC adds it to what users are told**, in the same change
/// that makes the claim true. `tekstide`'s `shell::tests::
/// no_production_code_names_the_reserved_restricted_mode_vocabulary` fails until that change
/// updates it, deliberately.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestrictedModeFeature {
    AutomaticLspStartup,
    WorkspaceAiProfileLoading,
    WorkspaceAiPromptLoading,
    WorkspaceEnvironmentLoading,
    WorkspacePluginLoading,
    AutomaticTaskExecution,
    TekstideInitiatedGitHook,
    WorkspaceCommandPaletteEntry,
    BackgroundProjectAutomation,
    /// RFC-023 §Workspace Configuration: a repository's own
    /// `.tekstide/config.toml`, blocked in Restricted Mode like every
    /// other feature here. Reserved vocabulary, not yet implemented --
    /// RFC-023 ships only defaults + user-global configuration in v1
    /// ("shipping only defaults + user-global in the first slice is
    /// acceptable, provided the blocked-feature vocabulary and
    /// precedence rule land with it"); there is no code anywhere that
    /// reads a workspace-local config file yet, so this variant has no
    /// real trigger to test end to end. Landing the vocabulary now,
    /// ahead of the loader, is deliberate: a future workspace-config
    /// reader can cite an already-reviewed variant instead of adding
    /// one alongside itself.
    WorkspaceConfigLoading,
}

impl RestrictedModeFeature {
    /// The full reserved vocabulary. Use this to test the *policy function*
    /// exhaustively: `assess_restricted_mode_feature` must correctly block every variant if it
    /// is ever checked. **Never build anything a user reads from it**: it lists what a future
    /// feature may be held to, not what Tekstide does (see the type's own doc, and review 752).
    pub const ALL: [Self; 10] = [
        Self::AutomaticLspStartup,
        Self::WorkspaceAiProfileLoading,
        Self::WorkspaceAiPromptLoading,
        Self::WorkspaceEnvironmentLoading,
        Self::WorkspacePluginLoading,
        Self::AutomaticTaskExecution,
        Self::TekstideInitiatedGitHook,
        Self::WorkspaceCommandPaletteEntry,
        Self::BackgroundProjectAutomation,
        Self::WorkspaceConfigLoading,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::AutomaticLspStartup => "automatic LSP startup",
            Self::WorkspaceAiProfileLoading => "workspace AI profile loading",
            Self::WorkspaceAiPromptLoading => "workspace AI prompt loading",
            Self::WorkspaceEnvironmentLoading => "workspace environment loading",
            Self::WorkspacePluginLoading => "workspace plugin loading",
            Self::AutomaticTaskExecution => "automatic task execution",
            Self::TekstideInitiatedGitHook => "Tekstide-initiated Git hook",
            Self::WorkspaceCommandPaletteEntry => "workspace command palette entry",
            Self::BackgroundProjectAutomation => "background project automation",
            Self::WorkspaceConfigLoading => "workspace configuration loading",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SecurityPolicyDecision {
    /// This Restricted Mode policy does not block the feature. Callers must still apply
    /// feature-specific configuration, user approval, adapter capability, and OS-level checks.
    Allowed,
    Blocked {
        feature: RestrictedModeFeature,
        reason: &'static str,
    },
}

pub fn effective_workspace_trust(trust: WorkspaceTrust) -> WorkspaceTrust {
    match trust {
        WorkspaceTrust::Trusted => WorkspaceTrust::Trusted,
        WorkspaceTrust::Unknown | WorkspaceTrust::Restricted | WorkspaceTrust::Revoked => {
            WorkspaceTrust::Restricted
        }
    }
}

pub fn is_restricted_mode(trust: WorkspaceTrust) -> bool {
    effective_workspace_trust(trust) == WorkspaceTrust::Restricted
}

pub fn assess_restricted_mode_feature(
    trust: WorkspaceTrust,
    feature: RestrictedModeFeature,
) -> SecurityPolicyDecision {
    if is_restricted_mode(trust) {
        SecurityPolicyDecision::Blocked {
            feature,
            reason: "workspace-local automation is blocked in Restricted Mode",
        }
    } else {
        SecurityPolicyDecision::Allowed
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RestrictedModeSummary {
    pub effective_trust: WorkspaceTrust,
    pub restricted_mode: bool,
    pub mode_label: &'static str,
}

impl RestrictedModeSummary {
    pub fn from_trust(trust: WorkspaceTrust) -> Self {
        let effective_trust = effective_workspace_trust(trust);
        let restricted_mode = effective_trust == WorkspaceTrust::Restricted;
        Self {
            effective_trust,
            restricted_mode,
            mode_label: if restricted_mode {
                "Restricted Mode"
            } else {
                "Trusted Mode"
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AiSessionSecurityLevel {
    Plain,
    Supervised,
    Managed,
}

impl AiSessionSecurityLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Plain => "Plain",
            Self::Supervised => "Supervised",
            Self::Managed => "Managed",
        }
    }

    pub fn surface_label(self) -> &'static str {
        match self {
            Self::Plain => "Plain Terminal",
            Self::Supervised => "Supervised AgentRun",
            Self::Managed => "Managed AgentRun",
        }
    }

    pub fn can_claim_managed_command_approval(self) -> bool {
        self == Self::Managed
    }

    pub fn command_approval_claim_label(self) -> &'static str {
        if self.can_claim_managed_command_approval() {
            "Managed command approval eligible"
        } else {
            "Managed command approval not guaranteed"
        }
    }
}

impl From<AgentCompatibilityLevel> for AiSessionSecurityLevel {
    fn from(level: AgentCompatibilityLevel) -> Self {
        match level {
            AgentCompatibilityLevel::Plain => Self::Plain,
            AgentCompatibilityLevel::Supervised => Self::Supervised,
            AgentCompatibilityLevel::Managed => Self::Managed,
        }
    }
}

impl From<TerminalKind> for AiSessionSecurityLevel {
    fn from(kind: TerminalKind) -> Self {
        match kind {
            TerminalKind::Plain => Self::Plain,
            TerminalKind::Supervised => Self::Supervised,
            TerminalKind::Managed => Self::Managed,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptStoragePolicy {
    MetadataOnlyNoBytes,
    LocalOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BoundedTranscriptRetention {
    pub max_bytes: Option<u64>,
    pub max_age_days: Option<u32>,
}

impl BoundedTranscriptRetention {
    pub fn by_size(max_bytes: u64) -> Self {
        Self {
            max_bytes: Some(max_bytes),
            max_age_days: None,
        }
    }

    pub fn by_age_days(max_age_days: u32) -> Self {
        Self {
            max_bytes: None,
            max_age_days: Some(max_age_days),
        }
    }

    pub fn by_size_and_age(max_bytes: u64, max_age_days: u32) -> Self {
        Self {
            max_bytes: Some(max_bytes),
            max_age_days: Some(max_age_days),
        }
    }

    pub fn is_bounded(self) -> bool {
        self.max_bytes.is_some_and(|max_bytes| max_bytes > 0)
            || self
                .max_age_days
                .is_some_and(|max_age_days| max_age_days > 0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptCaptureDefault {
    DisabledUntilRetentionPolicyExists,
    EnabledForTekstideAgentRuns,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptSearchIndexing {
    Disabled,
    ExplicitlyEnabled,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RedactionClaimScope {
    StructuredMetadataOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TranscriptPrivacyPolicy {
    pub storage: TranscriptStoragePolicy,
    pub retention: Option<BoundedTranscriptRetention>,
    pub capture_default: TranscriptCaptureDefault,
    pub per_run_opt_out_available: bool,
    pub purge_supported: bool,
    pub search_indexing: TranscriptSearchIndexing,
    pub redaction_scope: RedactionClaimScope,
}

impl TranscriptPrivacyPolicy {
    pub fn metadata_only_until_retention_ready() -> Self {
        Self {
            storage: TranscriptStoragePolicy::MetadataOnlyNoBytes,
            retention: None,
            capture_default: TranscriptCaptureDefault::DisabledUntilRetentionPolicyExists,
            per_run_opt_out_available: true,
            purge_supported: false,
            search_indexing: TranscriptSearchIndexing::Disabled,
            redaction_scope: RedactionClaimScope::StructuredMetadataOnly,
        }
    }

    pub fn local_bounded_agent_run_default(retention: BoundedTranscriptRetention) -> Self {
        Self {
            storage: TranscriptStoragePolicy::LocalOnly,
            retention: Some(retention),
            capture_default: TranscriptCaptureDefault::EnabledForTekstideAgentRuns,
            per_run_opt_out_available: true,
            purge_supported: true,
            search_indexing: TranscriptSearchIndexing::Disabled,
            redaction_scope: RedactionClaimScope::StructuredMetadataOnly,
        }
    }

    pub fn permits_transcript_byte_persistence(self) -> bool {
        self.storage == TranscriptStoragePolicy::LocalOnly
            && self
                .retention
                .map(BoundedTranscriptRetention::is_bounded)
                .unwrap_or(false)
            && self.capture_default == TranscriptCaptureDefault::EnabledForTekstideAgentRuns
            && self.per_run_opt_out_available
            && self.purge_supported
    }
}

#[cfg(test)]
mod tests;
