use std::path::Path;

use crate::agent::AgentRunLaunchPlan;
use crate::approval::ApprovalChannelEndpoint;
use crate::content::{SaveDecision, TextDocumentOpenError, TextDocumentSaveError};
use crate::domain::{
    AgentCompatibilityLevel, AgentRunId, ApprovalId, AuditEventId, AuditOperationId,
    FileAccessBlockedReason, FileAccessError, ProjectId, RiskLevel, TerminalId,
};
/// RFC-077 Stage 5: these two moved to `domain::audit` -- re-exported
/// from here unchanged so `tekstide_core::audit::{AuditObservationStatus,
/// CommandDecisionActionKind}` still resolves for every existing caller.
pub use crate::domain::{AuditObservationStatus, CommandDecisionActionKind};
use crate::project::{
    ProjectAgentRuntimeLaunchError, ProjectContentError, ProjectSession, ProjectTranscriptError,
    ProjectTranscriptPurgeSummary, TranscriptRetentionCleanup,
};
use crate::runtime::terminal::{TerminalRuntime, TerminalRuntimeEvent, TerminationOutcome};

use super::{
    AuditActionKind, AuditActionSource, AuditActorKind, AuditEventFamily, AuditOutcome,
    AuditReasonCode, AuditReference, AuditStore, AuditStoreError, AuditStoreErrorReason,
    AuditSubjectKind, DurableAuditRecordV1,
};

pub(crate) trait AuditRecordWriter {
    fn append_record(&mut self, record: &DurableAuditRecordV1) -> Result<(), AuditStoreError>;
}

