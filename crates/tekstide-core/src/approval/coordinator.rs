//! RFC-021 PR-021-E1/E2: the trusted-context coordinator.
//!
//! This is where a `CommandProposal`'s untrusted claims meet the actual,
//! already-authenticated `AgentRun`/`ProjectSession` state that
//! `approval::channel` and `approval::risk` deliberately do not depend on.
//! Properties this module exists specifically to enforce:
//!
//! 1. **`CommandProposal::cwd()` is never trusted for classification.**
//!    Response 111 (PR-021-C re-review) and response 113 (PR-021-D
//!    re-review) both flagged this as a gap between two individually-
//!    correct scope decisions: B correctly declined path containment as
//!    out of scope for a protocol decoder; C correctly takes paths as
//!    given, since a pure classifier has no independent way to know the
//!    "true" cwd. Neither was wrong to stop there -- but if this module
//!    read `proposal.cwd()` and passed it (or anything derived from it)
//!    into `risk::classify` as the project root or the resolution base, an
//!    adapter could choose the frame its own command is judged in --
//!    concretely, a proposal claiming `cwd = "/"` could make an external
//!    absolute path look project-internal if `cwd()`'s value were ever
//!    used as (or to derive) the containment boundary. This module's
//!    public API makes that structurally unreachable: every function here
//!    that needs a cwd or a project root takes it as a separate,
//!    caller-supplied parameter sourced from real, already-verified
//!    context. **There is no code path in this module that reads
//!    `CommandProposal::cwd()` at all.** `receive_proposal` takes
//!    `&agent::VerifiedCwd`, not `&Path`, for its `verified_cwd` parameter
//!    (response 114 Q3 / response 115): `VerifiedCwd` has no public
//!    constructor accepting an arbitrary path, so a caller cannot even
//!    typecheck passing `proposal.cwd()` here by mistake -- the only way
//!    to obtain one is to have already gone through
//!    `agent::AgentRunLaunchValidator::validate`. **The import this
//!    requires, `use crate::agent::VerifiedCwd`, is permanent** --
//!    RFC-077 found no way to cut it without widening `from_validated`'s
//!    visibility past `agent/launch.rs`, which would let this module mint
//!    a `VerifiedCwd` itself and defeat the point; see `ARCHITECTURE.md`'s
//!    seventh invariant, "a privilege-bearing type's dependency is the
//!    privilege," and `rfcs/handoffs/077-the-capability-split/
//!    staging-derived-from-measured-cut-cost.md`'s "Stage 6 does not
//!    happen as scoped." The two capability-gate tests named there --
//!    `verified_cwd_from_validated_has_exactly_one_production_call_site`
//!    and `receive_proposal_still_requires_a_verified_cwd_not_a_raw_path`
//!    -- are what keep that true after this comment is out of date.
//! 2. **A repeated proposal id is rejected outright, not resolved
//!    inertly.** Response 114 Required 1: an earlier version of this
//!    module returned the *original*, possibly-already-decided request on
//!    a repeat -- which meant a caller holding the repeat's *new* argv
//!    could read an `ApprovedOnce` decision that was never granted for
//!    that argv at all, laundering approval for one command onto another.
//!    A repeat now gets `ReceiveOutcome::DuplicateRejected`, which carries
//!    no `ApprovalRequest` whatsoever -- there is no value to
//!    (mis)interpret as authorization, regardless of whether the repeat's
//!    argv happens to match the original.
//! 3. **A decision, once made, is final.** A repeated `decide` call
//!    (whether from a genuine retry or a replayed decision message)
//!    returns the existing terminal state unchanged rather than
//!    re-running anything or overwriting the first decision.
//! 4. **A proposal's claimed `cwd` is compared against `verified_cwd`,
//!    and a mismatch is recorded as a best-effort audit anomaly -- never
//!    trusted, never used for classification (point 1 above still holds
//!    absolutely), but not silently discarded either.** Response 116
//!    Required 2: `CommandProposal::cwd()` has exactly one honest use in
//!    this module -- evidence that an adapter's claim disagreed with
//!    reality, which is what a `command_cwd_mismatch` audit anomaly
//!    means. The comparison happens in `receive_proposal`, strictly after
//!    classification and storage have already used `verified_cwd` alone.
//!
//! Durable audit (via `AuditCoordinator`), the `CommandDecision` round
//! trip back over the wire, and edit-and-approve reclassification
//! (`implementation-handoff.md` §7 -- the audit record must describe what
//! was approved, not what was proposed) are all implemented as of
//! PR-021-E2. This module has no further deferred work; PR-021-F
//! (closeout) writes no product code.

use std::collections::HashMap;
use std::path::Path;

use crate::agent::VerifiedCwd;
use crate::domain::{
    AgentRunId, ApprovalDecision, ApprovalId, ApprovalRequest, AuditObservationStatus,
    AuditOperationId, CommandDecisionActionKind, ProjectId, RiskLevel,
};

