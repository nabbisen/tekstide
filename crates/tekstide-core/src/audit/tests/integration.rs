use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::agent::{
    AgentRunLaunchPlan, AgentRunLaunchRequest, AgentRunLaunchValidator, AiCliExecutable,
    AiCliExecutableProvenance, AiCliProfile, AiCliProfileSource, AiCliWorkspaceDiscoveryPolicy,
    VerifiedCwd,
};
use crate::approval::{
    AcceptedProposal, ApprovalCoordinator, CommandProposal, DecideOutcome, PROTOCOL_VERSION,
    ReceiveOutcome,
};
use crate::audit::integration::AuditRecordWriter;
use crate::audit::{
    AuditActionKind, AuditCoordinator, AuditEventFamily, AuditHealth, AuditHealthStatus,
    AuditIntegrationError, AuditObservationStatus, AuditOutcome, AuditQuery, AuditReasonCode,
    AuditStore, AuditStoreError, AuditStoreErrorReason, AuditSubjectKind,
    CommandDecisionActionKind, DurableAuditRecordV1, SafeCloseDecision,
    TerminalSessionConfirmation,
};
use crate::domain::{
    AgentCompatibilityLevel, AgentRunId, AgentRunStatus, ApprovalDecision, ApprovalId,
    AuditOperationId, RiskLevel, TerminalId, TerminalKind, TerminalSession, TerminalStatus,
    Transcript,
};
use crate::project::root::ValidProjectRoot;
use crate::project::{ProjectContentError, ProjectId, ProjectSession, WorkspaceTrust};
use crate::runtime::terminal::{
    BoundedRuntimeSummary, TerminalRuntime, TerminalRuntimeHandle, TerminationOutcome,
    arm_pty_responsiveness_probe_for_test, wait_for_exit_draining, wait_for_shell_ready,
};

use super::support::TestAuditDirs;

#[test]
fn trust_grant_commits_authorization_before_mutation_and_applied_outcome() {
    let dirs = TestAuditDirs::new("integration-trust-grant");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = project_for(&dirs, 1);

    let result = AuditCoordinator::new(&mut store, &mut health).grant_project_trust(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Trusted);
    assert_eq!(result.audit_status, AuditObservationStatus::Persisted);
    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].outcome, AuditOutcome::Applied);
    assert_eq!(records[1].outcome, AuditOutcome::Authorized);
    assert_eq!(records[0].operation_id, records[1].operation_id);
    assert_eq!(health.status(), AuditHealthStatus::Healthy);
}

/// 742 round 4: the `Authorized` row is best-effort. A store that will not take
/// it does not refuse the grant (RFC-047 D4: unrecorded, not refused); the grant
/// takes effect, **no `Applied` row is attempted** (absent, never inconsistent),
/// and the result says it was not recorded. A revoke with a failing store keeps
/// taking effect, as before.
#[test]
fn a_failing_authorization_does_not_refuse_the_grant_and_writes_no_applied_row() {
    let dirs = TestAuditDirs::new("integration-trust-failure");
    let mut project = project_for(&dirs, 1);
    let mut health = AuditHealth::default();
    let mut failing = RecordingWriter::fail_on(1);

    let result =
        AuditCoordinator::with_writer(&mut failing, &mut health).grant_project_trust(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Trusted);
    assert_eq!(result.audit_status, AuditObservationStatus::Degraded);
    assert_eq!(
        failing.attempt_count, 1,
        "no Applied row is attempted after a failed Authorized"
    );
    assert!(failing.records.is_empty());
    assert_eq!(health.failure_count(), 1);

    let mut revoke_writer = RecordingWriter::fail_on(1);
    let result = AuditCoordinator::with_writer(&mut revoke_writer, &mut health)
        .revoke_project_trust(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Revoked);
    assert_eq!(result.audit_status, AuditObservationStatus::Degraded);
    assert_eq!(health.failure_count(), 2);
    assert_eq!(revoke_writer.attempt_count, 1);
}

/// 742 round 4: a grant needs no store. The project is `Trusted` for the
/// session, nothing is written, and no health is touched (no store was asked).
#[test]
fn a_grant_without_a_store_trusts_the_session_and_touches_no_health() {
    let dirs = TestAuditDirs::new("integration-grant-without-store");
    let mut project = project_for(&dirs, 1);
    assert_eq!(project.trust_state(), WorkspaceTrust::Restricted);
    let health = AuditHealth::default();

    crate::audit::grant_project_trust_without_a_store(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Trusted);
    assert_eq!(health.failure_count(), 0);
}

/// 742 round 3: a revoke needs no store. The project is `Revoked`, which is
/// restricted, and the health the caller already holds is untouched (no store
/// was asked, so there is nothing for this to record).
#[test]
fn a_revoke_without_a_store_takes_trust_away_and_touches_no_health() {
    let dirs = TestAuditDirs::new("integration-revoke-without-store");
    let mut project = project_for(&dirs, 1);
    project.grant_trust("granted for the test");
    assert_eq!(project.trust_state(), WorkspaceTrust::Trusted);
    let health = AuditHealth::default();

    crate::audit::revoke_project_trust_without_a_store(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Revoked);
    assert_eq!(health.failure_count(), 0);
}

#[test]
fn post_authorization_failure_preserves_applied_trust_and_degrades_health_once() {
    let dirs = TestAuditDirs::new("integration-trust-applied-failure");
    let mut project = project_for(&dirs, 1);
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(2);

    let result =
        AuditCoordinator::with_writer(&mut writer, &mut health).grant_project_trust(&mut project);

    assert_eq!(project.trust_state(), WorkspaceTrust::Trusted);
    assert_eq!(result.audit_status, AuditObservationStatus::Degraded);
    assert_eq!(writer.records.len(), 1);
    assert_eq!(writer.records[0].outcome, AuditOutcome::Authorized);
    assert_eq!(writer.attempt_count, 2);
    assert_eq!(health.failure_count(), 1);
}