impl AuditRecordWriter for AuditStore {
    fn append_record(&mut self, record: &DurableAuditRecordV1) -> Result<(), AuditStoreError> {
        self.append(record).map(|_| ())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AuditHealthStatus {
    #[default]
    Healthy,
    Degraded,
}

/// RFC-047 PR-047-B: what happened the one time this session a broken
/// store got fixed -- distinct from [`AuditHealth`]'s own
/// status/failure_count/last_failure, which track whether the store
/// works *right now*. This is the one-time disclosure D2 requires
/// ("tell the user the path of the quarantined file"): once a recovery
/// completes, the *current* state can go back to healthy, but a user
/// who had audit history moved aside still needs to be told where,
/// which is a fact about what happened, not about what is true now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuditRecoveryDisclosure {
    /// An interrupted-but-safe migration was retried to completion.
    /// Nothing was quarantined -- there is no path to report.
    Resumed,
    /// The store was unreadable; the old database was moved aside and a
    /// fresh one started. `quarantine_dir` is where the old one is --
    /// §3 of the risk document: without this, auto-recovering without
    /// asking first would not be defensible.
    Recovered { quarantine_dir: std::path::PathBuf },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AuditHealth {
    /// RFC-047 PR-047-D, §3.2 rule 1: whether the store currently
    /// *opens*. Cleared only by a successful open -- a successful write
    /// does not cure an open failure, since the two are different
    /// capabilities.
    open_status: AuditHealthStatus,
    /// §3.2 rule 1's other half: whether the store currently *accepts
    /// writes*. Cleared only by a successful write. Kept as a separate
    /// flag from `open_status` specifically because the naive fix --
    /// one shared flag, cleared by any success -- would let a real,
    /// current write failure be erased by an unrelated successful open
    /// (measured 2026-09-02: `record_failure(Busy)` then an ordinary
    /// open left the board falsely claiming health).
    write_status: AuditHealthStatus,
    /// §3.2 rule 2: session history, covering both kinds of failure.
    /// Never cleared within a session by anything in this crate --
    /// not by a later success of either kind, and not by
    /// [`Self::clear_open_failure`]/[`Self::clear_write_failure`],
    /// which today (pre-D) zeroed it and silently discarded the same
    /// history on the recovery path. `status()` answers "can this
    /// session record *right now*"; this answers "did it ever fail
    /// this session," and the two must not share one field or clearing
    /// one clears the other.
    failure_count: u32,
    last_failure: Option<AuditStoreErrorReason>,
    last_recovery: Option<AuditRecoveryDisclosure>,
}

impl AuditHealth {
    /// §3.2 rule 1: answers only *can this session record right now* --
    /// `Degraded` if either capability is currently down, regardless of
    /// which. Not a latch: each capability clears on the success that
    /// actually cures it (see the field docs on `open_status`/
    /// `write_status`).
    pub fn status(&self) -> AuditHealthStatus {
        if self.open_status == AuditHealthStatus::Degraded
            || self.write_status == AuditHealthStatus::Degraded
        {
            AuditHealthStatus::Degraded
        } else {
            AuditHealthStatus::Healthy
        }
    }

    pub fn failure_count(&self) -> u32 {
        self.failure_count
    }

    pub fn last_failure(&self) -> Option<AuditStoreErrorReason> {
        self.last_failure
    }

    /// RFC-047 PR-047-B. `None` until a recovery has actually happened
    /// this session; never cleared afterward by anything in this crate
    /// -- a durably-visible fact for the rest of the session, not a
    /// toast, matching §3's "the path is the condition, not the
    /// courtesy" (a disclosure a user could miss is not much of one).
    pub fn last_recovery(&self) -> Option<&AuditRecoveryDisclosure> {
        self.last_recovery.as_ref()
    }

    /// RFC-047 PR-047-D: the store did not *open*. The shell seam
    /// (`open_audit_store_recording_failure`, `tekstide` crate) is the
    /// only caller -- distinct from [`Self::record_write_failure`],
    /// which `AuditCoordinator`'s own write paths call, so the two
    /// capabilities stay independently clearable per §3.2 rule 1.
    pub fn record_open_failure(&mut self, reason: AuditStoreErrorReason) {
        self.open_status = AuditHealthStatus::Degraded;
        self.failure_count = self.failure_count.saturating_add(1);
        self.last_failure = Some(reason);
    }

    /// RFC-047 PR-047-D: a write to an already-open store failed --
    /// `AuditCoordinator::append_required`/`append_observation`'s own
    /// failure paths call this, never `record_open_failure`, since a
    /// write failure says nothing about whether the store still opens.
    pub fn record_write_failure(&mut self, reason: AuditStoreErrorReason) {
        self.write_status = AuditHealthStatus::Degraded;
        self.failure_count = self.failure_count.saturating_add(1);
        self.last_failure = Some(reason);
    }

    /// §3.2 rule 1: a successful open cures an open failure, and only
    /// an open failure -- a real, current write failure must survive
    /// this call unchanged, which is the property the naive one-flag
    /// fix breaks. `failure_count`/`last_failure` are untouched: session
    /// history is not what this clears (rule 2).
    pub fn clear_open_failure(&mut self) {
        self.open_status = AuditHealthStatus::Healthy;
    }

    /// §3.2 rule 1's other half: a successful write cures a write
    /// failure, and only a write failure. Same history exemption as
    /// [`Self::clear_open_failure`].
    pub fn clear_write_failure(&mut self) {
        self.write_status = AuditHealthStatus::Healthy;
    }

    /// RFC-047 PR-047-B, §3.1 of the risk document (added response 358,
    /// required R1): the disclosure alone. Call this whenever a
    /// resume/recover **mechanically happened** -- the rename or the
    /// resume really occurred and a usable store came back -- regardless
    /// of whether recording that fact into the durable store also
    /// succeeded. §4 governs `status` separately (see
    /// [`Self::record_open_failure`]/[`Self::clear_open_failure`]); this
    /// method never touches it. **Failing to attest a rename does not
    /// un-rename it** -- the collision §3.1 exists to resolve is exactly
    /// a caller that let a failed record-write suppress this call too,
    /// leaving a working store with a moved history and no way to find
    /// it.
    ///
    /// `last_recovery` is untouched by later failures -- it is history,
    /// not a live gauge. A second recovery this session replaces it with
    /// the newer fact, which is correct: "here's what most recently
    /// happened," not a log of every event.
    pub fn record_recovery(&mut self, disclosure: AuditRecoveryDisclosure) {
        self.last_recovery = Some(disclosure);
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditActionResult<T> {
    pub value: T,
    pub audit_status: AuditObservationStatus,
}

/// RFC-039 PR-039-C: `record_safe_close_decision`'s one parameter --
/// phase *two* of the two-phase shape `Closed` requires
/// (`record_safe_close_authorized` above is phase one, called earlier
/// with the same `operation_id`). Shaped so the `operation_id`/outcome
/// pairing `valid_safe_close` requires (`Authorized`/`Applied`/`Failed`
/// need one, `Cancelled` must have none) is enforced by construction
/// rather than left for the caller to get right by hand -- the same
/// reasoning behind this project's other recent move from a
/// runtime-checked invariant to one the type system makes
/// unrepresentable. `Cancelled` never has a phase-one call at all -- no
/// operation began, so there is nothing to authorize.
///
/// **RFC-079: `Closed` carries what the close learned as a three-state
/// [`TerminalSessionConfirmation`] plus whether the close completed -- no longer a bare
/// `bool`.** The `bool` this field used to be could not say *which* of two states a `false`
/// meant: a session that was checked and could not be confirmed empty, or no session ever
/// enumerated. The producer then had to infer the difference, which is exactly the
/// information that was lost, and a close with nothing to check was recorded `Failed`.
/// The mapping to an outcome is `safe_close_closed_outcome`; its table is pinned by a
/// test for every combination.
///
/// **History of the field this replaced: `terminal_session_confirmed_empty`, renamed again from
/// `terminal_process_groups_confirmed_empty`** (itself renamed from
/// `fully_confirmed`, `safe-close-confirmation-honesty.md`) **by RFC-043
/// PR-043-C, and not only renamed this time -- rewired to a different,
/// more honest source of truth.** The old field was *computed*, in
/// `shell.rs`, by matching `Terminated`'s own outcome variant
/// (`Exited`/`TerminatedBySignal`/`KilledAfterTimeout` counted as
/// confirmed, `OrphanedUnknown`/`Failed` did not) -- an inference from a
/// *different* fact than the one this field claims. This value now
/// comes directly from [`crate::runtime::terminal::TerminalRuntimeEvent::SessionConfirmedEmpty`]'s
/// own `confirmed` field instead: RFC-043 D3's real, independent
/// re-enumeration of the *whole session*, taken immediately before
/// `request_terminate` returns, not derived from which signal ended up
/// terminating the leader.
///
/// **This is a strictly stronger claim than the old field made, not
/// merely a renamed version of the same one.** The old inference could
/// not see a backgrounded job (`cmd &`) that survived in its own
/// process group *inside* the same session -- `request_terminate` used
/// to signal only the leader's own group, so `Exited`/`TerminatedBySignal`/
/// `KilledAfterTimeout` on the leader said nothing about a sibling job.
/// RFC-043 D1/D2 changed what gets signaled and enumerated to the whole
/// **session**, and D3's `SessionConfirmedEmpty` is a real re-scan of
/// that same session -- a surviving backgrounded job is a session member
/// step 4 would find, making `confirmed` correctly `false` in exactly
/// the case the old field's name (and every rename before this one)
/// warned readers not to assume it covered.
///
/// **What remains outside the claim, by design, is only a process that
/// left the session entirely** (`setsid`; a `nohup` or `disown` job stays
/// in the session and is ended): it is invisible to this session's own
/// enumeration, because the session is the boundary (RFC-043 D2). That is
/// a limit of the close, not an opt-out it offers, and not a gap this
/// field's honesty is compromised by. `false` also still covers the
/// mundane cases the old field did: a project-tracked terminal with no
/// live pane, or `request_terminate` erroring before emitting any
/// events at all.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SafeCloseDecision {
    Closed {
        operation_id: AuditOperationId,
        /// What the close learned about its own live terminal sessions.
        terminal_session: TerminalSessionConfirmation,
        /// Whether the project was actually closed. **Not redundant with
        /// `terminal_session`, and not to be dropped**: it is what keeps a close that did
        /// *not* go through from being recorded as confirmed (or as nothing-to-confirm). The
        /// `&& closed` the GUI used to apply by hand before collapsing the state to a `bool`
        /// lived in a conjunction; it is a field now so the mapping has to state every
        /// combination (see `safe_close_closed_outcome`).
        close_completed: bool,
    },
    Cancelled,
    /// RFC-066 D10/Amendment 1: the assessment already blocked the close -- a dirty file, a
    /// pending approval, a review-ready change -- before any confirmation was ever offered.
    /// Distinct from both siblings: `Cancelled` means the user actively declined a close
    /// that *was* offered, and `Closed`'s own `Failed` outcome implies a close was
    /// attempted and did not finish. Neither is true here. No `operation_id`, for the
    /// identical reason `Cancelled` carries none: no live-work operation ever began for
    /// this decision to be a phase of.
    Blocked,
}

/// What a project close learned about its own live terminal sessions, as a three-way
/// distinction a single `bool` could not make (the containment-watch decision, 2026-11-18;
/// moved here from the GUI crate by RFC-079 so there is **one** definition, defined in core
/// and used by the GUI, not mirrored). That gap was real, not hypothetical: the accumulator
/// used to initialise at `true` and never correct it when there was no live terminal -- a
/// project whose only live work is an active agent run with no terminal of its own opens the
/// close's confirmation modal, runs the termination loop zero times, and returned the
/// hopeful default as if every session had been checked and confirmed empty.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalSessionConfirmation {
    /// No live terminal needed checking at all (including: no project found by this id).
    /// Not a claim of confirmation or of its absence -- there was nothing here to confirm.
    NothingToCheck,
    /// At least one live terminal was checked, and every one's session was confirmed empty.
    Confirmed,
    /// At least one live terminal was checked, and at least one session could not be
    /// confirmed empty -- a real survivor, a missing pane, or the enumeration itself failing
    /// all read the same here: "say what is known, not more".
    NotConfirmed,
}

/// RFC-079 D2: the outcome a [`SafeCloseDecision::Closed`] is recorded as. **Exhaustive over
/// both inputs, no wildcard arm**: a new state is a compile error here, not a silent
/// `Failed`.
///
/// - A close that **did not complete** is `Failed` whatever the session check found: a
///   close was attempted and did not finish, and a check that ran is not a claim the close
///   went through. Review 695 Required 2 and the old `&& closed` kept this true by
///   accident; it is stated by design here. (The assessment-blocked refusal reaches this
///   with `NothingToCheck` and stays `Failed`, as RFC-079 requires.)
/// - A close that **completed** with every checked session confirmed empty is `Applied`.
/// - A close that completed but whose session could **not** be confirmed empty is `Failed`.
/// - A close that completed with **no session to check** is `NothingToConfirm` -- the case
///   that used to be recorded `Failed`.
fn safe_close_closed_outcome(
    terminal_session: TerminalSessionConfirmation,
    close_completed: bool,
) -> AuditOutcome {
    match (close_completed, terminal_session) {
        (false, TerminalSessionConfirmation::NothingToCheck)
        | (false, TerminalSessionConfirmation::Confirmed)
        | (false, TerminalSessionConfirmation::NotConfirmed) => AuditOutcome::Failed,
        (true, TerminalSessionConfirmation::Confirmed) => AuditOutcome::Applied,
        (true, TerminalSessionConfirmation::NotConfirmed) => AuditOutcome::Failed,
        (true, TerminalSessionConfirmation::NothingToCheck) => AuditOutcome::NothingToConfirm,
    }
}

/// RFC-046 PR-046-B, D2: no longer `Clone`/`Eq`/`PartialEq` -- forced by
/// `approval_endpoint` below, since `ApprovalChannelEndpoint` holds a
/// live `UnixListener` and implements neither. Nothing outside this
/// crate compared or cloned a value of this type before this change
/// (checked, not assumed): the only real caller today is this
/// producer's own test suite, which reads fields, not derived traits.
#[derive(Debug)]
pub struct AuditedAgentLaunch {
    agent_run_id: AgentRunId,
    terminal_id: TerminalId,
    operation_id: AuditOperationId,
    adapter_profile_ref: AuditReference,
    pub runtime_events: Vec<TerminalRuntimeEvent>,
    /// RFC-046 PR-046-B, D2: what production's own
    /// `launch_agent_run_with_runtime` already returns and
    /// `register_approval_channel` (`tekstide` crate) already consumes
    /// by value -- adopting the audited path must not silently drop
    /// this. `None` today (`Supervised`, this project's only real
    /// profile, never binds one), and `what-an-unrecorded-launch-means.md`
    /// §4 is explicit that `None` must not make the carrying test
    /// optional: the failure this guards against is command approval
    /// quietly not existing the day a `Managed` profile ships, with
    /// nothing in that day's diff naming why.
    pub approval_endpoint: Option<ApprovalChannelEndpoint>,
}

impl AuditedAgentLaunch {
    pub fn agent_run_id(&self) -> &AgentRunId {
        &self.agent_run_id
    }

    pub fn terminal_id(&self) -> &TerminalId {
        &self.terminal_id
    }

    pub fn operation_id(&self) -> &AuditOperationId {
        &self.operation_id
    }

    /// RFC-048 D5/D6: the four ids a termination record needs, separated from
    /// the launch's one-shot payload so a caller can **keep** them.
    ///
    /// `AuditedAgentLaunch` cannot be retained: `runtime_events` and
    /// `approval_endpoint` are consumed at the launch, and the endpoint owns a
    /// live listener. Production therefore dropped the whole value — including
    /// the `operation_id` — and had nothing to write a `Terminated` phase
    /// against, since the store admits one only after a `started` phase for the
    /// **same** operation id.
    pub fn identity(&self) -> AuditedAgentRunIdentity {
        AuditedAgentRunIdentity {
            agent_run_id: self.agent_run_id.clone(),
            terminal_id: self.terminal_id.clone(),
            operation_id: self.operation_id.clone(),
            adapter_profile_ref: self.adapter_profile_ref.clone(),
        }
    }
}

/// RFC-048: what a launch must remember about itself in order for its **ending**
/// to be recordable — the run, its terminal, and the operation id and profile
/// reference the `Started` phase was written with.
///
/// Carries no runtime payload, deliberately: §2 of
/// `what-a-termination-record-must-not-claim.md` keeps exit statuses, signal
/// numbers and `BoundedRuntimeSummary` text out of the record, and a type that
/// cannot hold them is a stronger guarantee than a producer that declines to
/// read them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditedAgentRunIdentity {
    pub agent_run_id: AgentRunId,
    pub terminal_id: TerminalId,
    pub operation_id: AuditOperationId,
    pub adapter_profile_ref: AuditReference,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuditIntegrationError {
    RequiredAuditUnavailable(AuditStoreErrorReason),
    InvalidTypedContext,
    AgentLaunch(ProjectAgentRuntimeLaunchError),
}

/// RFC-081 work order, 742 round 3: **a revoke does not need the audit store.**
///
/// Taking trust away is the safe direction, and RFC-047 D4's rule is that a
/// broken audit store makes an action *unrecorded*, not *refused*. The shell's
/// revoke handler used to return before touching the project when the store
/// would not open, so the button did nothing, said nothing, and the session,
/// the saved list and the next start all kept the trust the user had taken
/// away (since `0.10.0`).
///
/// This is the revoke for that case: the project becomes `Revoked` in memory,
/// with nothing written to a store there is none to write to. The caller keeps
/// the open failure the open already recorded on [`AuditHealth`], and saves the
/// project's entry so the next start restores nothing.
pub fn revoke_project_trust_without_a_store(project: &mut ProjectSession) {
    project.revoke_trust("workspace trust revoked (the audit store was unavailable)");
}

/// RFC-081 work order, 742 round 4: **a grant does not need the audit store
/// either.** The same rule as [`revoke_project_trust_without_a_store`], for the
/// other direction: the project becomes `Trusted` in memory, for this session
/// only, and **nothing is written**, not even an `Authorized` row, because there
/// is no store to write to. The caller records the open failure on
/// [`AuditHealth`] (the open already did), tells the user, and must not write
/// `Trusted` to the saved list: the file says `Trusted` only after a recorded
/// grant.
pub fn grant_project_trust_without_a_store(project: &mut ProjectSession) {
    project.grant_trust(
        "workspace trust granted for this session only (the audit store was unavailable)",
    );
}

pub struct AuditCoordinator<'a> {
    writer: &'a mut dyn AuditRecordWriter,
    health: &'a mut AuditHealth,
}

impl<'a> AuditCoordinator<'a> {
    pub fn new(store: &'a mut AuditStore, health: &'a mut AuditHealth) -> Self {
        Self {
            writer: store,
            health,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_writer(
        writer: &'a mut dyn AuditRecordWriter,
        health: &'a mut AuditHealth,
    ) -> Self {
        Self { writer, health }
    }

    /// RFC-081 work order, 742 round 4: **a grant takes effect whether or not it
    /// can be recorded**, and lasts for this session only when it was not.
    ///
    /// RFC-047 D4: a broken audit store makes an action *unrecorded*, not
    /// *refused*, and the grant dialog says so. Until round 4 the `Authorized`
    /// row was required, so a store that would not take it refused the grant
    /// without a word. It is now best-effort, as RFC-046 made it for agent runs.
    ///
    /// * `Authorized` is written first. If it is **not** written, the grant still
    ///   happens and **no `Applied` row is attempted**: the trail may be absent,
    ///   never inconsistent (an `Applied` with no `Authorized`).
    /// * If it is written, the grant happens and `Applied` follows.
    ///
    /// **`audit_status` is `Persisted` only when the `Applied` grant row was
    /// written**, which is what "recorded" means: only a recorded grant is one
    /// the next start can restore (`has_applied_trust_grant`). Anything else is
    /// `Degraded`, and the caller must not write `Trusted` to the saved list.
    pub fn grant_project_trust(&mut self, project: &mut ProjectSession) -> AuditActionResult<()> {
        let operation_id = AuditOperationId::new_uuid();
        let mut authorization = trust_record(
            project,
            AuditOutcome::Authorized,
            AuditActionKind::TrustGrant,
        );
        authorization.operation_id = Some(operation_id.clone());
        let authorized = self.append_observation(&authorization);

        project.grant_trust("workspace trust granted");

        if authorized != AuditObservationStatus::Persisted {
            return AuditActionResult {
                value: (),
                audit_status: AuditObservationStatus::Degraded,
            };
        }

        let mut applied = authorization;
        applied.event_id = AuditEventId::new_uuid();
        applied.outcome = AuditOutcome::Applied;
        applied.operation_id = Some(operation_id);
        let audit_status = self.append_observation(&applied);

        AuditActionResult {
            value: (),
            audit_status,
        }
    }

    pub fn revoke_project_trust(&mut self, project: &mut ProjectSession) -> AuditActionResult<()> {
        project.revoke_trust("workspace trust revoked");
        let record = trust_record(project, AuditOutcome::Applied, AuditActionKind::TrustRevoke);
        let audit_status = self.append_observation(&record);
        AuditActionResult {
            value: (),
            audit_status,
        }
    }

    /// RFC-033 PR-033-D: `transcript_purge`'s first producer.
    /// `what-purge-must-remove.md`: "Record that a purge occurred and
    /// its scope. Never a path, never a byte count." `valid_transcript_purge`
    /// only permits `Completed`/`Failed` -- no `Authorized`/`Applied`
    /// pair the way `grant_project_trust` uses, and `operation_id` must
    /// be `None` -- so there is no schema-representable "refused
    /// because we could not pre-authorize it" state here, unlike
    /// granting trust. This is the family's own `valid_*` function
    /// already settling a question that looked like a judgement call
    /// (the task breakdown's own warning, per PR-023-D's precedent):
    /// the schema was designed for a record-after-the-fact family, not
    /// a pre-authorized one, because a purge is performed and then
    /// reported, not authorized in advance the way a future grant is.
    ///
    /// So `ProjectSession::purge_project_transcripts` (already real,
    /// already tested, untouched by this slice) runs first; this
    /// records what happened -- `Completed` on success, `Failed` on
    /// error -- the same "record what happened, do not gate on
    /// recording it" shape [`Self::revoke_project_trust`] already uses,
    /// for the same reason: the deletion this documents has already
    /// taken effect on the real filesystem by the time this runs, so a
    /// failed audit write cannot and should not roll it back.
    /// Best-effort (`append_observation`).
    ///
    /// `subject_ref` is the one place this record can state scope at
    /// all -- `valid_transcript_purge` forces `subject_kind:
    /// Some(Transcript)`, and the crate-wide `subject_kind.is_some() ==
    /// subject_ref.is_some()` invariant then forces `subject_ref:
    /// Some(..)` too, unlike `sensitive_config_changed_record`'s own
    /// family, where `subject_kind` is forced `None` and `subject_ref`
    /// is therefore structurally unable to hold anything at all. This
    /// slice only ever purges an entire project's transcripts (the task
    /// breakdown's own scope decision for PR-033-C), so the fixed
    /// literal `"project"` is the whole of what "scope" means today --
    /// a compile-time constant that names the purge's breadth without
    /// naming which transcript, the same "never a path" property
    /// `AuditReference`'s own bounded ASCII charset already enforces
    /// structurally for every family, not only this one.
    pub fn purge_project_transcripts(
        &mut self,
        project: &mut ProjectSession,
    ) -> AuditActionResult<Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError>> {
        let project_id = project.id().clone();
        let outcome = project.purge_project_transcripts();
        let record = transcript_purge_record(
            project_id,
            if outcome.is_ok() {
                AuditOutcome::Completed
            } else {
                AuditOutcome::Failed
            },
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
        );
        let audit_status = self.append_observation(&record);
        AuditActionResult {
            value: outcome,
            audit_status,
        }
    }

    /// RFC-049 D6 and §4: the policy cleanup's own record, as
    /// **`(AppPolicy, ExplicitCleanup)`** — the pairing RFC-013 reserved for
    /// this RFC before this RFC existed, and which had no producer until now.
    ///
    /// **A cleanup that deleted nothing writes nothing**, and returns `None`.
    /// The triggers D2 names are frequent — every agent-run launch and every
    /// project open — so a record per trigger would drown the family that
    /// matters in "the policy looked and did nothing".
    ///
    /// **Outcome, where the RFC does not decide it:** `Completed` when every
    /// deletion in the pass succeeded, `Failed` when any failed, even though
    /// others succeeded. A partial failure recorded as `Completed` would say
    /// the cleanup did what it set out to do, which is the false half of the
    /// statement; the record exists at all only because bytes really were
    /// removed. **Flagged for review** — the alternative, two records, needs a
    /// second event the frozen schema does not have.
    ///
    /// Best-effort like every other producer here: a cleanup that already
    /// deleted bytes is not undone by an audit store that cannot be written.
    pub fn record_transcript_policy_cleanup(
        &mut self,
        project_id: ProjectId,
        cleanup: &TranscriptRetentionCleanup,
    ) -> Option<AuditObservationStatus> {
        if !cleanup.removed_anything() && !cleanup.a_deletion_failed() {
            return None;
        }
        let record = transcript_purge_record(
            project_id,
            if cleanup.failures.is_empty() {
                AuditOutcome::Completed
            } else {
                AuditOutcome::Failed
            },
            AuditActorKind::AppPolicy,
            AuditActionSource::ExplicitCleanup,
        );
        Some(self.append_observation(&record))
    }

    /// RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §4:
    /// `safe_close_decision` never had a producer before this slice --
    /// RFC-031 scoped it out for the exact reason the RFC-039 handoff
    /// names, that the dialog which would call it did not exist.
    ///
    /// Phase one of two, for every close that goes ahead and has a terminal to end: after the user
    /// answered the dialog, or, when nothing in the project needed asking about (RFC-081 review 748:
    /// only idle shells), after the close action itself. `Authorized` records that the user took the
    /// close action in trusted UI. **It does not record whether a question was shown.** `Cancelled`,
    /// a close that was offered and declined, skips this call entirely and goes straight to
    /// [`Self::record_safe_close_decision`].
    /// `AuditStore`'s own append path enforces the two-phase shape at the
    /// schema level for any record carrying an `operation_id`: a second
    /// phase (`Applied`/`Failed`) with no matching `Authorized` record
    /// already persisted for that same `operation_id` is rejected
    /// (`MissingAuthorization`), the same `ManagedProcessLifecycle`
    /// discipline [`Self::launch_audited_agent_run`] below also follows
    /// -- this is that same shape, not a new one. This one is
    /// best-effort (`append_observation`) for both phases: closing this
    /// project's local session has no third-party-facing accountability
    /// property to protect (`purge_project_transcripts`'s own reasoning
    /// above applies unchanged), so gating a real termination sequence on
    /// whether the audit store happens to be open would cost the user
    /// the thing they asked for and buy nothing.
    pub fn record_safe_close_authorized(
        &mut self,
        project_id: ProjectId,
        operation_id: AuditOperationId,
    ) -> AuditObservationStatus {
        let mut record = DurableAuditRecordV1::new(
            AuditEventFamily::SafeCloseDecision,
            AuditOutcome::Authorized,
            AuditActionKind::SafeCloseTerminate,
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
        );
        record.project_id = Some(project_id);
        record.operation_id = Some(operation_id);
        self.append_observation(&record)
    }

    /// Phase two: records the decision itself (closed, or cancelled).
    /// Each individual terminal's own termination is
    /// [`Self::record_plain_terminal_terminated`]'s job, already called
    /// once per terminal before this runs -- the same "two separate
    /// facts, two separate records" division `purge_project_transcripts`
    /// above draws between "the deletion happened" and "here is what was
    /// deleted." Best-effort (`append_observation`), for the same reason
    /// [`Self::record_safe_close_authorized`] is: by the time this runs
    /// the project has already been removed (or the user has already
    /// declined), so a transient audit-write failure cannot and must not
    /// roll either back.
    pub fn record_safe_close_decision(
        &mut self,
        project_id: ProjectId,
        decision: SafeCloseDecision,
    ) -> AuditObservationStatus {
        let record = safe_close_decision_record(project_id, decision);
        self.append_observation(&record)
    }

    /// RFC-046 PR-046-A: renamed from `launch_managed_agent_run` (D4) --
    /// the old name described a compatibility level this function does
    /// not check (it accepts `Supervised` and `Managed` alike, rejecting
    /// only `Plain`); the new one names what it does, audits the launch,
    /// not a level it never inspects. `Plain` is rejected because it is
    /// the unsupervised passthrough -- deliberately out of scope, since
    /// nothing this function could write about a `Plain` run's own I/O
    /// would be trustworthy when that I/O is itself unenforced.
    ///
    /// **What this trail answers, and what it does not**
    /// (`what-an-unrecorded-launch-means.md` §5): *was an agent run
    /// launched in this project, when, and under which adapter profile.*
    /// It does **not** answer whether the run is still going, how it
    /// ended (D3; a termination record is RFC-048, reserved and not
    /// authored), or why a launch was refused beyond the one Restricted
    /// Mode case `record_restricted_mode_blocked` already covers (D5) --
    /// `RunLimitExceeded`/validation/plan-transition refusals never
    /// reach this function at all and record nothing.
    ///
    /// **D1: a launch never depends on this store.** The `Authorized`
    /// phase is `append_observation`, not `append_required` -- RFC-047
    /// D4 decided a broken audit store must not refuse an agent run,
    /// only leave it unrecorded, and PR-047-C already ships a notice
    /// saying exactly that above the launch button; wiring this producer
    /// with `append_required` would make that notice false.
    ///
    /// **§3: absent is permitted, inconsistent is not.** What the D1
    /// trade keeps is that no `Started`/`Failed` record can exist whose
    /// own `Authorized` was never persisted -- `AuditStore` enforces
    /// this at the schema level (`MissingAuthorization`), but this
    /// function does not lean on that as the mechanism: `authorization_
    /// persisted` gates both the `Failed` and `Started` writes below, so
    /// the store's own check is a backstop this producer should never
    /// actually need, not the thing doing the work.
    pub fn launch_audited_agent_run(
        &mut self,
        project: &mut ProjectSession,
        plan: AgentRunLaunchPlan,
        runtime: &mut TerminalRuntime,
    ) -> Result<AuditActionResult<AuditedAgentLaunch>, AuditIntegrationError> {
        if !plan_is_auditable(&plan) {
            return Err(AuditIntegrationError::InvalidTypedContext);
        }
        let adapter_profile_ref = AuditReference::new(plan.spec().profile_id()).expect(
            "plan_is_auditable already confirmed this profile id is a valid AuditReference",
        );
        let project_id = project.id().clone();
        let agent_run_id = plan.agent_run().id.clone();
        if plan.spec().project_id() != &project_id || plan.agent_run().project_id != project_id {
            return Err(AuditIntegrationError::InvalidTypedContext);
        }

        let (prepared, approval_endpoint) = project
            .prepare_agent_run_launch(plan)
            .map_err(AuditIntegrationError::AgentLaunch)?;

        let operation_id = AuditOperationId::new_uuid();
        let authorization = managed_process_record(
            project.id().clone(),
            agent_run_id.clone(),
            operation_id.clone(),
            adapter_profile_ref.clone(),
            AuditOutcome::Authorized,
        );
        let authorization_persisted =
            self.append_observation(&authorization) == AuditObservationStatus::Persisted;

        let launch = project.launch_prepared_agent_run_with_runtime(prepared, runtime);
        let (launched_agent_run_id, runtime_events) = match launch {
            Ok(launch) => launch,
            Err(error) => {
                if authorization_persisted {
                    let mut failed = managed_process_record(
                        project.id().clone(),
                        agent_run_id,
                        operation_id,
                        adapter_profile_ref,
                        AuditOutcome::Failed,
                    );
                    failed.reason_code = Some(AuditReasonCode::RuntimeFailure);
                    self.append_observation(&failed);
                }
                return Err(AuditIntegrationError::AgentLaunch(error));
            }
        };

        if launched_agent_run_id != agent_run_id {
            return Err(AuditIntegrationError::InvalidTypedContext);
        }
        let terminal_id = project
            .agent_runs()
            .iter()
            .find(|run| run.id == launched_agent_run_id && run.project_id == *project.id())
            .and_then(|run| run.terminal_id.clone())
            .filter(|terminal_id| {
                project
                    .terminal_session(terminal_id)
                    .is_some_and(|terminal| terminal.project_id == *project.id())
            })
            .ok_or(AuditIntegrationError::InvalidTypedContext)?;

        let audit_status = if authorization_persisted {
            let mut started = managed_process_record(
                project.id().clone(),
                launched_agent_run_id.clone(),
                operation_id.clone(),
                adapter_profile_ref.clone(),
                AuditOutcome::Started,
            );
            started.terminal_id = Some(terminal_id.clone());
            self.append_observation(&started)
        } else {
            AuditObservationStatus::Degraded
        };

        Ok(AuditActionResult {
            value: AuditedAgentLaunch {
                agent_run_id: launched_agent_run_id,
                terminal_id,
                operation_id,
                adapter_profile_ref,
                runtime_events,
                approval_endpoint,
            },
            audit_status,
        })
    }

    pub fn apply_managed_agent_terminal_outcome(
        &mut self,
        project: &mut ProjectSession,
        launch: &AuditedAgentLaunch,
        outcome: &TerminationOutcome,
    ) -> Result<AuditActionResult<()>, AuditIntegrationError> {
        self.apply_agent_terminal_outcome(project, &launch.identity(), outcome)
    }

    /// RFC-048: **apply the outcome and record the ending, in one call.**
    ///
    /// This is the shape §4 asks for. The alternative — apply here, record
    /// there — is the shape that has already cost this project twice, at the
    /// adapter launch site (response 390) and the command-line project open
    /// (response 397). A caller cannot take the first half and forget the
    /// second, because there is no first half to take.
    ///
    /// **The mapping is D1's**, and the silence is §1's:
    ///
    /// | Outcome | Record |
    /// | --- | --- |
    /// | `Exited` | `Terminated` / `ProcessExited` |
    /// | `TerminatedBySignal`, `KilledAfterTimeout` | `Terminated` / `ProcessTerminated` |
    /// | `Failed` | `Terminated` / `RuntimeFailure` |
    /// | `OrphanedUnknown` | **nothing**, `NotRequired` |
    ///
    /// A zero and a non-zero exit are the same record: whether the run
    /// *succeeded* is `AgentRunStatus`'s answer, and the trail says only that
    /// the process ended and how it was ended.
    ///
    /// **`OrphanedUnknown` writes nothing at all** — not a hedged `Terminated`,
    /// not a `Failed` phase. The runtime lost track of the process, so there is
    /// no ending anyone observed, and a durable record outlives the session that
    /// could have explained it. The trail of a detached run ends at `Started`,
    /// forever, and that is disclosed rather than left to be discovered.
    ///
    /// **Nothing from the outcome's payload reaches the record** (§2). The
    /// identity carries no exit status, signal number or `BoundedRuntimeSummary`
    /// — `Failed` and `OrphanedUnknown` carry summaries that can contain paths —
    /// and the reason code is the whole of the detail.
    ///
    /// **Best-effort** (D4/§3): `append_observation`. The outcome is applied
    /// before the write is attempted, so a store that cannot be written makes an
    /// ending unrecorded, never a termination refused.
    ///
    /// **Ordering is the store's job** (D6): `valid_managed_phase` admits
    /// `Terminated` only after a `started` phase for the same operation id, and
    /// this producer deliberately does not re-check it.
    pub fn apply_agent_terminal_outcome(
        &mut self,
        project: &mut ProjectSession,
        identity: &AuditedAgentRunIdentity,
        outcome: &TerminationOutcome,
    ) -> Result<AuditActionResult<()>, AuditIntegrationError> {
        let owns_links = project.agent_runs().iter().any(|run| {
            run.id == identity.agent_run_id
                && run.project_id == *project.id()
                && run.terminal_id.as_ref() == Some(&identity.terminal_id)
        }) && project
            .terminal_session(&identity.terminal_id)
            .is_some_and(|terminal| terminal.project_id == *project.id());
        if !owns_links {
            return Err(AuditIntegrationError::InvalidTypedContext);
        }

        project
            .apply_agent_terminal_outcome(&identity.agent_run_id, &identity.terminal_id, outcome)
            .map_err(AuditIntegrationError::AgentLaunch)?;

        let reason_code = match outcome {
            TerminationOutcome::Exited { .. } => AuditReasonCode::ProcessExited,
            // 2026-11-10: `CommittedToExit` joined here deliberately, not
            // given a new code of its own. It was going to get one
            // (`ProcessCommittedToExit`) until that turned out to need a
            // real schema migration -- `reason_code`'s own `CHECK`
            // constraint in `schema.rs`'s frozen v3 DDL enumerates every
            // allowed value, and v3 is a frozen, already-shipped version
            // the same way v1/v2 are, not something this slice should
            // edit in place. That migration is real work (a v4 DDL, a
            // `3 -> 4` `MigrationStep`, a convergence test) this
            // proposal was never reviewed to include, so: reuse
            // `ProcessTerminated` instead. The imprecision this carries
            // (whether the process ended by its own hand or because
            // something terminated it) is the same ambiguity
            // `KilledAfterTimeout` already carries here -- an automatic
            // escalation, not always a direct action either -- so this
            // is one more case of an existing imprecision, not a new
            // kind of one.
            TerminationOutcome::TerminatedBySignal { .. }
            | TerminationOutcome::KilledAfterTimeout { .. }
            | TerminationOutcome::CommittedToExit { .. } => AuditReasonCode::ProcessTerminated,
            // RFC-048 D1: a runtime failure **after the run started** is an
            // ending, and one the trail can state. Before this it was grouped
            // with `OrphanedUnknown` and recorded nothing, which said of an
            // observed failure what §1 says only of an unobserved one.
            TerminationOutcome::Failed { .. } => AuditReasonCode::RuntimeFailure,
            TerminationOutcome::OrphanedUnknown { .. } => {
                return Ok(AuditActionResult {
                    value: (),
                    audit_status: AuditObservationStatus::NotRequired,
                });
            }
        };

        let mut terminated = managed_process_record(
            project.id().clone(),
            identity.agent_run_id.clone(),
            identity.operation_id.clone(),
            identity.adapter_profile_ref.clone(),
            AuditOutcome::Terminated,
        );
        terminated.terminal_id = Some(identity.terminal_id.clone());
        terminated.reason_code = Some(reason_code);
        let audit_status = self.append_observation(&terminated);

        Ok(AuditActionResult {
            value: (),
            audit_status,
        })
    }

    pub fn open_project_text_document(
        &mut self,
        project: &mut ProjectSession,
        selected_relative_path: impl AsRef<Path>,
    ) -> Result<AuditActionResult<()>, ProjectContentError> {
        match project.open_text_document(selected_relative_path) {
            Ok(()) => Ok(AuditActionResult {
                value: (),
                audit_status: AuditObservationStatus::NotRequired,
            }),
            Err(error) => {
                if let Some(reason) = root_block_reason(&error, project) {
                    let record = root_access_blocked_record(project, reason);
                    self.append_observation(&record);
                }
                Err(error)
            }
        }
    }

    pub fn save_project_text_document(
        &mut self,
        project: &mut ProjectSession,
    ) -> Result<AuditActionResult<SaveDecision>, ProjectContentError> {
        match project.save_active_text_document() {
            Ok(decision) => Ok(AuditActionResult {
                value: decision,
                audit_status: AuditObservationStatus::NotRequired,
            }),
            Err(error) => {
                if let Some(reason) = root_block_reason(&error, project) {
                    let record = root_access_blocked_record(project, reason);
                    self.append_observation(&record);
                }
                Err(error)
            }
        }
    }

    /// RFC-021 `command_request`: a proposal arrived. Best-effort --
    /// nothing is being authorized yet at this point (no execution to
    /// gate), so a failure here degrades `AuditHealth` but does not block
    /// receipt of the proposal.
    pub fn record_command_request(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        let record = command_approval_record(
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            AuditActionKind::CommandRequest,
            AuditOutcome::Requested,
            None,
            AuditActorKind::AppPolicy,
            AuditActionSource::Adapter,
        );
        self.append_observation(&record)
    }

    /// Authorizes a `command_approve`/`command_edit_and_approve` decision.
    /// **Required**, per the RFC's fail-closed matrix ("audit append
    /// failure for the authorization blocks execution", the same
    /// precedent as `grant_project_trust`'s trust-grant authorization):
    /// if this returns `Err`, the caller must not apply the decision or
    /// send it back over the channel.
    pub fn authorize_command_decision(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
    ) -> Result<AuditOperationId, AuditIntegrationError> {
        let operation_id = AuditOperationId::new_uuid();
        let record = command_approval_record(
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            action_kind.into(),
            AuditOutcome::Authorized,
            Some(operation_id.clone()),
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
        );
        self.append_required(&record)?;
        Ok(operation_id)
    }

    /// Best-effort follow-up after `authorize_command_decision` succeeded:
    /// records whether the decision was actually delivered back to the
    /// adapter (`Applied`) or not (`Failed`, e.g. the adapter had already
    /// disconnected). The decision itself is already authorized and final
    /// by this point regardless of which outcome this call records.
    #[allow(clippy::too_many_arguments)]
    pub fn record_command_decision_outcome(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
        operation_id: AuditOperationId,
        delivered: bool,
    ) -> AuditObservationStatus {
        let outcome = if delivered {
            AuditOutcome::Applied
        } else {
            AuditOutcome::Failed
        };
        let record = command_approval_record(
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            action_kind.into(),
            outcome,
            Some(operation_id),
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
        );
        self.append_observation(&record)
    }

    /// RFC-021 PR-021-E2 response 116 Required 2: a proposal's claimed
    /// `cwd` disagreed with `verified_cwd`. Best-effort, matching
    /// `record_command_request`'s treatment -- classification and storage
    /// have already used `verified_cwd` alone by the time this is called,
    /// so a write failure here degrades `AuditHealth` but blocks nothing;
    /// the anomaly is purely an observability signal, never a gate.
    pub fn record_cwd_mismatch_anomaly(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        let record = command_approval_record(
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            AuditActionKind::CommandCwdMismatch,
            AuditOutcome::Anomaly,
            None,
            AuditActorKind::AppPolicy,
            AuditActionSource::Adapter,
        );
        self.append_observation(&record)
    }

    /// `command_reject`: a single best-effort write, no `operation_id` --
    /// per the schema, rejection has no authorize-then-apply phase at all,
    /// since rejecting is always the safe direction and gates no
    /// execution. Blocking a rejection on an audit-write failure would be
    /// perverse: it would force an already-safe outcome into limbo.
    pub fn record_command_reject(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        let record = command_approval_record(
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            AuditActionKind::CommandReject,
            AuditOutcome::Applied,
            None,
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
        );
        self.append_observation(&record)
    }

    /// Response 116 Q3's confirmation, recorded here rather than only in
    /// `qa-evidence.md` since this is exactly the property a future change
    /// to `AuditStore::append` must preserve: **this can never write a
    /// record and still return `Err`.** `AuditStore::append`
    /// (`audit/store.rs`) does all validation and insertion inside a
    /// single `rusqlite` transaction and only reports success after
    /// `transaction.commit()` itself succeeds; every error path (failed
    /// validation, a duplicate/conflict check, a failed `insert`, or a
    /// failed `commit`) returns before or without a successful commit, and
    /// an uncommitted `rusqlite::Transaction` rolls back on drop. So a
    /// caller retrying after `RequiredAuditUnavailable` (e.g. a retried
    /// `decide` after `AuditBlocked`) can never produce an orphaned
    /// `Authorized` record with no matching `Applied` -- the failed
    /// attempt left nothing behind to orphan.
    fn append_required(
        &mut self,
        record: &DurableAuditRecordV1,
    ) -> Result<(), AuditIntegrationError> {
        match self.writer.append_record(record) {
            Ok(()) => {
                self.health.clear_write_failure();
                Ok(())
            }
            Err(error) => {
                self.health.record_write_failure(error.reason);
                Err(AuditIntegrationError::RequiredAuditUnavailable(
                    error.reason,
                ))
            }
        }
    }

    fn append_observation(&mut self, record: &DurableAuditRecordV1) -> AuditObservationStatus {
        match self.writer.append_record(record) {
            Ok(()) => {
                self.health.clear_write_failure();
                AuditObservationStatus::Persisted
            }
            Err(error) => {
                self.health.record_write_failure(error.reason);
                AuditObservationStatus::Degraded
            }
        }
    }

    /// RFC-017 PR-017-F: `plain_terminal_observation`'s first producer.
    /// `project_id`/`terminal_id` are both real ids already assigned to
    /// an existing `TerminalSession`. **`Failed` is still never produced
    /// by this producer family**: `valid_plain_terminal` requires
    /// `terminal_id` for *every* outcome, so a launch failure -- which
    /// has no `TerminalSession` to name -- has no valid way to be
    /// recorded in this frozen schema at all. `Terminated` is
    /// [`Self::record_plain_terminal_terminated`], wired into the GUI's
    /// poll loop by the terminal-launch-UX handoff. Best-effort
    /// (`append_observation`), matching this family's own `Started` case
    /// never blocking the launch it observes.
    pub fn record_plain_terminal_started(
        &mut self,
        project_id: ProjectId,
        terminal_id: TerminalId,
    ) -> AuditObservationStatus {
        let record = plain_terminal_record(project_id, terminal_id, AuditOutcome::Started, None);
        self.append_observation(&record)
    }

    /// Terminal launch UX handoff: `plain_terminal_observation`'s second
    /// producer, closing the PR-017-F known limitation that only
    /// `Started` was ever reachable. `outcome` is the real
    /// `TerminationOutcome` a non-blocking exit check produced -- the
    /// same `TerminationOutcome`-to-`AuditReasonCode` mapping
    /// `apply_managed_agent_terminal_outcome` already established for
    /// `ManagedProcessLifecycle`, reused rather than re-decided: a clean
    /// exit is `ProcessExited`, a signal-caused end is
    /// `ProcessTerminated`. `OrphanedUnknown`/`Failed` are not audited
    /// here either, matching that same precedent's own choice --
    /// `NotRequired`, not a forced guess at a reason code for an outcome
    /// this ambiguous.
    pub fn record_plain_terminal_terminated(
        &mut self,
        project_id: ProjectId,
        terminal_id: TerminalId,
        outcome: &TerminationOutcome,
    ) -> AuditObservationStatus {
        let reason_code = match outcome {
            TerminationOutcome::Exited { .. } => AuditReasonCode::ProcessExited,
            // 2026-11-10: `CommittedToExit` joined here, reusing
            // `ProcessTerminated` rather than a new code -- see this
            // function's sibling (`apply_managed_agent_terminal_outcome`'s
            // own mapping above) for why a new code was considered and
            // rejected (it would need a real schema migration, which
            // this proposal was never reviewed to include). Kept
            // consistent with that site's choice rather than decided
            // separately here.
            TerminationOutcome::TerminatedBySignal { .. }
            | TerminationOutcome::KilledAfterTimeout { .. }
            | TerminationOutcome::CommittedToExit { .. } => AuditReasonCode::ProcessTerminated,
            TerminationOutcome::OrphanedUnknown { .. } | TerminationOutcome::Failed { .. } => {
                return AuditObservationStatus::NotRequired;
            }
        };
        let record = plain_terminal_record(
            project_id,
            terminal_id,
            AuditOutcome::Terminated,
            Some(reason_code),
        );
        self.append_observation(&record)
    }

    /// RFC-018 PR-018-D: `paste_blocked`'s first and only producer.
    /// `reason_code` is fixed at `PastePolicy` -- `valid_paste_blocked`
    /// does not distinguish *which* `TerminalInputDecisionReason`
    /// `evaluate` returned (control-containing, wrong-project,
    /// wrong-terminal, or trusted-UI-active all collapse to the same
    /// `outcome == Blocked` record), so this producer takes no argument
    /// for it -- there is nothing for a caller to get wrong by passing
    /// the wrong one. **No pasted content, clipboard text, or command
    /// text is ever a parameter here**: the frozen schema has no field
    /// for any of them, so the type signature makes it impossible to
    /// pass one in, not merely a discipline not to. Best-effort
    /// (`append_observation`), matching every other producer in this
    /// file: an audit write failing must never fail the paste
    /// refusal it observes.
    pub fn record_paste_blocked(
        &mut self,
        project_id: ProjectId,
        terminal_id: TerminalId,
    ) -> AuditObservationStatus {
        let record = paste_blocked_record(project_id, terminal_id);
        self.append_observation(&record)
    }

    /// RFC-031 PR-031-A: `restricted_mode_blocked`'s first and only
    /// producer. Observes a refusal that already happened -- the same
    /// shape [`Self::record_paste_blocked`] uses, not a combined
    /// action-plus-audit method like [`Self::grant_project_trust`],
    /// since there is no domain mutation to perform here: a blocked
    /// launch changes nothing to roll into the same call.
    /// `what-the-store-may-hold.md`'s own required leave: `subject_ref`
    /// is `None` -- this project's canonical path is untrusted,
    /// attacker-influenceable text, and nothing here escapes it on
    /// read. `reason_code` is fixed at `RestrictedMode`, the one code
    /// this family's frozen schema allows -- RFC-004 blocks nine
    /// distinct features and this cannot say which; that coarseness is
    /// the accepted trade, recorded in evidence rather than left for a
    /// reader to assume finer granularity exists.
    pub fn record_restricted_mode_blocked(
        &mut self,
        project_id: ProjectId,
    ) -> AuditObservationStatus {
        let record = restricted_mode_blocked_record(project_id);
        self.append_observation(&record)
    }

    /// RFC-031 PR-031-B: `project_added`'s first and only producer.
    /// Observes a session that already exists -- `add_project_session`
    /// (`tekstide-core::app`) already created it by the time a caller
    /// can reach `AddProjectOutcome::Added`, so there is nothing to
    /// perform here either. `subject_ref` is `None`: `project_id`
    /// already identifies the project, and a project's own display
    /// name/path is exactly the untrusted, attacker-influenceable text
    /// `what-the-store-may-hold.md` says not to put in the store.
    pub fn record_project_added(&mut self, project_id: ProjectId) -> AuditObservationStatus {
        let record = project_added_record(project_id);
        self.append_observation(&record)
    }

    /// RFC-082 slice A: `mimlys_task_start`'s producer. Observes a command the user gave that has
    /// **already been sent** (a record that cannot be written must not undo a task that exists --
    /// mimlys keeps its own record of it): best-effort, like every producer of an observation.
    /// `task` is the id mimlys gave when it made one (`applied`); `None` records that none is known
    /// to have been made (`failed`, with `RuntimeFailure` when mimlys refused or could not run, and
    /// `OutcomeUnknown` when the result is not known -- the deadline passed). The goal is never
    /// stored: it is the user's own text, and mimlys has it.
    pub fn record_mimlys_task_start(
        &mut self,
        project_id: ProjectId,
        result: MimlysStartResult,
    ) -> AuditObservationStatus {
        let record = mimlys_task_start_record(project_id, result);
        self.append_observation(&record)
    }

    /// RFC-082 slice A, Part 2: authorizes a decision on a mimlys request. `request` is
    /// `<task id>:<approval id>`, the full ids. The row carries no risk level (Tekstide did not
    /// rate mimlys's action) and no approval id (those are Tekstide's own).
    ///
    /// **An approval is held to its row, as command approval's is**
    /// ([`Self::authorize_command_decision`]): `Err` means the row could not be written and the
    /// caller must not send the decision. **A reject, or a reject and halt, is not**, as command
    /// approval's reject is not ([`Self::record_command_reject`]): a record that cannot be written
    /// must never stop someone from refusing an action. Its row is best-effort, and `Ok(None)` says
    /// none was written: the caller sends the decision and attempts no closing row, which would
    /// have no `authorized` row to close. (Review 773, round 2, item 1.)
    pub fn authorize_mimlys_decision(
        &mut self,
        project_id: ProjectId,
        kind: MimlysDecisionKind,
        request: AuditReference,
    ) -> Result<Option<AuditOperationId>, AuditIntegrationError> {
        let operation_id = AuditOperationId::new_uuid();
        let record = mimlys_decision_record(
            project_id,
            kind,
            request,
            AuditOutcome::Authorized,
            None,
            Some(operation_id.clone()),
        );
        match kind {
            MimlysDecisionKind::Approve => {
                self.append_required(&record)?;
                Ok(Some(operation_id))
            }
            MimlysDecisionKind::Reject | MimlysDecisionKind::RejectAndHalt => Ok((self
                .append_observation(&record)
                == AuditObservationStatus::Persisted)
                .then_some(operation_id)),
        }
    }

    /// The closing row of a decision [`Self::authorize_mimlys_decision`] authorized. Best-effort,
    /// like [`Self::record_command_decision_outcome`]: the decision is already sent, and a record
    /// that cannot be written must not undo it.
    pub fn record_mimlys_decision_outcome(
        &mut self,
        project_id: ProjectId,
        kind: MimlysDecisionKind,
        request: AuditReference,
        operation_id: AuditOperationId,
        result: MimlysDecisionResult,
    ) -> AuditObservationStatus {
        let (outcome, reason) = match result {
            MimlysDecisionResult::Applied => (AuditOutcome::Applied, None),
            MimlysDecisionResult::DecidedElsewhere => (
                AuditOutcome::Blocked,
                Some(AuditReasonCode::DecidedElsewhere),
            ),
            MimlysDecisionResult::Refused => {
                (AuditOutcome::Failed, Some(AuditReasonCode::RuntimeFailure))
            }
            MimlysDecisionResult::OutcomeUnknown => {
                (AuditOutcome::Failed, Some(AuditReasonCode::OutcomeUnknown))
            }
        };
        let record = mimlys_decision_record(
            project_id,
            kind,
            request,
            outcome,
            reason,
            Some(operation_id),
        );
        self.append_observation(&record)
    }

    /// RFC-023 PR-023-D: `config_policy_increase`'s producer. Observes
    /// a change that has *already* been confirmed and applied by the
    /// time this is called -- there is no confirmation surface yet to
    /// call it from (M12 UI work), so, like `record_paste_blocked` and
    /// unlike `grant_project_trust`, this does not perform the change
    /// itself. Writes `Authorized` then `Applied` under one fresh
    /// `AuditOperationId`, the same two-stage shape
    /// `grant_project_trust` uses for the same reason: by the time
    /// either of these is called, the deliberate act (a confirmation
    /// dialog, in both cases) has already happened, so recording it as
    /// two linked stages in one call is complete and honest, not a
    /// fiction. Both writes are best-effort
    /// (`append_observation`, not `append_required`) -- this pack's own
    /// stated rule for every config producer: "audit-store availability
    /// is not guaranteed... a record that cannot be written must not
    /// break the action it was observing." `project_id` is always
    /// `None`: workspace configuration is not implemented (defaults +
    /// user-global only), so every config change today is global, with
    /// no project to attribute it to.
    pub fn record_sensitive_config_policy_increase(&mut self) -> AuditObservationStatus {
        let operation_id = AuditOperationId::new_uuid();
        let authorized = sensitive_config_changed_record(
            AuditActionKind::ConfigPolicyIncrease,
            AuditOutcome::Authorized,
            AuditActorKind::User,
            AuditActionSource::TrustedUi,
            Some(operation_id),
        );
        let _ = self.append_observation(&authorized);

        let mut applied = authorized;
        applied.event_id = AuditEventId::new_uuid();
        applied.outcome = AuditOutcome::Applied;
        self.append_observation(&applied)
    }

    /// RFC-023 PR-023-D: `config_policy_reduce`'s producer. Single
    /// stage -- `valid_config_change` fixes `outcome` to `Applied` and
    /// `operation_id` to `None` for this direction, matching RFC-023's
    /// own asymmetry: tightening never needs authorization, so there is
    /// no `Authorized` stage to write. `AppPolicy`/`PolicyEngine`, not
    /// `User`/`TrustedUi`: RFC-023 explicitly does not require a
    /// deliberate confirming act for this direction, so attributing it
    /// to a policy decision rather than a user click is accurate, not
    /// merely permitted by the schema's other allowed pairing.
    pub fn record_sensitive_config_policy_reduce(&mut self) -> AuditObservationStatus {
        let record = sensitive_config_changed_record(
            AuditActionKind::ConfigPolicyReduce,
            AuditOutcome::Applied,
            AuditActorKind::AppPolicy,
            AuditActionSource::PolicyEngine,
            None,
        );
        self.append_observation(&record)
    }
}

/// RFC-077 Stage 5, D5 move 2: `approval` is the one consumer of these
/// five methods outside `audit` itself, and it no longer names
/// `AuditCoordinator` directly -- it defines
/// [`crate::approval::CommandAuditRecorder`] for the five questions it
/// asks, and this impl is the provider orchestration supplies. Every
/// other caller of these same inherent methods (the ones below, called
/// directly as `AuditCoordinator::method(...)` from `tekstide::shell.rs`
/// and elsewhere) is unaffected -- this impl exists for the one consumer
/// that was reaching out of the module, not to replace the inherent
/// API.
impl crate::approval::CommandAuditRecorder for AuditCoordinator<'_> {
    fn record_command_request(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditCoordinator::record_command_request(
            self,
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
        )
    }

    fn record_cwd_mismatch_anomaly(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditCoordinator::record_cwd_mismatch_anomaly(
            self,
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
        )
    }

    fn authorize_command_decision(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
    ) -> Result<AuditOperationId, crate::approval::AuditIntegrationFailure> {
        AuditCoordinator::authorize_command_decision(
            self,
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            action_kind,
        )
        .map_err(|error| crate::approval::AuditIntegrationFailure::new(format!("{error:?}")))
    }

    fn record_command_decision_outcome(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
        operation_id: AuditOperationId,
        delivered: bool,
    ) -> AuditObservationStatus {
        AuditCoordinator::record_command_decision_outcome(
            self,
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
            action_kind,
            operation_id,
            delivered,
        )
    }

    fn record_command_reject(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditCoordinator::record_command_reject(
            self,
            project_id,
            agent_run_id,
            approval_id,
            risk_level,
        )
    }
}

fn trust_record(
    project: &ProjectSession,
    outcome: AuditOutcome,
    action_kind: AuditActionKind,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::TrustChange,
        outcome,
        action_kind,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(project.id().clone());
    record
}

/// [`AuditCoordinator::purge_project_transcripts`]'s own record --
/// `subject_ref: "project"` is a fixed literal, not derived from any
/// transcript's real identity or path; see that method's own doc
/// comment for why `subject_ref` cannot be `None` here and why
/// `"project"` is the whole of what this slice's own purge scope is.
///
/// RFC-049 D6: **the actor/source pairing is a parameter, not a second
/// near-identical constructor.** `valid_transcript_purge` already permits
/// `(User, TrustedUi | AppCommand)` and `(AppPolicy, ExplicitCleanup)`, and
/// §4 of `what-deleting-a-transcript-must-not-do.md` is why the difference
/// matters: a trail that cannot tell the product's own cleanup from a purge
/// the user clicked tells a later reader the user deleted their own data.
/// Everything else about the record — the fixed `"project"` scope, the
/// absent path and byte count — is identical for both, which is exactly why
/// one constructor with a parameter is the honest shape.
fn transcript_purge_record(
    project_id: ProjectId,
    outcome: AuditOutcome,
    actor_kind: AuditActorKind,
    action_source: AuditActionSource,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::TranscriptPurge,
        outcome,
        AuditActionKind::TranscriptPurge,
        actor_kind,
        action_source,
    );
    record.project_id = Some(project_id);
    record.subject_kind = Some(AuditSubjectKind::Transcript);
    record.subject_ref =
        Some(AuditReference::new("project").expect("\"project\" is a valid AuditReference"));
    record
}

/// `action_kind` is always `SafeCloseTerminate`, not a choice between it
/// and `SafeCloseAbandon` -- this producer is called only for a close that ends something: after
/// the user answered the dialog, or, when nothing in the project needed asking about (RFC-081
/// review 748: only idle shells), after the close action itself. `SafeCloseTerminate` names exactly
/// that: a close that had something to terminate. `subject_kind`/`subject_ref` stay `None`
/// (`valid_safe_close` permits either `None` or `AppResource`); the
/// project already has its own field on this record, and this decision
/// covers the whole project's terminals together, not one at a time --
/// naming any single one here would be arbitrary.
fn safe_close_decision_record(
    project_id: ProjectId,
    decision: SafeCloseDecision,
) -> DurableAuditRecordV1 {
    let (outcome, operation_id) = match decision {
        SafeCloseDecision::Closed {
            operation_id,
            terminal_session,
            close_completed,
        } => (
            safe_close_closed_outcome(terminal_session, close_completed),
            Some(operation_id),
        ),
        SafeCloseDecision::Cancelled => (AuditOutcome::Cancelled, None),
        // RFC-066 D10: the existing, dedicated outcome for "the described action did not
        // proceed" (`AuditOutcome::Blocked`'s own doc) -- not `Failed`, which implies an
        // attempt, and not `Cancelled`, which implies an offer the user declined.
        SafeCloseDecision::Blocked => (AuditOutcome::Blocked, None),
    };
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::SafeCloseDecision,
        outcome,
        AuditActionKind::SafeCloseTerminate,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(project_id);
    record.operation_id = operation_id;
    record
}

/// `reason_code` is only ever `Some` for `Failed`/`Terminated` --
/// `valid_plain_terminal` requires the opposite (`None` for `Started`,
/// `Some` otherwise). `Started` (`record_plain_terminal_started`) and
/// `Terminated` (`record_plain_terminal_terminated`) both call this;
/// `Failed` still has no caller (see `record_plain_terminal_started`'s
/// own doc for why it structurally cannot).
fn plain_terminal_record(
    project_id: ProjectId,
    terminal_id: TerminalId,
    outcome: AuditOutcome,
    reason_code: Option<AuditReasonCode>,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::PlainTerminalObservation,
        outcome,
        AuditActionKind::PlainTerminalLifecycle,
        AuditActorKind::Runtime,
        AuditActionSource::RuntimeObserver,
    );
    record.project_id = Some(project_id);
    record.terminal_id = Some(terminal_id);
    record.reason_code = reason_code;
    record
}

