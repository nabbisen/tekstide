use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::app::{AddProjectOutcome, AppState};
use crate::approval::{ApprovalCoordinator, DecideOutcome, ReceiveOutcome, SimpleDecision};
use crate::content::{SaveDecision, TextDocumentState};
use crate::domain::{
    AgentCompatibilityLevel, AgentRunId, AgentRunStatus, OwnershipError, TerminalId, TerminalKind,
    TerminalSession, TerminalStatus, TranscriptAbsence,
};
use crate::project::root::ValidProjectRoot;
use crate::project::{
    AgentAdapterApprovalError, ProjectActiveFileLaunchBlockReason,
    ProjectAgentActiveFileLaunchError, ProjectAgentLaunchError, ProjectAgentRuntimeLaunchError,
    ProjectContentError, ProjectId, ProjectSession,
};
use crate::runtime::terminal::{
    BoundedRuntimeSummary, TerminalEnvironmentPolicy, TerminalLaunchError, TerminalRuntime,
    TerminalRuntimeEvent, TerminalRuntimeHandle, TerminationOutcome, TerminationSignal,
    arm_pty_responsiveness_probe_for_test, wait_for_exit_draining, wait_for_shell_ready,
};
use crate::transcript::{
    TranscriptCaptureMode, TranscriptPathRequest, TranscriptPathResolver, TranscriptRetentionLimits,
};

use super::{
    AgentRunLaunchPlan, AgentRunLaunchRequest, AgentRunLaunchValidationError,
    AgentRunLaunchValidator, AgentRunTranscriptCaptureError, AiCliAdapterCapabilities,
    AiCliEnvironmentPolicy, AiCliExecutable, AiCliExecutableProvenance, AiCliProfile,
    AiCliProfileSource, AiCliPromptPolicy, AiCliWorkspaceDiscoveryPolicy, ExecutableLookupPath,
};

#[test]
fn built_in_profile_validates_in_a_trusted_project_with_reviewed_system_executable() {
    let root = test_root("agent-valid-trusted");
    let bin = test_root("agent-valid-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let request = AgentRunLaunchRequest::new(
        project.id().clone(),
        profile.id.clone(),
        "summarize current project",
    );

    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("reviewed built-in profile should validate");

    assert_eq!(validation.project_id(), project.id());
    assert_eq!(validation.profile_id(), "builtin-ai");
    assert_eq!(
        validation.executable_path(),
        executable.canonicalize().unwrap().as_path()
    );
    assert_eq!(
        validation.executable_provenance(),
        AiCliExecutableProvenance::SystemPathReviewed
    );
    assert_eq!(validation.cwd(), root.canonicalize().unwrap().as_path());
    assert_eq!(
        validation.compatibility_level(),
        AgentCompatibilityLevel::Supervised
    );
    assert_eq!(validation.prompt_summary(), "summarize current project");
    assert_eq!(
        validation.workspace_discovery_summary().as_str(),
        "CLI started with reviewed flag that disables project config discovery"
    );

    cleanup_root(root);
    cleanup_root(bin);
}

/// RFC-081 work order, 741: **a project that is not trusted refuses every agent
/// run**, including one whose profile declares, with evidence, that it reads
/// nothing in the workspace. Before 741 this profile validated in a Restricted
/// project -- that was the rule, and it is the rule that let a configured
/// profile (which declares nothing) through as well.
///
/// The control is the same profile, root and request after the grant: it
/// validates, so the refusal is the trust state and nothing else.
#[test]
fn a_restricted_project_refuses_a_profile_that_declares_it_reads_no_workspace_files() {
    let root = test_root("agent-restricted-refuses-declared-safe");
    let bin = test_root("agent-restricted-refuses-declared-safe-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    assert!(
        profile.workspace_discovery_policy.permits_restricted_mode(),
        "precondition: this profile declares it reads no workspace files"
    );
    let request = request_for(&project, &profile);

    let refusal = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("a Restricted project must refuse every agent run");
    assert!(
        matches!(
            refusal,
            AgentRunLaunchValidationError::ProjectNotTrusted { .. }
        ),
        "the refusal must be the trust one: {refusal:?}"
    );

    project.grant_trust("test: the control");
    AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("the same profile must validate once the project is trusted");

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn restricted_mode_rejects_workspace_local_profile_source() {
    let root = test_root("agent-workspace-profile");
    let executable = executable_file(&root, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.source = AiCliProfileSource::WorkspaceLocal;
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("workspace-local profile source must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceLocalProfileBlocked
    );
    cleanup_root(root);
}

#[test]
fn restricted_mode_rejects_workspace_local_executable_path() {
    let root = test_root("agent-workspace-executable");
    let executable = executable_file(&root, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.executable = AiCliExecutable::Absolute {
        path: executable.clone(),
        provenance: AiCliExecutableProvenance::WorkspaceLocal,
    };
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("workspace-local executable must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceLocalExecutableBlocked {
            path: executable.canonicalize().unwrap(),
        }
    );
    cleanup_root(root);
}

#[test]
fn restricted_mode_rejects_symlink_target_inside_project_root() {
    let root = test_root("agent-symlink-target");
    let outside = test_root("agent-symlink-outside");
    let executable = executable_file(&root, "ai-cli");
    let symlink_path = outside.join("ai-cli-link");
    symlink(&executable, &symlink_path).expect("test symlink should be created");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&symlink_path);
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("symlink resolving into project root must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceLocalExecutableBlocked {
            path: executable.canonicalize().unwrap(),
        }
    );
    cleanup_root(root);
    cleanup_root(outside);
}

#[test]
fn restricted_mode_rejects_project_local_path_lookup_before_resolution() {
    let root = test_root("agent-project-path");
    let project_bin = root.join("bin");
    std::fs::create_dir_all(&project_bin).expect("project bin should be created");
    executable_file(&project_bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&project_bin.join("ai-cli"));
    profile.executable = AiCliExecutable::PathLookup {
        command: "ai-cli".to_owned(),
        lookup_paths: vec![ExecutableLookupPath::project_local(&project_bin)],
        provenance: AiCliExecutableProvenance::SystemPathReviewed,
    };
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("project-local PATH lookup must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::ProjectLocalPathLookupBlocked { path: project_bin }
    );
    cleanup_root(root);
}

#[test]
fn restricted_mode_rejects_misclassified_project_local_path_lookup() {
    let root = test_root("agent-misclassified-project-path");
    let project_bin = root.join("bin");
    std::fs::create_dir_all(&project_bin).expect("project bin should be created");
    executable_file(&project_bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&project_bin.join("ai-cli"));
    profile.executable = AiCliExecutable::PathLookup {
        command: "ai-cli".to_owned(),
        lookup_paths: vec![ExecutableLookupPath::reviewed_system(&project_bin)],
        provenance: AiCliExecutableProvenance::SystemPathReviewed,
    };
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("canonical project-local PATH lookup must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::ProjectLocalPathLookupBlocked { path: project_bin }
    );
    cleanup_root(root);
}

#[test]
fn restricted_mode_rejects_misclassified_project_path_before_symlink_to_outside_resolution() {
    let root = test_root("agent-project-path-symlink");
    let outside = test_root("agent-project-path-outside");
    let project_bin = root.join("bin");
    std::fs::create_dir_all(&project_bin).expect("project bin should be created");
    let outside_executable = executable_file(&outside, "ai-cli-real");
    let symlink_path = project_bin.join("ai-cli");
    symlink(&outside_executable, &symlink_path).expect("PATH symlink should be created");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&symlink_path);
    profile.executable = AiCliExecutable::PathLookup {
        command: "ai-cli".to_owned(),
        lookup_paths: vec![ExecutableLookupPath::reviewed_system(&project_bin)],
        provenance: AiCliExecutableProvenance::SystemPathReviewed,
    };
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("project-local PATH dir must be blocked before symlink target resolution");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::ProjectLocalPathLookupBlocked { path: project_bin }
    );
    cleanup_root(root);
    cleanup_root(outside);
}

/// A `PathLookup` profile over reviewed system directories, for the
/// lookup-order tests below.
fn path_lookup_profile(command: &str, dirs: &[&Path]) -> AiCliProfile {
    let mut profile = built_in_profile(&dirs[0].join(command));
    profile.executable = AiCliExecutable::PathLookup {
        command: command.to_owned(),
        lookup_paths: dirs
            .iter()
            .map(|dir| ExecutableLookupPath::reviewed_system(*dir))
            .collect(),
        provenance: AiCliExecutableProvenance::SystemPathReviewed,
    };
    profile
}

/// Review 719/the shadow case: a candidate that exists but cannot run is
/// skipped and the lookup carries on, as a shell's `PATH` lookup does -- a
/// stale non-executable file in an earlier directory must not hide a
/// working one in a later directory.
#[test]
fn lookup_skips_a_non_executable_first_match_and_resolves_the_runnable_second() {
    let root = test_root("agent-lookup-skip-root");
    let stale = test_root("agent-lookup-skip-stale");
    let working = test_root("agent-lookup-skip-working");
    non_executable_file(&stale, "ai-cli");
    let runnable = executable_file(&working, "ai-cli");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let profile = path_lookup_profile("ai-cli", &[&stale, &working]);
    let request = request_for(&project, &profile);

    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("a runnable later match must be found past a non-executable earlier one");

    assert_eq!(
        validation.executable_path(),
        runnable.canonicalize().unwrap().as_path()
    );
    cleanup_root(root);
    cleanup_root(stale);
    cleanup_root(working);
}