#[test]
fn managed_launch_persists_authorized_started_and_terminated_runtime_truth() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let dirs = TestAuditDirs::new("integration-managed-launch");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();

    let launched = AuditCoordinator::new(&mut store, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    assert_eq!(launched.audit_status, AuditObservationStatus::Persisted);
    let handle =
        TerminalRuntimeHandle::new(launched.value.terminal_id().clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .unwrap()
        .unwrap();
    assert_eq!(outcome, TerminationOutcome::Exited { exit_status: 0 });

    let mut other_project = trusted_project_for(&dirs, 2);
    let wrong_project_error = AuditCoordinator::new(&mut store, &mut health)
        .apply_managed_agent_terminal_outcome(&mut other_project, &launched.value, &outcome)
        .unwrap_err();
    assert_eq!(
        wrong_project_error,
        AuditIntegrationError::InvalidTypedContext
    );

    let applied = AuditCoordinator::new(&mut store, &mut health)
        .apply_managed_agent_terminal_outcome(&mut project, &launched.value, &outcome)
        .unwrap();
    assert_eq!(applied.audit_status, AuditObservationStatus::Persisted);

    let mut query = AuditQuery::latest(10);
    query.operation_id = Some(launched.value.operation_id().clone());
    let records = store.query(&query).unwrap().records;
    assert_eq!(records.len(), 3);
    assert_eq!(records[0].record.outcome, AuditOutcome::Terminated);
    assert_eq!(records[1].record.outcome, AuditOutcome::Started);
    assert_eq!(records[2].record.outcome, AuditOutcome::Authorized);
    assert!(records.iter().all(|record| {
        record.record.project_id.as_ref() == Some(project.id())
            && record.record.agent_run_id.as_ref() == Some(launched.value.agent_run_id())
    }));
    assert_eq!(
        project
            .terminal_session(launched.value.terminal_id())
            .unwrap()
            .status(),
        TerminalStatus::Exited
    );
    let debug = format!("{records:?}");
    assert!(!debug.contains("private prompt sentinel"));
    assert!(!debug.contains("private command sentinel"));
    assert!(!debug.contains(project.root_path().to_string_lossy().as_ref()));
}

/// RFC-046 PR-046-B, D2, §4 of `what-an-unrecorded-launch-means.md`:
/// `AuditedAgentLaunch` must carry whatever `prepare_agent_run_launch`
/// returned rather than silently dropping it the way adopting the built
/// API verbatim would have -- production's own `launch_agent_run_with_
/// runtime` already returns it and `register_approval_channel`
/// (`tekstide` crate) already consumes it by value.
///
/// **`Supervised` must not bind a channel at all** -- its own guard,
/// response 369 required R1: `None` here is correct, but by itself
/// proves less than it looks like it does (see
/// `managed_launch_carries_a_real_bound_approval_endpoint` below for
/// the property that actually needs `Some`). Reading `launched.value.
/// approval_endpoint` in the assertion still makes the field's own
/// *presence* a compile-time dependency of this test -- deleting the
/// field breaks the build here, even though this test alone cannot
/// distinguish a correctly-absent endpoint from one silently dropped.
#[test]
fn supervised_launch_does_not_bind_an_approval_endpoint() {
    let dirs = TestAuditDirs::new("integration-managed-approval-endpoint");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();

    let launched = AuditCoordinator::new(&mut store, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();

    assert!(
        launched.value.approval_endpoint.is_none(),
        "Supervised must never bind an approval channel"
    );
}

/// Response 369 required R1: §4 of `what-an-unrecorded-launch-means.md`
/// claimed a test asserting a `Managed` launch's endpoint survives
/// "cannot be written at all yet and will be forgotten" -- false,
/// checked by writing it. The sibling `Supervised` test above fails only
/// if `approval_endpoint` is *deleted*; it cannot fail if the endpoint
/// were hardcoded `None`, or dropped anywhere in the plumbing between
/// `prepare_agent_run_launch` and the returned struct, since `None` is
/// also the correct answer for `Supervised` either way. **This is the
/// test that actually catches all three losses** -- deleted, hardcoded
/// `None`, dropped in transit -- because `Some(..)` is the only value a
/// genuinely-working path can produce here.
///
/// Trap for the next person who binds a real approval channel in a
/// test: the state root becomes part of a real Unix domain socket path,
/// bound by the kernel's own ~108-byte `sun_path` limit.
/// `TestAuditDirs`' own base (a `mktemp` path plus a descriptive label)
/// overflows it and fails with `Bind(SocketPathTooLong)` -- a
/// fixture-length problem that reads exactly like a bug in the code
/// under test. Use a short path instead (`$TMPDIR/tk<pid>` here).
#[test]
fn managed_launch_carries_a_real_bound_approval_endpoint() {
    let dirs = TestAuditDirs::new("integration-managed-approval-endpoint-some");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let approval_state_root = std::env::temp_dir().join(format!("tk{}", std::process::id()));
    fs::create_dir_all(&approval_state_root).unwrap();

    let mut profile = AiCliProfile::new(
        "builtin-ai",
        "Built-in AI",
        AiCliProfileSource::BuiltIn,
        AiCliExecutable::Absolute {
            path: Path::new("/bin/sh").to_path_buf(),
            provenance: AiCliExecutableProvenance::SystemPathReviewed,
        },
        AgentCompatibilityLevel::Managed,
    );
    profile.workspace_discovery_policy = AiCliWorkspaceDiscoveryPolicy::DisabledByLaunch {
        evidence: "reviewed project-config discovery disable flag".to_owned(),
    };
    profile.adapter_capabilities.structured_action_approval = true;
    let request = AgentRunLaunchRequest::new(
        project.id().clone(),
        profile.id.clone(),
        "private prompt sentinel",
    )
    .with_approval_channel(approval_state_root.clone());
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect(
            "a Managed profile with structured_action_approval and a configured approval \
             channel must validate",
        );
    let plan = AgentRunLaunchPlan::from_validation(validation, "private command sentinel").unwrap();
    let mut runtime = TerminalRuntime::new();

    let launched = AuditCoordinator::new(&mut store, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .expect("a Managed launch with a configured approval channel must launch and bind it");

    assert!(
        launched.value.approval_endpoint.is_some(),
        "a Managed launch must carry a real, bound approval channel endpoint out -- None here \
         would mean the endpoint was hardcoded, dropped in the plumbing, or never bound at all"
    );

    fs::remove_dir_all(&approval_state_root).ok();
}

/// RFC-017 PR-017-F: `plain_terminal_observation`'s first producer,
/// proven against a real, file-backed `AuditStore` (not a mock writer)
/// -- the same convention `trust_grant_commits_authorization_before_mutation_and_applied_outcome`
/// above uses. `record.validate()` is the direct proof this conforms to
/// the frozen family (`valid_plain_terminal`) rather than assuming a
/// hand-built record happens to satisfy it.
#[test]
fn plain_terminal_started_persists_a_valid_record() {
    let dirs = TestAuditDirs::new("plain-terminal-started");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();
    let terminal_id = TerminalId::new_uuid();

    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_plain_terminal_started(project_id.clone(), terminal_id.clone());

    assert_eq!(status, AuditObservationStatus::Persisted);
    assert_eq!(health.status(), AuditHealthStatus::Healthy);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::PlainTerminalObservation);
    assert_eq!(record.outcome, AuditOutcome::Started);
    assert_eq!(record.project_id, Some(project_id));
    assert_eq!(record.terminal_id, Some(terminal_id));
    assert!(
        record.reason_code.is_none(),
        "Started must carry no reason code, per valid_plain_terminal"
    );
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// Terminal launch UX handoff: `plain_terminal_observation`'s second
/// producer, closing the PR-017-F known limitation that only `Started`
/// was ever reachable. Proves the `TerminationOutcome::Exited` ->
/// `AuditReasonCode::ProcessExited` mapping (the review gate's own named
/// case: "conforming to the frozen family, with the `reason_code` the
/// schema requires for non-`Started` outcomes") against a real store,
/// the same way `plain_terminal_started_persists_a_valid_record` does
/// for `Started`.
#[test]
fn plain_terminal_terminated_persists_a_valid_record_with_the_real_exit_reason() {
    let dirs = TestAuditDirs::new("plain-terminal-terminated");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();
    let terminal_id = TerminalId::new_uuid();

    let status = AuditCoordinator::new(&mut store, &mut health).record_plain_terminal_terminated(
        project_id.clone(),
        terminal_id.clone(),
        &TerminationOutcome::Exited { exit_status: 0 },
    );

    assert_eq!(status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::PlainTerminalObservation);
    assert_eq!(record.outcome, AuditOutcome::Terminated);
    assert_eq!(record.project_id, Some(project_id));
    assert_eq!(record.terminal_id, Some(terminal_id));
    assert_eq!(record.reason_code, Some(AuditReasonCode::ProcessExited));
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// The signalled/killed-after-timeout side of the same mapping --
/// `ManagedProcessLifecycle`'s own established `TerminationOutcome`-to-
/// `AuditReasonCode` precedent, reused rather than re-decided.
#[test]
fn plain_terminal_terminated_maps_a_signal_outcome_to_process_terminated() {
    let dirs = TestAuditDirs::new("plain-terminal-terminated-signal");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();

    let status = AuditCoordinator::new(&mut store, &mut health).record_plain_terminal_terminated(
        ProjectId::new_uuid(),
        TerminalId::new_uuid(),
        &TerminationOutcome::TerminatedBySignal {
            signal: crate::runtime::terminal::TerminationSignal::Sigterm,
        },
    );

    assert_eq!(status, AuditObservationStatus::Persisted);
    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(
        records[0].record.reason_code,
        Some(AuditReasonCode::ProcessTerminated)
    );
}

/// Review 657 round 3's acceptance (`TerminationOutcome::CommittedToExit`):
/// unlike `Failed`/`OrphanedUnknown` just below, this *is* audited, under
/// `ProcessTerminated` -- reused rather than given a new code, since a
/// new code would need a real schema migration (`schema.rs`'s frozen v3
/// `CHECK` constraint enumerates every allowed value) this proposal was
/// never reviewed to include. Kept consistent with the agent-run-linked
/// path's identical choice (`apply_managed_agent_terminal_outcome`'s own
/// test cluster, further down this file).
#[test]
fn plain_terminal_terminated_maps_a_committed_to_exit_outcome_to_process_terminated() {
    let dirs = TestAuditDirs::new("plain-terminal-terminated-committed-to-exit");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();

    let status = AuditCoordinator::new(&mut store, &mut health).record_plain_terminal_terminated(
        ProjectId::new_uuid(),
        TerminalId::new_uuid(),
        &TerminationOutcome::CommittedToExit {
            summary: BoundedRuntimeSummary::new(
                "process has committed to exiting but no exit status arrived",
            ),
        },
    );

    assert_eq!(status, AuditObservationStatus::Persisted);
    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(
        records[0].record.reason_code,
        Some(AuditReasonCode::ProcessTerminated)
    );
}

/// `Failed`/`OrphanedUnknown` are ambiguous outcomes a plain, non-blocking
/// exit check cannot itself resolve into a confident reason -- matching
/// `ManagedProcessLifecycle`'s own precedent, nothing is written rather
/// than guessing a reason code.
#[test]
fn plain_terminal_terminated_is_not_required_for_an_ambiguous_outcome() {
    let dirs = TestAuditDirs::new("plain-terminal-terminated-ambiguous");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();

    let status = AuditCoordinator::new(&mut store, &mut health).record_plain_terminal_terminated(
        ProjectId::new_uuid(),
        TerminalId::new_uuid(),
        &TerminationOutcome::Failed {
            summary: BoundedRuntimeSummary::new("exited without exit code or signal"),
        },
    );

    assert_eq!(status, AuditObservationStatus::NotRequired);
    assert!(
        store
            .query(&AuditQuery::latest(10))
            .unwrap()
            .records
            .is_empty()
    );
}

/// RFC-018 PR-018-D: `paste_blocked`'s first producer, persisting a
/// record `valid_paste_blocked` itself accepts -- every field the
/// frozen family fixes (`action_kind`, `actor_kind`, `action_source`,
/// `reason_code`, `outcome`) checked explicitly, not only via
/// `validate()`, so a future change to `paste_blocked_record` that
/// drifted from the frozen contract fails here by name.
#[test]
fn paste_blocked_persists_a_valid_record_conforming_to_the_frozen_family() {
    let dirs = TestAuditDirs::new("paste-blocked");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();
    let terminal_id = TerminalId::new_uuid();

    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_paste_blocked(project_id.clone(), terminal_id.clone());

    assert_eq!(status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::PasteBlocked);
    assert_eq!(record.outcome, AuditOutcome::Blocked);
    assert_eq!(
        record.action_kind,
        crate::audit::AuditActionKind::TerminalPaste
    );
    assert_eq!(record.actor_kind, crate::audit::AuditActorKind::AppPolicy);
    assert_eq!(
        record.action_source,
        crate::audit::AuditActionSource::PolicyEngine
    );
    assert_eq!(record.reason_code, Some(AuditReasonCode::PastePolicy));
    assert_eq!(record.project_id, Some(project_id));
    assert_eq!(record.terminal_id, Some(terminal_id));
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// **Ablation**: `valid_paste_blocked` requires `outcome == Blocked`
/// specifically -- the constraint RFC-018 names as the reason this
/// family can only ever record refusals, never a paste the user
/// confirms. Constructing the same record shape with `outcome` swapped
/// to a value this family does not accept proves the schema's own
/// validation is what enforces this, not merely that the producer
/// happens to always pass `Blocked`.
#[test]
fn paste_blocked_schema_rejects_any_outcome_other_than_blocked() {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::PasteBlocked,
        AuditOutcome::Applied,
        crate::audit::AuditActionKind::TerminalPaste,
        crate::audit::AuditActorKind::AppPolicy,
        crate::audit::AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::new_uuid());
    record.terminal_id = Some(TerminalId::new_uuid());
    record.reason_code = Some(AuditReasonCode::PastePolicy);

    assert!(
        record.validate().is_err(),
        "outcome != Blocked must fail valid_paste_blocked -- a paste the user confirms has no \
         valid encoding in this family, and this is the check that enforces it"
    );
}

/// RFC-082 slice A: `mimlys_task_start`'s producer writes each of its three results as a row the
/// store reads back with the shape the work order names: the task as the subject when one was
/// made, none when none is known to have been, `risk_level` never, no goal anywhere.
#[test]
fn mimlys_task_start_persists_each_result_as_the_ordered_row() {
    use crate::audit::{AuditActionSource, AuditActorKind, AuditReference, MimlysStartResult};
    let dirs = TestAuditDirs::new("mimlys-task-start");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();
    let task = "01a2b756-5613-7636-8968-716bcfddc544";
    for result in [
        MimlysStartResult::Applied {
            task: AuditReference::new(task).unwrap(),
        },
        MimlysStartResult::Refused,
        MimlysStartResult::OutcomeUnknown,
    ] {
        let status = AuditCoordinator::new(&mut store, &mut health)
            .record_mimlys_task_start(project_id.clone(), result);
        assert_eq!(status, AuditObservationStatus::Persisted);
    }
    let mut records: Vec<_> = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|r| r.record)
        .collect();
    records.reverse();
    assert_eq!(records.len(), 3);
    for record in &records {
        assert_eq!(record.family, AuditEventFamily::Mimlys);
        assert_eq!(record.action_kind, AuditActionKind::MimlysTaskStart);
        assert_eq!(record.actor_kind, AuditActorKind::User);
        assert_eq!(record.action_source, AuditActionSource::TrustedUi);
        assert_eq!(record.project_id, Some(project_id.clone()));
        assert_eq!(record.risk_level, None, "Tekstide did not rate it");
        assert_eq!(record.operation_id, None);
        assert_eq!(record.terminal_id, None);
        assert_eq!(record.agent_run_id, None);
        assert_eq!(record.approval_id, None);
        assert_eq!(record.adapter_profile_ref, None);
    }
    assert_eq!(records[0].outcome, AuditOutcome::Applied);
    assert_eq!(records[0].subject_kind, Some(AuditSubjectKind::MimlysTask));
    assert_eq!(
        records[0].subject_ref.as_ref().map(AuditReference::as_str),
        Some(task)
    );
    assert_eq!(records[0].reason_code, None);
    assert_eq!(records[1].outcome, AuditOutcome::Failed);
    assert_eq!(
        records[1].reason_code,
        Some(AuditReasonCode::RuntimeFailure)
    );
    assert_eq!(records[1].subject_ref, None);
    assert_eq!(records[2].outcome, AuditOutcome::Failed);
    assert_eq!(
        records[2].reason_code,
        Some(AuditReasonCode::OutcomeUnknown)
    );
    assert_eq!(records[2].subject_kind, None);
}

/// RFC-031 PR-031-A: `restricted_mode_blocked`'s first producer,
/// persisting a record `valid_restricted_mode_blocked` itself accepts.
/// **The test that matters more than presence**, per
/// `what-the-store-may-hold.md`: `subject_ref`/`subject_kind` asserted
/// `None` directly, not merely unset by inspection -- this is the
/// assertion that fails if a future "improvement" starts putting the
/// project's directory name in.
#[test]
fn restricted_mode_blocked_persists_a_valid_record_conforming_to_the_frozen_family() {
    let dirs = TestAuditDirs::new("restricted-mode-blocked");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();

    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_restricted_mode_blocked(project_id.clone());

    assert_eq!(status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::RestrictedModeBlocked);
    assert_eq!(record.outcome, AuditOutcome::Blocked);
    assert_eq!(
        record.action_kind,
        crate::audit::AuditActionKind::RestrictedFeature
    );
    assert_eq!(record.actor_kind, crate::audit::AuditActorKind::AppPolicy);
    assert_eq!(
        record.action_source,
        crate::audit::AuditActionSource::PolicyEngine
    );
    assert_eq!(record.reason_code, Some(AuditReasonCode::RestrictedMode));
    assert_eq!(record.project_id, Some(project_id));
    assert_eq!(
        record.terminal_id, None,
        "a refused launch never reaches a terminal"
    );
    assert_eq!(record.agent_run_id, None);
    assert_eq!(record.approval_id, None);
    assert_eq!(
        record.subject_kind, None,
        "what-the-store-may-hold.md: no path-shaped text belongs in this record"
    );
    assert_eq!(
        record.subject_ref, None,
        "what-the-store-may-hold.md: no path-shaped text belongs in this record"
    );
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// **Ablation**: `valid_restricted_mode_blocked` requires
/// `outcome == Blocked` specifically, the same shape
/// `paste_blocked_schema_rejects_any_outcome_other_than_blocked` already
/// proves for a sibling family.
#[test]
fn restricted_mode_blocked_schema_rejects_any_outcome_other_than_blocked() {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::RestrictedModeBlocked,
        AuditOutcome::Failed,
        crate::audit::AuditActionKind::RestrictedFeature,
        crate::audit::AuditActorKind::AppPolicy,
        crate::audit::AuditActionSource::PolicyEngine,
    );
    record.project_id = Some(ProjectId::new_uuid());
    record.reason_code = Some(AuditReasonCode::RestrictedMode);

    assert!(
        record.validate().is_err(),
        "outcome != Blocked must fail valid_restricted_mode_blocked -- this family exists only \
         to record a refusal"
    );
}

/// RFC-031 PR-031-B: `project_added`'s first producer, persisting a
/// record `valid_project_added` itself accepts. `subject_ref` asserted
/// `None` directly, the same required check
/// `restricted_mode_blocked_persists_a_valid_record_conforming_to_the_frozen_family`
/// applies to its own family.
#[test]
fn project_added_persists_a_valid_record_conforming_to_the_frozen_family() {
    let dirs = TestAuditDirs::new("project-added");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();

    let status =
        AuditCoordinator::new(&mut store, &mut health).record_project_added(project_id.clone());

    assert_eq!(status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::ProjectAdded);
    assert_eq!(record.outcome, AuditOutcome::Applied);
    assert_eq!(
        record.action_kind,
        crate::audit::AuditActionKind::ProjectAdd
    );
    assert_eq!(record.actor_kind, crate::audit::AuditActorKind::User);
    assert_eq!(
        record.action_source,
        crate::audit::AuditActionSource::AppCommand
    );
    assert_eq!(record.project_id, Some(project_id));
    assert_eq!(record.terminal_id, None);
    assert_eq!(record.agent_run_id, None);
    assert_eq!(record.approval_id, None);
    assert_eq!(record.operation_id, None);
    assert_eq!(record.risk_level, None);
    assert_eq!(record.adapter_profile_ref, None);
    assert_eq!(record.reason_code, None);
    assert_eq!(
        record.subject_kind, None,
        "what-the-store-may-hold.md: no path-shaped text belongs in this record -- project_id \
         already identifies the project"
    );
    assert_eq!(record.subject_ref, None);
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// **Ablation**: `valid_project_added` requires `outcome == Applied`
/// specifically and `no_optional_context` (every optional field unset),
/// the same shape the sibling families' own schema-rejection tests use.
#[test]
fn project_added_schema_rejects_any_outcome_other_than_applied() {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::ProjectAdded,
        AuditOutcome::Requested,
        crate::audit::AuditActionKind::ProjectAdd,
        crate::audit::AuditActorKind::User,
        crate::audit::AuditActionSource::AppCommand,
    );
    record.project_id = Some(ProjectId::new_uuid());

    assert!(
        record.validate().is_err(),
        "outcome != Applied must fail valid_project_added -- adding a project is not a two-phase \
         operation in this schema"
    );
}

/// RFC-023 PR-023-D: `config_policy_increase`'s producer, the same
/// two-linked-records shape `trust_grant_commits_authorization_before_mutation_and_applied_outcome`
/// proves for `grant_project_trust` -- `Authorized` then `Applied`,
/// sharing one `operation_id`, both real, persisted, queried-back
/// records rather than in-memory values.
#[test]
fn sensitive_config_policy_increase_persists_authorized_then_applied_sharing_one_operation_id() {
    let dirs = TestAuditDirs::new("config-policy-increase");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();

    let status =
        AuditCoordinator::new(&mut store, &mut health).record_sensitive_config_policy_increase();
    assert_eq!(status, AuditObservationStatus::Persisted);

    let mut records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2, "{records:?}");
    records.sort_by_key(|record| record.outcome == AuditOutcome::Applied);
    let (authorized, applied) = (&records[0], &records[1]);

    for record in [authorized, applied] {
        assert_eq!(record.family, AuditEventFamily::SensitiveConfigChanged);
        assert_eq!(
            record.action_kind,
            crate::audit::AuditActionKind::ConfigPolicyIncrease
        );
        assert_eq!(record.actor_kind, crate::audit::AuditActorKind::User);
        assert_eq!(
            record.action_source,
            crate::audit::AuditActionSource::TrustedUi
        );
        assert_eq!(record.reason_code, Some(AuditReasonCode::PolicyChanged));
        assert_eq!(
            record.project_id, None,
            "no project to attribute a global config change to"
        );
        assert_eq!(record.subject_kind, None);
        assert_eq!(
            record.subject_ref, None,
            "structurally impossible for this family -- see sensitive_config_changed_record's \
             own doc comment"
        );
        record
            .validate()
            .expect("a real producer's record must satisfy the frozen family's own predicate");
    }
    assert_eq!(authorized.outcome, AuditOutcome::Authorized);
    assert_eq!(applied.outcome, AuditOutcome::Applied);
    assert!(authorized.operation_id.is_some());
    assert_eq!(authorized.operation_id, applied.operation_id);
    assert_ne!(
        authorized.event_id, applied.event_id,
        "two distinct events, not the same record persisted twice"
    );
}

/// **Ablation**: `valid_config_change`'s `ConfigPolicyIncrease` arm
/// requires `operation_id.is_some()`.
#[test]
fn sensitive_config_policy_increase_schema_rejects_a_missing_operation_id() {
    let record = DurableAuditRecordV1::new(
        AuditEventFamily::SensitiveConfigChanged,
        AuditOutcome::Authorized,
        crate::audit::AuditActionKind::ConfigPolicyIncrease,
        crate::audit::AuditActorKind::User,
        crate::audit::AuditActionSource::TrustedUi,
    );
    assert!(
        record.validate().is_err(),
        "ConfigPolicyIncrease without an operation_id must fail -- it is the one direction that \
         requires authorization to be traceable"
    );
}

/// RFC-023 PR-023-D: `config_policy_reduce`'s producer -- single stage,
/// no `operation_id`, `AppPolicy`/`PolicyEngine` rather than a user
/// actor, matching the asymmetry RFC-023's own §Audit pins: tightening
/// never needs authorization.
#[test]
fn sensitive_config_policy_reduce_persists_a_valid_record_conforming_to_the_frozen_family() {
    let dirs = TestAuditDirs::new("config-policy-reduce");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();

    let status =
        AuditCoordinator::new(&mut store, &mut health).record_sensitive_config_policy_reduce();
    assert_eq!(status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::SensitiveConfigChanged);
    assert_eq!(record.outcome, AuditOutcome::Applied);
    assert_eq!(
        record.action_kind,
        crate::audit::AuditActionKind::ConfigPolicyReduce
    );
    assert_eq!(record.actor_kind, crate::audit::AuditActorKind::AppPolicy);
    assert_eq!(
        record.action_source,
        crate::audit::AuditActionSource::PolicyEngine
    );
    assert_eq!(record.reason_code, Some(AuditReasonCode::PolicyChanged));
    assert_eq!(record.operation_id, None);
    assert_eq!(record.project_id, None);
    assert_eq!(record.subject_kind, None);
    assert_eq!(record.subject_ref, None);
    record
        .validate()
        .expect("a real producer's record must satisfy the frozen family's own predicate");
}

/// **Ablation**: `valid_config_change`'s `ConfigPolicyReduce` arm
/// requires `outcome == Applied` and `operation_id.is_none()` --
/// checked here with a present `operation_id`, the direction-specific
/// half `sensitive_config_policy_increase_schema_rejects_a_missing_operation_id`
/// does not cover.
#[test]
fn sensitive_config_policy_reduce_schema_rejects_a_present_operation_id() {
    let mut record = DurableAuditRecordV1::new(
        AuditEventFamily::SensitiveConfigChanged,
        AuditOutcome::Applied,
        crate::audit::AuditActionKind::ConfigPolicyReduce,
        crate::audit::AuditActorKind::AppPolicy,
        crate::audit::AuditActionSource::PolicyEngine,
    );
    record.reason_code = Some(AuditReasonCode::PolicyChanged);
    record.operation_id = Some(crate::domain::AuditOperationId::new_uuid());

    assert!(
        record.validate().is_err(),
        "ConfigPolicyReduce with an operation_id must fail -- reduce never requires \
         authorization, so an operation_id here would imply a confirmation step that did not \
         happen"
    );
}

/// RFC-023's own required sentinel test (implementation-handoff.md §8,
/// modeled on RFC-012's own): the honest form it takes here is that
/// *neither producer method accepts a config value as a parameter at
/// all* -- `record_sensitive_config_policy_increase`/`_reduce` take no
/// arguments describing what changed, only that a change of a given
/// direction occurred. A distinctive, secret-shaped string is not
/// merely absent from the real, persisted, queried-back record; there
/// is no code path by which one could reach it, the same "inert by
/// construction" shape this pack has used throughout
/// (`ConfigDiagnostic.message`, whose type is `&'static str`). Proven
/// against the real store round-trip (write, persist, query, format),
/// not by reading the source.
///
/// RFC-045 removed the other example this comment used to cite,
/// `RestrictedDefaultTrust` — a one-valued type guarding a field D3'
/// withdrew. The property it demonstrated now lives in the parser's own
/// permanent refusal of `projects.default_trust`
/// (`config::tests::model::configuration_can_never_grant_workspace_trust`).
#[test]
fn no_config_value_can_reach_a_sensitive_config_changed_record() {
    let dirs = TestAuditDirs::new("config-policy-sentinel");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let sentinel = "sk-live-sentinel-config-value-should-never-appear-here";

    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    coordinator.record_sensitive_config_policy_increase();
    coordinator.record_sensitive_config_policy_reduce();

    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    let debug = format!("{records:?}");
    assert!(!debug.contains(sentinel));
    assert!(!debug.contains("agent.profile"));
    assert!(!debug.contains("restricted_mode_blocks"));
}

#[test]
fn managed_launch_failure_is_recorded_after_authorization_without_process_attachment() {
    let dirs = TestAuditDirs::new("integration-managed-failure");
    let executable = dirs.base.join("temporary-agent");
    fs::write(&executable, "#!/bin/sh\nexit 0\n").unwrap();
    let mut permissions = fs::metadata(&executable).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o755);
    fs::set_permissions(&executable, permissions).unwrap();
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, &executable);
    fs::remove_file(&executable).unwrap();
    let mut runtime = TerminalRuntime::new();

    let error = AuditCoordinator::new(&mut store, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap_err();

    assert!(matches!(error, AuditIntegrationError::AgentLaunch(_)));
    assert!(project.agent_runs().is_empty());
    assert!(project.terminal_sessions().is_empty());
    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].record.outcome, AuditOutcome::Failed);
    assert_eq!(records[1].record.outcome, AuditOutcome::Authorized);
    assert_eq!(
        records[0].record.operation_id,
        records[1].record.operation_id
    );
}