/// `valid_paste_blocked` fixes `outcome`, `action_kind`, `actor_kind`,
/// `action_source`, and `reason_code` all to a single combination --
/// unlike `plain_terminal_record`, there is nothing here for a caller
/// to choose, so this function takes no outcome/reason parameters at
/// all.
fn paste_blocked_record(project_id: ProjectId, terminal_id: TerminalId) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::PasteBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::TerminalPaste,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(project_id);
    record.terminal_id = Some(terminal_id);
    record.reason_code = Some(AuditReasonCode::PastePolicy);
    record
}

/// `valid_restricted_mode_blocked` fixes every field but `project_id` --
/// same shape as `paste_blocked_record`, one fewer domain link (no
/// `terminal_id`: a refused agent-run launch never reaches a terminal
/// at all).
fn restricted_mode_blocked_record(project_id: ProjectId) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::RestrictedModeBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::RestrictedFeature,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(project_id);
    record.reason_code = Some(AuditReasonCode::RestrictedMode);
    record
}

/// `valid_project_added` fixes `action_kind`/`outcome` and requires
/// `no_optional_context` -- nothing here to set beyond `project_id`.
/// `AuditActorKind::User` with `AuditActionSource::AppCommand`: the
/// real production caller is `boot()`'s CLI-argument path
/// (`crates/tekstide/src/main.rs`), which runs before any GUI widget
/// exists to make this `TrustedUi` -- closer to a startup directive
/// than an interactive click, and `AppCommand` is the schema's other
/// allowed source for a `User` actor (the same pairing
/// `ManagedAgentLaunch`'s own `Authorized` outcome accepts).
fn project_added_record(project_id: ProjectId) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::ProjectAdded,
        AuditOutcome::Applied,
        AuditActionKind::ProjectAdd,
        AuditActorKind::User,
        AuditActionSource::AppCommand,
    );
    record.project_id = Some(project_id);
    record
}

