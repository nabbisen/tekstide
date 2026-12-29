use crate::domain::{
    AgentRunId, ApprovalId, AuditEventId, AuditOperationId, DomainTimestamp, ProjectId, RiskLevel,
    TerminalId,
};

pub const AUDIT_RECORD_SCHEMA_VERSION: u32 = 1;
const MAX_REFERENCE_LEN: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditEventFamily {
    ProjectAdded,
    TrustChange,
    CommandApproval,
    ManagedProcessLifecycle,
    PlainTerminalObservation,
    PasteBlocked,
    RestrictedModeBlocked,
    RootAccessBlocked,
    SafeCloseDecision,
    SensitiveConfigChanged,
    TranscriptPurge,
    AuditStoreRecovery,
    /// **RFC-082 slice A, schema 5.** What the user did to a mimlys task in Tekstide: start it, and
    /// (Part 2) answer its request. mimlys keeps its own record of the task itself. **Never has a
    /// `risk_level`**: Tekstide did not rate a mimlys action, and the table's `CHECK` makes that true
    /// by construction.
    Mimlys,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditOutcome {
    Requested,
    Authorized,
    Applied,
    Failed,
    Started,
    Terminated,
    Blocked,
    Cancelled,
    Completed,
    /// RFC-021 PR-021-E2 response 116 Required 2: an informational
    /// observation, not a gate. Deliberately distinct from `Blocked` --
    /// `Blocked` in every other family here means the described action did
    /// not proceed (paste blocked, root access blocked); an `Anomaly`
    /// record (currently only `command_cwd_mismatch`) is recorded
    /// alongside an action that proceeded normally, using trusted data the
    /// anomaly itself has no bearing on. Reusing `Blocked` would overstate
    /// what happened.
    Anomaly,
    /// RFC-079: a project close **went through**, and **no terminal session was ever
    /// enumerated**, because the project had none to check (for example a project whose only
    /// live work is an agent run with no terminal of its own). Deliberately distinct from
    /// both neighbours it exists *not* to overstate: `Applied` claims a session was checked
    /// and confirmed empty, which is false here; `Failed` claims a close did not finish or
    /// could not be confirmed, which is also false here. Only `safe_close_decision` writes
    /// it, as the second phase of a close, so it carries an `operation_id` like `Applied`
    /// and `Failed` do.
    ///
    /// **Not a general "nothing happened"** -- the next producer that wants a soft outcome
    /// must not reuse this one. It means exactly: a close that completed with no terminal
    /// session to check. A close that was *refused* is still `Blocked` (assessment) or
    /// `Failed` (attempted, did not finish), whether or not a session existed.
    ///
    /// **Downgrade (RFC-079 D3, decided: not supported, and stated here).** The store's
    /// schema version rises to 4 with this outcome, so a build that predates it opens a
    /// store written by a build that knows it and **refuses the whole store at its first
    /// gate** (`AuditStoreErrorReason::UnsupportedSchema`, "the store was written by a newer
    /// version of Tekstide"), before it reads any row. An unknown outcome code is only the
    /// second gate (`from_code` returns `None`, which `decode_row_inner` turns into a decode
    /// failure) and is not reached in practice. Nothing is rewritten or relabelled: rows
    /// already stored as `Failed` stay `Failed`, and a reader cannot tell which of them were
    /// vacuous closes.
    NothingToConfirm,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditActionKind {
    ProjectAdd,
    TrustGrant,
    TrustRevoke,
    CommandRequest,
    CommandApprove,
    CommandEditAndApprove,
    CommandReject,
    /// RFC-021 PR-021-E2 response 116 Required 2: a proposal's claimed
    /// `cwd` disagreed with the caller-supplied, already-verified
    /// `verified_cwd`. Never used for classification or containment (see
    /// `approval::coordinator`'s module doc) -- this is the one honest use
    /// `CommandProposal::cwd()` has: evidence that an adapter's claim was
    /// wrong, recorded best-effort as an `Anomaly`, alongside the
    /// classification that correctly used `verified_cwd` alone.
    CommandCwdMismatch,
    ManagedAgentLaunch,
    PlainTerminalLifecycle,
    TerminalPaste,
    RestrictedFeature,
    RootAccess,
    SafeCloseTerminate,
    SafeCloseAbandon,
    DestructiveAction,
    ConfigPolicyIncrease,
    ConfigPolicyReduce,
    TranscriptPurge,
    AuditStoreRecovery,
    /// Schema 5: a mimlys task was started from Tekstide. Subject: `mimlys_task`, the task id.
    MimlysTaskStart,
    /// Schema 5: a decision on a mimlys request. Subject: `mimlys_request`, `<task>:<approval>`.
    MimlysApprove,
    MimlysReject,
    MimlysRejectAndHalt,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditRiskLevel {
    Low,
    Medium,
    High,
    Destructive,
}

/// RFC-021 PR-021-E2: `domain::RiskLevel` (the risk classifier's output)
/// and `AuditRiskLevel` (this schema's persisted column) are kept as
/// separate types deliberately -- one is `approval::risk`'s in-memory
/// vocabulary, the other is the frozen, on-disk `command_approval` audit
/// shape -- but their variants correspond exactly, so the conversion is a
/// straight match with no room for a silent severity change to slip in
/// unnoticed the way it would if the two just happened to share a type.
impl From<RiskLevel> for AuditRiskLevel {
    fn from(level: RiskLevel) -> Self {
        match level {
            RiskLevel::Low => AuditRiskLevel::Low,
            RiskLevel::Medium => AuditRiskLevel::Medium,
            RiskLevel::High => AuditRiskLevel::High,
            RiskLevel::Destructive => AuditRiskLevel::Destructive,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditActorKind {
    User,
    AppPolicy,
    Runtime,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditActionSource {
    TrustedUi,
    AppCommand,
    PolicyEngine,
    Adapter,
    RuntimeObserver,
    ExplicitCleanup,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditSubjectKind {
    AppResource,
    Transcript,
    RecoveryBundle,
    /// Schema 5: a mimlys task, by its id.
    MimlysTask,
    /// Schema 5: a mimlys request, `<task id>:<approval id>`.
    MimlysRequest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditReasonCode {
    RootEscape,
    SymlinkEscape,
    RestrictedMode,
    PastePolicy,
    UserCancelled,
    RuntimeFailure,
    StorageFailure,
    ProcessExited,
    ProcessTerminated,
    PolicyChanged,
    RecoveryCompleted,
    /// Schema 5: the command was sent and its result is not known: the deadline passed, the
    /// output could not be read, or the process could not be waited on. **Never recorded as
    /// decided or refused.**
    OutcomeUnknown,
    /// Schema 5: mimlys answered `state` to a decision: the request was answered elsewhere, or
    /// asked again, and nothing was decided.
    DecidedElsewhere,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditReference(String);

impl AuditReference {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into();
        if value.is_empty()
            || value.len() > MAX_REFERENCE_LEN
            || !value.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':')
            })
        {
            return None;
        }
        Some(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub(crate) fn from_persisted(value: String) -> Option<Self> {
        Self::new(value)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DurableAuditRecordV1 {
    pub event_id: AuditEventId,
    pub schema_version: u32,
    pub project_id: Option<ProjectId>,
    pub family: AuditEventFamily,
    pub outcome: AuditOutcome,
    pub operation_id: Option<AuditOperationId>,
    pub terminal_id: Option<TerminalId>,
    pub agent_run_id: Option<AgentRunId>,
    pub approval_id: Option<ApprovalId>,
    pub subject_kind: Option<AuditSubjectKind>,
    pub subject_ref: Option<AuditReference>,
    pub action_kind: AuditActionKind,
    pub risk_level: Option<AuditRiskLevel>,
    pub actor_kind: AuditActorKind,
    pub action_source: AuditActionSource,
    pub adapter_profile_ref: Option<AuditReference>,
    pub reason_code: Option<AuditReasonCode>,
    pub created_at: DomainTimestamp,
}

impl DurableAuditRecordV1 {
    pub fn new(
        family: AuditEventFamily,
        outcome: AuditOutcome,
        action_kind: AuditActionKind,
        actor_kind: AuditActorKind,
        action_source: AuditActionSource,
    ) -> Self {
        Self {
            event_id: AuditEventId::new_uuid(),
            schema_version: AUDIT_RECORD_SCHEMA_VERSION,
            project_id: None,
            family,
            outcome,
            operation_id: None,
            terminal_id: None,
            agent_run_id: None,
            approval_id: None,
            subject_kind: None,
            subject_ref: None,
            action_kind,
            risk_level: None,
            actor_kind,
            action_source,
            adapter_profile_ref: None,
            reason_code: None,
            created_at: DomainTimestamp::now_utc(),
        }
    }

    pub fn validate(&self) -> Result<(), AuditRecordValidationError> {
        if self.schema_version != AUDIT_RECORD_SCHEMA_VERSION {
            return Err(self.error(AuditRecordValidationErrorReason::UnsupportedSchemaVersion));
        }
        if !valid_actor_source(self.actor_kind, self.action_source) {
            return Err(self.error(AuditRecordValidationErrorReason::InvalidActorSource));
        }
        if self.subject_kind.is_some() != self.subject_ref.is_some() {
            return Err(self.error(AuditRecordValidationErrorReason::IncompleteSubject));
        }

        let valid = match self.family {
            AuditEventFamily::ProjectAdded => self.valid_project_added(),
            AuditEventFamily::TrustChange => self.valid_trust_change(),
            AuditEventFamily::CommandApproval => self.valid_command_approval(),
            AuditEventFamily::ManagedProcessLifecycle => self.valid_managed_process(),
            AuditEventFamily::PlainTerminalObservation => self.valid_plain_terminal(),
            AuditEventFamily::PasteBlocked => self.valid_paste_blocked(),
            AuditEventFamily::RestrictedModeBlocked => self.valid_restricted_mode_blocked(),
            AuditEventFamily::RootAccessBlocked => self.valid_root_access_blocked(),
            AuditEventFamily::SafeCloseDecision => self.valid_safe_close(),
            AuditEventFamily::SensitiveConfigChanged => self.valid_config_change(),
            AuditEventFamily::TranscriptPurge => self.valid_transcript_purge(),
            AuditEventFamily::AuditStoreRecovery => self.valid_store_recovery(),
            AuditEventFamily::Mimlys => self.valid_mimlys(),
        };

        if valid {
            Ok(())
        } else {
            Err(self.error(AuditRecordValidationErrorReason::InvalidFamilyFields))
        }
    }

    fn valid_project_added(&self) -> bool {
        self.project_id.is_some()
            && self.action_kind == AuditActionKind::ProjectAdd
            && self.outcome == AuditOutcome::Applied
            && no_domain_links(self)
            && no_optional_context(self)
            && matches!(
                (self.actor_kind, self.action_source),
                (
                    AuditActorKind::User,
                    AuditActionSource::TrustedUi | AuditActionSource::AppCommand
                ) | (AuditActorKind::AppPolicy, AuditActionSource::PolicyEngine)
            )
    }

    fn valid_trust_change(&self) -> bool {
        if self.project_id.is_none()
            || !no_domain_links(self)
            || self.subject_kind.is_some()
            || self.risk_level.is_some()
            || self.adapter_profile_ref.is_some()
            || self.reason_code.is_some()
            || !matches!(
                (self.actor_kind, self.action_source),
                (AuditActorKind::User, AuditActionSource::TrustedUi)
                    | (AuditActorKind::AppPolicy, AuditActionSource::PolicyEngine)
            )
        {
            return false;
        }

        match self.action_kind {
            AuditActionKind::TrustGrant => {
                self.operation_id.is_some()
                    && matches!(
                        self.outcome,
                        AuditOutcome::Authorized | AuditOutcome::Applied | AuditOutcome::Failed
                    )
            }
            AuditActionKind::TrustRevoke => {
                self.operation_id.is_none() && self.outcome == AuditOutcome::Applied
            }
            _ => false,
        }
    }

    fn valid_command_approval(&self) -> bool {
        if self.project_id.is_none()
            || self.approval_id.is_none()
            || self.terminal_id.is_some()
            || self.subject_kind.is_some()
            || self.risk_level.is_none()
            || self.reason_code.is_some()
        {
            return false;
        }

        match self.action_kind {
            AuditActionKind::CommandRequest => {
                self.operation_id.is_none()
                    && self.outcome == AuditOutcome::Requested
                    && self.actor_kind == AuditActorKind::AppPolicy
                    && self.action_source == AuditActionSource::Adapter
            }
            AuditActionKind::CommandApprove | AuditActionKind::CommandEditAndApprove => {
                self.operation_id.is_some()
                    && matches!(
                        self.outcome,
                        AuditOutcome::Authorized | AuditOutcome::Applied | AuditOutcome::Failed
                    )
                    && self.actor_kind == AuditActorKind::User
                    && self.action_source == AuditActionSource::TrustedUi
            }
            AuditActionKind::CommandReject => {
                self.operation_id.is_none()
                    && self.outcome == AuditOutcome::Applied
                    && self.actor_kind == AuditActorKind::User
                    && self.action_source == AuditActionSource::TrustedUi
            }
            AuditActionKind::CommandCwdMismatch => {
                self.operation_id.is_none()
                    && self.outcome == AuditOutcome::Anomaly
                    && self.actor_kind == AuditActorKind::AppPolicy
                    && self.action_source == AuditActionSource::Adapter
            }
            _ => false,
        }
    }

    fn valid_managed_process(&self) -> bool {
        if self.project_id.is_none()
            || self.agent_run_id.is_none()
            || self.approval_id.is_some()
            || self.operation_id.is_none()
            || self.subject_kind.is_some()
            || self.risk_level.is_some()
            || self.adapter_profile_ref.is_none()
            || self.action_kind != AuditActionKind::ManagedAgentLaunch
        {
            return false;
        }

        match self.outcome {
            AuditOutcome::Authorized => {
                matches!(
                    (self.actor_kind, self.action_source),
                    (
                        AuditActorKind::User,
                        AuditActionSource::TrustedUi | AuditActionSource::AppCommand
                    ) | (AuditActorKind::AppPolicy, AuditActionSource::PolicyEngine)
                ) && self.reason_code.is_none()
            }
            AuditOutcome::Started => {
                self.terminal_id.is_some()
                    && self.actor_kind == AuditActorKind::Runtime
                    && self.action_source == AuditActionSource::RuntimeObserver
                    && self.reason_code.is_none()
            }
            AuditOutcome::Failed => {
                self.actor_kind == AuditActorKind::Runtime
                    && self.action_source == AuditActionSource::RuntimeObserver
                    && self.reason_code.is_some()
            }
            AuditOutcome::Terminated => {
                self.terminal_id.is_some()
                    && self.actor_kind == AuditActorKind::Runtime
                    && self.action_source == AuditActionSource::RuntimeObserver
                    && self.reason_code.is_some()
            }
            _ => false,
        }
    }

    fn valid_plain_terminal(&self) -> bool {
        self.project_id.is_some()
            && self.terminal_id.is_some()
            && self.agent_run_id.is_none()
            && self.approval_id.is_none()
            && self.operation_id.is_none()
            && self.subject_kind.is_none()
            && self.action_kind == AuditActionKind::PlainTerminalLifecycle
            && self.risk_level.is_none()
            && self.actor_kind == AuditActorKind::Runtime
            && self.action_source == AuditActionSource::RuntimeObserver
            && self.adapter_profile_ref.is_none()
            && matches!(
                self.outcome,
                AuditOutcome::Started | AuditOutcome::Failed | AuditOutcome::Terminated
            )
            && (self.outcome == AuditOutcome::Started || self.reason_code.is_some())
    }

    fn valid_paste_blocked(&self) -> bool {
        self.project_id.is_some()
            && self.agent_run_id.is_none()
            && self.approval_id.is_none()
            && self.operation_id.is_none()
            && self.subject_kind.is_none()
            && self.action_kind == AuditActionKind::TerminalPaste
            && self.risk_level.is_none()
            && self.actor_kind == AuditActorKind::AppPolicy
            && self.action_source == AuditActionSource::PolicyEngine
            && self.adapter_profile_ref.is_none()
            && self.reason_code == Some(AuditReasonCode::PastePolicy)
            && self.outcome == AuditOutcome::Blocked
    }

    fn valid_restricted_mode_blocked(&self) -> bool {
        self.project_id.is_some()
            && no_domain_links(self)
            && self.operation_id.is_none()
            && self.subject_kind.is_none()
            && self.action_kind == AuditActionKind::RestrictedFeature
            && self.risk_level.is_none()
            && self.actor_kind == AuditActorKind::AppPolicy
            && self.action_source == AuditActionSource::PolicyEngine
            && self.adapter_profile_ref.is_none()
            && self.reason_code == Some(AuditReasonCode::RestrictedMode)
            && self.outcome == AuditOutcome::Blocked
    }

    fn valid_root_access_blocked(&self) -> bool {
        self.project_id.is_some()
            && no_domain_links(self)
            && self.operation_id.is_none()
            && self.subject_kind.is_none()
            && self.action_kind == AuditActionKind::RootAccess
            && self.risk_level.is_none()
            && self.actor_kind == AuditActorKind::AppPolicy
            && self.action_source == AuditActionSource::PolicyEngine
            && self.adapter_profile_ref.is_none()
            && matches!(
                self.reason_code,
                Some(AuditReasonCode::RootEscape | AuditReasonCode::SymlinkEscape)
            )
            && self.outcome == AuditOutcome::Blocked
    }

    fn valid_safe_close(&self) -> bool {
        if self.project_id.is_none()
            || !no_domain_links(self)
            || !matches!(
                self.subject_kind,
                None | Some(AuditSubjectKind::AppResource)
            )
            || self.risk_level.is_some()
            || self.adapter_profile_ref.is_some()
            || self.actor_kind != AuditActorKind::User
            || !matches!(
                self.action_source,
                AuditActionSource::TrustedUi | AuditActionSource::AppCommand
            )
            || !matches!(
                self.action_kind,
                AuditActionKind::SafeCloseTerminate
                    | AuditActionKind::SafeCloseAbandon
                    | AuditActionKind::DestructiveAction
            )
        {
            return false;
        }

        match self.outcome {
            // RFC-079: `NothingToConfirm` is phase two of a close that went through, so it
            // carries the same `operation_id` as `Applied`/`Failed`. It must be listed here:
            // the arm below is `_ => false`, so an unlisted outcome makes the record invalid
            // and `AuditStore::append` would refuse to write the close's record at all.
            AuditOutcome::Authorized
            | AuditOutcome::Applied
            | AuditOutcome::Failed
            | AuditOutcome::NothingToConfirm => self.operation_id.is_some(),
            AuditOutcome::Cancelled => self.operation_id.is_none(),
            // RFC-066 D10: the assessment blocked the close before any operation began --
            // the same "no operation_id" shape `Cancelled` already has, for the identical
            // reason (no live-work operation was ever authorized).
            AuditOutcome::Blocked => self.operation_id.is_none(),
            _ => false,
        }
    }

    fn valid_config_change(&self) -> bool {
        if !no_domain_links(self)
            || self.subject_kind.is_some()
            || self.risk_level.is_some()
            || self.adapter_profile_ref.is_some()
            || self.reason_code != Some(AuditReasonCode::PolicyChanged)
            || !matches!(
                (self.actor_kind, self.action_source),
                (AuditActorKind::User, AuditActionSource::TrustedUi)
                    | (AuditActorKind::AppPolicy, AuditActionSource::PolicyEngine)
            )
        {
            return false;
        }

        match self.action_kind {
            AuditActionKind::ConfigPolicyIncrease => {
                self.operation_id.is_some()
                    && matches!(
                        self.outcome,
                        AuditOutcome::Authorized | AuditOutcome::Applied | AuditOutcome::Failed
                    )
            }
            AuditActionKind::ConfigPolicyReduce => {
                self.operation_id.is_none() && self.outcome == AuditOutcome::Applied
            }
            _ => false,
        }
    }

    /// Schema 5. Every row of the family has a project, **no terminal, agent run, approval or
    /// adapter** (`approval_id` is Tekstide's own ids only), **no risk level** (Tekstide did not
    /// rate it), and is the user's act through the trusted UI.
    fn valid_mimlys(&self) -> bool {
        if self.project_id.is_none()
            || !no_domain_links(self)
            || self.risk_level.is_some()
            || self.adapter_profile_ref.is_some()
            || self.actor_kind != AuditActorKind::User
            || self.action_source != AuditActionSource::TrustedUi
        {
            return false;
        }
        let failed_reason = matches!(
            self.reason_code,
            Some(AuditReasonCode::RuntimeFailure | AuditReasonCode::OutcomeUnknown)
        );
        match self.action_kind {
            AuditActionKind::MimlysTaskStart => {
                self.operation_id.is_none()
                    && match self.outcome {
                        // The task that was made, by its id.
                        AuditOutcome::Applied => {
                            self.subject_kind == Some(AuditSubjectKind::MimlysTask)
                                && self.reason_code.is_none()
                        }
                        // No task is named: none was made, or none is known to have been.
                        AuditOutcome::Failed => self.subject_kind.is_none() && failed_reason,
                        _ => false,
                    }
            }
            AuditActionKind::MimlysApprove
            | AuditActionKind::MimlysReject
            | AuditActionKind::MimlysRejectAndHalt => {
                self.operation_id.is_some()
                    && self.subject_kind == Some(AuditSubjectKind::MimlysRequest)
                    && match self.outcome {
                        AuditOutcome::Authorized | AuditOutcome::Applied => {
                            self.reason_code.is_none()
                        }
                        AuditOutcome::Blocked => {
                            self.reason_code == Some(AuditReasonCode::DecidedElsewhere)
                        }
                        AuditOutcome::Failed => failed_reason,
                        _ => false,
                    }
            }
            _ => false,
        }
    }

    fn valid_transcript_purge(&self) -> bool {
        self.project_id.is_some()
            && self.terminal_id.is_none()
            && self.approval_id.is_none()
            && self.operation_id.is_none()
            && self.subject_kind == Some(AuditSubjectKind::Transcript)
            && self.action_kind == AuditActionKind::TranscriptPurge
            && self.risk_level.is_none()
            && self.adapter_profile_ref.is_none()
            && self.reason_code.is_none()
            && matches!(self.outcome, AuditOutcome::Completed | AuditOutcome::Failed)
            && matches!(
                (self.actor_kind, self.action_source),
                (
                    AuditActorKind::User,
                    AuditActionSource::TrustedUi | AuditActionSource::AppCommand
                ) | (
                    AuditActorKind::AppPolicy,
                    AuditActionSource::ExplicitCleanup
                )
            )
    }

    fn valid_store_recovery(&self) -> bool {
        self.project_id.is_none()
            && no_domain_links(self)
            && self.operation_id.is_none()
            && self.subject_kind == Some(AuditSubjectKind::RecoveryBundle)
            && self.action_kind == AuditActionKind::AuditStoreRecovery
            && self.risk_level.is_none()
            && self.adapter_profile_ref.is_none()
            && self.reason_code == Some(AuditReasonCode::RecoveryCompleted)
            && self.outcome == AuditOutcome::Completed
            && self.actor_kind == AuditActorKind::User
            && matches!(
                self.action_source,
                AuditActionSource::TrustedUi | AuditActionSource::AppCommand
            )
    }

    fn error(&self, reason: AuditRecordValidationErrorReason) -> AuditRecordValidationError {
        AuditRecordValidationError {
            event_id: self.event_id.clone(),
            reason,
        }
    }
}

fn valid_actor_source(actor: AuditActorKind, source: AuditActionSource) -> bool {
    matches!(
        (actor, source),
        (
            AuditActorKind::User,
            AuditActionSource::TrustedUi | AuditActionSource::AppCommand
        ) | (
            AuditActorKind::AppPolicy,
            AuditActionSource::PolicyEngine
                | AuditActionSource::Adapter
                | AuditActionSource::ExplicitCleanup
        ) | (AuditActorKind::Runtime, AuditActionSource::RuntimeObserver)
    )
}

fn no_domain_links(record: &DurableAuditRecordV1) -> bool {
    record.terminal_id.is_none() && record.agent_run_id.is_none() && record.approval_id.is_none()
}

fn no_optional_context(record: &DurableAuditRecordV1) -> bool {
    record.operation_id.is_none()
        && record.subject_kind.is_none()
        && record.risk_level.is_none()
        && record.adapter_profile_ref.is_none()
        && record.reason_code.is_none()
}

macro_rules! impl_code {
    ($type_name:ident { $($variant:ident => $code:literal),+ $(,)? }) => {
        impl $type_name {
            pub(crate) fn as_code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }

            pub(crate) fn from_code(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant)),+,
                    _ => None,
                }
            }
        }
    };
}

impl_code!(AuditEventFamily {
    ProjectAdded => "project_added",
    TrustChange => "trust_change",
    CommandApproval => "command_approval",
    ManagedProcessLifecycle => "managed_process_lifecycle",
    PlainTerminalObservation => "plain_terminal_observation",
    PasteBlocked => "paste_blocked",
    RestrictedModeBlocked => "restricted_mode_blocked",
    RootAccessBlocked => "root_access_blocked",
    SafeCloseDecision => "safe_close_decision",
    SensitiveConfigChanged => "sensitive_config_changed",
    TranscriptPurge => "transcript_purge",
    AuditStoreRecovery => "audit_store_recovery",
    Mimlys => "mimlys",
});

impl_code!(AuditOutcome {
    Requested => "requested",
    Authorized => "authorized",
    Applied => "applied",
    Failed => "failed",
    Started => "started",
    Terminated => "terminated",
    Blocked => "blocked",
    Cancelled => "cancelled",
    Completed => "completed",
    Anomaly => "anomaly",
    NothingToConfirm => "nothing_to_confirm",
});

impl_code!(AuditActionKind {
    ProjectAdd => "project_add",
    TrustGrant => "trust_grant",
    TrustRevoke => "trust_revoke",
    CommandRequest => "command_request",
    CommandApprove => "command_approve",
    CommandEditAndApprove => "command_edit_and_approve",
    CommandReject => "command_reject",
    CommandCwdMismatch => "command_cwd_mismatch",
    ManagedAgentLaunch => "managed_agent_launch",
    PlainTerminalLifecycle => "plain_terminal_lifecycle",
    TerminalPaste => "terminal_paste",
    RestrictedFeature => "restricted_feature",
    RootAccess => "root_access",
    SafeCloseTerminate => "safe_close_terminate",
    SafeCloseAbandon => "safe_close_abandon",
    DestructiveAction => "destructive_action",
    ConfigPolicyIncrease => "config_policy_increase",
    ConfigPolicyReduce => "config_policy_reduce",
    TranscriptPurge => "transcript_purge",
    AuditStoreRecovery => "audit_store_recovery",
    MimlysTaskStart => "mimlys_task_start",
    MimlysApprove => "mimlys_approve",
    MimlysReject => "mimlys_reject",
    MimlysRejectAndHalt => "mimlys_reject_and_halt",
});

impl_code!(AuditRiskLevel {
    Low => "low",
    Medium => "medium",
    High => "high",
    Destructive => "destructive",
});

impl_code!(AuditActorKind {
    User => "user",
    AppPolicy => "app_policy",
    Runtime => "runtime",
});

impl_code!(AuditActionSource {
    TrustedUi => "trusted_ui",
    AppCommand => "app_command",
    PolicyEngine => "policy_engine",
    Adapter => "adapter",
    RuntimeObserver => "runtime_observer",
    ExplicitCleanup => "explicit_cleanup",
});

impl_code!(AuditSubjectKind {
    AppResource => "app_resource",
    Transcript => "transcript",
    RecoveryBundle => "recovery_bundle",
    MimlysTask => "mimlys_task",
    MimlysRequest => "mimlys_request",
});

impl_code!(AuditReasonCode {
    RootEscape => "root_escape",
    SymlinkEscape => "symlink_escape",
    RestrictedMode => "restricted_mode",
    PastePolicy => "paste_policy",
    UserCancelled => "user_cancelled",
    RuntimeFailure => "runtime_failure",
    StorageFailure => "storage_failure",
    ProcessExited => "process_exited",
    ProcessTerminated => "process_terminated",
    PolicyChanged => "policy_changed",
    RecoveryCompleted => "recovery_completed",
    OutcomeUnknown => "outcome_unknown",
    DecidedElsewhere => "decided_elsewhere",
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuditRecordValidationErrorReason {
    UnsupportedSchemaVersion,
    InvalidActorSource,
    IncompleteSubject,
    InvalidFamilyFields,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditRecordValidationError {
    pub event_id: AuditEventId,
    pub reason: AuditRecordValidationErrorReason,
}