/// RFC-046 PR-046-A, D1: the inverse of what this test asserted before
/// D1 -- renamed from `managed_launch_does_not_create_process_when_
/// authorization_cannot_persist`, since that is exactly the behaviour
/// D1 removes. RFC-047 D4: a broken audit store does not make an agent
/// run more dangerous, only unrecorded, so a launch must proceed even
/// when its own `Authorized` write fails. **This is the task
/// breakdown's own required ablation target**: reverting
/// `append_observation` back to `append_required` on the `Authorized`
/// write must make this test fail (it would return `Err` before ever
/// reaching the launch), not merely change what it asserts.
#[test]
fn managed_launch_still_creates_a_process_when_authorization_cannot_persist() {
    let dirs = TestAuditDirs::new("integration-managed-audit-failure");
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(1);
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();

    let _launched = AuditCoordinator::with_writer(&mut writer, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .expect("a launch must not depend on the audit store accepting its own Authorized write");

    assert!(
        !project.agent_runs().is_empty(),
        "the real process must exist regardless of the failed write"
    );
    assert!(!project.terminal_sessions().is_empty());
    assert_eq!(
        health.failure_count(),
        1,
        "the failed write is still real session history -- monotonic, so this alone does not \
         depend on what happens to any later write"
    );

    // Deliberately not asserted here: `launched.audit_status` and
    // `health.status()`. Both are entangled with whether the `Started`
    // write is attempted at all -- with `fail_on(1)`, a wrongly-attempted
    // `Started` write is attempt 2, which *succeeds*, which would flip
    // `audit_status` to `Persisted` and clear `write_status` back to
    // `Healthy`. That is `no_started_write_is_attempted_when_its_own_
    // authorized_did_not_persist`'s own property below, not this one's --
    // asserting it here is exactly the entanglement response 367 named
    // (this test's own first draft asserted both and failed under either
    // ablation, so a broken §3 guarantee would have pointed a reader at
    // launch unconditionality instead of at the thing that actually
    // broke).
}

/// Response 367 required R1: split out of
/// `managed_launch_still_creates_a_process_when_authorization_cannot_
/// persist`, which carried this property and the previous test's own
/// property under one name -- ablating the two independently both
/// failed the same test, so a future reader who broke *this* guarantee
/// would have been told about launch unconditionality instead, §4.1's
/// own test-naming form of the RFC's recurring defect. §3: absent is
/// permitted, inconsistent is not -- once the `Authorized` write fails
/// to persist, the `Started` write must never even be attempted, not
/// merely rejected by the store's own `MissingAuthorization` check.
#[test]
fn no_started_write_is_attempted_when_its_own_authorized_did_not_persist() {
    let dirs = TestAuditDirs::new("integration-managed-no-started-without-authorized");
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(1);
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();

    let launched = AuditCoordinator::with_writer(&mut writer, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .expect("a launch must not depend on the audit store accepting its own Authorized write");

    // Both of these are symptoms specific to *this* property: if the
    // `Started` write were wrongly attempted, it would succeed (attempt
    // 2 under `fail_on(1)`), flipping `audit_status` to `Persisted` and
    // clearing `write_status` back to `Healthy` -- exactly the two
    // signals the sibling test above deliberately does not check.
    assert_eq!(
        launched.audit_status,
        AuditObservationStatus::Degraded,
        "no write after the failed Authorized attempt can have succeeded, since none should have \
         been attempted"
    );
    assert_eq!(
        health.status(),
        AuditHealthStatus::Degraded,
        "a wrongly-attempted and wrongly-successful Started write would clear this"
    );

    assert_eq!(
        writer.attempt_count, 1,
        "no Started record may be attempted once its own Authorized failed to persist -- only the \
         one failed Authorized attempt should exist, not a second, doomed write"
    );
    assert!(
        writer.records.is_empty(),
        "the one attempt failed, so nothing was actually persisted"
    );
}

#[test]
fn plain_agent_launch_is_not_relabelled_as_durably_authorized() {
    let dirs = TestAuditDirs::new("integration-plain-launch");
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(usize::MAX);
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for_level(
        &project,
        Path::new("/bin/sh"),
        AgentCompatibilityLevel::Plain,
    );
    let mut runtime = TerminalRuntime::new();

    let error = AuditCoordinator::with_writer(&mut writer, &mut health)
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap_err();

    assert_eq!(error, AuditIntegrationError::InvalidTypedContext);
    assert_eq!(writer.attempt_count, 0);
    assert!(project.agent_runs().is_empty());
    assert!(project.terminal_sessions().is_empty());
    assert_eq!(health.status(), AuditHealthStatus::Healthy);
}

#[test]
fn termination_truth_survives_observational_audit_failure() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let dirs = TestAuditDirs::new("integration-termination-audit-failure");
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(3);
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let (launched, result) = {
        let mut coordinator = AuditCoordinator::with_writer(&mut writer, &mut health);
        let launched = coordinator
            .launch_audited_agent_run(&mut project, plan, &mut runtime)
            .unwrap();
        let handle =
            TerminalRuntimeHandle::new(launched.value.terminal_id().clone(), project.id().clone());
        wait_for_shell_ready(&mut runtime, &handle);
        runtime.write_input(&handle, b"exit 0\n").unwrap();
        let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let result = coordinator
            .apply_managed_agent_terminal_outcome(&mut project, &launched.value, &outcome)
            .unwrap();
        (launched, result)
    };

    assert_eq!(result.audit_status, AuditObservationStatus::Degraded);
    assert_eq!(
        project
            .terminal_session(launched.value.terminal_id())
            .unwrap()
            .status(),
        TerminalStatus::Exited
    );
    assert_eq!(writer.records.len(), 2);
    assert_eq!(writer.attempt_count, 3);
    assert_eq!(health.failure_count(), 1);
}

/// RFC-048: **the ending, read back from a real store.** A real run exits, and
/// the trail carries `Terminated`/`ProcessExited` after its own `Started`, under
/// the **same operation id** — which is what makes the two phases one run's
/// story rather than two unrelated rows.
///
/// The record's fields are asserted **exhaustively**, and that is the proof §2
/// asks for: there is no field left that an exit status, a signal number or a
/// `BoundedRuntimeSummary` could have reached.
#[test]
fn a_run_that_exits_records_terminated_with_no_payload_from_the_outcome() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let dirs = TestAuditDirs::new("integration-agent-termination-exited");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();

    let identity = {
        let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
        let launched = coordinator
            .launch_audited_agent_run(&mut project, plan, &mut runtime)
            .unwrap();
        let identity = launched.value.identity();
        let handle = TerminalRuntimeHandle::new(identity.terminal_id.clone(), project.id().clone());
        wait_for_shell_ready(&mut runtime, &handle);
        runtime.write_input(&handle, b"exit 0\n").unwrap();
        let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
            .unwrap()
            .unwrap();
        coordinator
            .apply_agent_terminal_outcome(&mut project, &identity, &outcome)
            .unwrap();
        identity
    };

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    let terminated = records
        .iter()
        .find(|record| record.outcome == AuditOutcome::Terminated)
        .expect("the ending must be in the store, not only in the return value");
    let started = records
        .iter()
        .find(|record| record.outcome == AuditOutcome::Started)
        .expect("its own Started phase");

    assert_eq!(
        terminated.operation_id, started.operation_id,
        "the two phases are one run's story only if they share an operation id"
    );
    assert_eq!(terminated.family, AuditEventFamily::ManagedProcessLifecycle);
    assert_eq!(
        terminated.reason_code,
        Some(crate::audit::AuditReasonCode::ProcessExited)
    );
    // Exhaustive, deliberately: every remaining field of the record is named
    // here, so there is nowhere an exit status or a runtime summary could be
    // hiding (§2).
    assert_eq!(terminated.project_id, Some(project.id().clone()));
    assert_eq!(terminated.agent_run_id, Some(identity.agent_run_id.clone()));
    assert_eq!(terminated.terminal_id, Some(identity.terminal_id.clone()));
    assert_eq!(
        terminated.adapter_profile_ref,
        Some(identity.adapter_profile_ref.clone())
    );
    assert_eq!(
        terminated.action_kind,
        crate::audit::AuditActionKind::ManagedAgentLaunch
    );
    // Not the user: a process ending is observed, not asked for — the same
    // pairing `managed_process_record` gives every phase but `Authorized`.
    assert_eq!(terminated.actor_kind, crate::audit::AuditActorKind::Runtime);
    assert_eq!(
        terminated.action_source,
        crate::audit::AuditActionSource::RuntimeObserver
    );
    assert!(terminated.approval_id.is_none());
    assert!(terminated.subject_kind.is_none());
    assert!(terminated.subject_ref.is_none());
    assert!(terminated.risk_level.is_none());
}