use super::channel::{AcceptedProposal, ApprovalChannelError};
use super::protocol::{CommandDecision, DecisionOutcome, PROTOCOL_VERSION, ProposalId};
use super::risk;

/// RFC-077 Stage 5, D5 move 2: the five questions this module asks of
/// whatever records a command's audit trail -- named identically to the
/// inherent methods they replace, never a mirror of
/// `audit::AuditCoordinator`'s own wider API. `audit::AuditCoordinator`
/// is the provider orchestration supplies (its own `impl`, in
/// `audit/integration.rs`, next to the methods it delegates to).
pub trait CommandAuditRecorder {
    fn record_command_request(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus;

    fn record_cwd_mismatch_anomaly(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus;

    fn authorize_command_decision(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
    ) -> Result<AuditOperationId, AuditIntegrationFailure>;

    #[allow(clippy::too_many_arguments)]
    fn record_command_decision_outcome(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
        action_kind: CommandDecisionActionKind,
        operation_id: AuditOperationId,
        delivered: bool,
    ) -> AuditObservationStatus;

    fn record_command_reject(
        &mut self,
        project_id: ProjectId,
        agent_run_id: Option<AgentRunId>,
        approval_id: ApprovalId,
        risk_level: RiskLevel,
    ) -> AuditObservationStatus;
}

/// RFC-077 Stage 5: this module's own description of "audit integration
/// failed," carrying the real `audit::AuditIntegrationError`'s own
/// `Debug` text rather than the concrete type -- which itself depends on
/// `project::ProjectAgentRuntimeLaunchError`, a dependency this module
/// otherwise has none of. Loses no observable behaviour: nothing
/// downstream of [`DecideOutcome::AuditBlocked`] inspects this value's
/// structure today (`tekstide::shell.rs`'s own match treats every
/// non-`Decided` outcome identically), confirmed by reading that call
/// site before relying on it, not assumed from the type's own obscurity.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuditIntegrationFailure(String);

impl AuditIntegrationFailure {
    pub fn new(reason: impl Into<String>) -> Self {
        Self(reason.into())
    }

    pub fn reason(&self) -> &str {
        &self.0
    }
}

/// Review 774, U11: the recorder for a decision made when **there is no audit store to record in**
/// (it could not be opened). It is the honest "nothing can be written" of [`CommandAuditRecorder`]:
/// an **approval's** authorization is refused (`authorize_command_decision` is `Err`, so `decide`
/// returns [`DecideOutcome::AuditBlocked`] and nothing is sent: an approval is never sent without
/// its record), and every best-effort record, **a reject's included**, reports
/// [`AuditObservationStatus::Degraded`] and writes nothing. So a reject still reaches the AI CLI:
/// a record that cannot be written must never stop someone from refusing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct NoAuditStore;

impl CommandAuditRecorder for NoAuditStore {
    fn record_command_request(
        &mut self,
        _project_id: ProjectId,
        _agent_run_id: Option<AgentRunId>,
        _approval_id: ApprovalId,
        _risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditObservationStatus::Degraded
    }

    fn record_cwd_mismatch_anomaly(
        &mut self,
        _project_id: ProjectId,
        _agent_run_id: Option<AgentRunId>,
        _approval_id: ApprovalId,
        _risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditObservationStatus::Degraded
    }

    fn authorize_command_decision(
        &mut self,
        _project_id: ProjectId,
        _agent_run_id: Option<AgentRunId>,
        _approval_id: ApprovalId,
        _risk_level: RiskLevel,
        _action_kind: CommandDecisionActionKind,
    ) -> Result<AuditOperationId, AuditIntegrationFailure> {
        Err(AuditIntegrationFailure::new("there is no audit store"))
    }

    fn record_command_decision_outcome(
        &mut self,
        _project_id: ProjectId,
        _agent_run_id: Option<AgentRunId>,
        _approval_id: ApprovalId,
        _risk_level: RiskLevel,
        _action_kind: CommandDecisionActionKind,
        _operation_id: AuditOperationId,
        _delivered: bool,
    ) -> AuditObservationStatus {
        AuditObservationStatus::Degraded
    }

    fn record_command_reject(
        &mut self,
        _project_id: ProjectId,
        _agent_run_id: Option<AgentRunId>,
        _approval_id: ApprovalId,
        _risk_level: RiskLevel,
    ) -> AuditObservationStatus {
        AuditObservationStatus::Degraded
    }
}

/// The `requested_action_kind` recorded on every `ApprovalRequest` this
/// coordinator creates. RFC-021 defines exactly one proposal kind (a
/// command execution request); kept as a named constant rather than an
/// inline literal so a future second kind has one place to branch on.
const COMMAND_EXECUTION_ACTION_KIND: &str = "command_execution";

/// Result of [`ApprovalCoordinator::receive_proposal`].
#[derive(Clone, Debug)]
pub enum ReceiveOutcome {
    /// First time this `(AgentRunId, ProposalId)` pair has been seen: a
    /// fresh `Pending` request was created and classified. The
    /// classifier's reasons live on `request.risk_reasons` itself
    /// (response 115 Q2 -- relocated from a separate field here, since a
    /// caller that stores `request` and lets this `ReceiveOutcome` go out
    /// of scope still needs to answer "why" later).
    Created {
        // Boxed per clippy::large_enum_variant: `ApprovalRequest` is large
        // relative to `DuplicateRejected`'s single `ProposalId`, and this
        // enum is returned by value from `receive_proposal` on every call,
        // not just the rare duplicate case.
        request: Box<ApprovalRequest>,
        /// Whether the `command_request` audit event was durably
        /// recorded. Best-effort (response 113's/RFC's design: nothing is
        /// authorized yet at this point, so a failure here degrades
        /// `AuditHealth` but never blocks receipt of the proposal) --
        /// carried here so a caller can still observe degraded audit
        /// health without this module returning an error for a condition
        /// it does not treat as fatal.
        command_request_audit: AuditObservationStatus,
        /// Whether a `command_cwd_mismatch` anomaly was recorded, i.e.
        /// whether `accepted.proposal.cwd()` disagreed with
        /// `verified_cwd` at all (response 116 Required 2). `None` when
        /// the claim and the verified value agreed -- there is nothing to
        /// report, not a report this module withheld. `Some` carries
        /// whether the best-effort write itself succeeded, exactly like
        /// `command_request_audit`.
        cwd_mismatch_audit: Option<AuditObservationStatus>,
    },
    /// This proposal id was already seen for this run. **No
    /// `ApprovalRequest` is returned, regardless of whether the repeat's
    /// argv matches the original or not** (response 114 Required 1) -- a
    /// repeated proposal id is either an adapter bug or a replay, and
    /// neither should be serviceable by handing back a value a caller
    /// could read as authorization for whatever argv arrived this time.
    /// The duplicate's connection is dropped along with it (its
    /// `AcceptedProposal` is not retained), so no decision can ever be
    /// sent back over it either.
    DuplicateRejected { proposal_id: ProposalId },
    /// RFC-022 PR-022-E ("the arrival model"): the queue this proposal
    /// would join is already at its bound -- see [`ApprovalQueueLimits`]
    /// and [`ApprovalQueueLimitScope`]. Same shape as `DuplicateRejected`:
    /// no `ApprovalRequest` is created or returned, and the connection
    /// this proposal arrived on is dropped along with it, so nothing can
    /// later send a decision back over it either. "The queue" here means
    /// *live* entries only -- `Pending` and still connected (checked via
    /// [`AcceptedProposal::is_connection_still_open`]) -- an expired
    /// entry holds no file descriptor and is not counted against either
    /// bound, matching the fd-exhaustion rationale both limits exist for.
    QueueLimitExceeded {
        scope: ApprovalQueueLimitScope,
        limit: u32,
    },
}

/// RFC-022 PR-022-E: which of [`ApprovalQueueLimits`]'s two bounds a
/// [`ReceiveOutcome::QueueLimitExceeded`] refusal hit -- carried so a
/// caller (a queue-full notice, an audit anomaly) can say which,
/// rather than a bare "queue full."
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApprovalQueueLimitScope {
    PerAgentRun,
    PerProject,
}

/// RFC-022 PR-022-E ("the arrival model"), response 224: the two bounds
/// `receive_proposal` enforces, sourced by the caller from
/// `ProjectResourceLimits` (`agent_run_approval_limit`/
/// `approval_request_limit` respectively) -- this module has no
/// dependency on `tekstide-core::project` otherwise, so the caller
/// passes the two numbers rather than the whole limits struct.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub struct ApprovalQueueLimits {
    pub per_agent_run: Option<u32>,
    pub per_project: Option<u32>,
}

impl ReceiveOutcome {
    /// The created request, if this is a fresh receipt. Deliberately
    /// `None` for `DuplicateRejected`/`QueueLimitExceeded` -- there is no
    /// request to return, not merely one this accessor withholds.
    pub fn request(&self) -> Option<&ApprovalRequest> {
        match self {
            ReceiveOutcome::Created { request, .. } => Some(request.as_ref()),
            ReceiveOutcome::DuplicateRejected { .. }
            | ReceiveOutcome::QueueLimitExceeded { .. } => None,
        }
    }

