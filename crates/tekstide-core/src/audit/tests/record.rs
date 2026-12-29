use crate::audit::{
    AUDIT_RECORD_SCHEMA_VERSION, AuditActionKind, AuditActionSource, AuditActorKind,
    AuditEventFamily, AuditOutcome, AuditReasonCode, AuditRecordValidationErrorReason,
    AuditReference, AuditRiskLevel, AuditSubjectKind, DurableAuditRecordV1,
};
use crate::domain::{AgentRunId, ApprovalId, AuditOperationId, TerminalId, TranscriptId};
use crate::project::ProjectId;

#[test]
fn retained_v1_families_accept_their_required_field_contracts() {
    for record in valid_family_records() {
        record
            .validate()
            .unwrap_or_else(|error| panic!("{:?} rejected: {error:?}", record.family));
    }
}

#[test]
fn invalid_actor_source_pair_is_rejected() {
    let mut record = project_added();
    record.actor_kind = AuditActorKind::Runtime;
    record.action_source = AuditActionSource::TrustedUi;

    let error = record.validate().unwrap_err();

    assert_eq!(
        error.reason,
        AuditRecordValidationErrorReason::InvalidActorSource
    );
}

#[test]
fn unsupported_schema_and_incomplete_subject_are_rejected() {
    let mut wrong_version = project_added();
    wrong_version.schema_version = AUDIT_RECORD_SCHEMA_VERSION + 1;
    assert_eq!(
        wrong_version.validate().unwrap_err().reason,
        AuditRecordValidationErrorReason::UnsupportedSchemaVersion
    );

    let mut incomplete_subject = transcript_purge();
    incomplete_subject.subject_ref = None;
    assert_eq!(
        incomplete_subject.validate().unwrap_err().reason,
        AuditRecordValidationErrorReason::IncompleteSubject
    );
}

#[test]
fn unrelated_entity_and_phase_combinations_are_rejected() {
    let mut project = project_added();
    project.terminal_id = Some(TerminalId::for_test(1));
    assert_invalid_family(project);

    let mut revoke = trust_revoke();
    revoke.operation_id = Some(AuditOperationId::for_test(1));
    assert_invalid_family(revoke);

    let mut managed = managed_authorized();
    managed.outcome = AuditOutcome::Started;
    managed.actor_kind = AuditActorKind::Runtime;
    managed.action_source = AuditActionSource::RuntimeObserver;
    assert_invalid_family(managed);

    let mut root = root_blocked();
    root.reason_code = Some(AuditReasonCode::RuntimeFailure);
    assert_invalid_family(root);

    let mut recovery = store_recovery();
    recovery.outcome = AuditOutcome::Failed;
    assert_invalid_family(recovery);

    let mut close = safe_close_authorized();
    close.subject_kind = Some(AuditSubjectKind::Transcript);
    close.subject_ref = AuditReference::new("transcript-opaque-id");
    assert_invalid_family(close);
}

#[test]
fn authorization_shapes_require_operation_ids() {
    let mut trust = trust_grant_authorized();
    trust.operation_id = None;
    assert_invalid_family(trust);

    let mut approval = command_approved_authorized();
    approval.operation_id = None;
    assert_invalid_family(approval);

    let mut launch = managed_authorized();
    launch.operation_id = None;
    assert_invalid_family(launch);

    let mut close = safe_close_authorized();
    close.operation_id = None;
    assert_invalid_family(close);
}