/// RFC-048 D1: a run **killed** — the shape a project close produces — records
/// `ProcessTerminated`. The signal number itself never reaches the record.
#[test]
fn a_run_killed_by_a_signal_records_process_terminated_without_the_signal() {
    let dirs = TestAuditDirs::new("integration-agent-termination-killed");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    let launched = coordinator
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    let identity = launched.value.identity();
    let killed = TerminationOutcome::KilledAfterTimeout {
        initial_signal: crate::runtime::terminal::TerminationSignal::Sigterm,
        fallback_signal: crate::runtime::terminal::TerminationSignal::Sigkill,
    };

    coordinator
        .apply_agent_terminal_outcome(&mut project, &identity, &killed)
        .unwrap();

    let terminated = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .find(|record| record.outcome == AuditOutcome::Terminated)
        .expect("a killed run has an ending the trail can state");
    assert_eq!(
        terminated.reason_code,
        Some(crate::audit::AuditReasonCode::ProcessTerminated)
    );
    let debug = format!("{terminated:?}");
    assert!(
        !debug.contains("Sigterm") && !debug.contains("Sigkill"),
        "no signal reaches the record: {debug}"
    );

    let handle = TerminalRuntimeHandle::new(identity.terminal_id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
}

/// RFC-048 D1: a runtime failure **after the run started** is an ending, and the
/// trail can state it — `RuntimeFailure`.
///
/// This is the one behaviour change to the existing producer: `Failed` used to be
/// grouped with `OrphanedUnknown` and recorded nothing, which said of an observed
/// failure what §1 says only of an unobserved one. The summary it carries — which
/// can contain paths — still reaches no field.
#[test]
fn a_post_start_runtime_failure_records_runtime_failure_without_its_summary() {
    let dirs = TestAuditDirs::new("integration-agent-termination-failed");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    let launched = coordinator
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    let identity = launched.value.identity();
    let failed = TerminationOutcome::Failed {
        summary: BoundedRuntimeSummary::new("/home/someone/private/path sentinel"),
    };

    coordinator
        .apply_agent_terminal_outcome(&mut project, &identity, &failed)
        .unwrap();

    let terminated = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .find(|record| record.outcome == AuditOutcome::Terminated)
        .expect("an observed failure is an ending, unlike an unobserved one");
    assert_eq!(
        terminated.reason_code,
        Some(crate::audit::AuditReasonCode::RuntimeFailure)
    );
    let debug = format!("{terminated:?}");
    assert!(
        !debug.contains("sentinel") && !debug.contains("private"),
        "no runtime summary text reaches the record (§2): {debug}"
    );

    let handle = TerminalRuntimeHandle::new(identity.terminal_id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
}

/// Review 657 round 3's acceptance: the same shape as the runtime-failure
/// test immediately above, for `TerminationOutcome::CommittedToExit` --
/// an observed ending (unlike `OrphanedUnknown`, tested below), audited
/// as `ProcessTerminated` rather than `RuntimeFailure` (the process has
/// not failed) or silence. `ProcessTerminated`, not a new code: a new
/// code would need a real schema migration (`schema.rs`'s frozen v3
/// `CHECK` constraint enumerates every allowed `reason_code` value),
/// which this proposal was never reviewed to include -- see this
/// crate's `apply_managed_agent_terminal_outcome` for the full reasoning.
#[test]
fn a_committed_to_exit_outcome_records_process_terminated_without_its_summary() {
    let dirs = TestAuditDirs::new("integration-agent-termination-committed-to-exit");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    let launched = coordinator
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    let identity = launched.value.identity();
    let committed = TerminationOutcome::CommittedToExit {
        summary: BoundedRuntimeSummary::new("/home/someone/private/path sentinel"),
    };

    coordinator
        .apply_agent_terminal_outcome(&mut project, &identity, &committed)
        .unwrap();

    let terminated = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .find(|record| record.outcome == AuditOutcome::Terminated)
        .expect("a committed-to-exit outcome is an observed ending the trail can state");
    assert_eq!(
        terminated.reason_code,
        Some(crate::audit::AuditReasonCode::ProcessTerminated)
    );
    let debug = format!("{terminated:?}");
    assert!(
        !debug.contains("sentinel") && !debug.contains("private"),
        "no runtime summary text reaches the record (§2): {debug}"
    );

    let handle = TerminalRuntimeHandle::new(identity.terminal_id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
}

/// RFC-048 D6: **the ordering is the store's job.** The producer does not
/// re-check it, so this asserts the store refuses a `Terminated` phase for an
/// operation id that has no `started` one — the case an unaudited launch would
/// otherwise produce.
#[test]
fn the_store_refuses_a_termination_for_a_run_that_never_started() {
    let dirs = TestAuditDirs::new("integration-agent-termination-unstarted");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    let launched = coordinator
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    // The same run, but an operation id the store has never seen a `started`
    // phase for: exactly what a launch that was not audited would hand over.
    let unstarted = crate::audit::AuditedAgentRunIdentity {
        operation_id: crate::domain::AuditOperationId::new_uuid(),
        ..launched.value.identity()
    };
    let outcome = TerminationOutcome::Exited { exit_status: 0 };

    let result = coordinator
        .apply_agent_terminal_outcome(&mut project, &unstarted, &outcome)
        .unwrap();

    assert_eq!(
        result.audit_status,
        AuditObservationStatus::Degraded,
        "the store refuses the phase, and the producer reports it rather than hiding it"
    );
    let terminated = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .filter(|record| record.record.outcome == AuditOutcome::Terminated)
        .count();
    assert_eq!(terminated, 0, "and nothing was written");
}

#[test]
fn orphaned_runtime_truth_is_not_mislabeled_as_durable_termination() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let dirs = TestAuditDirs::new("integration-orphaned-runtime");
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(usize::MAX);
    let mut project = trusted_project_for(&dirs, 1);
    let plan = launch_plan_for(&project, Path::new("/bin/sh"));
    let mut runtime = TerminalRuntime::new();
    let mut coordinator = AuditCoordinator::with_writer(&mut writer, &mut health);
    let launched = coordinator
        .launch_audited_agent_run(&mut project, plan, &mut runtime)
        .unwrap();
    let handle =
        TerminalRuntimeHandle::new(launched.value.terminal_id().clone(), project.id().clone());
    let orphaned = TerminationOutcome::OrphanedUnknown {
        summary: BoundedRuntimeSummary::new("private observer failure sentinel"),
    };

    let result = coordinator
        .apply_managed_agent_terminal_outcome(&mut project, &launched.value, &orphaned)
        .unwrap();

    assert_eq!(result.audit_status, AuditObservationStatus::NotRequired);
    assert_eq!(writer.attempt_count, 2);
    assert_eq!(
        project
            .terminal_session(launched.value.terminal_id())
            .unwrap()
            .status(),
        TerminalStatus::OrphanedUnknown
    );
    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Detached);
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .unwrap()
        .unwrap();
}

#[test]
fn open_and_save_symlink_blocks_persist_typed_reasons_without_paths() {
    let dirs = TestAuditDirs::new("integration-root-block");
    let project_root = dirs.base.join("project");
    let outside = dirs.base.join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(
        outside.join("secret-sentinel.txt"),
        "secret-content-sentinel",
    )
    .unwrap();
    symlink(
        outside.join("secret-sentinel.txt"),
        project_root.join("escape-sentinel"),
    )
    .unwrap();
    fs::write(project_root.join("editable.txt"), "before").unwrap();
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = project_for(&dirs, 1);

    let open_error = AuditCoordinator::new(&mut store, &mut health)
        .open_project_text_document(&mut project, "escape-sentinel")
        .unwrap_err();
    assert!(matches!(open_error, ProjectContentError::Open(_)));

    project.open_text_document("editable.txt").unwrap();
    project.replace_active_text("after").unwrap();
    fs::remove_file(project_root.join("editable.txt")).unwrap();
    symlink(
        outside.join("secret-sentinel.txt"),
        project_root.join("editable.txt"),
    )
    .unwrap();
    let save_error = AuditCoordinator::new(&mut store, &mut health)
        .save_project_text_document(&mut project)
        .unwrap_err();
    assert!(matches!(save_error, ProjectContentError::Save(_)));

    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 2);
    assert!(records.iter().all(|record| {
        record.record.family == AuditEventFamily::RootAccessBlocked
            && record.record.reason_code == Some(AuditReasonCode::SymlinkEscape)
            && record.record.project_id.as_ref() == Some(project.id())
            && record.record.terminal_id.is_none()
            && record.record.agent_run_id.is_none()
            && record.record.subject_ref.is_none()
    }));
    let debug = format!("{records:?}");
    assert!(!debug.contains("secret-sentinel"));
    assert!(!debug.contains("editable.txt"));
    assert!(!debug.contains("secret-content-sentinel"));
}