/// `valid_config_change` forces `subject_kind: None`, and a separate,
/// crate-wide invariant (`DurableAuditRecordV1::validate`) forces
/// `subject_kind.is_some() == subject_ref.is_some()` -- so `subject_ref`
/// is not merely left `None` by convention here, it is **structurally
/// unable to hold anything** for this family. That matters for
/// `SecuritySensitiveField::AgentProfiles`: a profile name is
/// user-supplied text from the file, the same class as RFC-031's
/// `subject_ref` question and this RFC's own `key`-bounding work, and
/// the schema itself -- not a judgment call made here -- is what
/// prevents it from ever reaching the store. `project_id` is always
/// `None`, for the same reason `record_sensitive_config_policy_increase`'s
/// own doc states: no project to attribute a global config change to.
/// `operation_id` is the one field the two directions disagree on
/// (`Some` for increase, `None` for reduce), so it stays a parameter
/// rather than being fixed here.
fn sensitive_config_changed_record(
    action_kind: AuditActionKind,
    outcome: AuditOutcome,
    actor_kind: AuditActorKind,
    action_source: AuditActionSource,
    operation_id: Option<AuditOperationId>,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::SensitiveConfigChanged,
        outcome,
        action_kind,
        actor_kind,
        action_source,
    );
    record.reason_code = Some(AuditReasonCode::PolicyChanged);
    record.operation_id = operation_id;
    record
}