/// RFC-079: the validator's `_ => false` arm is what would make a close with nothing to
/// confirm an *invalid* record, so `AuditStore::append` would refuse to write it at all --
/// and no compiler warning says so. This pins both halves: accepted with its `operation_id`,
/// refused without, and refused in every family that has no such outcome.
#[test]
fn nothing_to_confirm_is_a_safe_close_second_phase_and_nowhere_else() {
    safe_close_nothing_to_confirm().validate().unwrap();

    let mut without_operation = safe_close_nothing_to_confirm();
    without_operation.operation_id = None;
    assert_invalid_family(without_operation);

    // Derived from the one list of valid records, not hand-picked (review 724 Required 3): every
    // record whose family is not `SafeCloseDecision`, including the families whose second phases
    // already take an `operation_id` (trust, approval, managed launch, config) -- the ones most
    // likely to accept it by mistake.
    let mut checked = 0;
    for mut other in valid_family_records() {
        if other.family == AuditEventFamily::SafeCloseDecision {
            continue;
        }
        let family = other.family;
        other.outcome = AuditOutcome::NothingToConfirm;
        assert_eq!(
            other.validate().unwrap_err().reason,
            AuditRecordValidationErrorReason::InvalidFamilyFields,
            "{family:?} must not accept NothingToConfirm"
        );
        checked += 1;
    }
    assert!(
        checked >= 15,
        "the derivation must cover every non-close record, not a handful (got {checked})"
    );
}

#[test]
fn audit_references_accept_identifiers_and_reject_content_or_paths() {
    assert_eq!(
        AuditReference::new("profile.codex-v1").unwrap().as_str(),
        "profile.codex-v1"
    );
    assert!(AuditReference::new(TranscriptId::for_test(1).as_str()).is_some());
    assert!(AuditReference::new("/workspace/private/file.rs").is_none());
    assert!(AuditReference::new("secret command --token value").is_none());
    assert!(AuditReference::new("line\nbreak").is_none());
    assert!(AuditReference::new("x".repeat(129)).is_none());
}

fn valid_family_records() -> Vec<DurableAuditRecordV1> {
    vec![
        project_added(),
        trust_grant_authorized(),
        trust_revoke(),
        command_requested(),
        command_approved_authorized(),
        managed_authorized(),
        managed_started(),
        managed_failed(),
        managed_terminated(),
        plain_terminal_started(),
        paste_blocked(),
        restricted_mode_blocked(),
        root_blocked(),
        safe_close_authorized(),
        safe_close_cancelled(),
        safe_close_nothing_to_confirm(),
        config_increase_authorized(),
        config_reduce_applied(),
        transcript_purge(),
        store_recovery(),
        mimlys_task_started(),
        mimlys_task_failed(),
        mimlys_decision_authorized(),
        mimlys_decision_blocked(),
    ]
}

fn record(
    family: AuditEventFamily,
    outcome: AuditOutcome,
    action: AuditActionKind,
    actor: AuditActorKind,
    source: AuditActionSource,
) -> DurableAuditRecordV1 {
    DurableAuditRecordV1::new(family, outcome, action, actor, source)
}

fn project_added() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::ProjectAdded,
        AuditOutcome::Applied,
        AuditActionKind::ProjectAdd,
        AuditActorKind::User,
        AuditActionSource::AppCommand,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record
}

fn trust_grant_authorized() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::TrustChange,
        AuditOutcome::Authorized,
        AuditActionKind::TrustGrant,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.operation_id = Some(AuditOperationId::for_test(1));
    record
}

fn trust_revoke() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::TrustChange,
        AuditOutcome::Applied,
        AuditActionKind::TrustRevoke,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record
}

fn command_requested() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::CommandApproval,
        AuditOutcome::Requested,
        AuditActionKind::CommandRequest,
        AuditActorKind::AppPolicy,
        AuditActionSource::Adapter,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.agent_run_id = Some(AgentRunId::for_test(1));
    record.approval_id = Some(ApprovalId::for_test(1));
    record.risk_level = Some(AuditRiskLevel::High);
    record.adapter_profile_ref = AuditReference::new("profile:codex");
    record
}

fn command_approved_authorized() -> DurableAuditRecordV1 {
    let mut record = command_requested();
    record.outcome = AuditOutcome::Authorized;
    record.action_kind = AuditActionKind::CommandApprove;
    record.actor_kind = AuditActorKind::User;
    record.action_source = AuditActionSource::TrustedUi;
    record.operation_id = Some(AuditOperationId::for_test(2));
    record
}

fn managed_authorized() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::ManagedProcessLifecycle,
        AuditOutcome::Authorized,
        AuditActionKind::ManagedAgentLaunch,
        AuditActorKind::User,
        AuditActionSource::AppCommand,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.agent_run_id = Some(AgentRunId::for_test(1));
    record.operation_id = Some(AuditOperationId::for_test(3));
    record.adapter_profile_ref = AuditReference::new("profile:codex");
    record
}