// --- RFC-021 PR-021-E2: command_approval family ---------------------------

/// `record_command_request` (`command_request`) is best-effort: nothing is
/// being authorized yet at this point (no execution to gate), so a write
/// failure degrades `AuditHealth` but is not surfaced as an error at all.
#[test]
fn command_request_is_best_effort_and_degrades_health_without_blocking() {
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(1);

    let result = AuditCoordinator::with_writer(&mut writer, &mut health).record_command_request(
        ProjectId::for_test(1),
        None,
        ApprovalId::new_uuid(),
        RiskLevel::Low,
    );

    assert_eq!(result, AuditObservationStatus::Degraded);
    assert_eq!(health.failure_count(), 1);
}

/// The RFC's fail-closed matrix, applied to `command_approve`/`command_
/// edit_and_approve`: the authorization write is **required** -- a
/// failure here must propagate as `Err`, exactly like `grant_project_
/// trust`'s authorization. `command_reject` has no authorization phase at
/// all and must never block, even when every write fails -- rejecting is
/// always the safe direction, and blocking it on an audit failure would
/// force an already-safe outcome into limbo.
#[test]
fn command_approve_authorization_failure_blocks_and_command_reject_never_blocks() {
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(1);

    let error = AuditCoordinator::with_writer(&mut writer, &mut health)
        .authorize_command_decision(
            ProjectId::for_test(1),
            None,
            ApprovalId::new_uuid(),
            RiskLevel::High,
            CommandDecisionActionKind::Approve,
        )
        .unwrap_err();
    assert_eq!(
        error,
        AuditIntegrationError::RequiredAuditUnavailable(AuditStoreErrorReason::StorageFull)
    );
    assert_eq!(health.failure_count(), 1);

    let mut reject_writer = RecordingWriter::fail_on(1);
    let result = AuditCoordinator::with_writer(&mut reject_writer, &mut health)
        .record_command_reject(
            ProjectId::for_test(1),
            None,
            ApprovalId::new_uuid(),
            RiskLevel::Low,
        );
    assert_eq!(result, AuditObservationStatus::Degraded);
    assert_eq!(health.failure_count(), 2);
}

/// `command_approve`'s full authorize-then-apply shape, persisted to a
/// real store and read back: `Authorized` then `Applied`, sharing one
/// `operation_id`, both in the `command_approval` family.
#[test]
fn command_approve_persists_authorized_then_applied_with_matching_operation_id() {
    let dirs = TestAuditDirs::new("integration-command-approve");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let approval_id = ApprovalId::new_uuid();

    let operation_id = AuditCoordinator::new(&mut store, &mut health)
        .authorize_command_decision(
            ProjectId::for_test(1),
            None,
            approval_id.clone(),
            RiskLevel::Medium,
            CommandDecisionActionKind::Approve,
        )
        .unwrap();
    AuditCoordinator::new(&mut store, &mut health).record_command_decision_outcome(
        ProjectId::for_test(1),
        None,
        approval_id,
        RiskLevel::Medium,
        CommandDecisionActionKind::Approve,
        operation_id.clone(),
        true,
    );

    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].record.outcome, AuditOutcome::Applied);
    assert_eq!(records[1].record.outcome, AuditOutcome::Authorized);
    assert_eq!(records[0].record.operation_id, Some(operation_id.clone()));
    assert_eq!(records[1].record.operation_id, Some(operation_id));
    assert!(records.iter().all(|record| {
        record.record.family == AuditEventFamily::CommandApproval
            && record.record.terminal_id.is_none()
            && record.record.subject_kind.is_none()
    }));
}

/// RFC-021 PR-021-E2 response 116 Required 1: on `DecideOutcome::
/// AuditBlocked` for an edit-and-approve, the stored request must remain
/// exactly as it was before the edit -- `display_command`, `risk_level`,
/// and `risk_reasons` all still describing the *original* proposal, never
/// the edited argv that was never actually authorized. This is the one
/// property `approval::tests::coordinator` cannot reach on its own: that
/// module has no path to a fake failing `AuditRecordWriter` (the trait is
/// `pub(crate)` but lives in the private `audit::integration` module,
/// which is never re-exported, so it cannot be named -- or implemented for
/// a caller's own type -- from outside `audit` and its descendants). This
/// module IS a descendant of `audit`, so it can use `RecordingWriter` and
/// `AuditCoordinator::with_writer` exactly as every other required-vs-
/// best-effort proof in this file does, while calling into
/// `approval::ApprovalCoordinator` (a fully public, crate-external type)
/// to exercise the property that actually lives there.
#[test]
fn edit_and_approve_audit_block_leaves_the_stored_request_describing_the_original_proposal() {
    const PROJECT_ROOT: &str = "/home/user/project";
    const STATE_ROOT: &str = "/home/user/.local/share/tekstide";

    let mut health = AuditHealth::default();
    // Attempt 1 is `record_command_request` during `receive_proposal`
    // (must succeed, or there is no request to edit); attempt 2 is
    // `authorize_command_decision` during `decide_with_edited_argv` (must
    // fail, to exercise `AuditBlocked`).
    let mut writer = RecordingWriter::fail_on(2);

    let command_proposal = CommandProposal::decode(
        PROTOCOL_VERSION,
        "t".repeat(64),
        "proposal-1".to_string(),
        vec!["git".to_string(), "status".to_string()],
        PathBuf::from(PROJECT_ROOT),
        None,
        None,
    )
    .expect("test proposal must decode");
    let (accepted, _peer) = AcceptedProposal::for_test(command_proposal.clone());

    let mut coordinator = ApprovalCoordinator::new();
    let agent_run_id = AgentRunId::for_test(1);
    let ReceiveOutcome::Created {
        request: original, ..
    } = coordinator.receive_proposal(
        ProjectId::for_test(1),
        agent_run_id.clone(),
        &VerifiedCwd::for_test(PROJECT_ROOT),
        Path::new(PROJECT_ROOT),
        Path::new(STATE_ROOT),
        accepted,
        crate::approval::ApprovalQueueLimits::default(),
        &mut AuditCoordinator::with_writer(&mut writer, &mut health),
    )
    else {
        panic!("must create a request");
    };
    assert_eq!(original.risk_level, RiskLevel::Low);

    let outcome = coordinator.decide_with_edited_argv(
        &agent_run_id,
        command_proposal.proposal_id(),
        vec!["rm".to_string(), "-rf".to_string(), "/etc".to_string()],
        &VerifiedCwd::for_test(PROJECT_ROOT),
        Path::new(PROJECT_ROOT),
        Path::new(STATE_ROOT),
        &mut AuditCoordinator::with_writer(&mut writer, &mut health),
    );

    let DecideOutcome::AuditBlocked(error) = outcome else {
        panic!("must be blocked -- got {outcome:?}");
    };
    // RFC-077 Stage 5: `approval::AuditIntegrationFailure` carries the
    // real `AuditIntegrationError`'s own `Debug` text rather than the
    // concrete type (which `approval` no longer names) -- checked here
    // against the same text that type's own `Debug` would produce, so
    // this still proves the underlying failure was the one expected,
    // not merely that *some* failure occurred.
    assert_eq!(
        error.reason(),
        format!(
            "{:?}",
            AuditIntegrationError::RequiredAuditUnavailable(AuditStoreErrorReason::StorageFull)
        )
    );
    // Nothing durable was written for the blocked authorization attempt --
    // only the one successful `command_request` write from receipt.
    assert_eq!(writer.records.len(), 1);

    let still_pending = coordinator
        .find(&agent_run_id, command_proposal.proposal_id())
        .expect("the request must still exist -- AuditBlocked does not remove it");
    assert_eq!(
        still_pending.decision,
        ApprovalDecision::Pending,
        "a blocked authorization must not apply the decision"
    );
    assert_eq!(still_pending.display_command, original.display_command);
    assert_eq!(still_pending.risk_level, original.risk_level);
    assert_eq!(still_pending.risk_reasons, original.risk_reasons);
}