/// RFC-046 PR-046-C response 371 R1: whether [`AuditCoordinator::
/// launch_audited_agent_run`] will accept this plan for its own producer
/// role, rather than declining to audit it (`InvalidTypedContext`).
/// Exposed so a production call site can decide -- *before* `plan` is
/// moved into that function -- whether to route the launch there at all,
/// or straight to the unaudited fallback
/// (`ProjectSession::launch_agent_run_with_runtime`) instead of finding
/// out only after the fact. `Plain` is the unsupervised passthrough
/// RFC-046 deliberately places out of audit scope, not a malformed
/// state; a profile id outside `AuditReference`'s bounded charset is
/// unreachable today only because production hardcodes
/// `default_for_host()`, and RFC-045 is reserved to make it
/// reachable. Neither is a bug to crash on -- both mean "launch this
/// unaudited," the same as the audit store itself failing to open.
///
/// This mirrors the first two checks at the top of
/// `launch_audited_agent_run` exactly -- the two are meant to be edited
/// together, and that function's own first checks now call this rather
/// than repeating the logic, so they cannot drift apart silently.
pub fn plan_is_auditable(plan: &AgentRunLaunchPlan) -> bool {
    plan.spec().compatibility_level() != AgentCompatibilityLevel::Plain
        && AuditReference::new(plan.spec().profile_id()).is_some()
}