/// The other half: skipping must not turn "nothing runnable anywhere"
/// into success.
#[test]
fn lookup_still_refuses_when_the_only_match_is_not_executable() {
    let root = test_root("agent-lookup-only-root");
    let stale = test_root("agent-lookup-only-stale");
    non_executable_file(&stale, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = path_lookup_profile("ai-cli", &[&stale]);
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("a lookup that finds nothing runnable must refuse");

    assert!(
        matches!(
            error,
            AgentRunLaunchValidationError::ExecutableUnavailable { .. }
        ),
        "expected ExecutableUnavailable, got {error:?}"
    );
    cleanup_root(root);
    cleanup_root(stale);
}

/// The boundary: only "cannot run" is skipped. A first-directory candidate
/// that resolves into the workspace (here by symlink from a directory
/// outside it) is a security refusal and stops the lookup, even though a
/// later directory holds a runnable file.
#[test]
fn lookup_stops_at_a_first_candidate_that_resolves_into_the_workspace() {
    let root = test_root("agent-lookup-stop-root");
    let outside_first = test_root("agent-lookup-stop-first");
    let outside_later = test_root("agent-lookup-stop-later");
    let workspace_target = executable_file(&root, "ai-cli");
    symlink(&workspace_target, outside_first.join("ai-cli")).expect("symlink should be created");
    executable_file(&outside_later, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = path_lookup_profile("ai-cli", &[&outside_first, &outside_later]);
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("a candidate resolving into the workspace must stop the lookup");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceLocalExecutableBlocked {
            path: workspace_target.canonicalize().unwrap(),
        }
    );
    cleanup_root(root);
    cleanup_root(outside_first);
    cleanup_root(outside_later);
}

/// Pins the ORDER, which is the security property: the workspace check
/// runs before the runnable check, so a workspace-resolving candidate
/// whose mode bits the workspace controls (here: not executable) still
/// stops the lookup with the security refusal -- it is not skipped to the
/// runnable file in the later directory.
#[test]
fn lookup_stops_at_a_workspace_resolving_candidate_even_when_it_is_not_executable() {
    let root = test_root("agent-lookup-order-root");
    let outside_first = test_root("agent-lookup-order-first");
    let outside_later = test_root("agent-lookup-order-later");
    let workspace_target = non_executable_file(&root, "ai-cli");
    symlink(&workspace_target, outside_first.join("ai-cli")).expect("symlink should be created");
    executable_file(&outside_later, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = path_lookup_profile("ai-cli", &[&outside_first, &outside_later]);
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("a non-executable workspace candidate must still stop the lookup");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceLocalExecutableBlocked {
            path: workspace_target.canonicalize().unwrap(),
        }
    );
    cleanup_root(root);
    cleanup_root(outside_first);
    cleanup_root(outside_later);
}

#[test]
fn restricted_mode_rejects_implicit_workspace_discovery_when_not_disabled() {
    let root = test_root("agent-discovery-blocked");
    let bin = test_root("agent-discovery-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.workspace_discovery_policy = AiCliWorkspaceDiscoveryPolicy::MayDiscoverWorkspaceFiles {
        summary: "CLI auto-loads project agent instructions".to_owned(),
    };
    let request = request_for(&project, &profile);

    let error = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect_err("implicit workspace discovery must be blocked");

    assert_eq!(
        error,
        AgentRunLaunchValidationError::WorkspaceDiscoveryBlocked {
            summary: super::AgentLaunchSummary::new("CLI auto-loads project agent instructions"),
        }
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn restricted_mode_rejects_workspace_prompt_and_environment_sources() {
    let root = test_root("agent-workspace-policy");
    let bin = test_root("agent-workspace-policy-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.prompt_policy = AiCliPromptPolicy::WorkspaceLocalTemplate;
    let request = request_for(&project, &profile);

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &request)
            .expect_err("workspace prompt template must be blocked"),
        AgentRunLaunchValidationError::WorkspaceLocalPromptBlocked
    );

    profile.prompt_policy = AiCliPromptPolicy::Interactive;
    profile.environment_policy = AiCliEnvironmentPolicy::WorkspaceLocalEnvFile(root.join(".env"));

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &request)
            .expect_err("workspace environment file must be blocked"),
        AgentRunLaunchValidationError::WorkspaceLocalEnvironmentBlocked
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn managed_profile_requires_structured_action_capability() {
    let root = test_root("agent-managed-capability");
    let bin = test_root("agent-managed-capability-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    let request = request_for(&project, &profile);

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &request)
            .expect_err("managed profile requires structured action capability"),
        AgentRunLaunchValidationError::ManagedCapabilityMissing
    );

    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };

    AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("managed profile validates with reviewed capability evidence");
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn required_transcript_capture_rejects_missing_state_root() {
    let root = test_root("agent-transcript-required-root");
    let bin = test_root("agent-transcript-required-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let mut request = request_for(&project, &profile);
    request.transcript_capture_mode = TranscriptCaptureMode::RequiredLocalBounded;

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &request)
            .expect_err("required transcript capture needs a state root"),
        AgentRunLaunchValidationError::RequiredTranscriptStateRootMissing
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn required_transcript_capture_rejects_unbounded_policy() {
    let root = test_root("agent-transcript-unbounded-root");
    let state_root = test_root("agent-transcript-unbounded-state");
    let bin = test_root("agent-transcript-unbounded-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let request = request_for(&project, &profile)
        .with_required_local_bounded_transcript(&state_root)
        .with_transcript_retention_limits(TranscriptRetentionLimits::new(0, 0, 0, 0));

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &request)
            .expect_err("required transcript capture needs bounded policy"),
        AgentRunLaunchValidationError::RequiredTranscriptPolicyDoesNotPermitBytes
    );
    cleanup_root(root);
    cleanup_root(state_root);
    cleanup_root(bin);
}

#[test]
fn launch_validation_rejects_cross_project_and_cwd_escape() {
    let root = test_root("agent-cwd-root");
    let outside = test_root("agent-cwd-outside");
    let bin = test_root("agent-cwd-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let cross_project_request =
        AgentRunLaunchRequest::new(ProjectId::for_test(2), &profile.id, "prompt");

    assert_eq!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &cross_project_request)
            .expect_err("cross-project request must be blocked"),
        AgentRunLaunchValidationError::CrossProject
    );

    let mut escaping_request = request_for(&project, &profile);
    escaping_request.cwd = Some(outside.clone());

    assert!(matches!(
        AgentRunLaunchValidator
            .validate(&project, &profile, &escaping_request)
            .expect_err("cwd escape must be blocked"),
        AgentRunLaunchValidationError::CwdEscapesProjectRoot { .. }
    ));
    cleanup_root(root);
    cleanup_root(outside);
    cleanup_root(bin);
}

#[test]
fn launch_plan_builds_ready_agent_run_and_matching_terminal_spec() {
    let root = test_root("agent-plan-root");
    let bin = test_root("agent-plan-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.environment_policy = AiCliEnvironmentPolicy::Named("agent-minimal".to_owned());
    let request = request_for(&project, &profile);
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("profile should validate before plan construction");

    let plan = AgentRunLaunchPlan::from_validation(validation, "Built-in AI")
        .expect("validated launch should create a plan");

    assert_eq!(plan.spec().project_id(), project.id());
    assert_eq!(plan.agent_run().project_id, project.id().clone());
    assert_eq!(plan.agent_run().profile_id, "builtin-ai");
    assert_eq!(plan.agent_run().status, AgentRunStatus::Ready);
    assert_eq!(plan.agent_run().terminal_id, None);
    assert_eq!(plan.terminal_launch_intent().project_id(), project.id());
    assert_eq!(
        plan.terminal_launch_intent().compatibility_level(),
        AgentCompatibilityLevel::Supervised
    );
    assert_eq!(
        plan.terminal_launch_intent().cwd().to_path_buf(),
        root.canonicalize().unwrap()
    );
    assert_eq!(
        plan.terminal_launch_intent().shell().to_path_buf(),
        executable.canonicalize().unwrap()
    );
    assert_eq!(
        plan.terminal_launch_intent().environment_policy(),
        &TerminalEnvironmentPolicy::Named("agent-minimal".to_owned())
    );

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn launch_plan_preserves_distinct_explicit_environment_allowlists() {
    let root = test_root("agent-plan-allowlist-root");
    let bin = test_root("agent-plan-allowlist-bin");
    let executable = executable_file(&bin, "ai-cli");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let mut path_only_profile = built_in_profile(&executable);
    path_only_profile.environment_policy =
        AiCliEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned()]);
    let mut path_home_profile = path_only_profile.clone();
    path_home_profile.environment_policy =
        AiCliEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned(), "HOME".to_owned()]);

    let path_only_plan = launch_plan_for(&project, &path_only_profile);
    let path_home_plan = launch_plan_for(&project, &path_home_profile);

    assert_eq!(
        path_only_plan.terminal_launch_intent().environment_policy(),
        &TerminalEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned()])
    );
    assert_eq!(
        path_home_plan.terminal_launch_intent().environment_policy(),
        &TerminalEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned(), "HOME".to_owned()])
    );
    assert_ne!(
        path_only_plan.terminal_launch_intent().environment_policy(),
        path_home_plan.terminal_launch_intent().environment_policy()
    );

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_attaches_launch_plan_to_matching_terminal() {
    let root = test_root("agent-attach-root");
    let bin = test_root("agent-attach-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.environment_policy = AiCliEnvironmentPolicy::Named("agent-minimal".to_owned());
    let plan = launch_plan_for(&project, &profile);
    let terminal = terminal_from_plan(&plan);
    let terminal_id = terminal.id.clone();
    let agent_run_id = plan.agent_run().id.clone();

    let attached_agent_run_id = project
        .attach_agent_launch_plan(plan, terminal)
        .expect("matching plan and terminal should attach");

    assert_eq!(attached_agent_run_id, agent_run_id);
    assert_eq!(project.terminal_sessions().len(), 1);
    assert_eq!(project.agent_runs().len(), 1);
    let run = &project.agent_runs()[0];
    assert_eq!(run.id, agent_run_id);
    assert_eq!(run.status, AgentRunStatus::Ready);
    assert_eq!(run.terminal_id, Some(terminal_id));
    assert_eq!(
        project.terminal_sessions()[0].environment_policy_ref,
        Some("agent-minimal".to_owned())
    );
    assert_eq!(project.runtime_summary().agent_run_count, Some(1));
    assert_eq!(project.runtime_summary().terminal_count, Some(1));

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_records_explicit_environment_allowlist_metadata() {
    let root = test_root("agent-attach-allowlist-root");
    let bin = test_root("agent-attach-allowlist-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&executable);
    profile.environment_policy =
        AiCliEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned(), "HOME".to_owned()]);
    let plan = launch_plan_for(&project, &profile);
    let terminal = terminal_from_plan(&plan);

    project
        .attach_agent_launch_plan(plan, terminal)
        .expect("explicit allowlist launch plan should attach");

    assert_eq!(
        project.terminal_sessions()[0].environment_policy_ref,
        Some("explicit allowlist: PATH, HOME".to_owned())
    );

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_launches_agent_run_through_terminal_runtime_and_completes() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-runtime-launch-root");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, events, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("validated minimal AgentRun should launch through terminal runtime");
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("launched AgentRun should be in project collection");
    let terminal_id = run
        .terminal_id
        .clone()
        .expect("runtime-launched AgentRun should be attached to terminal");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    assert_eq!(run.status, AgentRunStatus::Running);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().kind,
        TerminalKind::Supervised
    );
    assert_eq!(project.runtime_summary().running_processes, 1);
    assert_eq!(
        project.runtime_summary().close_resources.running_processes,
        1
    );
    assert!(matches!(
        events.as_slice(),
        [
            TerminalRuntimeEvent::LaunchAccepted { .. },
            TerminalRuntimeEvent::ProcessStarted { .. },
        ]
    ));

    wait_for_shell_ready(&mut runtime, &handle);
    // Review 628's own throwaway measurement, this one site only: review
    // 627/628's own hypothesis is that an exiting shell can wedge inside
    // `proc_exit` when nobody is draining its PTY master -- every test
    // the handshake actually fixed has a reader thread already draining
    // it (the wake notifier, both `transcript::reader` members), and
    // every one of the 13 still-failing sites does not. Spawning the
    // reader thread here, before the exit command goes in, is the one
    // change this measurement tests; nothing reads from the reader
    // itself, since the mechanism under test is the background thread's
    // own continuous `read()` keeping the master's kernel buffer from
    // filling, not anything this test does with the bytes.
    let _draining_reader = runtime
        .spawn_output_reader(&handle)
        .expect("reader thread should spawn against a real PTY master");
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to AgentRun PTY");
    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("AgentRun shell wait should not fail")
        .expect("AgentRun shell should exit");
    assert_eq!(outcome, TerminationOutcome::Exited { exit_status: 0 });

    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("clean terminal exit should complete AgentRun");

    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .unwrap();
    assert_eq!(run.status, AgentRunStatus::Completed);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        crate::domain::TerminalStatus::Exited
    );
    assert_eq!(project.runtime_summary().running_processes, 0);

    cleanup_root(root);
}