/// RFC-033 PR-033-D: `transcript_purge`'s required gate, per the
/// handoff -- record that a purge occurred and its scope, **never a
/// path, never a byte count**. The real transcript's own path and its
/// real byte count are both asserted absent from the persisted record's
/// own `Debug` text, not merely "no field happens to be named that" --
/// the same kind of direct proof
/// `local_data_summary_counts_retained_bytes_without_transcript_content`
/// already uses for a comparable secret-content concern.
#[test]
fn purge_persists_a_completed_record_naming_only_the_project_scope() {
    let dirs = TestAuditDirs::new("integration-transcript-purge");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = project_for(&dirs, 1);
    let real_bytes = b"a real transcript's real, sensitive content";
    attach_real_transcript(&mut project, &dirs, real_bytes);
    let transcript_path = dirs.base.join("state").join("transcript.log");

    let result =
        AuditCoordinator::new(&mut store, &mut health).purge_project_transcripts(&mut project);

    let summary = result
        .value
        .expect("a real, non-project-local transcript purges cleanly");
    assert_eq!(summary.purged_transcripts, 1);
    assert_eq!(summary.bytes_removed, real_bytes.len() as u64);
    assert_eq!(result.audit_status, AuditObservationStatus::Persisted);
    assert_eq!(health.status(), AuditHealthStatus::Healthy);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(
        records.len(),
        1,
        "single-phase family, per valid_transcript_purge's own Completed/Failed-only outcome"
    );
    let record = &records[0];
    assert_eq!(record.family, AuditEventFamily::TranscriptPurge);
    assert_eq!(
        record.action_kind,
        crate::audit::AuditActionKind::TranscriptPurge
    );
    assert_eq!(record.outcome, AuditOutcome::Completed);
    assert_eq!(record.project_id, Some(project.id().clone()));
    assert_eq!(record.subject_kind, Some(AuditSubjectKind::Transcript));
    assert_eq!(
        record
            .subject_ref
            .as_ref()
            .map(|reference| reference.as_str()),
        Some("project")
    );
    assert!(record.operation_id.is_none());
    assert!(record.terminal_id.is_none());
    assert!(record.agent_run_id.is_none());
    assert!(record.approval_id.is_none());
    assert!(record.risk_level.is_none());
    assert!(record.adapter_profile_ref.is_none());
    assert!(record.reason_code.is_none());
    // Every field `DurableAuditRecordV1` has is now asserted above --
    // the exhaustive check IS the "no byte count" proof: there is no
    // field left the count could have gone into. A `record_debug`
    // substring check for a *number* was tried and dropped: short byte
    // counts (e.g. `45`) collide with digits inside `event_id`'s own
    // UUID and `created_at`'s own timestamp often enough to make that
    // assertion flaky rather than meaningful.

    let record_debug = format!("{record:?}");
    assert!(
        !record_debug.contains(transcript_path.to_str().unwrap()),
        "the real transcript path must never reach the audit record: {record_debug}"
    );
    assert!(
        !record_debug.contains("sensitive content"),
        "no transcript content must ever reach the audit record: {record_debug}"
    );
}

/// RFC-049 D6 and §4 of `what-deleting-a-transcript-must-not-do.md`: **the
/// trail must say the product did this, not the user.** Both pairings are
/// written here, into one real store, and read back together — the distinction
/// is only meaningful as a comparison, and §4 asks for it in one place.
///
/// A deliberate composition: one test, two records, and each assertion names
/// which pairing it is about.
#[test]
fn a_policy_cleanup_and_a_user_purge_are_recorded_as_different_actors() {
    let dirs = TestAuditDirs::new("integration-transcript-policy-cleanup");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = project_for(&dirs, 1);
    attach_real_transcript(&mut project, &dirs, b"a real transcript's real content");

    let cleanup = crate::project::TranscriptRetentionCleanup {
        expired: crate::project::ProjectTranscriptPurgeSummary {
            requested_transcripts: 1,
            purged_transcripts: 1,
            bytes_removed: 31,
            ..Default::default()
        },
        ..Default::default()
    };
    let policy_status = AuditCoordinator::new(&mut store, &mut health)
        .record_transcript_policy_cleanup(project.id().clone(), &cleanup)
        .expect("a cleanup that removed bytes writes a record");
    assert_eq!(policy_status, AuditObservationStatus::Persisted);

    let user =
        AuditCoordinator::new(&mut store, &mut health).purge_project_transcripts(&mut project);
    user.value.expect("the user's own purge still succeeds");

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2, "one record each, and nothing else");

    let policy = records
        .iter()
        .find(|record| record.actor_kind == crate::audit::AuditActorKind::AppPolicy)
        .expect("the policy cleanup's record");
    assert_eq!(
        policy.action_source,
        crate::audit::AuditActionSource::ExplicitCleanup,
        "D6: the pairing RFC-013 reserved for this RFC, which had no producer until now"
    );
    assert_eq!(policy.family, AuditEventFamily::TranscriptPurge);
    assert_eq!(policy.outcome, AuditOutcome::Completed);
    assert_eq!(policy.project_id, Some(project.id().clone()));

    let user_purge = records
        .iter()
        .find(|record| record.actor_kind == crate::audit::AuditActorKind::User)
        .expect("the user's own purge record");
    assert_eq!(
        user_purge.action_source,
        crate::audit::AuditActionSource::TrustedUi,
        "the user's purge is unchanged by this slice"
    );
    assert_ne!(
        policy.actor_kind, user_purge.actor_kind,
        "a trail that cannot tell these apart says the user deleted their own data (§4)"
    );
}

/// §4's second half: **a cleanup that deletes nothing writes nothing.** The
/// triggers are every launch and every project open, so a record per trigger
/// would drown the family that matters.
#[test]
fn a_policy_cleanup_that_removed_nothing_writes_no_record() {
    let dirs = TestAuditDirs::new("integration-transcript-policy-cleanup-empty");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project = project_for(&dirs, 1);

    let status = AuditCoordinator::new(&mut store, &mut health).record_transcript_policy_cleanup(
        project.id().clone(),
        &crate::project::TranscriptRetentionCleanup::default(),
    );

    assert!(status.is_none(), "nothing removed, so nothing recorded");
    assert!(
        store
            .query(&AuditQuery::latest(10))
            .unwrap()
            .records
            .is_empty(),
        "and nothing reached the store"
    );
}

/// Response 396's required addition: **a cleanup that removed nothing because
/// every deletion failed still records `Failed`.**
///
/// §4's *"a cleanup that deleted nothing writes no record"* is for **nothing to
/// do**, not for **everything failed** — and the second is the case a user most
/// needs to find later, since a failed candidate goes on stopping the budget
/// pass at every trigger. Before this, `removed_anything()` alone decided, and
/// both existing tests that carry failures also carry a successful purge, so
/// nothing held it.
#[test]
fn a_policy_cleanup_whose_every_deletion_failed_still_records_failed() {
    let dirs = TestAuditDirs::new("integration-transcript-policy-cleanup-all-failed");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project = project_for(&dirs, 1);
    let cleanup = crate::project::TranscriptRetentionCleanup {
        expired: crate::project::ProjectTranscriptPurgeSummary {
            requested_transcripts: 1,
            purged_transcripts: 0,
            ..Default::default()
        },
        failures: vec![crate::project::ProjectTranscriptError::MissingTranscript],
        ..Default::default()
    };

    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_transcript_policy_cleanup(project.id().clone(), &cleanup)
        .expect("a cleanup that tried and failed is not a cleanup with nothing to do");

    assert_eq!(status, AuditObservationStatus::Persisted);
    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].record.outcome, AuditOutcome::Failed);
    assert_eq!(
        records[0].record.actor_kind,
        crate::audit::AuditActorKind::AppPolicy
    );
}

/// The outcome choice this slice had to make, pinned so a later reader can
/// disagree with it deliberately: a pass that removed some transcripts and
/// failed on others records **`Failed`**. The record exists because bytes were
/// removed; calling it `Completed` would claim the cleanup did what it set out
/// to do, which is the false half of the statement.
#[test]
fn a_policy_cleanup_that_removed_some_and_failed_on_others_records_failed() {
    let dirs = TestAuditDirs::new("integration-transcript-policy-cleanup-partial");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project = project_for(&dirs, 1);
    let cleanup = crate::project::TranscriptRetentionCleanup {
        expired: crate::project::ProjectTranscriptPurgeSummary {
            requested_transcripts: 2,
            purged_transcripts: 1,
            bytes_removed: 10,
            ..Default::default()
        },
        failures: vec![crate::project::ProjectTranscriptError::MissingTranscript],
        ..Default::default()
    };

    AuditCoordinator::new(&mut store, &mut health)
        .record_transcript_policy_cleanup(project.id().clone(), &cleanup)
        .expect("bytes were removed, so there is a record");

    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].record.outcome, AuditOutcome::Failed);
}

/// The other outcome `valid_transcript_purge` permits: `Failed`, still
/// recorded rather than silently dropped -- the deletion itself refused
/// (`UnsafeProjectPath`, already tested at the model layer), and the
/// audit trail says so, not nothing.
#[test]
fn purge_failure_still_persists_a_failed_record() {
    let dirs = TestAuditDirs::new("integration-transcript-purge-failure");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let mut project = project_for(&dirs, 1);
    attach_project_local_transcript(&mut project, &dirs);

    let result =
        AuditCoordinator::new(&mut store, &mut health).purge_project_transcripts(&mut project);

    result
        .value
        .expect_err("a project-local transcript path must be refused, not purged");
    assert_eq!(result.audit_status, AuditObservationStatus::Persisted);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].outcome, AuditOutcome::Failed);
    assert_eq!(records[0].family, AuditEventFamily::TranscriptPurge);
}