fn managed_process_record(
    project_id: ProjectId,
    agent_run_id: AgentRunId,
    operation_id: AuditOperationId,
    adapter_profile_ref: AuditReference,
    outcome: AuditOutcome,
) -> DurableAuditRecordV1 {
    let (actor_kind, action_source) = if outcome == AuditOutcome::Authorized {
        (AuditActorKind::User, AuditActionSource::TrustedUi)
    } else {
        (AuditActorKind::Runtime, AuditActionSource::RuntimeObserver)
    };
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::ManagedProcessLifecycle,
        outcome,
        AuditActionKind::ManagedAgentLaunch,
        actor_kind,
        action_source,
    );
    record.project_id = Some(project_id);
    record.agent_run_id = Some(agent_run_id);
    record.operation_id = Some(operation_id);
    record.adapter_profile_ref = Some(adapter_profile_ref);
    record
}

/// The two decisions that need an `operation_id` (RFC-021's
/// authorize-then-apply phase). `CommandReject` is deliberately not a
/// variant of `CommandDecisionActionKind` -- it never has an
/// `operation_id`, so `record_command_reject` does not take this type at
/// all.
impl From<CommandDecisionActionKind> for AuditActionKind {
    fn from(kind: CommandDecisionActionKind) -> Self {
        match kind {
            CommandDecisionActionKind::Approve => AuditActionKind::CommandApprove,
            CommandDecisionActionKind::EditAndApprove => AuditActionKind::CommandEditAndApprove,
        }
    }
}