fn managed_started() -> DurableAuditRecordV1 {
    let mut record = managed_authorized();
    record.outcome = AuditOutcome::Started;
    record.actor_kind = AuditActorKind::Runtime;
    record.action_source = AuditActionSource::RuntimeObserver;
    record.terminal_id = Some(TerminalId::for_test(1));
    record
}

fn managed_failed() -> DurableAuditRecordV1 {
    let mut record = managed_authorized();
    record.outcome = AuditOutcome::Failed;
    record.actor_kind = AuditActorKind::Runtime;
    record.action_source = AuditActionSource::RuntimeObserver;
    record.reason_code = Some(AuditReasonCode::RuntimeFailure);
    record
}

fn managed_terminated() -> DurableAuditRecordV1 {
    let mut record = managed_started();
    record.outcome = AuditOutcome::Terminated;
    record.reason_code = Some(AuditReasonCode::ProcessExited);
    record
}

fn plain_terminal_started() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::PlainTerminalObservation,
        AuditOutcome::Started,
        AuditActionKind::PlainTerminalLifecycle,
        AuditActorKind::Runtime,
        AuditActionSource::RuntimeObserver,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.terminal_id = Some(TerminalId::for_test(1));
    record
}

fn paste_blocked() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::PasteBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::TerminalPaste,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.terminal_id = Some(TerminalId::for_test(1));
    record.reason_code = Some(AuditReasonCode::PastePolicy);
    record
}

fn restricted_mode_blocked() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::RestrictedModeBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::RestrictedFeature,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.reason_code = Some(AuditReasonCode::RestrictedMode);
    record
}

fn root_blocked() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::RootAccessBlocked,
        AuditOutcome::Blocked,
        AuditActionKind::RootAccess,
        AuditActorKind::AppPolicy,
        AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.reason_code = Some(AuditReasonCode::SymlinkEscape);
    record
}

fn safe_close_authorized() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::SafeCloseDecision,
        AuditOutcome::Authorized,
        AuditActionKind::SafeCloseTerminate,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.operation_id = Some(AuditOperationId::for_test(4));
    record.subject_kind = Some(AuditSubjectKind::AppResource);
    record.subject_ref = AuditReference::new("terminal:1");
    record
}

fn safe_close_cancelled() -> DurableAuditRecordV1 {
    let mut record = safe_close_authorized();
    record.outcome = AuditOutcome::Cancelled;
    record.operation_id = None;
    record.reason_code = Some(AuditReasonCode::UserCancelled);
    record
}

/// RFC-079: phase two of a close that went through with no session to check. Carries the
/// `operation_id` `Applied`/`Failed` carry.
fn safe_close_nothing_to_confirm() -> DurableAuditRecordV1 {
    let mut record = safe_close_authorized();
    record.outcome = AuditOutcome::NothingToConfirm;
    record
}

fn config_increase_authorized() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::SensitiveConfigChanged,
        AuditOutcome::Authorized,
        AuditActionKind::ConfigPolicyIncrease,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.operation_id = Some(AuditOperationId::for_test(5));
    record.reason_code = Some(AuditReasonCode::PolicyChanged);
    record
}

fn config_reduce_applied() -> DurableAuditRecordV1 {
    let mut record = config_increase_authorized();
    record.outcome = AuditOutcome::Applied;
    record.action_kind = AuditActionKind::ConfigPolicyReduce;
    record.operation_id = None;
    record
}

fn transcript_purge() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::TranscriptPurge,
        AuditOutcome::Completed,
        AuditActionKind::TranscriptPurge,
        AuditActorKind::AppPolicy,
        AuditActionSource::ExplicitCleanup,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record.agent_run_id = Some(AgentRunId::for_test(1));
    record.subject_kind = Some(AuditSubjectKind::Transcript);
    record.subject_ref = AuditReference::new(TranscriptId::for_test(1).as_str());
    record
}