/// RFC-050 PR-050-A, D3: a run whose transcript file another handle has
/// locked **starts without capture**. It is not refused — the run is
/// unrecorded, not more dangerous — and it never writes unlocked. No record
/// points at the held file, the held bytes are untouched, and the run says
/// why it has no transcript.
#[test]
fn a_launch_whose_transcript_file_is_locked_starts_without_capture() {
    let root = test_root("agent-transcript-locked-root");
    let state_root = test_root("agent-transcript-locked-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_local_bounded_transcript(&state_root),
        )
        .expect("local bounded transcript launch should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();

    let held = TranscriptPathResolver
        .resolve_agent_run(TranscriptPathRequest::new(
            &state_root,
            &root,
            project.id().clone(),
            plan.agent_run().id.clone(),
        ))
        .unwrap();
    std::fs::create_dir_all(held.transcript_dir()).unwrap();
    std::fs::write(held.transcript_file(), b"bytes another writer owns").unwrap();
    let holder = std::fs::File::open(held.transcript_file()).unwrap();
    holder.try_lock().unwrap();

    let mut runtime = TerminalRuntime::new();
    let (agent_run_id, _events, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("a locked transcript file must not refuse the launch (RFC-050 D3)");

    assert_eq!(
        project.runtime_summary().running_processes,
        1,
        "the process started"
    );
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("AgentRun should be recorded");
    assert_eq!(run.status, AgentRunStatus::Running);
    assert_eq!(run.transcript_ref, None);
    assert!(
        project.transcripts().is_empty(),
        "no record may point this session's purge at a file another handle holds"
    );
    assert_eq!(
        run.transcript_absence,
        Some(TranscriptAbsence::WriterLockUnavailable),
        "the run says why it has no transcript, which opt-out never sets"
    );
    assert_eq!(
        std::fs::read(held.transcript_file()).unwrap(),
        b"bytes another writer owns"
    );

    let handle = TerminalRuntimeHandle::new(run.terminal_id.clone().unwrap(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
    drop(holder);
    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-050 PR-050-A follow-up (response 388): **`RequiredLocalBounded`
/// refuses** a launch whose transcript file another handle has locked. No
/// process starts, nothing is recorded, and the held bytes are untouched.
///
/// **Unreachable from the product**: no production launch requests this mode
/// (RFC-049 D4′, RFC-011 *"must not… be used by an unreviewed workflow"*), so
/// this is reached through the builder. It is still the core's contract, and
/// PR-050-A had broken it by degrading every mode.
#[test]
fn a_required_local_bounded_launch_is_refused_when_its_transcript_file_is_locked() {
    let root = test_root("agent-transcript-required-locked-root");
    let state_root = test_root("agent-transcript-required-locked-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_required_local_bounded_transcript(&state_root),
        )
        .expect("required local bounded transcript launch should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();

    let held = TranscriptPathResolver
        .resolve_agent_run(TranscriptPathRequest::new(
            &state_root,
            &root,
            project.id().clone(),
            plan.agent_run().id.clone(),
        ))
        .unwrap();
    std::fs::create_dir_all(held.transcript_dir()).unwrap();
    std::fs::write(held.transcript_file(), b"bytes another writer owns").unwrap();
    let holder = std::fs::File::open(held.transcript_file()).unwrap();
    holder.try_lock().unwrap();

    let mut runtime = TerminalRuntime::new();
    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("a mode that requires capture must refuse when capture cannot be prepared");

    assert!(
        matches!(
            error,
            ProjectAgentRuntimeLaunchError::TerminalLaunch(
                TerminalLaunchError::TranscriptWriterUnavailable { .. }
            )
        ),
        "refused for the transcript writer, not for anything else: {error:?}"
    );
    assert_eq!(
        project.runtime_summary().running_processes,
        0,
        "no process starts"
    );
    assert!(project.agent_runs().is_empty());
    assert!(project.transcripts().is_empty());
    assert_eq!(
        std::fs::read(held.transcript_file()).unwrap(),
        b"bytes another writer owns"
    );

    drop(holder);
    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-049 D4′: when preflight cleanup leaves a byte budget over its limit, a
/// `LocalBounded` run **starts anyway, without capture** — it is not refused,
/// and nothing live is deleted to make room (§2).
///
/// Both halves are asserted: the process really started, and no transcript
/// exists for it — no file on disk, no `Transcript` record, no reference on the
/// run. The run records **why**, which neither opt-out nor a failed write is.
#[test]
fn a_launch_whose_budget_is_exhausted_starts_without_capture() {
    let root = test_root("agent-budget-exhausted-root");
    let state_root = test_root("agent-budget-exhausted-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile)
                .with_local_bounded_transcript(&state_root)
                .with_transcript_budget_exhausted(true),
        )
        .expect("D4′ disables capture for this mode rather than refusing the launch");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();

    let would_be = TranscriptPathResolver
        .resolve_agent_run(TranscriptPathRequest::new(
            &state_root,
            &root,
            project.id().clone(),
            plan.agent_run().id.clone(),
        ))
        .unwrap();

    let mut runtime = TerminalRuntime::new();
    let (agent_run_id, _events, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("an exhausted budget must not refuse a LocalBounded launch (D4′)");

    assert_eq!(
        project.runtime_summary().running_processes,
        1,
        "the process started"
    );
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("AgentRun should be recorded");
    assert_eq!(run.transcript_ref, None);
    assert!(
        project.transcripts().is_empty(),
        "no transcript record exists for a run that was never given one"
    );
    assert!(
        !would_be.transcript_file().exists(),
        "and no file was created at the path a captured run would have used"
    );
    assert_eq!(
        run.transcript_absence,
        Some(TranscriptAbsence::BudgetExhausted),
        "the run says why, distinctly from the user declining capture"
    );

    let handle = TerminalRuntimeHandle::new(run.terminal_id.clone().unwrap(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime.write_input(&handle, b"exit 0\n").unwrap();
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-011: *"`RequiredLocalBounded` should reject launch or fail preflight
/// before process start."* An exhausted budget is that case — the transcript
/// this mode requires cannot be written, and freeing bytes would mean deleting
/// one a run may still be writing (§2).
///
/// **Unreachable from the product**, like the locked-file refusal above: nothing
/// in it requests this mode, and RFC-011 says such a workflow must be reviewed
/// before it exists. Reached here through the builder, because it is still the
/// core's contract.
#[test]
fn a_required_local_bounded_launch_is_refused_when_the_budget_is_exhausted() {
    let root = test_root("agent-budget-required-root");
    let state_root = test_root("agent-budget-required-state");
    let project = restricted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));

    let error = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile)
                .with_required_local_bounded_transcript(&state_root)
                .with_transcript_budget_exhausted(true),
        )
        .expect_err("a mode that requires capture must be refused before any process starts");

    assert_eq!(
        error,
        crate::agent::AgentRunLaunchValidationError::RequiredTranscriptBudgetExhausted
    );
    assert_eq!(
        project.runtime_summary().running_processes,
        0,
        "no process starts"
    );
    assert!(project.agent_runs().is_empty());
    assert!(project.transcripts().is_empty());

    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-050 PR-050-B, the acceptance test: **a real restart.** A real launch
/// writes a real transcript; the application's state is dropped and a fresh
/// `AppState` is restored from the first one's saved recent-project state, as
/// the next start of Tekstide does; the project is reopened.
///
/// Before loading, the reopened session knows nothing about the earlier
/// transcript — the shipped defect, `0.12.0` through `0.18.0`. After loading,
/// it is counted, and purge deletes **the file on disk**.
#[test]
fn a_transcript_from_an_earlier_run_is_counted_and_purged_after_a_real_restart() {
    let root = test_root("agent-restart-root");
    let state_root = test_root("agent-restart-state");

    let mut first = AppState::default();
    let AddProjectOutcome::Added(project_id) = first.add_project_from_path(&root).unwrap() else {
        panic!("a fresh project should be added");
    };
    let transcript_path = {
        let project = first.project_mut(&project_id).unwrap();
        project.grant_trust("test: an agent run needs a trusted project");
        let profile = built_in_profile(Path::new("/bin/sh"));
        let validation = AgentRunLaunchValidator
            .validate(
                project,
                &profile,
                &request_for(project, &profile).with_local_bounded_transcript(&state_root),
            )
            .expect("local bounded transcript launch should validate");
        let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
        let mut runtime = TerminalRuntime::new();
        let (agent_run_id, _events, _endpoint) = project
            .launch_agent_run_with_runtime(plan, &mut runtime)
            .expect("the earlier run should launch");
        let run = project
            .agent_runs()
            .iter()
            .find(|run| run.id == agent_run_id)
            .unwrap();
        let terminal_id = run.terminal_id.clone().unwrap();
        let transcript_id = run.transcript_ref.clone().unwrap();
        let path = project
            .transcripts()
            .iter()
            .find(|transcript| transcript.id == transcript_id)
            .unwrap()
            .storage_path
            .clone();
        let handle = TerminalRuntimeHandle::new(terminal_id, project.id().clone());
        wait_for_shell_ready(&mut runtime, &handle);
        runtime
            .write_input(&handle, b"printf 'from-the-earlier-run\\n'\nexit 0\n")
            .unwrap();
        let _ = read_until_contains(&mut runtime, &handle, b"from-the-earlier-run");
        let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
        path
    };
    assert!(
        transcript_path.exists(),
        "the earlier run left a transcript on disk"
    );
    let saved = first.recent_project_state();
    drop(first);
    // Review 591: `drop(first)` does not synchronously guarantee the
    // earlier session's transcript writer -- a capture thread -- has
    // released its file lock; the thread's own shutdown can lag `drop`
    // by a few schedules, more so under CI's own contention than
    // locally. This test's own premise is that the lock is already gone
    // by the time it loads, which `drop` alone never promised. Same
    // shape as row 1's own `wait_for_path_to_stop_answering`
    // (`approval/tests/channel.rs`): wait, bounded, for the real
    // condition rather than assuming it, and fail loudly naming the
    // budget if it never arrives.
    wait_until_transcript_lock_is_released(&transcript_path, Duration::from_secs(2));

    let mut second = AppState::default();
    second.restore_recent_projects(saved);
    let AddProjectOutcome::Added(reopened) = second.add_project_from_path(&root).unwrap() else {
        panic!("the project should open in the restarted application");
    };
    assert_eq!(
        reopened, project_id,
        "the recent list gives the reopened project its earlier id"
    );
    let project = second.project_mut(&reopened).unwrap();
    assert_eq!(
        project.purgeable_transcript_count(),
        0,
        "before loading, the restarted session knows nothing of the earlier run"
    );

    let loaded = project.load_transcripts_from_disk(&state_root);
    assert_eq!(loaded.loaded, 1);
    assert_eq!(project.purgeable_transcript_count(), 1);

    let purged = project.purge_project_transcripts().unwrap();
    assert_eq!(purged.purged_transcripts, 1);
    assert!(
        !transcript_path.exists(),
        "purge deletes the earlier run's file on disk, not only a record"
    );

    cleanup_root(root);
    cleanup_root(state_root);
}

/// Review 591: the same `File::open` + `try_lock` probe
/// `transcript/loading.rs`'s own (private) `lock_is_held` uses, reused
/// here rather than reinvented -- bounded and failing loudly, not an
/// unconditional wait, so a genuine stuck lock (a real defect, not this
/// test's own precondition) still surfaces as a clear panic rather than
/// hanging the suite.
fn wait_until_transcript_lock_is_released(path: &std::path::Path, budget: Duration) {
    let start = std::time::Instant::now();
    loop {
        let Ok(file) = std::fs::File::open(path) else {
            return; // can't check here; the real load call will surface whatever this is
        };
        let held = file.try_lock().is_err();
        drop(file);
        if !held {
            return;
        }
        if start.elapsed() >= budget {
            panic!(
                "the earlier run's transcript writer still held its file lock {budget:?} after \
                 the owning AppState was dropped -- this is this test's own precondition, not \
                 the thing under test; see test-process-leak.md's own row for this test"
            );
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn local_bounded_agent_run_transcript_capture_attaches_metadata_and_writes_output() {
    let root = test_root("agent-transcript-capture-root");
    let state_root = test_root("agent-transcript-capture-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_local_bounded_transcript(&state_root),
        )
        .expect("local bounded transcript launch should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("transcript-enabled AgentRun should launch");
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("AgentRun should be recorded");
    let transcript_id = run
        .transcript_ref
        .clone()
        .expect("AgentRun should have transcript metadata");
    let terminal_id = run
        .terminal_id
        .clone()
        .expect("AgentRun should attach terminal");
    let terminal = project.terminal_session(&terminal_id).unwrap();
    let transcript = project
        .transcripts()
        .iter()
        .find(|transcript| transcript.id == transcript_id)
        .expect("transcript metadata should be recorded");

    assert_eq!(terminal.transcript_ref, Some(transcript_id.clone()));
    assert_eq!(transcript.agent_run_id(), Some(&agent_run_id));
    assert_eq!(transcript.terminal_id(), Some(&terminal_id));
    assert!(transcript.storage_path.starts_with(&state_root));
    assert!(!transcript.storage_path.starts_with(&root));

    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"printf 'tekstide-transcript-ok\\n'\nexit 0\n")
        .expect("transcript marker command should write to PTY");
    let output = read_until_contains(&mut runtime, &handle, b"tekstide-transcript-ok");
    assert!(contains_subsequence(&output, b"tekstide-transcript-ok"));
    let transcript_bytes = std::fs::read(&transcript.storage_path).unwrap();
    assert!(contains_subsequence(
        &transcript_bytes,
        b"tekstide-transcript-ok"
    ));

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("transcript AgentRun wait should not fail")
        .expect("transcript AgentRun should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("transcript AgentRun cleanup should apply");

    cleanup_root(root);
    cleanup_root(state_root);
}

#[test]
fn transcript_capture_retains_pty_bytes_dropped_from_ui_buffer() {
    let root = test_root("agent-transcript-dropped-ui-root");
    let state_root = test_root("agent-transcript-dropped-ui-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_local_bounded_transcript(&state_root),
        )
        .expect("local bounded transcript launch should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("transcript-enabled AgentRun should launch");
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("AgentRun should be recorded");
    let transcript_id = run.transcript_ref.clone().unwrap();
    let terminal_id = run.terminal_id.clone().unwrap();
    let transcript_path = project
        .transcripts()
        .iter()
        .find(|transcript| transcript.id == transcript_id)
        .unwrap()
        .storage_path
        .clone();
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);

    runtime
        .write_input(
            &handle,
            b"printf 'aaaaabbbbbccccc-transcript-tail\\n'\nexit 0\n",
        )
        .expect("large transcript marker command should write to PTY");
    let mut returned_output = Vec::new();
    let mut saw_dropped_bytes = false;
    for _ in 0..80 {
        let (chunk, event) = runtime
            .read_available_bounded_for(&handle, Duration::from_millis(50), 8)
            .expect("bounded PTY output read should succeed");
        returned_output.extend_from_slice(&chunk);
        if let TerminalRuntimeEvent::OutputBuffered { summary, .. } = event
            && summary.dropped_bytes > 0
        {
            saw_dropped_bytes = true;
            break;
        }
    }

    assert!(saw_dropped_bytes);
    assert!(!contains_subsequence(&returned_output, b"transcript-tail"));
    let transcript_bytes = std::fs::read(&transcript_path).unwrap();
    assert!(contains_subsequence(&transcript_bytes, b"transcript-tail"));

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("overflow AgentRun wait should not fail")
        .expect("overflow AgentRun should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("overflow AgentRun cleanup should apply");

    cleanup_root(root);
    cleanup_root(state_root);
}

#[test]
fn transcript_opt_out_launches_without_transcript_metadata() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-transcript-opt-out-root");
    let state_root = test_root("agent-transcript-opt-out-state");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile)
                .with_local_bounded_transcript(&state_root)
                .without_transcript_capture(),
        )
        .expect("opted-out transcript launch should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("opted-out AgentRun should launch");
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .expect("AgentRun should be recorded");
    let terminal_id = run.terminal_id.clone().unwrap();
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    assert!(run.transcript_ref.is_none());
    assert!(
        project
            .terminal_session(&terminal_id)
            .unwrap()
            .transcript_ref
            .is_none()
    );
    assert!(project.transcripts().is_empty());

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to opted-out AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("opted-out AgentRun wait should not fail")
        .expect("opted-out AgentRun should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("opted-out cleanup should apply");

    cleanup_root(root);
    cleanup_root(state_root);
}

#[test]
fn required_transcript_capture_rejects_project_local_state_root_before_runtime_launch() {
    let root = test_root("agent-transcript-required-project-root");
    let state_root = root.join(".tekstide-state");
    std::fs::create_dir_all(&state_root).unwrap();
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_required_local_bounded_transcript(&state_root),
        )
        .expect("required transcript request should validate before path preflight");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("required project-local transcript path must reject before runtime launch");

    assert!(matches!(
        error,
        ProjectAgentRuntimeLaunchError::TranscriptCapture(AgentRunTranscriptCaptureError::Path(_))
    ));
    assert!(project.agent_runs().is_empty());
    assert!(project.terminal_sessions().is_empty());
    assert!(project.transcripts().is_empty());
    assert!(!state_root.join("transcripts").exists());

    cleanup_root(root);
}

#[test]
fn local_bounded_transcript_capture_disables_when_path_preflight_fails() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-transcript-local-disabled-root");
    let state_root = root.join(".tekstide-state");
    std::fs::create_dir_all(&state_root).unwrap();
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let validation = AgentRunLaunchValidator
        .validate(
            &project,
            &profile,
            &request_for(&project, &profile).with_local_bounded_transcript(&state_root),
        )
        .expect("local bounded transcript request should validate before path preflight");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Agent").unwrap();
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("local bounded capture should disable when preflight fails");
    let run = project
        .agent_runs()
        .iter()
        .find(|run| run.id == agent_run_id)
        .unwrap();
    let terminal_id = run.terminal_id.clone().unwrap();
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    assert!(run.transcript_ref.is_none());
    assert!(project.transcripts().is_empty());
    assert!(!state_root.join("transcripts").exists());

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to local bounded AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("local bounded disabled AgentRun wait should not fail")
        .expect("local bounded disabled AgentRun should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("local bounded disabled cleanup should apply");

    cleanup_root(root);
}

#[test]
fn project_session_launches_validated_managed_agent_run_through_terminal_runtime() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-runtime-managed-root");
    // Deliberately not `test_root`: this test binds a real
    // `ApprovalChannelEndpoint` socket under this root, and a Unix
    // `sun_path` is bounded to ~107 bytes. The real (UUID-based)
    // `agent_run.id` this launch generates already spends 46 of that
    // budget on its own (`agent-run-<uuid>`), and `test_root`'s own
    // `tekstide-{name}-{pid}-{nanos}` scheme is descriptive enough to
    // blow the rest even with a short `name` -- see
    // `approval::tests::reference_adapter`'s own `unique_temp_dir` doc
    // comment for the same finding, made first there.
    let state_root = std::env::temp_dir().join(format!("ta-mg-{}", std::process::id()));
    std::fs::create_dir_all(&state_root).expect("approval state root should be creatable");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(Path::new("/bin/sh"));
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };
    // RFC-022 PR-022-C: a `Managed` launch now also binds a real
    // `ApprovalChannelEndpoint`, which needs a real state root the same
    // way transcript capture does -- `request_for`'s bare default (no
    // state root at all) stopped being a complete `Managed` request the
    // moment that became true, so this test supplies one explicitly
    // rather than relying on the shared helper's plain-shell-era default.
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
        .with_local_bounded_transcript(state_root.clone());
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("Managed profile should validate before launch plan creation");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Built-in AI")
        .expect("validated Managed launch should produce a launch plan");
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("validated Managed AgentRun should launch through terminal runtime");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("runtime-launched AgentRun should have terminal id");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    assert_eq!(project.agent_runs()[0].id, agent_run_id);
    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Running);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().kind,
        TerminalKind::Managed
    );
    assert_eq!(project.runtime_summary().running_processes, 1);

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to Managed AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("Managed AgentRun shell wait should not fail")
        .expect("Managed AgentRun shell should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("Managed AgentRun cleanup outcome should apply");

    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-022 PR-022-C: the adapter spawn path proven for real, end to end,
/// headless -- the reference adapter (PR-022-B) launched through the
/// *production* spawn path (`prepare_agent_run_launch` ->
/// `launch_prepared_agent_run_with_runtime` -> `launch_project_adapter` ->
/// `spawn_adapter`), not the bare `Command` PR-022-B's own tests use,
/// completing a real approval round trip against a real, production-bound
/// `ApprovalChannelEndpoint` and `ApprovalCoordinator`.
///
/// **What this proves.** `spawn_adapter`'s environment wiring
/// (`.env_clear()`, the token, the socket path) is correct against a
/// real client that only knows the two sanctioned env vars, not a
/// test-only shortcut. `inject_token_into_environment`'s first
/// production caller really delivers a token the real channel accepts.
/// Transcript capture, configured via `prepare_transcript_capture`
/// (already non-test code, now reached for the first time by a
/// `Managed` production `AgentRun`) really writes the adapter's own PTY
/// output to disk -- read back below and checked, not assumed.
///
/// **What this does not prove.** That a real AI CLI behaves this way --
/// nothing speaks this protocol except what this project wrote (RFC-022's
/// own scope). Nor a GUI-triggered launch or the dialog -- PR-022-D/E's
/// job, not this test's.
#[test]
fn a_real_adapter_completes_a_real_approval_round_trip_through_the_production_spawn_path() {
    let root = test_root("agent-adapter-roundtrip-root");
    // Deliberately not `test_root` -- see the previous test's own
    // comment on why: a real socket bind needs a short state root.
    let state_root = std::env::temp_dir().join(format!("ta-rt-{}", std::process::id()));
    std::fs::create_dir_all(&state_root)
        .expect("approval/transcript state root should be creatable");
    let mut project = trusted_project(ProjectId::for_test(1), &root);

    let mut profile = built_in_profile(&reference_adapter_binary_path());
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
        .with_local_bounded_transcript(state_root.clone());
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("Managed reference-adapter profile should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Reference Adapter")
        .expect("validated Managed launch should produce a launch plan");
    let verified_cwd = plan.spec().verified_cwd().clone();
    let project_root = plan.spec().project_root().to_path_buf();

    let (prepared, endpoint) = project
        .prepare_agent_run_launch(plan)
        .expect("prepare should succeed for a Managed profile with a real state root");
    let endpoint = endpoint.expect("a Managed launch must bind a real approval channel endpoint");

    let mut runtime = TerminalRuntime::new();
    let (agent_run_id, _events) = project
        .launch_prepared_agent_run_with_runtime(prepared, &mut runtime)
        .expect("prepared Managed launch should spawn the real adapter binary");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("runtime-launched AgentRun should have a terminal id");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    let accepted = endpoint
        .accept_proposal()
        .expect("the real, production-spawned adapter's proposal should authenticate and parse");
    let proposal_id = accepted.proposal.proposal_id().clone();

    let mut coordinator = ApprovalCoordinator::new();
    let mut audit = RoundTripAudit::new("adapter-roundtrip");
    let receive_outcome = coordinator.receive_proposal(
        project.id().clone(),
        agent_run_id.clone(),
        &verified_cwd,
        &project_root,
        &state_root,
        accepted,
        crate::approval::ApprovalQueueLimits::default(),
        &mut audit.coordinator(),
    );
    assert!(
        matches!(receive_outcome, ReceiveOutcome::Created { .. }),
        "the real adapter's first proposal should be accepted as Created: {receive_outcome:?}"
    );

    let decide_outcome = coordinator.decide(
        &agent_run_id,
        &proposal_id,
        SimpleDecision::ApprovedOnce,
        &mut audit.coordinator(),
    );
    let DecideOutcome::Decided { sent, .. } = decide_outcome else {
        panic!("deciding a freshly-created proposal should reach Decided: {decide_outcome:?}");
    };
    sent.expect(
        "sending the decision back over the real production-spawned connection should succeed",
    );

    // The decision travels back over the PTY, not a piped `Stdio` --
    // `spawn_adapter` goes through the same PTY machinery `spawn_shell`
    // does, unlike PR-022-B's own tests, which spawn the adapter as a
    // bare `Command` outside any terminal at all.
    let reader = runtime
        .spawn_output_reader(&handle)
        .expect("reader thread should spawn against the real adapter's PTY master");
    let mut drained = Vec::new();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while !String::from_utf8_lossy(&drained).contains("approved_once")
        && std::time::Instant::now() < deadline
    {
        let drain = reader.drain_available();
        drained.extend_from_slice(drain.bytes());
        if drain.bytes().is_empty() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    assert!(
        String::from_utf8_lossy(&drained).contains("approved_once"),
        "the real adapter should have printed the decision it actually received over the PTY; \
         captured: {}",
        String::from_utf8_lossy(&drained)
    );

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("waiting on the real adapter's exit should not fail")
        .expect("the real adapter should have exited");
    assert_eq!(
        outcome,
        TerminationOutcome::Exited { exit_status: 0 },
        "the reference adapter's own exit-code contract: 0 means approved_once"
    );
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("adapter run cleanup outcome should apply");

    // Transcript capture, exercised for the first time by a production
    // `Managed` `AgentRun` (RFC-011 Amendment 2's first real production
    // exercise) -- read back from disk, not assumed from configuration
    // alone. Proves the mechanism reached this specific, real spawn path;
    // it does not re-prove Amendment 2's own byte-identical/ordering
    // guarantees, which are that amendment's own evidence, not this
    // test's.
    let transcript_storage = TranscriptPathResolver
        .resolve_agent_run(TranscriptPathRequest::new(
            &state_root,
            &root,
            project.id().clone(),
            agent_run_id.clone(),
        ))
        .expect("the same transcript path production code resolved should resolve again");
    let transcript_bytes = std::fs::read(transcript_storage.transcript_file())
        .expect("the transcript file production code wrote to should be readable");
    assert!(
        String::from_utf8_lossy(&transcript_bytes).contains("approved_once"),
        "the transcript must contain the same real adapter output the channel carried; \
         transcript: {}",
        String::from_utf8_lossy(&transcript_bytes)
    );

    drop(reader);
    cleanup_root(root);
    cleanup_root(state_root);
}

/// RFC-022 PR-022-C response 216 (required change): a `Managed` launch
/// that opts out of transcript capture must still be able to bind its
/// approval channel via `AgentRunLaunchRequest::with_approval_channel`.
/// The first version of `prepare_adapter_approval` reused
/// `transcript_state_root` outright, which made this combination
/// impossible -- `without_transcript_capture()` zeroed the only root the
/// approval channel could reach, coupling an RFC-011 privacy control to
/// RFC-022 command approval without either RFC deciding that. Proven
/// here by actually launching (not just constructing a plan and
/// inspecting it): no transcript file is written, no
/// `AgentRunTranscriptCaptureError` occurs, and the real bound endpoint
/// still accepts a real proposal from a really-spawned adapter.
#[test]
fn a_managed_launch_can_bind_its_approval_channel_without_transcript_capture() {
    let root = test_root("agent-adapter-no-transcript-root");
    let approval_state_root = std::env::temp_dir().join(format!("ta-noxs-{}", std::process::id()));
    std::fs::create_dir_all(&approval_state_root).expect("approval state root should be creatable");
    let mut project = trusted_project(ProjectId::for_test(1), &root);

    let mut profile = built_in_profile(&reference_adapter_binary_path());
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
        .without_transcript_capture()
        .with_approval_channel(approval_state_root.clone());
    assert_eq!(
        request.transcript_state_root, None,
        "the request must genuinely have no transcript state root, or this test would not \
         be exercising the case response 216 found broken"
    );
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("Managed profile with an explicit approval channel should validate");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Reference Adapter")
        .expect("validated Managed launch should produce a launch plan");
    let verified_cwd = plan.spec().verified_cwd().clone();
    let project_root = plan.spec().project_root().to_path_buf();

    let (prepared, endpoint) = project.prepare_agent_run_launch(plan).expect(
        "a Managed launch with no transcript capture but an explicit approval channel \
         must still prepare successfully -- this is the exact combination response 216 \
         found impossible",
    );
    let endpoint = endpoint.expect("a Managed launch must bind a real approval channel endpoint");
    assert!(
        !prepared.has_transcript_storage_path(),
        "no transcript capture was configured, so no transcript storage path should exist"
    );

    let mut runtime = TerminalRuntime::new();
    let (agent_run_id, _events) = project
        .launch_prepared_agent_run_with_runtime(prepared, &mut runtime)
        .expect("prepared Managed launch should spawn the real adapter binary");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("runtime-launched AgentRun should have a terminal id");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    let accepted = endpoint.accept_proposal().expect(
        "the real adapter's proposal should authenticate and parse even without transcript \
         capture configured",
    );
    let proposal_id = accepted.proposal.proposal_id().clone();

    let mut coordinator = ApprovalCoordinator::new();
    let mut audit = RoundTripAudit::new("adapter-no-transcript");
    let receive_outcome = coordinator.receive_proposal(
        project.id().clone(),
        agent_run_id.clone(),
        &verified_cwd,
        &project_root,
        &approval_state_root,
        accepted,
        crate::approval::ApprovalQueueLimits::default(),
        &mut audit.coordinator(),
    );
    assert!(
        matches!(receive_outcome, ReceiveOutcome::Created { .. }),
        "the real adapter's proposal should be accepted as Created: {receive_outcome:?}"
    );
    let decide_outcome = coordinator.decide(
        &agent_run_id,
        &proposal_id,
        SimpleDecision::ApprovedOnce,
        &mut audit.coordinator(),
    );
    let DecideOutcome::Decided { sent, .. } = decide_outcome else {
        panic!("deciding a freshly-created proposal should reach Decided: {decide_outcome:?}");
    };
    sent.expect("sending the decision back over the real connection should succeed");

    let reader = runtime
        .spawn_output_reader(&handle)
        .expect("reader thread should spawn against the real adapter's PTY master");
    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("waiting on the real adapter's exit should not fail")
        .expect("the real adapter should have exited");
    assert_eq!(
        outcome,
        TerminationOutcome::Exited { exit_status: 0 },
        "the reference adapter's own exit-code contract: 0 means approved_once"
    );
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("adapter run cleanup outcome should apply");

    drop(reader);
    cleanup_root(root);
    cleanup_root(approval_state_root);
}

/// The other half of response 216's fix: a `Managed` launch with **no**
/// state root configured by either route (no transcript capture, no
/// explicit approval channel) must still fail closed. Decoupling the two
/// controls must not silently turn a required-infrastructure check into
/// an optional one -- `StateRootMissing` now means "neither route
/// configured a location," a real, complete absence.
#[test]
fn a_managed_launch_still_fails_closed_with_no_state_root_configured_at_all() {
    let root = test_root("agent-adapter-no-state-root-at-all");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&reference_adapter_binary_path());
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
        .without_transcript_capture();
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("Managed profile should validate independent of state-root availability");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Reference Adapter")
        .expect("validated Managed launch should produce a launch plan");

    let result = project.prepare_agent_run_launch(plan);
    let Err(error) = result else {
        panic!(
            "a Managed launch with no state root configured by either route must still fail \
             closed"
        );
    };
    assert!(matches!(
        error,
        ProjectAgentRuntimeLaunchError::AdapterApproval(
            AgentAdapterApprovalError::StateRootMissing
        )
    ));
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());

    cleanup_root(root);
}

#[test]
fn authorized_supervised_plan_spec_cannot_be_mutated_to_managed_runtime_launch() {
    let root = test_root("agent-runtime-authority-mutation-root");
    let project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut terminal_spec =
        crate::project::assemble_terminal_launch_spec(plan.terminal_launch_intent());
    terminal_spec.kind = TerminalKind::Managed;

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, terminal_spec)
        .expect_err("authorized Supervised plan spec must not be mutable into Managed launch");

    assert_eq!(error, TerminalLaunchError::UnsupportedTerminalKind);
    cleanup_root(root);
}

#[test]
fn active_clean_text_document_permits_agent_runtime_launch() {
    // Review 626: armed because this site is under investigation for
    // review 625's libproc-blindness finding -- see
    // `arm_pty_responsiveness_probe_for_test`'s own doc comment.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-active-clean-root");
    std::fs::write(root.join("note.txt"), "original\n").expect("active file should be written");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("note.txt")
        .expect("active clean document should open");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("clean active document should permit launch");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("launched AgentRun should attach terminal");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    assert_eq!(project.agent_runs()[0].id, agent_run_id);
    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Running);
    assert_eq!(
        project
            .content_workspace()
            .active_document()
            .unwrap()
            .state(),
        TextDocumentState::Clean
    );

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("AgentRun shell wait should not fail")
        .expect("AgentRun shell should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("cleanup outcome should apply");

    cleanup_root(root);
}

#[test]
fn active_dirty_text_document_blocks_agent_runtime_launch_before_process_start() {
    let root = test_root("agent-active-dirty-root");
    std::fs::write(root.join("note.txt"), "original\n").expect("active file should be written");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("note.txt")
        .expect("active document should open");
    project
        .replace_active_text("edited\n")
        .expect("active document should become dirty");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("dirty active document should block launch");

    assert_active_file_blocked(error, ProjectActiveFileLaunchBlockReason::Dirty);
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());
    assert_eq!(project.runtime_summary().dirty_files, 1);
    assert_eq!(
        project.content_workspace().status().label(),
        "edited",
        "dirty refresh before launch must keep dirty state visible"
    );
    cleanup_root(root);
}

#[test]
fn active_external_changed_text_document_blocks_agent_runtime_launch_before_process_start() {
    let root = test_root("agent-active-external-root");
    std::fs::write(root.join("note.txt"), "original\n").expect("active file should be written");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("note.txt")
        .expect("active document should open");
    std::fs::write(root.join("note.txt"), "external\n")
        .expect("active file should be externally changed");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("externally changed active document should block launch");

    assert_active_file_blocked(error, ProjectActiveFileLaunchBlockReason::ExternalChanged);
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());
    assert_eq!(
        project
            .content_workspace()
            .active_document()
            .unwrap()
            .state(),
        TextDocumentState::ExternalChanged
    );
    cleanup_root(root);
}

#[test]
fn active_conflict_text_document_blocks_agent_runtime_launch_before_process_start() {
    let root = test_root("agent-active-conflict-root");
    std::fs::write(root.join("note.txt"), "original\n").expect("active file should be written");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("note.txt")
        .expect("active document should open");
    project
        .replace_active_text("edited\n")
        .expect("active document should become dirty");
    std::fs::write(root.join("note.txt"), "external\n")
        .expect("active file should be externally changed");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("conflicted active document should block launch");

    assert_active_file_blocked(error, ProjectActiveFileLaunchBlockReason::Conflict);
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());
    assert_eq!(
        project
            .content_workspace()
            .active_document()
            .unwrap()
            .state(),
        TextDocumentState::Conflict
    );
    cleanup_root(root);
}

#[test]
fn active_save_error_text_document_blocks_agent_runtime_launch_before_process_start() {
    let root = test_root("agent-active-save-error-root");
    std::fs::write(root.join("target.txt"), "original\n").expect("target file should be written");
    symlink(root.join("target.txt"), root.join("link.txt")).expect("in-root symlink should exist");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("link.txt")
        .expect("in-root symlink document should open");
    project
        .replace_active_text("edited\n")
        .expect("active document should become dirty");
    project
        .save_active_text_document()
        .expect_err("unsafe symlink save should set SaveError state");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("save-error active document should block launch");

    assert_active_file_blocked(error, ProjectActiveFileLaunchBlockReason::SaveError);
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());
    assert_eq!(
        project
            .content_workspace()
            .active_document()
            .unwrap()
            .state(),
        TextDocumentState::SaveError
    );
    assert_eq!(project.content_workspace().status().label(), "save error");
    cleanup_root(root);
}

#[test]
fn safe_save_blocks_external_change_while_agent_run_is_active() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-active-safe-save-root");
    std::fs::write(root.join("note.txt"), "original\n").expect("active file should be written");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    project
        .open_text_document("note.txt")
        .expect("active clean document should open");
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("clean active document should permit launch");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("launched AgentRun should attach terminal");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    project
        .replace_active_text("edited\n")
        .expect("active document edit should be accepted while AgentRun is active");
    std::fs::write(root.join("note.txt"), "external\n")
        .expect("external change should be written while AgentRun is active");

    let error = project
        .save_active_text_document()
        .expect_err("safe-save should block external overwrite while AgentRun is active");

    assert!(matches!(
        error,
        ProjectContentError::Save(ref save_error)
            if save_error.decision() == SaveDecision::BlockedExternalChange
    ));
    assert_eq!(
        project
            .content_workspace()
            .active_document()
            .unwrap()
            .state(),
        TextDocumentState::Conflict
    );
    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Running);

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 0\n")
        .expect("cleanup exit should write to AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("AgentRun shell wait should not fail")
        .expect("AgentRun shell should exit");
    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("cleanup outcome should apply");

    cleanup_root(root);
}

#[test]
fn runtime_launch_rejects_non_minimal_environment_policy_without_project_mutation() {
    let root = test_root("agent-runtime-env-reject-root");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(Path::new("/bin/sh"));
    profile.environment_policy = AiCliEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned()]);
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("runtime must reject unsupported env policy before process launch");

    assert!(matches!(
        error,
        ProjectAgentRuntimeLaunchError::TerminalLaunch(
            TerminalLaunchError::UnsupportedEnvironmentPolicy { .. }
        )
    ));
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());

    cleanup_root(root);
}