/// What a `mimlys_task_start` row records. Only these shapes are values: the table holds no
/// other, and none carries the goal.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MimlysStartResult {
    /// A task was made; its id (mimlys's, shape-checked) is the subject.
    Applied { task: AuditReference },
    /// mimlys refused, or could not be run: no task was made.
    Refused,
    /// The command was sent and its result is not known: a task may or may not exist.
    OutcomeUnknown,
}

/// Which decision a mimlys decision row is for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MimlysDecisionKind {
    Approve,
    Reject,
    RejectAndHalt,
}

impl From<MimlysDecisionKind> for AuditActionKind {
    fn from(kind: MimlysDecisionKind) -> Self {
        match kind {
            MimlysDecisionKind::Approve => AuditActionKind::MimlysApprove,
            MimlysDecisionKind::Reject => AuditActionKind::MimlysReject,
            MimlysDecisionKind::RejectAndHalt => AuditActionKind::MimlysRejectAndHalt,
        }
    }
}

/// What a decision's closing row records. Only these shapes are values.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MimlysDecisionResult {
    /// mimlys took the decision.
    Applied,
    /// mimlys answered `state`: nothing was decided (`blocked`, `decided_elsewhere`).
    DecidedElsewhere,
    /// Any other refusal, or the program could not be run: nothing was decided.
    Refused,
    /// The deadline passed, the output could not be read, or the wait failed.
    OutcomeUnknown,
}