fn store_recovery() -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::AuditStoreRecovery,
        AuditOutcome::Completed,
        AuditActionKind::AuditStoreRecovery,
        AuditActorKind::User,
        AuditActionSource::AppCommand,
    );
    record.subject_kind = Some(AuditSubjectKind::RecoveryBundle);
    record.subject_ref = AuditReference::new("recovery:1");
    record.reason_code = Some(AuditReasonCode::RecoveryCompleted);
    record
}

const MIMLYS_TASK: &str = "01a2b756-5613-7636-8968-716bcfddc544";
const MIMLYS_REQUEST: &str =
    "01a2b756-5613-7636-8968-716bcfddc544:01a2b756-5615-76c6-a2b3-527fd961626a";

fn mimlys_row(outcome: AuditOutcome, action: AuditActionKind) -> DurableAuditRecordV1 {
    let mut record = record(
        AuditEventFamily::Mimlys,
        outcome,
        action,
        AuditActorKind::User,
        AuditActionSource::TrustedUi,
    );
    record.project_id = Some(ProjectId::for_test(1));
    record
}

fn mimlys_task_started() -> DurableAuditRecordV1 {
    let mut record = mimlys_row(AuditOutcome::Applied, AuditActionKind::MimlysTaskStart);
    record.subject_kind = Some(AuditSubjectKind::MimlysTask);
    record.subject_ref = AuditReference::new(MIMLYS_TASK);
    record
}

fn mimlys_task_failed() -> DurableAuditRecordV1 {
    let mut record = mimlys_row(AuditOutcome::Failed, AuditActionKind::MimlysTaskStart);
    record.reason_code = Some(AuditReasonCode::OutcomeUnknown);
    record
}

fn mimlys_decision_authorized() -> DurableAuditRecordV1 {
    let mut record = mimlys_row(AuditOutcome::Authorized, AuditActionKind::MimlysApprove);
    record.operation_id = Some(AuditOperationId::for_test(1));
    record.subject_kind = Some(AuditSubjectKind::MimlysRequest);
    record.subject_ref = AuditReference::new(MIMLYS_REQUEST);
    record
}

fn mimlys_decision_blocked() -> DurableAuditRecordV1 {
    let mut record = mimlys_decision_authorized();
    record.outcome = AuditOutcome::Blocked;
    record.action_kind = AuditActionKind::MimlysRejectAndHalt;
    record.reason_code = Some(AuditReasonCode::DecidedElsewhere);
    record
}