    pub fn command_request_audit(&self) -> Option<AuditObservationStatus> {
        match self {
            ReceiveOutcome::Created {
                command_request_audit,
                ..
            } => Some(*command_request_audit),
            ReceiveOutcome::DuplicateRejected { .. }
            | ReceiveOutcome::QueueLimitExceeded { .. } => None,
        }
    }

    /// `Some` only when a mismatch was actually detected and an anomaly
    /// record attempted; `None` for `DuplicateRejected`/`QueueLimitExceeded`
    /// *and* for a `Created` outcome where the claim and `verified_cwd`
    /// agreed -- these are not distinguished here because a caller
    /// checking audit health only cares whether a write was attempted
    /// and failed, not why none was attempted.
    pub fn cwd_mismatch_audit(&self) -> Option<AuditObservationStatus> {
        match self {
            ReceiveOutcome::Created {
                cwd_mismatch_audit, ..
            } => *cwd_mismatch_audit,
            ReceiveOutcome::DuplicateRejected { .. }
            | ReceiveOutcome::QueueLimitExceeded { .. } => None,
        }
    }

    pub fn is_duplicate_rejected(&self) -> bool {
        matches!(self, ReceiveOutcome::DuplicateRejected { .. })
    }
}

/// Result of [`ApprovalCoordinator::decide`] and
/// [`ApprovalCoordinator::decide_with_edited_argv`].
#[derive(Debug)]
pub enum DecideOutcome {
    /// The first decision for this proposal id. `request` now reflects
    /// it, and the coordinator has attempted to send the corresponding
    /// `CommandDecision` back over the connection the proposal arrived
    /// on. `sent` is `Err` if that send failed (e.g. the adapter already
    /// disconnected) -- the decision was still made and is still final
    /// (`request.decision` is authoritative regardless), but the adapter
    /// may never learn about it. Not treated as a reason to undo the
    /// decision: PR-021-E2 has no execution wiring yet for this to race
    /// against, and a decision the user actually made must not be
    /// silently reverted because a notification failed.
    Decided {
        request: ApprovalRequest,
        sent: Result<(), ApprovalChannelError>,
    },
    /// This proposal id was already decided; the decision requested this
    /// time (whatever it was) had no effect -- the existing terminal state
    /// is returned unchanged, and nothing is sent again (a replay must be
    /// fully inert, not just non-overwriting).
    AlreadyDecided(ApprovalRequest),
    /// No request exists for this `(AgentRunId, ProposalId)` pair -- a
    /// decision cannot be made for a proposal that was never received.
    NotFound,
    /// RFC-022 PR-022-E ("the arrival model"): the adapter's connection
    /// is already gone -- checked via `AcceptedProposal::is_connection_still_open`
    /// *before* anything is authorized or recorded, not discovered after
    /// the fact via `Decided.sent` being `Err`. Unlike an ordinary send
    /// failure (a genuine race, where the decision was already made and
    /// stays final -- `Decided`'s own doc explains why), this is the
    /// case `task-breakdown-pr-plan.md`'s PR-022-E gate names explicitly:
    /// "left alone, the user clicks Approve, an approval is written...
    /// and it is sent to a connection nobody is reading." Nothing is
    /// authorized, nothing is recorded, and `pending.request.decision`
    /// stays `Pending` -- call [`ApprovalCoordinator::find`] to observe
    /// it, the same way [`Self::AuditBlocked`] directs.
    Undeliverable,
    /// The audit write **authorizing** this decision failed. Per the
    /// RFC's fail-closed matrix ("audit append failure for the
    /// authorization blocks execution", the same precedent as
    /// `AuditCoordinator::grant_project_trust`'s trust-grant
    /// authorization): the decision is **not** applied. The stored
    /// request remains `Pending` -- a caller may retry `decide` later,
    /// once audit is healthy again -- and nothing is sent over the
    /// channel. `Rejected` decisions never reach this path (rejection has
    /// no authorization phase to fail; see `SimpleDecision`'s doc).
    ///
    /// This variant carries no request (see [`Self::request`]): the
    /// request was never mutated, but it still exists and is still
    /// `Pending` -- call [`ApprovalCoordinator::find`] to observe it, not
    /// `.request()` here, which would otherwise read as "the request is
    /// gone" rather than "retry once audit is healthy."
    AuditBlocked(AuditIntegrationFailure),
}

impl DecideOutcome {
    pub fn request(&self) -> Option<&ApprovalRequest> {
        match self {
            DecideOutcome::Decided { request, .. } => Some(request),
            DecideOutcome::AlreadyDecided(request) => Some(request),
            DecideOutcome::NotFound
            | DecideOutcome::AuditBlocked(_)
            | DecideOutcome::Undeliverable => None,
        }
    }
}

/// The decisions [`ApprovalCoordinator::decide`] accepts directly.
/// `EditedAndApproved` is deliberately not a variant here: it always
/// requires edited argv, both to re-classify against and to include on
/// the wire (`CommandDecision::decode` itself rejects `EditedAndApproved`
/// with no edited argv), and `decide` has no parameter for that.
/// [`ApprovalCoordinator::decide_with_edited_argv`] is the only way to
/// reach it -- reaching it that way makes the required argv structurally
/// unavoidable rather than a runtime check this type could otherwise skip.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SimpleDecision {
    ApprovedOnce,
    Rejected,
}