/// RFC-022 PR-022-C: the same rejection, proven again for the *adapter*
/// spawn path specifically -- the review gate's own wording ("nothing
/// inherited -- `ExplicitAllowlist` stays rejected, and a test pins that
/// it is still rejected") is about this path, not the shell one the
/// test above already covers. `launch_project_adapter` calls the same,
/// unmodified `validate_launch_spec` `launch_project_shell` does, so
/// this is a real re-proof that the shared check still reaches the new
/// path, not an assumption that it must.
#[test]
fn runtime_launch_rejects_non_minimal_environment_policy_for_the_adapter_path_too() {
    let root = test_root("agent-runtime-env-reject-adapter-root");
    let state_root = std::env::temp_dir().join(format!("ta-envrej-{}", std::process::id()));
    std::fs::create_dir_all(&state_root)
        .expect("approval/transcript state root should be creatable");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let mut profile = built_in_profile(&reference_adapter_binary_path());
    profile.compatibility_level = AgentCompatibilityLevel::Managed;
    profile.adapter_capabilities = AiCliAdapterCapabilities {
        structured_action_approval: true,
    };
    profile.environment_policy = AiCliEnvironmentPolicy::ExplicitAllowlist(vec!["PATH".to_owned()]);
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
        .with_local_bounded_transcript(state_root.clone());
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("Managed profile should validate before launch plan creation");
    let plan = AgentRunLaunchPlan::from_validation(validation, "Reference Adapter")
        .expect("validated Managed launch should produce a launch plan");
    let mut runtime = TerminalRuntime::new();

    let error = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect_err("the adapter path must reject unsupported env policy before process launch");

    assert!(matches!(
        error,
        ProjectAgentRuntimeLaunchError::TerminalLaunch(
            TerminalLaunchError::UnsupportedEnvironmentPolicy { .. }
        )
    ));
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());

    cleanup_root(root);
    cleanup_root(state_root);
}