/// RFC-082 slice A: the family's rows have **no risk level** (Tekstide did not rate a mimlys
/// action), no terminal, run, approval or adapter, are the user's act through the trusted UI, and
/// name a task (a start that made one) or a request (a decision) -- and nothing else.
#[test]
fn the_mimlys_family_refuses_every_shape_it_does_not_hold() {
    for record in [
        mimlys_task_started(),
        mimlys_task_failed(),
        mimlys_decision_authorized(),
        mimlys_decision_blocked(),
    ] {
        record.validate().unwrap();
        let mut rated = record.clone();
        rated.risk_level = Some(AuditRiskLevel::Low);
        assert_invalid_family(rated);
        let mut linked = record.clone();
        linked.terminal_id = Some(TerminalId::for_test(1));
        assert_invalid_family(linked);
        let mut run = record.clone();
        run.agent_run_id = Some(AgentRunId::for_test(1));
        assert_invalid_family(run);
        let mut approval = record.clone();
        approval.approval_id = Some(ApprovalId::for_test(1));
        assert_invalid_family(approval);
        let mut adapter = record.clone();
        adapter.adapter_profile_ref = AuditReference::new("profile.x");
        assert_invalid_family(adapter);
        let mut no_project = record.clone();
        no_project.project_id = None;
        assert_invalid_family(no_project);
        let mut policy = record.clone();
        policy.actor_kind = AuditActorKind::AppPolicy;
        policy.action_source = AuditActionSource::PolicyEngine;
        assert_invalid_family(policy);
        let mut command = record.clone();
        command.action_source = AuditActionSource::AppCommand;
        assert_invalid_family(command);
    }

    // A start names its task when it made one, and none otherwise.
    let mut started = mimlys_task_started();
    started.subject_kind = None;
    started.subject_ref = None;
    assert_invalid_family(started);
    let mut failed_with_task = mimlys_task_failed();
    failed_with_task.subject_kind = Some(AuditSubjectKind::MimlysTask);
    failed_with_task.subject_ref = AuditReference::new(MIMLYS_TASK);
    assert_invalid_family(failed_with_task);
    let mut started_with_reason = mimlys_task_started();
    started_with_reason.reason_code = Some(AuditReasonCode::RuntimeFailure);
    assert_invalid_family(started_with_reason);
    let mut failed_without_reason = mimlys_task_failed();
    failed_without_reason.reason_code = None;
    assert_invalid_family(failed_without_reason);
    let mut failed_other_reason = mimlys_task_failed();
    failed_other_reason.reason_code = Some(AuditReasonCode::PolicyChanged);
    assert_invalid_family(failed_other_reason);
    let mut start_with_operation = mimlys_task_started();
    start_with_operation.operation_id = Some(AuditOperationId::for_test(1));
    assert_invalid_family(start_with_operation);
    // A start that is only authorized, or blocked, is not a shape the family holds.
    for outcome in [
        AuditOutcome::Authorized,
        AuditOutcome::Blocked,
        AuditOutcome::Completed,
    ] {
        let mut odd = mimlys_task_started();
        odd.outcome = outcome;
        assert_invalid_family(odd);
    }

    // A decision has an operation, names a request, and each outcome its own reason.
    let mut no_operation = mimlys_decision_authorized();
    no_operation.operation_id = None;
    assert_invalid_family(no_operation);
    let mut wrong_subject = mimlys_decision_authorized();
    wrong_subject.subject_kind = Some(AuditSubjectKind::MimlysTask);
    assert_invalid_family(wrong_subject);
    let mut blocked_without_reason = mimlys_decision_blocked();
    blocked_without_reason.reason_code = None;
    assert_invalid_family(blocked_without_reason);
    let mut blocked_wrong_reason = mimlys_decision_blocked();
    blocked_wrong_reason.reason_code = Some(AuditReasonCode::RuntimeFailure);
    assert_invalid_family(blocked_wrong_reason);
    let mut applied_with_reason = mimlys_decision_authorized();
    applied_with_reason.outcome = AuditOutcome::Applied;
    applied_with_reason.reason_code = Some(AuditReasonCode::OutcomeUnknown);
    assert_invalid_family(applied_with_reason);
    let mut failed_decided_elsewhere = mimlys_decision_authorized();
    failed_decided_elsewhere.outcome = AuditOutcome::Failed;
    failed_decided_elsewhere.reason_code = Some(AuditReasonCode::DecidedElsewhere);
    assert_invalid_family(failed_decided_elsewhere);
    let mut failed_runtime = mimlys_decision_authorized();
    failed_runtime.outcome = AuditOutcome::Failed;
    failed_runtime.reason_code = Some(AuditReasonCode::RuntimeFailure);
    failed_runtime.validate().unwrap();
    // The two new reasons are not accepted by the families whose reasons are fixed by their own
    // validators. (Others take whatever reason they observed -- the terminal observation, a
    // managed process, a close -- and never did refuse an unknown one.)
    for mut other in valid_family_records() {
        if !matches!(
            other.family,
            AuditEventFamily::ProjectAdded
                | AuditEventFamily::TrustChange
                | AuditEventFamily::PasteBlocked
                | AuditEventFamily::RestrictedModeBlocked
        ) {
            continue;
        }
        other.reason_code = Some(AuditReasonCode::DecidedElsewhere);
        assert!(
            other.validate().is_err(),
            "{:?} accepted decided_elsewhere",
            other.family
        );
        other.reason_code = Some(AuditReasonCode::OutcomeUnknown);
        assert!(
            other.validate().is_err(),
            "{:?} accepted outcome_unknown",
            other.family
        );
    }
}

fn assert_invalid_family(record: DurableAuditRecordV1) {
    assert_eq!(
        record.validate().unwrap_err().reason,
        AuditRecordValidationErrorReason::InvalidFamilyFields
    );
}