impl From<SimpleDecision> for ApprovalDecision {
    fn from(simple: SimpleDecision) -> Self {
        match simple {
            SimpleDecision::ApprovedOnce => ApprovalDecision::ApprovedOnce,
            SimpleDecision::Rejected => ApprovalDecision::Rejected,
        }
    }
}

impl From<SimpleDecision> for DecisionOutcome {
    fn from(simple: SimpleDecision) -> Self {
        match simple {
            SimpleDecision::ApprovedOnce => DecisionOutcome::ApprovedOnce,
            SimpleDecision::Rejected => DecisionOutcome::Rejected,
        }
    }
}

/// A request still awaiting (or already past) a decision, alongside the
/// still-open connection its proposal arrived on. Response 114 Required 1
/// keeps `ApprovalRequest` itself Clone-friendly and freely returnable;
/// `AcceptedProposal` (holding a live `UnixStream`) is not clonable and is
/// not returned to callers at all -- it is used exactly once, internally,
/// when `decide`/`decide_with_edited_argv` sends the resulting
/// `CommandDecision` back.
struct PendingRequest {
    request: ApprovalRequest,
    accepted: AcceptedProposal,
}

/// Per-run, in-memory bookkeeping for proposal-id uniqueness, single-use
/// decisions, and the connection each proposal arrived on. Nothing here is
/// durable -- see the module doc for why audit wiring is explicitly out of
/// scope for this slice, and `qa-evidence.md`'s Known Limitations for why
/// that non-durability is safe rather than merely unaddressed (response
/// 114 Q2: a restart loses the map, but `bind()` also generates a fresh
/// token per endpoint, so a pre-restart token cannot authenticate
/// afterward either -- the failure mode is "forgotten and nothing
/// executes," not "replayed").
#[derive(Default)]
pub struct ApprovalCoordinator {
    requests: HashMap<(AgentRunId, ProposalId), PendingRequest>,
}