#[test]
fn project_session_maps_nonzero_agent_run_exit_to_failed() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("agent-runtime-nonzero-root");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(Path::new("/bin/sh"));
    let plan = launch_plan_for(&project, &profile);
    let mut runtime = TerminalRuntime::new();

    let (agent_run_id, _, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("validated minimal AgentRun should launch through terminal runtime");
    let terminal_id = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("runtime-launched AgentRun should have terminal id");
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project.id().clone());

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit 7\n")
        .expect("nonzero exit should write to AgentRun PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("AgentRun shell wait should not fail")
        .expect("AgentRun shell should exit");
    assert_eq!(outcome, TerminationOutcome::Exited { exit_status: 7 });

    project
        .apply_agent_terminal_outcome(&agent_run_id, &terminal_id, &outcome)
        .expect("nonzero terminal exit should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Failed);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        crate::domain::TerminalStatus::Exited
    );

    cleanup_root(root);
}

#[test]
fn project_session_maps_signal_agent_run_outcome_to_cancelled() {
    let (mut project, agent_run_id, terminal_id, root, bin) =
        project_with_running_agent_for_outcome("agent-outcome-signal");

    project
        .apply_agent_terminal_outcome(
            &agent_run_id,
            &terminal_id,
            &TerminationOutcome::TerminatedBySignal {
                signal: TerminationSignal::Sigterm,
            },
        )
        .expect("signal terminal outcome should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Cancelled);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        TerminalStatus::Exited
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_maps_timeout_agent_run_outcome_to_cancelled() {
    let (mut project, agent_run_id, terminal_id, root, bin) =
        project_with_running_agent_for_outcome("agent-outcome-timeout");

    project
        .apply_agent_terminal_outcome(
            &agent_run_id,
            &terminal_id,
            &TerminationOutcome::KilledAfterTimeout {
                initial_signal: TerminationSignal::Sigterm,
                fallback_signal: TerminationSignal::Sigkill,
            },
        )
        .expect("timeout terminal outcome should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Cancelled);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        TerminalStatus::Exited
    );
    cleanup_root(root);
    cleanup_root(bin);
}

/// Review 657 round 3's acceptance (`TerminationOutcome::CommittedToExit`):
/// joined to the same arm as the two signal-based outcomes above, not to
/// `OrphanedUnknown` below -- `apply_agent_terminal_outcome`'s own
/// 2026-11-10 comment says why (`AgentRunStatus::Detached` would set
/// `RunEnding::Unknown`, which this variant exists specifically to not
/// claim). Pinned here by the same property the other four already are:
/// the real status this call produces, not the variant's own name.
#[test]
fn project_session_maps_committed_to_exit_agent_run_outcome_to_cancelled() {
    let (mut project, agent_run_id, terminal_id, root, bin) =
        project_with_running_agent_for_outcome("agent-outcome-committed-to-exit");

    project
        .apply_agent_terminal_outcome(
            &agent_run_id,
            &terminal_id,
            &TerminationOutcome::CommittedToExit {
                summary: BoundedRuntimeSummary::new(
                    "process has committed to exiting but no exit status arrived",
                ),
            },
        )
        .expect("committed-to-exit terminal outcome should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Cancelled);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        TerminalStatus::Exited
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_maps_orphaned_agent_run_outcome_to_detached() {
    let (mut project, agent_run_id, terminal_id, root, bin) =
        project_with_running_agent_for_outcome("agent-outcome-orphaned");

    project
        .apply_agent_terminal_outcome(
            &agent_run_id,
            &terminal_id,
            &TerminationOutcome::OrphanedUnknown {
                summary: BoundedRuntimeSummary::new("process group state unknown"),
            },
        )
        .expect("orphaned terminal outcome should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Detached);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        TerminalStatus::OrphanedUnknown
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_maps_failed_agent_run_outcome_to_failed() {
    let (mut project, agent_run_id, terminal_id, root, bin) =
        project_with_running_agent_for_outcome("agent-outcome-failed");

    project
        .apply_agent_terminal_outcome(
            &agent_run_id,
            &terminal_id,
            &TerminationOutcome::Failed {
                summary: BoundedRuntimeSummary::new("runtime wait failed"),
            },
        )
        .expect("failed terminal outcome should update AgentRun");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Failed);
    assert_eq!(
        project.terminal_session(&terminal_id).unwrap().status(),
        TerminalStatus::Failed
    );
    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_rejects_mismatched_terminal_without_partial_attachment() {
    let root = test_root("agent-attach-mismatch-root");
    let bin = test_root("agent-attach-mismatch-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let plan = launch_plan_for(&project, &profile);
    let mut terminal = terminal_from_plan(&plan);
    terminal.command_line_summary = "different command".to_owned();

    let error = project
        .attach_agent_launch_plan(plan, terminal)
        .expect_err("terminal metadata must match launch spec");

    assert_eq!(
        error,
        ProjectAgentLaunchError::TerminalDoesNotMatchLaunchSpec
    );
    assert!(project.terminal_sessions().is_empty());
    assert!(project.agent_runs().is_empty());

    cleanup_root(root);
    cleanup_root(bin);
}

#[test]
fn project_session_rejects_duplicate_launch_plan_without_extra_attachment() {
    let root = test_root("agent-attach-duplicate-root");
    let bin = test_root("agent-attach-duplicate-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let plan = launch_plan_for(&project, &profile);
    let terminal = terminal_from_plan(&plan);

    project
        .attach_agent_launch_plan(plan.clone(), terminal.clone())
        .expect("first launch plan attachment should succeed");
    let error = project
        .attach_agent_launch_plan(plan, terminal)
        .expect_err("duplicate plan attachment must be rejected");

    assert_eq!(
        error,
        ProjectAgentLaunchError::Ownership(OwnershipError::DuplicateAttachment)
    );
    assert_eq!(project.terminal_sessions().len(), 1);
    assert_eq!(project.agent_runs().len(), 1);

    cleanup_root(root);
    cleanup_root(bin);
}

/// A project with `agent_run_limit` of 1 and nothing launched. Shared by the limit tests below.
fn project_with_an_agent_run_limit_of_one(root: &Path) -> ProjectSession {
    let mut project = trusted_project(ProjectId::for_test(1), root);
    project.set_resource_limits(crate::project::ProjectResourceLimits {
        visible_terminal_limit: None,
        terminal_session_limit: None,
        agent_run_limit: Some(1),
        approval_request_limit: None,
        agent_run_approval_limit: None,
        approval_history_limit: None,

        open_document_limit: None,
    });
    project
}

/// Attaches a run whose plan has been moved to `status` first, through the transitions the
/// domain allows (`Ready -> Preparing -> Running -> status`). A real launch attaches at
/// `Running`; this reaches the other statuses a run has later without a process.
fn attach_a_run_in_status(
    project: &mut ProjectSession,
    profile: &AiCliProfile,
    status: AgentRunStatus,
) -> Result<AgentRunId, ProjectAgentLaunchError> {
    let mut plan = launch_plan_for(project, profile);
    let terminal = terminal_from_plan(&plan);
    plan.transition_agent_run_to(AgentRunStatus::Preparing)
        .expect("Ready -> Preparing");
    if status != AgentRunStatus::Preparing {
        plan.transition_agent_run_to(AgentRunStatus::Running)
            .expect("Preparing -> Running");
    }
    if !matches!(status, AgentRunStatus::Preparing | AgentRunStatus::Running) {
        plan.transition_agent_run_to(status)
            .expect("Running -> the status under test");
    }
    project.attach_agent_launch_plan(plan, terminal)
}

/// RFC-022 PR-022-D: mirrors `project::tests::collections::terminal_session_limit_is_enforced_with_a_typed_refusal`
/// -- the review gate's own required pattern, applied to `agent_run_limit`
/// (previously declared on `ProjectResourceLimits` but read by nothing).
/// Enforced in `attach_agent_launch_plan` itself, not by a caller that
/// could forget to check -- the same reasoning `terminal_session_limit`
/// already established, restated here because this is the first slice
/// where a user action can spawn a real, transcript-capturing, audited
/// process (response 217): whatever limit is enforced is the only thing
/// between a held-down keybinding and unbounded adapter processes.
#[test]
fn agent_run_limit_is_enforced_with_a_typed_refusal() {
    let root = test_root("agent-run-limit-root");
    let bin = test_root("agent-run-limit-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = project_with_an_agent_run_limit_of_one(&root);
    let profile = built_in_profile(&executable);

    attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running)
        .expect("the first agent run must be accepted, under the limit");

    let second_plan = launch_plan_for(&project, &profile);
    let second_terminal = terminal_from_plan(&second_plan);
    assert_eq!(
        project.attach_agent_launch_plan(second_plan, second_terminal),
        Err(ProjectAgentLaunchError::AgentRunLimitExceeded { limit: 1 })
    );
    assert_eq!(
        project.agent_runs().len(),
        1,
        "a refused agent run must not be added"
    );

    cleanup_root(root);
    cleanup_root(bin);
}

/// **The limit counts runs that are still active, which is what its refusal says** ("N running --
/// close one to start another"). `agent_runs` is never pruned in a session, so counting its
/// length counted every run since the project was opened, and closing one could not make room.
/// A second launch is allowed once the first run has ended -- `Completed`, `Failed` and
/// `Cancelled` each -- and a `ReviewReady` run does not count.
///
/// The ablation: put `self.agent_runs.len()` back in `attach_agent_launch_plan`, and every case
/// here fails at "allowed once ended".
#[test]
fn a_second_agent_run_is_allowed_once_the_first_has_ended_or_is_ready_for_review() {
    for ended in [
        AgentRunStatus::Completed,
        AgentRunStatus::Failed,
        AgentRunStatus::Cancelled,
        AgentRunStatus::ReviewReady,
    ] {
        let root = test_root("agent-run-limit-ended-root");
        let bin = test_root("agent-run-limit-ended-bin");
        let executable = executable_file(&bin, "ai-cli");
        let mut project = project_with_an_agent_run_limit_of_one(&root);
        let profile = built_in_profile(&executable);

        attach_a_run_in_status(&mut project, &profile, ended)
            .expect("the first run is under the limit");
        let second = attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running);

        assert!(
            second.is_ok(),
            "a second launch must be allowed once the first run is {ended:?}: {second:?}"
        );
        assert_eq!(project.agent_runs().len(), 2);

        cleanup_root(root);
        cleanup_root(bin);
    }
}

/// The other half of the rule: a run that has not ended does count, whichever active status it
/// is in -- `Preparing`, `Running` and `AwaitingApproval` are `agent_run_status_is_active`'s three.
#[test]
fn a_run_that_is_preparing_running_or_awaiting_approval_counts_against_the_limit() {
    for active in [
        AgentRunStatus::Preparing,
        AgentRunStatus::Running,
        AgentRunStatus::AwaitingApproval,
    ] {
        let root = test_root("agent-run-limit-active-root");
        let bin = test_root("agent-run-limit-active-bin");
        let executable = executable_file(&bin, "ai-cli");
        let mut project = project_with_an_agent_run_limit_of_one(&root);
        let profile = built_in_profile(&executable);

        attach_a_run_in_status(&mut project, &profile, active)
            .expect("the first run is under the limit");
        let second = attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running);

        assert!(
            matches!(
                second,
                Err(ProjectAgentLaunchError::AgentRunLimitExceeded { limit: 1 })
            ),
            "a {active:?} run must count against the limit: {second:?}"
        );

        cleanup_root(root);
        cleanup_root(bin);
    }
}

/// The ending a user actually causes: the run's process exits, the runtime reports it, and the
/// project applies the outcome. After that the limit has room again.
#[test]
fn a_run_ended_by_its_process_exit_makes_room_under_the_limit() {
    let root = test_root("agent-run-limit-exit-root");
    let bin = test_root("agent-run-limit-exit-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = project_with_an_agent_run_limit_of_one(&root);
    let profile = built_in_profile(&executable);

    let first = attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running)
        .expect("the first run is under the limit");
    let first_terminal = project.agent_runs()[0]
        .terminal_id
        .clone()
        .expect("an attached run has its terminal");
    assert!(matches!(
        attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running),
        Err(ProjectAgentLaunchError::AgentRunLimitExceeded { limit: 1 })
    ));

    // The fixture's terminal was never started; a process that exits was running.
    project
        .transition_terminal_status(&first_terminal, TerminalStatus::Running)
        .expect("Starting -> Running");
    project
        .apply_agent_terminal_outcome(
            &first,
            &first_terminal,
            &TerminationOutcome::Exited { exit_status: 0 },
        )
        .expect("the outcome applies to the run it belongs to");

    assert_eq!(project.agent_runs()[0].status, AgentRunStatus::Completed);
    attach_a_run_in_status(&mut project, &profile, AgentRunStatus::Running)
        .expect("room under the limit once the first run has ended");

    cleanup_root(root);
    cleanup_root(bin);
}

/// RFC-022 PR-022-D: the selected-run concept the review gate asks for
/// -- `ProjectOpenSurface::AgentRunDetail` carries no id of its own, so
/// something has to track "which run" a detail view would show. Set on
/// every successful attach, moving to whichever run was most recently
/// launched -- nothing else mutates it yet (a user explicitly selecting
/// a *different*, already-running run is the future detail view's
/// concern, not this slice's).
#[test]
fn attach_agent_launch_plan_selects_the_just_launched_run() {
    let root = test_root("agent-run-select-root");
    let bin = test_root("agent-run-select-bin");
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);

    assert_eq!(project.selected_agent_run(), None);

    let plan = launch_plan_for(&project, &profile);
    let terminal = terminal_from_plan(&plan);
    let agent_run_id = plan.agent_run().id.clone();
    let attached = project
        .attach_agent_launch_plan(plan, terminal)
        .expect("agent run should attach");

    assert_eq!(attached, agent_run_id);
    assert_eq!(project.selected_agent_run(), Some(&agent_run_id));

    let second_plan = launch_plan_for(&project, &profile);
    let second_terminal = terminal_from_plan(&second_plan);
    let second_id = second_plan.agent_run().id.clone();
    project
        .attach_agent_launch_plan(second_plan, second_terminal)
        .expect("a second agent run should attach");
    assert_eq!(
        project.selected_agent_run(),
        Some(&second_id),
        "the most recently launched run becomes selected"
    );

    cleanup_root(root);
    cleanup_root(bin);
}

/// RFC-022 PR-022-D (response 218): the profile's shape when a real
/// `HOME` is available -- prefers `$HOME/.local/bin` (the real install
/// location confirmed on the reference dev machine), then falls back to
/// the reviewed system directories, none of them `project_local` (this
/// profile is never satisfied by anything inside the project root).
#[test]
fn claude_code_profile_lookup_paths_prefer_home_local_bin_when_home_is_set() {
    let profile = AiCliProfile::claude_code_linux_from_env(Some("/home/example"));
    match &profile.executable {
        AiCliExecutable::PathLookup {
            command,
            lookup_paths,
            provenance,
        } => {
            assert_eq!(command, "claude");
            assert_eq!(*provenance, AiCliExecutableProvenance::UserGlobal);
            assert_eq!(
                lookup_paths
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect::<Vec<_>>(),
                vec![
                    PathBuf::from("/home/example/.local/bin"),
                    PathBuf::from("/usr/local/bin"),
                    PathBuf::from("/usr/bin"),
                ]
            );
            assert!(
                lookup_paths.iter().all(|entry| !entry.project_local),
                "none of these paths are inside any project"
            );
        }
        other => panic!("expected a PathLookup executable, got {other:?}"),
    }
    assert_eq!(
        profile.compatibility_level,
        AgentCompatibilityLevel::Supervised
    );
    // RFC-023 PR-023-F response 281: BuiltIn, not UserGlobal -- this
    // profile is compiled into the binary, not read from a file.
    // UserGlobal is reserved for what config::to_ai_cli_profile actually
    // produces (proven the other direction by
    // to_ai_cli_profile_sets_user_global_source,
    // crates/tekstide-core/src/config/tests/profile.rs); asserting both
    // here is the point, since a regression collapsing the distinction
    // back to one value would otherwise be silent -- the two sources are
    // behaviourally interchangeable everywhere `AgentRunLaunchValidator`
    // reads `profile.source` today.
    assert_eq!(profile.source, AiCliProfileSource::BuiltIn);
    assert!(
        matches!(
            profile.workspace_discovery_policy,
            AiCliWorkspaceDiscoveryPolicy::MayDiscoverWorkspaceFiles { .. }
        ),
        "Claude Code genuinely reads workspace files -- disclosing anything less would be \
         the dishonest disclosure this project's dialogs are built to avoid"
    );
}

/// The `HOME`-unavailable branch: falls back to the reviewed system
/// directories only, never silently substituting something else.
#[test]
fn claude_code_profile_falls_back_to_system_paths_only_without_home() {
    let profile = AiCliProfile::claude_code_linux_from_env(None::<&str>);
    match &profile.executable {
        AiCliExecutable::PathLookup { lookup_paths, .. } => {
            assert_eq!(
                lookup_paths
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect::<Vec<_>>(),
                vec![PathBuf::from("/usr/local/bin"), PathBuf::from("/usr/bin")]
            );
        }
        other => panic!("expected a PathLookup executable, got {other:?}"),
    }
}

/// RFC-028 D8: the macOS arm gains exactly one extra entry over its Linux
/// sibling, in Apple Silicon Homebrew's own install location, ahead of the
/// two directories shared with Linux -- a GUI-launched macOS app does not
/// inherit the user's interactive shell `PATH`, so without this a bare
/// `claude` command fails to resolve for the common Homebrew-installed
/// case, not an edge one.
#[test]
fn claude_code_macos_profile_lookup_paths_add_homebrew_ahead_of_the_shared_directories() {
    let profile = AiCliProfile::claude_code_macos_from_env(Some("/Users/example"));
    match &profile.executable {
        AiCliExecutable::PathLookup { lookup_paths, .. } => {
            assert_eq!(
                lookup_paths
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect::<Vec<_>>(),
                vec![
                    PathBuf::from("/Users/example/.local/bin"),
                    PathBuf::from("/opt/homebrew/bin"),
                    PathBuf::from("/usr/local/bin"),
                    PathBuf::from("/usr/bin"),
                ]
            );
            assert!(
                lookup_paths.iter().all(|entry| !entry.project_local),
                "none of these paths are inside any project"
            );
        }
        other => panic!("expected a PathLookup executable, got {other:?}"),
    }
}

/// The `HOME`-unavailable branch on macOS: still falls back to Homebrew
/// plus the two directories shared with Linux, never silently dropping
/// Homebrew because `$HOME` was unset.
#[test]
fn claude_code_macos_profile_falls_back_to_homebrew_and_system_paths_without_home() {
    let profile = AiCliProfile::claude_code_macos_from_env(None::<&str>);
    match &profile.executable {
        AiCliExecutable::PathLookup { lookup_paths, .. } => {
            assert_eq!(
                lookup_paths
                    .iter()
                    .map(|entry| entry.path.clone())
                    .collect::<Vec<_>>(),
                vec![
                    PathBuf::from("/opt/homebrew/bin"),
                    PathBuf::from("/usr/local/bin"),
                    PathBuf::from("/usr/bin"),
                ]
            );
        }
        other => panic!("expected a PathLookup executable, got {other:?}"),
    }
}

/// RFC-022 PR-022-D: `launch_agent_run_with_runtime`'s real-profile
/// proof -- validates and launches a `claude_code_linux_from_env` profile for
/// real, through the exact same de-gated, now-`pub` entry point the GUI
/// crate's production `Ctrl+Alt+A` path calls. Deliberately does **not**
/// invoke the real, live Claude Code CLI: it points the profile at a
/// stand-in script under a fake `$HOME/.local/bin/claude`, the same
/// "real spawn machinery, controlled test artifact" shape every other
/// real-process test in this file already uses (`built_in_profile` +
/// `executable_file`) -- the real product requires interactive auth and
/// makes real network calls, and spawning it from an automated test
/// would be unbounded and unsafe, not merely slow.
///
/// Requires a **trusted** project: `claude_code_linux_from_env`'s honest
/// `MayDiscoverWorkspaceFiles` policy is correctly refused in the
/// default `Restricted` project (proven separately in
/// `restricted_mode_blocks_workspace_local_automation_paths`-adjacent
/// coverage; `security::tests` already proves `WorkspaceDiscoveryBlocked`
/// fires under `Restricted`) -- this test's job is to prove the other
/// side: that a genuinely trusted, genuinely resolvable launch actually
/// works end to end, not merely validates.
#[test]
fn a_trusted_project_launches_a_real_claude_code_profile_through_the_production_spawn_path() {
    let root = test_root("agent-claude-code-root");
    let home = test_root("agent-claude-code-home");
    let state_root = test_root("agent-claude-code-state");
    executable_file(&home.join(".local/bin"), "claude");

    let mut project = restricted_project(ProjectId::for_test(1), &root);
    project.grant_trust("test: workspace discovery requires a trusted project");

    let profile = AiCliProfile::claude_code_linux_from_env(Some(&home));
    let request = AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "test session")
        .with_local_bounded_transcript(state_root.clone());
    let validation = AgentRunLaunchValidator
        .validate(&project, &profile, &request)
        .expect("a trusted project with a real, resolvable executable should validate");
    assert_eq!(
        validation.compatibility_level(),
        AgentCompatibilityLevel::Supervised
    );

    let plan = AgentRunLaunchPlan::from_validation(validation, "Claude Code")
        .expect("validated launch should produce a launch plan");

    let mut runtime = TerminalRuntime::new();
    let (agent_run_id, _events, _endpoint) = project
        .launch_agent_run_with_runtime(plan, &mut runtime)
        .expect("the de-gated production entry point should launch for real");

    assert_eq!(project.agent_runs().len(), 1);
    assert_eq!(project.selected_agent_run(), Some(&agent_run_id));
    let run = &project.agent_runs()[0];
    assert_eq!(run.id, agent_run_id);
    assert_eq!(run.status, AgentRunStatus::Running);
    assert!(
        run.terminal_id.is_some(),
        "a runtime-launched AgentRun must have a real terminal id"
    );

    cleanup_root(root);
    cleanup_root(home);
    cleanup_root(state_root);
}

fn built_in_profile(executable: &Path) -> AiCliProfile {
    let mut profile = AiCliProfile::new(
        "builtin-ai",
        "Built-in AI",
        AiCliProfileSource::BuiltIn,
        AiCliExecutable::Absolute {
            path: executable.to_path_buf(),
            provenance: AiCliExecutableProvenance::SystemPathReviewed,
        },
        AgentCompatibilityLevel::Supervised,
    );
    profile.workspace_discovery_policy = AiCliWorkspaceDiscoveryPolicy::DisabledByLaunch {
        evidence: "CLI started with reviewed flag that disables project config discovery"
            .to_owned(),
    };
    profile
}

fn launch_plan_for(project: &ProjectSession, profile: &AiCliProfile) -> AgentRunLaunchPlan {
    let request = request_for(project, profile);
    let validation = AgentRunLaunchValidator
        .validate(project, profile, &request)
        .expect("profile should validate before launch plan creation");
    AgentRunLaunchPlan::from_validation(validation, "Built-in AI")
        .expect("validated launch should produce a launch plan")
}

fn terminal_from_plan(plan: &AgentRunLaunchPlan) -> TerminalSession {
    let intent = plan.terminal_launch_intent();
    TerminalSession::new(
        intent.project_id().clone(),
        crate::runtime::terminal::terminal_kind_from_compatibility(intent.compatibility_level()),
        intent.title().to_owned(),
        intent.cwd().to_path_buf(),
        intent.command_line_summary().to_owned(),
    )
}

fn assert_active_file_blocked(
    error: ProjectAgentRuntimeLaunchError,
    expected_reason: ProjectActiveFileLaunchBlockReason,
) {
    match error {
        ProjectAgentRuntimeLaunchError::ActiveFile(ProjectAgentActiveFileLaunchError::Blocked(
            assessment,
        )) => {
            assert_eq!(
                assessment.decision,
                crate::project::ProjectActiveFileLaunchDecision::Blocked(expected_reason)
            );
            assert!(assessment.active_path_hint.is_some());
            assert!(assessment.state.is_some());
        }
        other => panic!("expected active-file launch block, got {other:?}"),
    }
}

fn project_with_running_agent_for_outcome(
    name: &str,
) -> (ProjectSession, AgentRunId, TerminalId, PathBuf, PathBuf) {
    let root = test_root(&format!("{name}-root"));
    let bin = test_root(&format!("{name}-bin"));
    let executable = executable_file(&bin, "ai-cli");
    let mut project = trusted_project(ProjectId::for_test(1), &root);
    let profile = built_in_profile(&executable);
    let mut plan = launch_plan_for(&project, &profile);
    plan.transition_agent_run_to(AgentRunStatus::Preparing)
        .unwrap();
    plan.transition_agent_run_to(AgentRunStatus::Running)
        .unwrap();
    let agent_run_id = plan.agent_run().id.clone();
    let mut terminal = terminal_from_plan(&plan);
    terminal.transition_to(TerminalStatus::Running).unwrap();
    let terminal_id = terminal.id.clone();

    project
        .attach_agent_launch_plan(plan, terminal)
        .expect("running model AgentRun should attach");

    (project, agent_run_id, terminal_id, root, bin)
}

fn request_for(project: &ProjectSession, profile: &AiCliProfile) -> AgentRunLaunchRequest {
    AgentRunLaunchRequest::new(project.id().clone(), &profile.id, "prompt")
}

/// RFC-081 work order, 741: **no agent run starts in a project that is not
/// trusted.** A test whose subject is what happens once a launch is allowed
/// starts from a project that has been granted trust; a test whose subject is
/// a refusal keeps [`restricted_project`].
fn trusted_project(project_id: ProjectId, root: &Path) -> ProjectSession {
    let mut project = restricted_project(project_id, root);
    project.grant_trust("test: an agent run needs a trusted project");
    project
}

fn restricted_project(project_id: ProjectId, root: &Path) -> ProjectSession {
    ProjectSession::new(
        project_id,
        ValidProjectRoot::for_test("Project", root, root),
    )
}

fn executable_file(root: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(root).expect("test executable directory should exist");
    let executable = root.join(name);
    std::fs::write(&executable, "#!/bin/sh\n").expect("test executable should be written");
    let mut permissions = std::fs::metadata(&executable)
        .expect("test executable metadata should be readable")
        .permissions();
    permissions.set_mode(0o700);
    std::fs::set_permissions(&executable, permissions)
        .expect("test executable permissions should be set");
    executable
}

fn non_executable_file(root: &Path, name: &str) -> PathBuf {
    std::fs::create_dir_all(root).expect("test directory should exist");
    let file = root.join(name);
    std::fs::write(&file, "#!/bin/sh\n").expect("test file should be written");
    let mut permissions = std::fs::metadata(&file)
        .expect("test file metadata should be readable")
        .permissions();
    permissions.set_mode(0o644);
    std::fs::set_permissions(&file, permissions).expect("test file permissions should be set");
    file
}

fn test_root(name: &str) -> PathBuf {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    let root = std::env::temp_dir().join(format!("tekstide-{name}-{}-{nonce}", std::process::id()));
    std::fs::create_dir_all(&root).expect("test root should be created");
    // Review 617/618: same SymlinkAmbiguous class as watch_test_root() --
    // $TMPDIR is reached through a symlink on macOS.
    std::fs::canonicalize(&root).unwrap_or(root)
}

fn cleanup_root(root: PathBuf) {
    let _ = std::fs::remove_dir_all(root);
}

/// One shared rule now, not six independently-maintained copies --
/// `test_support::spawned_helper_binary_path` (review's own helper-
/// binary-path brief).
fn reference_adapter_binary_path() -> PathBuf {
    crate::test_support::spawned_helper_binary_path("reference_adapter")
}

/// A real, sqlite-backed `AuditStore` -- duplicated from
/// `approval::tests::coordinator`'s own `TestAudit` (private to a sibling
/// module tree), same reasoning as `reference_adapter_binary_path` above.
struct RoundTripAudit {
    store: crate::audit::AuditStore,
    health: crate::audit::AuditHealth,
}

impl RoundTripAudit {
    fn new(name: &str) -> Self {
        let state_root =
            std::env::temp_dir().join(format!("ta-audit-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&state_root).expect("create temp audit state root");
        crate::test_support::remove_when_this_test_ends(state_root.clone());
        let state_root = state_root
            .canonicalize()
            .expect("canonicalize temp audit state root");
        let storage_path = crate::audit::AuditPathResolver
            .resolve(crate::audit::AuditPathRequest::new(state_root, Vec::new()))
            .expect("resolve audit storage path");
        let store = crate::audit::AuditStore::open(storage_path).expect("open a real audit store");
        Self {
            store,
            health: crate::audit::AuditHealth::default(),
        }
    }

    fn coordinator(&mut self) -> crate::audit::AuditCoordinator<'_> {
        crate::audit::AuditCoordinator::new(&mut self.store, &mut self.health)
    }
}

fn read_until_contains(
    runtime: &mut TerminalRuntime,
    handle: &TerminalRuntimeHandle,
    marker: &[u8],
) -> Vec<u8> {
    let mut output = Vec::new();
    for _ in 0..80 {
        let (chunk, _) = runtime
            .read_available_bounded_for(handle, Duration::from_millis(50), 16 * 1024)
            .expect("PTY output read should succeed");
        output.extend_from_slice(&chunk);
        if contains_subsequence(&output, marker) {
            break;
        }
    }
    output
}

fn contains_subsequence(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}