/// Response 278's own reasoning, proven directly: the deletion already
/// took effect on the real filesystem by the time the record is built,
/// so a write failure for that one record must not be able to claim the
/// deletion itself did not happen.
#[test]
fn purge_write_failure_degrades_health_but_the_deletion_already_happened() {
    let dirs = TestAuditDirs::new("integration-transcript-purge-write-failure");
    let mut project = project_for(&dirs, 1);
    let real_bytes = b"real bytes that must actually be removed from disk";
    attach_real_transcript(&mut project, &dirs, real_bytes);
    let transcript_path = dirs.base.join("state").join("transcript.log");
    let mut health = AuditHealth::default();
    let mut failing = RecordingWriter::fail_on(1);

    let result = AuditCoordinator::with_writer(&mut failing, &mut health)
        .purge_project_transcripts(&mut project);

    let summary = result
        .value
        .expect("a degraded audit write must not roll back a deletion that already happened");
    assert_eq!(summary.bytes_removed, real_bytes.len() as u64);
    assert!(
        !transcript_path.exists(),
        "the real file must be gone from disk regardless of the audit write's own outcome"
    );
    assert_eq!(result.audit_status, AuditObservationStatus::Degraded);
    assert_eq!(health.failure_count(), 1);
}

/// RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §4:
/// `safe_close_decision`'s first producer pair, the confirmed-and-closed
/// path -- `record_safe_close_authorized` (phase one) then
/// `record_safe_close_decision` (phase two,
/// `Confirmed` and the close completed, since every
/// terminated terminal reported a real exit, not an orphan)
/// maps to `Applied`, carrying the same `operation_id` phase one
/// authorized. `AuditStore`'s own schema enforces this pairing: a phase
/// two write with no matching `Authorized` record for its `operation_id`
/// is rejected outright (`missing_authorization_rejects_a_bare_closed_record`
/// below proves it), the same two-phase discipline
/// `ManagedProcessLifecycle` already has.
#[test]
fn safe_close_decision_persists_an_applied_record_with_its_operation_id() {
    let dirs = TestAuditDirs::new("integration-safe-close-applied");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::for_test(1);
    let operation_id = AuditOperationId::for_test(1);
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);

    let authorized_status =
        coordinator.record_safe_close_authorized(project_id.clone(), operation_id.clone());
    assert_eq!(authorized_status, AuditObservationStatus::Persisted);

    let status = coordinator.record_safe_close_decision(
        project_id.clone(),
        SafeCloseDecision::Closed {
            operation_id: operation_id.clone(),
            terminal_session: TerminalSessionConfirmation::Confirmed,
            close_completed: true,
        },
    );

    assert_eq!(status, AuditObservationStatus::Persisted);
    assert_eq!(health.status(), AuditHealthStatus::Healthy);

    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|record| record.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2, "one record per phase");
    let applied = records
        .iter()
        .find(|record| record.outcome == AuditOutcome::Applied)
        .expect("the second phase's own record");
    assert_eq!(applied.family, AuditEventFamily::SafeCloseDecision);
    assert_eq!(applied.action_kind, AuditActionKind::SafeCloseTerminate);
    assert_eq!(applied.project_id, Some(project_id));
    assert_eq!(applied.operation_id, Some(operation_id));
    assert!(applied.subject_kind.is_none());
    assert!(applied.subject_ref.is_none());
    assert!(applied.terminal_id.is_none());
    assert!(applied.agent_run_id.is_none());
}

/// The uncertain half of the same decision: at least one terminated
/// terminal's own outcome was ambiguous (`OrphanedUnknown`/`Failed`),
/// so the project was still removed but the record says `Failed`, not
/// `Applied` -- honest that termination was not confirmed, matching
/// `record_plain_terminal_terminated`'s own refusal to guess a reason
/// code for the same two outcomes.
#[test]
fn safe_close_decision_persists_a_failed_record_when_termination_was_not_confirmed() {
    let dirs = TestAuditDirs::new("integration-safe-close-unconfirmed");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::for_test(2);
    let operation_id = AuditOperationId::for_test(2);
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    coordinator.record_safe_close_authorized(project_id.clone(), operation_id.clone());

    coordinator.record_safe_close_decision(
        project_id,
        SafeCloseDecision::Closed {
            operation_id,
            terminal_session: TerminalSessionConfirmation::NotConfirmed,
            close_completed: true,
        },
    );

    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 2);
    assert!(
        records
            .iter()
            .any(|record| record.record.outcome == AuditOutcome::Failed)
    );
}

/// RFC-079 D4, the vacuous state -- **the one the code used to get wrong**: a close that
/// went through with **no terminal session to check** (for example a project whose only live
/// work was an agent run with no terminal of its own) is recorded `NothingToConfirm`, not
/// `Failed`. Reachability of this case was asserted by a code comment and by no test before.
#[test]
fn safe_close_decision_persists_nothing_to_confirm_when_no_session_was_checked() {
    let dirs = TestAuditDirs::new("integration-safe-close-nothing-to-confirm");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::for_test(6);
    let operation_id = AuditOperationId::for_test(6);
    let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
    coordinator.record_safe_close_authorized(project_id.clone(), operation_id.clone());

    let status = coordinator.record_safe_close_decision(
        project_id.clone(),
        SafeCloseDecision::Closed {
            operation_id: operation_id.clone(),
            terminal_session: TerminalSessionConfirmation::NothingToCheck,
            close_completed: true,
        },
    );

    assert_eq!(
        status,
        AuditObservationStatus::Persisted,
        "the close's own record must be WRITTEN, not refused by the validator, the phase \
         check or the schema: a missing record is worse than a wrong one"
    );
    assert_eq!(health.status(), AuditHealthStatus::Healthy);
    let records = store
        .query(&AuditQuery::latest(10))
        .unwrap()
        .records
        .into_iter()
        .map(|sequenced| sequenced.record)
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 2, "one record per phase");
    let decision = records
        .iter()
        .find(|record| record.outcome != AuditOutcome::Authorized)
        .expect("the second phase's own record");
    assert_eq!(decision.outcome, AuditOutcome::NothingToConfirm);
    assert_eq!(decision.family, AuditEventFamily::SafeCloseDecision);
    assert_eq!(decision.project_id, Some(project_id));
    assert_eq!(decision.operation_id, Some(operation_id));
    assert!(
        !records
            .iter()
            .any(|record| record.outcome == AuditOutcome::Failed),
        "a close with nothing to confirm is not a failure"
    );
}

/// RFC-079 D2/D4: every `(close_completed, terminal_session)` combination, through the real
/// producer and a real store. The `close_completed == false` rows are the `&& closed` the
/// old `bool` applied by hand -- stated per combination now, because a `Confirmed` check on
/// a close that did not go through must not be recorded as confirmed.
#[test]
fn every_safe_close_combination_is_recorded_as_the_outcome_the_table_states() {
    use TerminalSessionConfirmation::{Confirmed, NotConfirmed, NothingToCheck};
    let table = [
        (NothingToCheck, true, AuditOutcome::NothingToConfirm),
        (Confirmed, true, AuditOutcome::Applied),
        (NotConfirmed, true, AuditOutcome::Failed),
        // A close that did not complete is `Failed` whatever the check found.
        (NothingToCheck, false, AuditOutcome::Failed),
        (Confirmed, false, AuditOutcome::Failed),
        (NotConfirmed, false, AuditOutcome::Failed),
    ];
    for (index, (terminal_session, close_completed, expected)) in table.into_iter().enumerate() {
        let dirs = TestAuditDirs::new(&format!("integration-safe-close-table-{index}"));
        let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
        let mut health = AuditHealth::default();
        let seed = u64::try_from(10 + index).unwrap();
        let project_id = ProjectId::for_test(seed);
        let operation_id = AuditOperationId::for_test(seed);
        let mut coordinator = AuditCoordinator::new(&mut store, &mut health);
        coordinator.record_safe_close_authorized(project_id.clone(), operation_id.clone());
        coordinator.record_safe_close_decision(
            project_id,
            SafeCloseDecision::Closed {
                operation_id,
                terminal_session,
                close_completed,
            },
        );
        let outcomes = store
            .query(&AuditQuery::latest(10))
            .unwrap()
            .records
            .into_iter()
            .map(|sequenced| sequenced.record.outcome)
            .filter(|outcome| *outcome != AuditOutcome::Authorized)
            .collect::<Vec<_>>();
        assert_eq!(
            outcomes,
            vec![expected],
            "{terminal_session:?} with close_completed = {close_completed}"
        );
    }
}

/// The two-phase enforcement itself, proven rather than assumed: a
/// `Closed` record with no preceding `record_safe_close_authorized` call
/// for its own `operation_id` is refused, not silently accepted --
/// `AuditStore`'s own schema-level guard against a phase-two write with
/// nothing to authorize it (`AuditStoreErrorReason::MissingAuthorization`,
/// surfaced here only as `Degraded` since `append_observation` never
/// exposes the reason to its caller, matching every other best-effort
/// producer in this file).
#[test]
fn missing_authorization_rejects_a_bare_closed_record() {
    let dirs = TestAuditDirs::new("integration-safe-close-missing-authorization");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::for_test(4);
    let operation_id = AuditOperationId::for_test(4);

    let status = AuditCoordinator::new(&mut store, &mut health).record_safe_close_decision(
        project_id,
        SafeCloseDecision::Closed {
            operation_id,
            terminal_session: TerminalSessionConfirmation::Confirmed,
            close_completed: true,
        },
    );

    assert_eq!(status, AuditObservationStatus::Degraded);
    assert_eq!(health.status(), AuditHealthStatus::Degraded);
    assert!(
        store
            .query(&AuditQuery::latest(10))
            .unwrap()
            .records
            .is_empty(),
        "a rejected write must not persist anything"
    );
}

// --- RFC-047 PR-047-D: `status` is not a latch, §3.2 --------------------

/// §3.2 rule 1's write-side half: a real, current write failure (the
/// same `MissingAuthorization` refusal `missing_authorization_rejects_a_
/// bare_closed_record` above triggers) must be cleared by the next
/// *successful* write -- not left standing, and not requiring anything
/// special beyond an ordinary write that actually succeeds.
#[test]
fn a_successful_write_clears_a_prior_write_failure() {
    let dirs = TestAuditDirs::new("integration-write-failure-clears-on-success");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    health.record_write_failure(AuditStoreErrorReason::MissingAuthorization);
    assert_eq!(health.status(), AuditHealthStatus::Degraded);

    let project_id = ProjectId::for_test(5);
    let operation_id = AuditOperationId::for_test(5);
    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_safe_close_authorized(project_id, operation_id);

    assert_eq!(status, AuditObservationStatus::Persisted);
    assert_eq!(
        health.status(),
        AuditHealthStatus::Healthy,
        "a genuine successful write must clear a prior write failure"
    );
    assert_eq!(
        health.failure_count(),
        1,
        "session history is not what a success clears -- only the current-capability flag is"
    );
}

/// §3.2 rule 1's other required independence, the mirror of
/// `open_audit_store_recording_failure_does_not_clear_a_write_failure_
/// on_a_successful_open` (`tekstide` crate): a real, current *open*
/// failure must not be cleared by an unrelated successful *write* --
/// the two capabilities are independent in both directions, not only
/// the direction the naive one-flag fix happens to break first.
#[test]
fn a_successful_write_does_not_clear_a_prior_open_failure() {
    let dirs = TestAuditDirs::new("integration-open-failure-survives-write-success");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    health.record_open_failure(AuditStoreErrorReason::Busy);
    assert_eq!(health.status(), AuditHealthStatus::Degraded);

    let project_id = ProjectId::for_test(6);
    let operation_id = AuditOperationId::for_test(6);
    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_safe_close_authorized(project_id, operation_id);

    assert_eq!(status, AuditObservationStatus::Persisted);
    assert_eq!(
        health.status(),
        AuditHealthStatus::Degraded,
        "a write succeeding says nothing about whether the store still opens -- an open failure \
         must survive an unrelated write success"
    );
}