impl ApprovalCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Classifies and registers a freshly-authenticated proposal, taking
    /// ownership of the `AcceptedProposal` (and the live connection it
    /// holds) so that a later `decide`/`decide_with_edited_argv` call can
    /// send the resulting `CommandDecision` back over the same
    /// connection -- the protocol has no separate mechanism to address a
    /// decision to a specific adapter connection, so the connection the
    /// proposal arrived on is the only route back to it.
    ///
    /// `verified_cwd` and `project_root` must come from the caller's own,
    /// already-authenticated `AgentRun`/`ProjectSession` state -- **never**
    /// from `accepted.proposal.cwd()`. There is no parameter here that
    /// accepts `proposal.cwd()`'s value at all: this module never reads it.
    ///
    /// `verified_cwd` takes `&VerifiedCwd`, not `&Path` (response 114 Q3 /
    /// response 115: a plain `&Path` parameter did not stop a caller from
    /// *passing* `proposal.cwd()` here by mistake, since both are `&Path`
    /// and the compiler cannot tell an adapter's untrusted claim apart
    /// from a validated one). `VerifiedCwd` has no public constructor
    /// that accepts an arbitrary path -- the only way a caller can obtain
    /// one is by already having gone through
    /// `agent::AgentRunLaunchValidator::validate`, so passing
    /// `proposal.cwd()` here no longer typechecks at all.
    ///
    /// Records the `command_request` audit event via `audit`
    /// (best-effort -- see [`ReceiveOutcome::Created`]'s doc for why a
    /// failure here does not block receipt).
    #[allow(clippy::too_many_arguments)]
    pub fn receive_proposal(
        &mut self,
        project_id: ProjectId,
        agent_run_id: AgentRunId,
        verified_cwd: &VerifiedCwd,
        project_root: &Path,
        state_root: &Path,
        accepted: AcceptedProposal,
        limits: ApprovalQueueLimits,
        audit: &mut impl CommandAuditRecorder,
    ) -> ReceiveOutcome {
        let key = (
            agent_run_id.clone(),
            accepted.proposal.proposal_id().clone(),
        );
        if self.requests.contains_key(&key) {
            // The duplicate's own connection (`accepted`) is dropped here,
            // without ever being stored -- it is never retained, so
            // nothing can later send a decision back over it either.
            return ReceiveOutcome::DuplicateRejected {
                proposal_id: accepted.proposal.proposal_id().clone(),
            };
        }

        // RFC-022 PR-022-E: checked before any classification/audit work
        // below, and before this proposal is stored -- "live" means
        // `Pending` and still connected, so an expired entry (no file
        // descriptor held) never counts against either bound, matching
        // the fd-exhaustion rationale both limits exist for (response
        // 224). Per-run checked first: a single looping adapter should
        // hit its own budget before it can ever contribute meaningfully
        // to the project-wide one.
        let live = |scope_matches: &dyn Fn(&PendingRequest) -> bool| {
            self.requests
                .values()
                .filter(|pending| scope_matches(pending))
                .filter(|pending| pending.request.decision == ApprovalDecision::Pending)
                .filter(|pending| pending.accepted.is_connection_still_open())
                .count() as u32
        };
        if let Some(limit) = limits.per_agent_run
            && live(&|pending| pending.request.agent_run_id.as_ref() == Some(&agent_run_id))
                >= limit
        {
            return ReceiveOutcome::QueueLimitExceeded {
                scope: ApprovalQueueLimitScope::PerAgentRun,
                limit,
            };
        }
        if let Some(limit) = limits.per_project
            && live(&|pending| pending.request.project_id == project_id) >= limit
        {
            return ReceiveOutcome::QueueLimitExceeded {
                scope: ApprovalQueueLimitScope::PerProject,
                limit,
            };
        }

        let verified_cwd_path = verified_cwd.as_path();
        let assessment = risk::classify(
            accepted.proposal.argv(),
            verified_cwd_path,
            project_root,
            state_root,
        );
        let display_command = display_argv(accepted.proposal.argv());
        let request = ApprovalRequest::pending(
            project_id,
            Some(agent_run_id),
            COMMAND_EXECUTION_ACTION_KIND,
            display_command,
            assessment.level,
            assessment.reasons,
            verified_cwd_path,
        );
        let command_request_audit = audit.record_command_request(
            request.project_id.clone(),
            request.agent_run_id.clone(),
            request.id.clone(),
            request.risk_level,
        );
        // Response 116 Required 2: compare the adapter's claimed cwd
        // against verified_cwd, strictly *after* classification and
        // storage above have already used verified_cwd alone -- this
        // comparison exists purely to produce an anomaly signal, never to
        // influence anything that already happened. Best-effort, matching
        // command_request's treatment: a mismatch is information, not a
        // reason to fail an otherwise-safe receipt.
        let cwd_mismatch_audit = if accepted.proposal.cwd() != verified_cwd_path {
            Some(audit.record_cwd_mismatch_anomaly(
                request.project_id.clone(),
                request.agent_run_id.clone(),
                request.id.clone(),
                request.risk_level,
            ))
        } else {
            None
        };
        let returned = request.clone();
        self.requests
            .insert(key, PendingRequest { request, accepted });
        ReceiveOutcome::Created {
            request: Box::new(returned),
            command_request_audit,
            cwd_mismatch_audit,
        }
    }

    /// Applies `ApprovedOnce` or `Rejected` to a previously-received
    /// request and sends the corresponding `CommandDecision` back over
    /// the connection its proposal arrived on. See [`DecideOutcome`] for
    /// what happens on a replay, and [`Self::decide_with_edited_argv`]
    /// for `EditedAndApproved`.
    ///
    /// `Rejected` has no authorization phase to fail (rejecting is always
    /// the safe direction) and is recorded best-effort via
    /// `audit.record_command_reject`. `ApprovedOnce` **requires** a
    /// durable authorization record first (`audit.authorize_command_
    /// decision`) -- if that fails, this returns `DecideOutcome::
    /// AuditBlocked` and the decision is not applied at all.
    pub fn decide(
        &mut self,
        agent_run_id: &AgentRunId,
        proposal_id: &ProposalId,
        decision: SimpleDecision,
        audit: &mut impl CommandAuditRecorder,
    ) -> DecideOutcome {
        let key = (agent_run_id.clone(), proposal_id.clone());
        let Some(pending) = self.requests.get_mut(&key) else {
            return DecideOutcome::NotFound;
        };
        if pending.request.decision != ApprovalDecision::Pending {
            // Single-use, inert replay: the decision requested this call
            // (whatever it is) is discarded, and the existing terminal
            // state is returned unchanged -- not an error the caller must
            // specially handle, since a replay is an expected event on
            // this path (a resent decision message, a retried UI action),
            // not an exceptional one. Nothing is sent (or audited) again
            // either: a replay must be fully inert, not merely
            // non-overwriting.
            return DecideOutcome::AlreadyDecided(pending.request.clone());
        }
        if !pending.accepted.is_connection_still_open() {
            // RFC-022 PR-022-E: checked before anything below runs, not
            // after -- the whole point is that authorization and the
            // send attempt never happen for a proposal that is already
            // undeliverable.
            return DecideOutcome::Undeliverable;
        }

        let operation_id = if decision == SimpleDecision::ApprovedOnce {
            match audit.authorize_command_decision(
                pending.request.project_id.clone(),
                pending.request.agent_run_id.clone(),
                pending.request.id.clone(),
                pending.request.risk_level,
                CommandDecisionActionKind::Approve,
            ) {
                Ok(operation_id) => Some(operation_id),
                Err(error) => return DecideOutcome::AuditBlocked(error),
            }
        } else {
            None
        };

        pending
            .request
            .decide(decision.into())
            .expect("guarded immediately above: request.decision was just checked to be Pending");

        let wire_decision = build_wire_decision(proposal_id, decision.into(), None);
        let sent = pending.accepted.send_decision(&wire_decision);

        match (decision, operation_id) {
            (SimpleDecision::ApprovedOnce, Some(operation_id)) => {
                audit.record_command_decision_outcome(
                    pending.request.project_id.clone(),
                    pending.request.agent_run_id.clone(),
                    pending.request.id.clone(),
                    pending.request.risk_level,
                    CommandDecisionActionKind::Approve,
                    operation_id,
                    sent.is_ok(),
                );
            }
            (SimpleDecision::Rejected, _) => {
                audit.record_command_reject(
                    pending.request.project_id.clone(),
                    pending.request.agent_run_id.clone(),
                    pending.request.id.clone(),
                    pending.request.risk_level,
                );
            }
            (SimpleDecision::ApprovedOnce, None) => unreachable!(
                "authorize_command_decision must have already returned AuditBlocked above \
                 if it did not produce an operation_id for ApprovedOnce"
            ),
        }

        DecideOutcome::Decided {
            request: pending.request.clone(),
            sent,
        }
    }

    /// `EditedAndApproved`: re-runs the risk classifier on `edited_argv`
    /// and updates the stored request's `display_command`/`risk_level`/
    /// `risk_reasons` to reflect the *edited* argv before recording the
    /// decision -- `implementation-handoff.md` §7's rule that "the audit
    /// record must describe what was approved, not what was proposed."
    /// `verified_cwd`/`project_root`/`state_root` are required again for
    /// the same reason `receive_proposal` needs them: re-classification
    /// must use the same trusted context, never anything derived from the
    /// proposal's own claims.
    ///
    /// Like `ApprovedOnce`, this **requires** a durable authorization
    /// record first -- if it fails, this returns `DecideOutcome::
    /// AuditBlocked` and neither the reclassification nor the decision is
    /// applied.
    #[allow(clippy::too_many_arguments)]
    pub fn decide_with_edited_argv(
        &mut self,
        agent_run_id: &AgentRunId,
        proposal_id: &ProposalId,
        edited_argv: Vec<String>,
        verified_cwd: &VerifiedCwd,
        project_root: &Path,
        state_root: &Path,
        audit: &mut impl CommandAuditRecorder,
    ) -> DecideOutcome {
        let key = (agent_run_id.clone(), proposal_id.clone());
        let Some(pending) = self.requests.get_mut(&key) else {
            return DecideOutcome::NotFound;
        };
        if pending.request.decision != ApprovalDecision::Pending {
            return DecideOutcome::AlreadyDecided(pending.request.clone());
        }
        if !pending.accepted.is_connection_still_open() {
            return DecideOutcome::Undeliverable;
        }

        // Response 116 Required 1: reclassify *before* authorizing, into
        // locals -- classification is pure computation with no side
        // effects or external visibility, so computing it here does not
        // weaken "authorization precedes execution" (that ordering
        // constrains application, not arithmetic). The authorizing record
        // must describe the command that was actually approved, not the
        // one that was proposed; the previous ordering authorized against
        // `pending.request.risk_level` (still the proposed level) and
        // only reclassified afterward, so the audit record an incident
        // review reads first answered the wrong question for exactly the
        // case edit-and-approve exists to cover. Nothing is written onto
        // `pending.request` until authorization succeeds, so an
        // `AuditBlocked` result still leaves the stored request describing
        // the original proposal, unchanged.
        let assessment = risk::classify(
            &edited_argv,
            verified_cwd.as_path(),
            project_root,
            state_root,
        );
        let display_command = display_argv(&edited_argv);

        let operation_id = match audit.authorize_command_decision(
            pending.request.project_id.clone(),
            pending.request.agent_run_id.clone(),
            pending.request.id.clone(),
            assessment.level,
            CommandDecisionActionKind::EditAndApprove,
        ) {
            Ok(operation_id) => operation_id,
            Err(error) => return DecideOutcome::AuditBlocked(error),
        };

        pending.request.display_command = display_command;
        pending.request.risk_level = assessment.level;
        pending.request.risk_reasons = assessment.reasons;
        pending
            .request
            .decide(ApprovalDecision::EditedAndApproved)
            .expect("guarded immediately above: request.decision was just checked to be Pending");

        let wire_decision = build_wire_decision(
            proposal_id,
            DecisionOutcome::EditedAndApproved,
            Some(edited_argv),
        );
        let sent = pending.accepted.send_decision(&wire_decision);
        audit.record_command_decision_outcome(
            pending.request.project_id.clone(),
            pending.request.agent_run_id.clone(),
            pending.request.id.clone(),
            pending.request.risk_level,
            CommandDecisionActionKind::EditAndApprove,
            operation_id,
            sent.is_ok(),
        );

        DecideOutcome::Decided {
            request: pending.request.clone(),
            sent,
        }
    }

    /// Looks up a request without mutating anything, for callers that need
    /// to inspect current state (e.g. before deciding).
    pub fn find(
        &self,
        agent_run_id: &AgentRunId,
        proposal_id: &ProposalId,
    ) -> Option<&ApprovalRequest> {
        self.requests
            .get(&(agent_run_id.clone(), proposal_id.clone()))
            .map(|pending| &pending.request)
    }

    /// RFC-022 PR-022-E ("the arrival model"): whether a still-`Pending`
    /// request's connection is still open -- what a queued (not yet
    /// promoted) entry renders as "live" or "expired" with, and the same
    /// check `decide`/`decide_with_edited_argv` use as their own guard
    /// (exposed separately so a queue view can ask without attempting a
    /// decision). A request that does not exist, or one that has already
    /// been decided, is not "still answerable" either -- both fold into
    /// `false` rather than a `bool` that only means one narrow thing.
    pub fn is_still_answerable(&self, agent_run_id: &AgentRunId, proposal_id: &ProposalId) -> bool {
        self.requests
            .get(&(agent_run_id.clone(), proposal_id.clone()))
            .is_some_and(|pending| {
                pending.request.decision == ApprovalDecision::Pending
                    && pending.accepted.is_connection_still_open()
            })
    }
}