fn mimlys_decision_record(
    project_id: ProjectId,
    kind: MimlysDecisionKind,
    request: AuditReference,
    outcome: AuditOutcome,
    reason: Option<AuditReasonCode>,
    operation_id: Option<AuditOperationId>,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::Mimlys,
        outcome,
        kind.into(),
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(project_id);
    record.operation_id = operation_id;
    record.subject_kind = Some(AuditSubjectKind::MimlysRequest);
    record.subject_ref = Some(request);
    record.reason_code = reason;
    record
}

fn mimlys_task_start_record(
    project_id: ProjectId,
    result: MimlysStartResult,
) -> DurableAuditRecordV1 {
    let (outcome, subject, reason) = match result {
        MimlysStartResult::Applied { task } => (AuditOutcome::Applied, Some(task), None),
        MimlysStartResult::Refused => (
            AuditOutcome::Failed,
            None,
            Some(AuditReasonCode::RuntimeFailure),
        ),
        MimlysStartResult::OutcomeUnknown => (
            AuditOutcome::Failed,
            None,
            Some(AuditReasonCode::OutcomeUnknown),
        ),
    };
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::Mimlys,
        outcome,
        AuditActionKind::MimlysTaskStart,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(project_id);
    if let Some(task) = subject {
        record.subject_kind = Some(AuditSubjectKind::MimlysTask);
        record.subject_ref = Some(task);
    }
    record.reason_code = reason;
    record
}

#[allow(clippy::too_many_arguments)]
fn command_approval_record(
    project_id: ProjectId,
    agent_run_id: Option<AgentRunId>,
    approval_id: ApprovalId,
    risk_level: RiskLevel,
    action_kind: AuditActionKind,
    outcome: AuditOutcome,
    operation_id: Option<AuditOperationId>,
    actor_kind: AuditActorKind,
    action_source: AuditActionSource,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::CommandApproval,
        outcome,
        action_kind,
        actor_kind,
        action_source,
    );
    record.project_id = Some(project_id);
    record.agent_run_id = agent_run_id;
    record.approval_id = Some(approval_id);
    record.risk_level = Some(risk_level.into());
    record.operation_id = operation_id;
    record
}

fn root_access_blocked_record(
    project: &ProjectSession,
    reason: AuditReasonCode,
) -> DurableAuditRecordV1 {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::RootAccessBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::RootAccess,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(project.id().clone());
    record.reason_code = Some(reason);
    record
}

fn root_block_reason(
    error: &ProjectContentError,
    project: &ProjectSession,
) -> Option<AuditReasonCode> {
    let access = match error {
        ProjectContentError::Open(TextDocumentOpenError::Access(access)) => Some(access),
        ProjectContentError::Save(
            TextDocumentSaveError::Access(access) | TextDocumentSaveError::RootEscape(access),
        ) => Some(access),
        _ => None,
    }?;
    if access.project_id != *project.id() {
        return None;
    }
    map_root_reason(access)
}

fn map_root_reason(access: &FileAccessError) -> Option<AuditReasonCode> {
    match access.reason {
        FileAccessBlockedReason::RootEscape => Some(AuditReasonCode::RootEscape),
        FileAccessBlockedReason::SymlinkEscape => Some(AuditReasonCode::SymlinkEscape),
        _ => None,
    }
}