/// The declined half of `safe_close_decision`: `valid_safe_close`
/// requires `Cancelled` to carry **no** `operation_id` -- there was no
/// termination operation, because the user never authorized one.
#[test]
fn safe_close_decision_persists_a_cancelled_record_with_no_operation_id() {
    let dirs = TestAuditDirs::new("integration-safe-close-cancelled");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::for_test(3);

    let status = AuditCoordinator::new(&mut store, &mut health)
        .record_safe_close_decision(project_id.clone(), SafeCloseDecision::Cancelled);

    assert_eq!(status, AuditObservationStatus::Persisted);
    let records = store.query(&AuditQuery::latest(10)).unwrap().records;
    assert_eq!(records.len(), 1);
    let record = &records[0].record;
    assert_eq!(record.outcome, AuditOutcome::Cancelled);
    assert_eq!(record.project_id, Some(project_id));
    assert!(
        record.operation_id.is_none(),
        "a cancelled close has no termination operation to name"
    );
}

/// RFC-081 work order, 741: a launch needs a trusted project, so a test about
/// what a launch records starts from one.
fn trusted_project_for(dirs: &TestAuditDirs, sequence: u64) -> ProjectSession {
    let mut project = project_for(dirs, sequence);
    project.grant_trust("test: an agent run needs a trusted project");
    project
}

fn project_for(dirs: &TestAuditDirs, sequence: u64) -> ProjectSession {
    let root = dirs.base.join("project");
    ProjectSession::new(
        ProjectId::for_test(sequence),
        ValidProjectRoot::for_test("Project", &root, &root),
    )
}

/// RFC-033 PR-033-D: a real transcript, with real bytes on a real file,
/// attached to `project` -- the minimum `purge_project_transcripts`
/// needs something real to delete. `storage_path` lives under
/// `dirs.base.join("state")`, outside the project root `project_for`
/// uses, so a normal call is not refused by `UnsafeProjectPath`;
/// `attach_project_local_transcript` below is the deliberate opposite,
/// for proving the `Failed` outcome is still recorded.
fn attach_real_transcript(project: &mut ProjectSession, dirs: &TestAuditDirs, bytes: &[u8]) {
    let transcript_path = dirs.base.join("state").join("transcript.log");
    fs::create_dir_all(transcript_path.parent().unwrap()).unwrap();
    fs::write(&transcript_path, bytes).unwrap();

    let terminal = TerminalSession::new(
        project.id().clone(),
        TerminalKind::Supervised,
        "Agent",
        dirs.base.join("project"),
        "agent-cli",
    );
    let transcript = Transcript::metadata(
        project.id().clone(),
        terminal.id.clone(),
        None,
        &transcript_path,
        "local-bounded-agent-run",
    );
    project.add_terminal_session(terminal).unwrap();
    project.add_transcript(transcript).unwrap();
}

/// The deliberate `UnsafeProjectPath` trigger: a transcript record whose
/// own `storage_path` resolves *inside* the project's canonical root --
/// `transcript_path_is_project_local`'s own refusal condition, already
/// tested at the model layer
/// (`transcript_purge_never_deletes_project_files`,
/// `crates/tekstide-core/src/project/tests/transcripts.rs`). Used here
/// only to prove the coordinator still records `Failed` rather than
/// silently dropping the audit trail when the underlying purge itself
/// refuses.
fn attach_project_local_transcript(project: &mut ProjectSession, dirs: &TestAuditDirs) {
    let project_root = dirs.base.join("project");
    let transcript_path = project_root.join("inside-project.log");
    fs::write(
        &transcript_path,
        b"must not be treated as a real transcript store",
    )
    .unwrap();

    let terminal = TerminalSession::new(
        project.id().clone(),
        TerminalKind::Supervised,
        "Agent",
        &project_root,
        "agent-cli",
    );
    let transcript = Transcript::metadata(
        project.id().clone(),
        terminal.id.clone(),
        None,
        &transcript_path,
        "local-bounded-agent-run",
    );
    project.add_terminal_session(terminal).unwrap();
    project.add_transcript(transcript).unwrap();
}

fn launch_plan_for(project: &ProjectSession, executable: &Path) -> AgentRunLaunchPlan {
    launch_plan_for_level(project, executable, AgentCompatibilityLevel::Supervised)
}

fn launch_plan_for_level(
    project: &ProjectSession,
    executable: &Path,
    compatibility_level: AgentCompatibilityLevel,
) -> AgentRunLaunchPlan {
    let mut profile = AiCliProfile::new(
        "builtin-ai",
        "Built-in AI",
        AiCliProfileSource::BuiltIn,
        AiCliExecutable::Absolute {
            path: executable.to_path_buf(),
            provenance: AiCliExecutableProvenance::SystemPathReviewed,
        },
        compatibility_level,
    );
    profile.workspace_discovery_policy = AiCliWorkspaceDiscoveryPolicy::DisabledByLaunch {
        evidence: "reviewed project-config discovery disable flag".to_owned(),
    };
    let request = AgentRunLaunchRequest::new(
        project.id().clone(),
        profile.id.clone(),
        "private prompt sentinel",
    );
    let validation = AgentRunLaunchValidator
        .validate(project, &profile, &request)
        .unwrap();
    AgentRunLaunchPlan::from_validation(validation, "private command sentinel").unwrap()
}

struct RecordingWriter {
    records: Vec<DurableAuditRecordV1>,
    fail_on_attempt: usize,
    attempt_count: usize,
}

impl RecordingWriter {
    fn fail_on(attempt: usize) -> Self {
        Self {
            records: Vec::new(),
            fail_on_attempt: attempt,
            attempt_count: 0,
        }
    }
}

impl AuditRecordWriter for RecordingWriter {
    fn append_record(&mut self, record: &DurableAuditRecordV1) -> Result<(), AuditStoreError> {
        self.attempt_count += 1;
        if self.attempt_count == self.fail_on_attempt {
            return Err(AuditStoreError::new(AuditStoreErrorReason::StorageFull));
        }
        self.records.push(record.clone());
        Ok(())
    }
}

/// RFC-082 slice A, Part 2: a decision on a mimlys request writes an `authorized` row, then one
/// closing row under the same operation, and each of the four closings is a row the table accepts
/// (the store's own `CHECK` and its phase rule are what validate it): `applied`; `blocked` with
/// `decided_elsewhere`; `failed` with `runtime_failure`; `failed` with `outcome_unknown`.
#[test]
fn a_mimlys_decision_writes_authorized_then_each_closing_row() {
    use crate::audit::{
        AuditActionSource, AuditActorKind, AuditReference, MimlysDecisionKind, MimlysDecisionResult,
    };
    let dirs = TestAuditDirs::new("mimlys-decision");
    let mut store = AuditStore::open(dirs.storage_path.clone()).unwrap();
    let mut health = AuditHealth::default();
    let project_id = ProjectId::new_uuid();
    let request = "01a2b756-5613-7636-8968-716bcfddc544:01a2b756-5614-7a2c-8f5d-2f0c9a1b3c4d";
    let cases = [
        (
            MimlysDecisionKind::Approve,
            AuditActionKind::MimlysApprove,
            MimlysDecisionResult::Applied,
            AuditOutcome::Applied,
            None,
        ),
        (
            MimlysDecisionKind::Reject,
            AuditActionKind::MimlysReject,
            MimlysDecisionResult::DecidedElsewhere,
            AuditOutcome::Blocked,
            Some(AuditReasonCode::DecidedElsewhere),
        ),
        (
            MimlysDecisionKind::RejectAndHalt,
            AuditActionKind::MimlysRejectAndHalt,
            MimlysDecisionResult::Refused,
            AuditOutcome::Failed,
            Some(AuditReasonCode::RuntimeFailure),
        ),
        (
            MimlysDecisionKind::Approve,
            AuditActionKind::MimlysApprove,
            MimlysDecisionResult::OutcomeUnknown,
            AuditOutcome::Failed,
            Some(AuditReasonCode::OutcomeUnknown),
        ),
    ];
    let mut operations = Vec::new();
    for (kind, action, result, outcome, reason) in cases {
        let subject = AuditReference::new(request).unwrap();
        let operation = AuditCoordinator::new(&mut store, &mut health)
            .authorize_mimlys_decision(project_id.clone(), kind, subject.clone())
            .expect("the authorizing row is written")
            .expect("and its operation is returned");
        let status = AuditCoordinator::new(&mut store, &mut health).record_mimlys_decision_outcome(
            project_id.clone(),
            kind,
            subject,
            operation.clone(),
            result,
        );
        assert_eq!(
            status,
            AuditObservationStatus::Persisted,
            "{result:?}: the closing row is accepted"
        );
        operations.push((operation, action, outcome, reason));
    }
    let records: Vec<_> = store
        .query(&AuditQuery::latest(20))
        .unwrap()
        .records
        .into_iter()
        .map(|r| r.record)
        .collect();
    assert_eq!(records.len(), 8, "two rows per decision");
    for (operation, action, outcome, reason) in operations {
        let mut mine: Vec<_> = records
            .iter()
            .filter(|r| r.operation_id.as_ref() == Some(&operation))
            .collect();
        mine.sort_by_key(|r| r.outcome != AuditOutcome::Authorized);
        assert_eq!(mine.len(), 2);
        assert_eq!(mine[0].outcome, AuditOutcome::Authorized);
        assert_eq!(mine[1].outcome, outcome);
        assert_eq!(mine[1].reason_code, reason);
        for record in mine {
            assert_eq!(record.family, AuditEventFamily::Mimlys);
            assert_eq!(record.action_kind, action);
            assert_eq!(record.actor_kind, AuditActorKind::User);
            assert_eq!(record.action_source, AuditActionSource::TrustedUi);
            assert_eq!(record.project_id, Some(project_id.clone()));
            assert_eq!(record.subject_kind, Some(AuditSubjectKind::MimlysRequest));
            assert_eq!(
                record.subject_ref.as_ref().map(AuditReference::as_str),
                Some(request)
            );
            assert_eq!(record.risk_level, None, "Tekstide did not rate it");
            assert_eq!(record.approval_id, None, "Tekstide's own ids only");
            assert_eq!(record.terminal_id, None);
            assert_eq!(record.agent_run_id, None);
            assert_eq!(record.adapter_profile_ref, None);
        }
    }
}

/// The `authorized` row of a mimlys **approval** is required, as command approval's is: when it
/// cannot be written the caller gets the error and must send nothing. **A reject's is not** (review
/// 773, round 2): `Ok(None)`, so the caller sends the decision and attempts no closing row.
#[test]
fn a_mimlys_approval_whose_authorizing_row_cannot_be_written_is_refused_and_a_reject_is_not() {
    use crate::audit::{AuditReference, MimlysDecisionKind};
    let mut health = AuditHealth::default();
    let mut writer = RecordingWriter::fail_on(1);
    let error = AuditCoordinator::with_writer(&mut writer, &mut health)
        .authorize_mimlys_decision(
            ProjectId::for_test(1),
            MimlysDecisionKind::Approve,
            AuditReference::new("a:b").unwrap(),
        )
        .unwrap_err();
    assert_eq!(
        error,
        AuditIntegrationError::RequiredAuditUnavailable(AuditStoreErrorReason::StorageFull)
    );
    assert_eq!(health.failure_count(), 1);

    for kind in [
        MimlysDecisionKind::Reject,
        MimlysDecisionKind::RejectAndHalt,
    ] {
        let mut health = AuditHealth::default();
        let mut writer = RecordingWriter::fail_on(1);
        let operation = AuditCoordinator::with_writer(&mut writer, &mut health)
            .authorize_mimlys_decision(
                ProjectId::for_test(1),
                kind,
                AuditReference::new("a:b").unwrap(),
            )
            .expect("a reject is never refused for its record");
        assert_eq!(
            operation, None,
            "{kind:?}: no row was written, so no operation"
        );
        assert_eq!(
            health.failure_count(),
            1,
            "{kind:?}: the failure is counted"
        );
    }
}