/// Builds the wire `CommandDecision` for an already-validated proposal id
/// and an outcome this coordinator itself determined -- both are trusted,
/// internally-generated values by this point (the proposal id was already
/// validated when the original proposal was decoded; `outcome`/
/// `edited_argv` come from this module's own logic, not from re-parsing
/// anything adapter-supplied), so a decode failure here would indicate a
/// bug in this function, not adversarial input.
fn build_wire_decision(
    proposal_id: &ProposalId,
    outcome: DecisionOutcome,
    edited_argv: Option<Vec<String>>,
) -> CommandDecision {
    CommandDecision::decode(
        PROTOCOL_VERSION,
        proposal_id.as_str().to_string(),
        outcome,
        edited_argv,
    )
    .expect("a decision built from an already-validated proposal id must satisfy decode's bounds")
}

// --- Display-only argv rendering (response 114 Required 2) -------------
//
// The character-escaping half (bidi/format-control -> visible `<U+XXXX>`
// marker) is NOT implemented here. RFC-016 PR-016-C consolidated it into
// `crate::text_safety`, since this module's private copy (added under
// RFC-021 review pressure in PR-021-E1/response 115, before RFC-016
// existed to own it) was exactly the duplication RFC-016 §Risks warns
// against: "escaping belongs to the shared untrusted-text render path,
// not to each surface." Only the argv-specific half stays here: per-entry
// POSIX-style quoting, which is shaped around "argv is a vector of
// entries," not around "text contains untrusted characters," and has no
// equivalent in `text_safety`'s single-string API.

/// Shell metacharacters that make an argument's boundary ambiguous when
/// simply concatenated with neighbours -- not an attempt at a complete or
/// execution-safe shell-quoting implementation (nothing here is ever
/// re-parsed or executed), just enough to keep a human reading the
/// rendered string from mistaking one argument for several.
const SHELL_METACHARACTERS: &[char] = &[
    ';', '|', '&', '`', '$', '\\', '"', '\'', '<', '>', '(', ')', '*', '?', '[', ']', '{', '}',
    '~', '#', '!',
];

fn needs_quoting(entry: &str) -> bool {
    entry.is_empty()
        || entry.chars().any(|c| {
            c.is_whitespace()
                || crate::text_safety::is_untrusted_display_control(c)
                || SHELL_METACHARACTERS.contains(&c)
        })
}

/// Renders one argv entry for display: control characters (including
/// RFC-016's bidi range) become visible `<U+XXXX>` markers via
/// `crate::text_safety::escape_untrusted_chars` (the shared, canonical
/// implementation as of RFC-016 PR-016-C -- see the section doc above),
/// and the whole entry is single-quoted if it is empty or contains
/// anything that would otherwise make its boundary ambiguous next to its
/// neighbours.
fn display_entry(entry: &str) -> String {
    let escaped = crate::text_safety::escape_untrusted_chars(entry);
    if !needs_quoting(entry) {
        return escaped;
    }
    format!("'{}'", escaped.replace('\'', r"'\''"))
}

/// Renders `argv` for human display only -- never re-parsed, never
/// executed. Response 114 Required 1: the previous version,
/// `argv.join(" ")`, put back exactly the ambiguity "argv is a vector,
/// never a shell string" exists to prevent, at the one layer where a
/// human makes the approval decision -- an entry containing a semicolon
/// could read as two shell commands, an entry containing a space could
/// read as two arguments, an embedded newline could hide text, and an
/// empty entry vanished with no trace. Quoting and escaping per entry
/// closes all four.
fn display_argv(argv: &[String]) -> String {
    argv.iter()
        .map(|entry| display_entry(entry))
        .collect::<Vec<_>>()
        .join(" ")
}
