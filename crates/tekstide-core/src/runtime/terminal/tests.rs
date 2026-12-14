use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use std::os::unix::fs::PermissionsExt;

use crate::domain::{TerminalId, TerminalKind, TerminalStatus};
use crate::project::root::ValidProjectRoot;
use crate::project::{ProjectId, ProjectSession};

use super::*;

#[test]
fn plain_shell_launch_spec_is_project_owned_and_plain() {
    let project_id = ProjectId::for_test(1);
    let spec = TerminalLaunchSpec::plain_shell(
        project_id.clone(),
        "Shell",
        "/workspace/project",
        "/bin/sh",
    );

    assert_eq!(spec.project_id, project_id);
    assert_eq!(spec.kind, TerminalKind::Plain);
    assert_eq!(spec.cwd, PathBuf::from("/workspace/project"));
    assert_eq!(spec.shell, PathBuf::from("/bin/sh"));
    assert_eq!(spec.environment_policy, TerminalEnvironmentPolicy::Minimal);
    assert_eq!(spec.dimensions, TerminalDimensions { rows: 24, cols: 80 });
}

#[test]
fn runtime_handle_carries_identity_without_process_handles() {
    let terminal_id = TerminalId::for_test(1);
    let project_id = ProjectId::for_test(2);
    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project_id.clone());

    assert_eq!(handle.terminal_id, terminal_id);
    assert_eq!(handle.project_id, project_id);
}

#[test]
fn output_summary_records_truncation_from_dropped_bytes() {
    assert_eq!(
        TerminalOutputSummary::new(1024, 0),
        TerminalOutputSummary {
            buffered_bytes: 1024,
            dropped_bytes: 0,
            truncated: false,
        }
    );
    assert_eq!(
        TerminalOutputSummary::new(1024, 256),
        TerminalOutputSummary {
            buffered_bytes: 1024,
            dropped_bytes: 256,
            truncated: true,
        }
    );
}

#[test]
fn bounded_runtime_summary_truncates_long_text() {
    let summary = BoundedRuntimeSummary::new("x".repeat(BoundedRuntimeSummary::MAX_CHARS + 1));

    assert_eq!(
        summary.as_str().chars().count(),
        BoundedRuntimeSummary::MAX_CHARS
    );
    assert!(summary.was_truncated());
}

#[test]
fn termination_request_bounds_reason_text() {
    let request = TerminationRequest::user_requested(
        "user requested terminal close with a bounded human-readable reason",
    );

    assert_eq!(request.source, TerminationRequestSource::User);
    assert!(!request.reason.was_truncated());
}

#[test]
fn linux_runtime_rejects_cross_project_launch() {
    let root = test_root("cross-project-launch");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(ProjectId::for_test(2), "Shell", &root, "/bin/sh");

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, spec)
        .expect_err("cross-project terminal launch must be rejected");

    assert_eq!(error, TerminalLaunchError::CrossProject);
    cleanup_root(root);
}

#[test]
fn linux_runtime_rejects_raw_managed_launch_without_agent_authority() {
    let root = test_root("raw-managed-launch");
    let project = project_session(ProjectId::for_test(1), &root);
    let mut spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    spec.kind = TerminalKind::Managed;

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, spec)
        .expect_err("raw terminal launch must not mint Managed AgentRun label");

    assert_eq!(error, TerminalLaunchError::UnsupportedTerminalKind);
    cleanup_root(root);
}

#[test]
fn linux_runtime_rejects_cwd_escape() {
    let root = test_root("cwd-escape-project");
    let outside = test_root("cwd-escape-outside");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &outside, "/bin/sh");

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, spec)
        .expect_err("cwd outside project root must be rejected");

    assert!(matches!(
        error,
        TerminalLaunchError::CwdEscapesProjectRoot { .. }
    ));
    cleanup_root(root);
    cleanup_root(outside);
}

#[test]
fn linux_runtime_rejects_non_executable_shell_before_spawn() {
    let root = test_root("non-executable-shell");
    let shell = root.join("fake-sh");
    std::fs::write(&shell, "#!/bin/sh\n").expect("fake shell should be created");
    let mut permissions = std::fs::metadata(&shell)
        .expect("fake shell metadata should be readable")
        .permissions();
    permissions.set_mode(0o600);
    std::fs::set_permissions(&shell, permissions).expect("fake shell should be non-executable");

    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, &shell);

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, spec)
        .expect_err("non-executable shell path must be rejected");

    assert!(matches!(
        error,
        TerminalLaunchError::ShellUnavailable { .. }
    ));
    cleanup_root(root);
}

/// RFC-028 D5, review 594: the regression review 593's follow-up found
/// and fixed. The shell here passes every pre-check above (exists,
/// executable bit set) and only fails once `exec` actually runs,
/// against an interpreter named in its own `#!` line that does not
/// exist -- `ENOENT`, not `ENOEXEC`. That distinction matters: a
/// shebang-less file fails with `ENOEXEC`, which glibc's own `execvp`
/// silently retries via `/bin/sh -c`, running the file as a script and
/// masking this exact defect regardless of which `pre_exec` close-loop
/// body is used (an earlier probe built against that case produced no
/// usable evidence either way, for exactly this reason). `ENOENT` is
/// not retried, so this is the one shape that actually exercises
/// `spawn_pty_child`'s own `pre_exec` closure racing `Command::spawn`'s
/// internal errno pipe -- see that closure's own comment for the full
/// mechanism. **Must report failure, not `Ok` followed by a dead
/// child with no diagnostic attached.**
#[test]
fn launching_a_shell_with_a_nonexistent_interpreter_reports_failure_not_a_dead_child() {
    let root = test_root("nonexistent-interpreter-shell");
    let shell = root.join("shell-with-missing-interpreter");
    std::fs::write(
        &shell,
        "#!/definitely/not/a/real/interpreter/tekstide-probe\n",
    )
    .expect("fake shell should be created");
    let mut permissions = std::fs::metadata(&shell)
        .expect("fake shell metadata should be readable")
        .permissions();
    permissions.set_mode(0o700);
    std::fs::set_permissions(&shell, permissions).expect("fake shell should be marked executable");

    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, &shell);

    let error = TerminalRuntime::new()
        .launch_project_shell(&project, spec)
        .expect_err(
            "a shell whose interpreter does not exist must be reported as a launch failure, not \
             as a successful launch of a child that is about to die with no diagnostic",
        );

    assert!(matches!(error, TerminalLaunchError::SpawnFailed { .. }));
    cleanup_root(root);
}

#[test]
fn linux_runtime_launches_project_shell_and_reads_marker() {
    let root = test_root("launch-shell");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, events) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());

    assert_eq!(terminal.project_id, project.id().clone());
    assert_eq!(terminal.kind, TerminalKind::Plain);
    assert_eq!(terminal.status(), TerminalStatus::Running);
    assert_eq!(
        events,
        vec![
            TerminalRuntimeEvent::LaunchAccepted {
                handle: handle.clone(),
            },
            TerminalRuntimeEvent::ProcessStarted {
                handle: handle.clone(),
            },
        ]
    );

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"printf 'tekstide-runtime-ok\\n'\nexit\n")
        .expect("marker command should write to PTY");
    let output = read_until_contains(&mut runtime, &handle, b"tekstide-runtime-ok");
    assert!(
        contains_subsequence(&output, b"tekstide-runtime-ok"),
        "PTY output should contain marker; captured: {}",
        String::from_utf8_lossy(&output)
    );

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("shell wait should not fail");
    assert_eq!(outcome, Some(TerminationOutcome::Exited { exit_status: 0 }));
    cleanup_root(root);
}

#[test]
fn linux_runtime_rejects_cross_project_input_handle() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("cross-project-input");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let cross_project_handle =
        TerminalRuntimeHandle::new(terminal.id.clone(), ProjectId::for_test(2));

    let error = runtime
        .write_input(&cross_project_handle, b"printf 'must-not-write\\n'\n")
        .expect_err("cross-project input handle must be rejected");

    assert_eq!(
        error,
        TerminalRuntimeError::CrossProjectHandle {
            terminal_id: terminal.id.clone(),
        }
    );

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit\n")
        .expect("cleanup exit should write to PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("shell wait should not fail");
    assert_eq!(outcome, Some(TerminationOutcome::Exited { exit_status: 0 }));
    cleanup_root(root);
}

#[test]
fn linux_runtime_reads_output_through_bounded_buffer() {
    let root = test_root("bounded-output");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);

    runtime
        .write_input(
            &handle,
            b"i=0; while [ \"$i\" -lt 200 ]; do printf 'tekstide-output-%03d-abcdefghijklmnopqrstuvwxyz\\n' \"$i\"; i=$((i + 1)); done\nexit\n",
        )
        .expect("output flood command should write to PTY");
    let (output, event) = runtime
        .read_available_bounded_for(&handle, Duration::from_secs(2), 256)
        .expect("bounded PTY read should succeed");

    assert_eq!(output.len(), 256);
    // Review 624: the echo of the command's own unexpanded `printf`
    // format string carries the literal text `%03d`, which satisfies a
    // bare length assertion whether or not the shell ever ran it --
    // exactly the debt review 622 named. Only a running shell expands
    // `"$i"` and produces the real first line.
    assert!(
        contains_subsequence(&output, b"tekstide-output-000-"),
        "flood output should contain the real, expanded first line, not just enough echoed \
         bytes to fill the buffer; captured: {}",
        String::from_utf8_lossy(&output)
    );
    assert!(matches!(
        event,
        TerminalRuntimeEvent::OutputBuffered {
            summary:
                TerminalOutputSummary {
                    buffered_bytes: 256,
                    dropped_bytes,
                    truncated: true,
                },
            ..
        } if dropped_bytes > 0
    ));

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("shell wait should not fail");
    assert_eq!(outcome, Some(TerminationOutcome::Exited { exit_status: 0 }));
    cleanup_root(root);
}

#[test]
fn linux_runtime_routes_resize_to_project_terminal() {
    let root = test_root("resize-terminal");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let dimensions = TerminalDimensions {
        rows: 40,
        cols: 100,
    };

    let event = runtime
        .resize(&handle, dimensions)
        .expect("PTY resize should be routed");
    assert_eq!(
        event,
        TerminalRuntimeEvent::Resized {
            handle: handle.clone(),
            dimensions,
        }
    );

    runtime
        .write_input(&handle, b"stty size\nexit\n")
        .expect("stty command should write to PTY");
    let output = read_until_contains(&mut runtime, &handle, b"40 100");
    assert!(
        contains_subsequence(&output, b"40 100"),
        "PTY output should contain resized dimensions; captured: {}",
        String::from_utf8_lossy(&output)
    );

    let outcome = runtime
        .wait_for_exit(&handle, Duration::from_secs(5))
        .expect("shell wait should not fail");
    assert_eq!(outcome, Some(TerminationOutcome::Exited { exit_status: 0 }));
    cleanup_root(root);
}

/// Review 579: `request_terminate` closes the PTY master (line 86) before
/// sending `SIGHUP` (line 93) -- and this test's own child is `/bin/cat`,
/// not a shell. `cat`'s blocking read on the slave can return EOF (the
/// master closed cleanly, `cat` exits 0) or `EIO` (the master closed
/// mid-read, `cat` reports exit 1) *before* the `SIGHUP` a few lines
/// later ever arrives -- the two `TerminationOutcome::Exited` values this
/// row's flake has shown are exactly those two cases, not a timing
/// coincidence. `request_terminate`'s own doc comment (D3) already states
/// the contract this test used to violate: outcomes are reported
/// "as `waitpid` reports... never inferred from which signal was sent or
/// which `TerminationOutcome` the session leader itself produced." Pinning
/// one specific `TerminationOutcome` asserted exactly that inference.
/// What the contract actually promises -- a `SIGHUP` sent, and the session
/// re-confirmed empty by real enumeration -- is still asserted above,
/// unconditionally; only the session leader's own, genuinely racy exit
/// shape is now accepted in any of its real forms.
#[test]
fn linux_runtime_terminates_session_leader_with_sighup() {
    let root = test_root("terminate-sighup");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Cat", &root, "/bin/cat");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain terminal process launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("terminate process group smoke"),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request.clone(),
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");

    assert_eq!(
        events.first(),
        Some(&TerminalRuntimeEvent::TerminationRequested {
            handle: handle.clone(),
            request,
        })
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::TerminationSignalSent {
            handle: handle.clone(),
            signal: TerminationSignal::Sighup,
        })
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty by a real re-enumeration, not merely inferred: \
         {events:?}"
    );
    match events.last() {
        Some(TerminalRuntimeEvent::Terminated {
            handle: event_handle,
            outcome,
        }) if *event_handle == handle => {
            assert!(
                matches!(
                    outcome,
                    TerminationOutcome::TerminatedBySignal {
                        signal: TerminationSignal::Sighup
                    } | TerminationOutcome::Exited { exit_status: 0 }
                        | TerminationOutcome::Exited { exit_status: 1 }
                ),
                "the session leader's own exit shape is genuinely racy (D3: reported as \
                 `waitpid` sees it, never inferred) -- `SIGHUP` winning, `cat` seeing EOF on the \
                 closed master (exit 0), or `cat` seeing EIO (exit 1) are all the contract \
                 promises; got {outcome:?}"
            );
        }
        other => panic!("expected a final Terminated event for this handle, got {other:?}"),
    }

    let error = runtime
        .write_input(&handle, b"printf 'after-close\\n'\n")
        .expect_err("terminated runtime session must be removed");
    assert_eq!(
        error,
        TerminalRuntimeError::UnknownTerminal {
            terminal_id: terminal.id,
        }
    );
    cleanup_root(root);
}

#[test]
fn linux_runtime_rejects_cross_project_termination_handle() {
    // Review 626: armed, under investigation for review 625's finding.
    let _pty_probe_guard = arm_pty_responsiveness_probe_for_test();
    let root = test_root("cross-project-terminate");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let cross_project_handle =
        TerminalRuntimeHandle::new(terminal.id.clone(), ProjectId::for_test(2));
    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("cross-project terminate smoke"),
    };

    let error = runtime
        .request_terminate(
            &cross_project_handle,
            request,
            Duration::from_millis(100),
            Duration::from_millis(100),
        )
        .expect_err("cross-project termination handle must be rejected");

    assert_eq!(
        error,
        TerminalRuntimeError::CrossProjectHandle {
            terminal_id: terminal.id.clone(),
        }
    );

    wait_for_shell_ready(&mut runtime, &handle);
    runtime
        .write_input(&handle, b"exit\n")
        .expect("cleanup exit should write to PTY");
    let outcome = wait_for_exit_draining(&mut runtime, &handle, Duration::from_secs(5))
        .expect("shell wait should not fail");
    assert_eq!(outcome, Some(TerminationOutcome::Exited { exit_status: 0 }));
    cleanup_root(root);
}

/// A plain foreground child (a bare `sleep 30`, no trap) turned out not
/// to exercise this path at all under the new sequence: a session
/// leader blocked in a foreground `wait()` still receives and acts on
/// `SIGHUP` immediately (confirmed directly -- an earlier version of
/// this test using a bare foreground `sleep` found the whole session
/// already confirmed empty after step 1 alone, `TerminatedBySignal
/// { signal: Sighup }`, no timeout, no escalation). A job has to
/// deliberately ignore `SIGHUP` (`trap '' HUP`) the same way the
/// overclaim test's own descendant ignores `SIGTERM` -- to survive the
/// shell's own hangup and force the real escalation to `SIGKILL`.
#[test]
fn linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup() {
    let root = test_root("terminate-sigkill-fallback");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());

    runtime
        .write_input(
            &handle,
            b"(trap '' HUP; printf 'hup-ignoring-job-started subshell-pid=%s\\n' \"$$\"; \
              sleep 30) &\n",
        )
        .expect("hup-ignoring background command should write to PTY");
    let output = read_until_contains(&mut runtime, &handle, b"hup-ignoring-job-started");
    assert!(
        contains_subsequence(&output, b"hup-ignoring-job-started"),
        "PTY output should contain the background-job marker; captured: {}",
        String::from_utf8_lossy(&output)
    );
    // Review 657's own trap-survival probe, not an assertion: the marker
    // above proves the subshell ran and `trap '' HUP` executed, but not
    // that the trap still governed the process that actually received
    // `SIGHUP` later. Printed so a future failure has the subshell's own
    // pid to correlate against whatever else is captured at the time,
    // instead of only the fact that it failed.
    //
    // **Correction, same push: a `$!` companion read was here and is
    // removed, not merely left out.** It broke this exact test on the
    // real macOS runner (`41591213561`) with `sh: !": event not found` --
    // macOS's `/bin/sh` is an interactive bash (RFC-028's own established
    // platform fact), and bash's history expansion fires on a literal `!`
    // even inside double quotes, before parameter expansion ever sees
    // `$!`. Found on this push's own CI run, not predicted -- two local
    // Linux (`dash`) runs never hit it, because `dash` has no history
    // expansion to trigger, which is exactly why this did not show up
    // here before it reached the one platform that actually has the
    // behavior this test is about.
    eprintln!(
        "[trap-survival-probe] subshell-pid ($$), compare on a failing run: {}",
        String::from_utf8_lossy(&output)
    );

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("force sigkill fallback against a sighup-ignoring job"),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request,
            Duration::from_millis(100),
            Duration::from_secs(2),
        )
        .expect("termination request should complete with fallback");

    assert!(
        events.contains(&TerminalRuntimeEvent::TerminationSignalSent {
            handle: handle.clone(),
            signal: TerminationSignal::Sighup,
        })
    );
    assert!(events.contains(&TerminalRuntimeEvent::TerminationTimedOut {
        handle: handle.clone(),
        after_signal: TerminationSignal::Sighup,
    }));
    assert!(
        events.contains(&TerminalRuntimeEvent::TerminationSignalSent {
            handle: handle.clone(),
            signal: TerminationSignal::Sigkill,
        })
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty by a real re-enumeration: {events:?}"
    );
    assert_eq!(
        events.last(),
        Some(&TerminalRuntimeEvent::Terminated {
            handle,
            outcome: TerminationOutcome::KilledAfterTimeout {
                initial_signal: TerminationSignal::Sighup,
                fallback_signal: TerminationSignal::Sigkill,
            },
        })
    );
    cleanup_root(root);
}

/// RFC-043's own required claim, checked the way its own README insists
/// on: "an OS-level check, not an inference from the dialog." Whatever
/// `request_terminate`'s returned events say, `kill(pid, 0)` on the
/// backgrounded job's own real pid is the thing this test actually
/// trusts.
///
/// This test's own history is worth keeping: it used to be named
/// `..._does_not_overclaim_when_child_outlives_direct_shell_after_sigterm`,
/// with a descendant that trapped `SIGTERM` specifically to survive the
/// old (process-group-only) termination path and demonstrate that path
/// lying about success. Under RFC-043's new sequence that exact
/// scenario no longer survives at all: a `SIGTERM`-trapping job does not
/// trap `SIGHUP`, so the shell's own job-control hangup (step 1) reaps
/// it before `SIGKILL` is ever needed -- confirmed directly, not assumed
/// (`confirmed: true`, `TerminatedBySignal { signal: Sighup }`, no
/// escalation at all). That is not a broken test; it is the fix working
/// on the exact case that used to demonstrate the defect. Replaced with
/// this plainer scenario -- an ordinary backgrounded job, no traps --
/// since the interesting question after this RFC is no longer "does the
/// report lie," it's "is the job actually gone," which is what RFC-043's
/// own acceptance claim asks for directly.
///
/// **A plain, non-trapping job proves less than this test's own name
/// claims**: its dying after a real close is consistent with containment
/// working *or* with the shell's own possible `SIGHUP` propagation to
/// its jobs having done the killing instead (see
/// `spawn_hup_immune_background_job`'s own doc comment). Ablation pieces
/// 1 and 2 (`a_live_hup_immune_backgrounded_job_is_reported_as_a_session_
/// member`, `a_real_close_kills_a_live_hup_immune_backgrounded_job`) are
/// the stronger property, with that confound removed by signal semantics
/// rather than ruled out by assumption. This test still earns its place
/// as the ordinary case -- not rewritten, since an untrapped job is a
/// real scenario too, just not the one that isolates containment alone.
#[test]
fn a_real_backgrounded_job_is_dead_after_a_real_close() {
    let root = CleanupOnDrop(test_root("terminate-real-backgrounded-job"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    // Captured before the close, not derived from `background_pid` after
    // it -- review 634's own measurement needs the real session id even
    // if the backgrounded job's own `getsid` became unanswerable by the
    // time the diagnostic runs.
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    runtime
        .write_input(&handle, b"sleep 300 & echo BGPID=$!\n")
        .expect("backgrounded sleep command should write to PTY");
    let background_pid =
        read_until_parsed(&mut runtime, &handle, parse_bgpid).unwrap_or_else(|output| {
            panic!(
                "real backgrounded job's own pid should be parseable from PTY output; \
                 captured: {}",
                String::from_utf8_lossy(&output)
            )
        });
    // Review 639 patched this precondition directly against the
    // zombie-reads-alive defect; review 640 fixed it in `process_is_alive`
    // itself instead, so this site needs nothing extra of its own now.
    assert!(
        crate::runtime::terminal::process_is_alive(background_pid),
        "test precondition: the real backgrounded job must be alive before the close"
    );
    // Review 635's own required control: fired here, against a pid known
    // alive and known in the session, before trusting the same call's
    // negative answer in the failure branch below. `FOUND` is the
    // expected answer; anything else indicts the instrument rather than
    // the hypothesis under test.
    super::launch::report_session_members_via_kern_proc_session(
        "control, pre-close",
        session_id,
        background_pid as libc::pid_t,
    );

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("real backgrounded job smoke"),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request,
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");

    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty by a real re-enumeration: {events:?}"
    );
    // Review 637's own required correction: fired in *both* branches, not
    // only the failing one. This test is intermittent -- it has failed
    // suite-wide and passed on an isolated re-run seconds later -- so a
    // failure-branch-only diagnostic never produces the passing-run
    // control ("no record") that makes a `SZOMB` reading on a failing run
    // trustworthy rather than merely assumed.
    super::launch::report_pid_p_stat_via_sysctl(background_pid as libc::pid_t, session_id);
    // Review 638 corrected this assertion directly, against the defect
    // `kill(pid, 0)` alone has -- it succeeds against an unreaped zombie
    // too (proved deterministically, no runner needed, in
    // `test_support::tests::kill_signal_zero_succeeds_against_an_unreaped_zombie`).
    // Review 640 moved that correction into `process_is_alive` itself, so
    // this plain call is the complete, honest check now: `false` means
    // gone *or* departing, the property RFC-043 actually asks for -- a
    // corpse satisfies "closing a project kills the backgrounded
    // descendant" exactly as hard reaping does.
    let background_job_alive = crate::runtime::terminal::process_is_alive(background_pid);
    if background_job_alive {
        // Review 634's own named measurement, fired only in the branch it
        // answers: does `KERN_PROC_SESSION` see this exact pid when the
        // bulk `proc_listallpids` scan and the ordinary member check did
        // not stop it from surviving the close? See the function's own
        // doc comment for the mechanism and what it does and does not
        // establish.
        super::launch::report_session_members_via_kern_proc_session(
            "failure branch, post-close",
            session_id,
            background_pid as libc::pid_t,
        );
    }
    assert!(
        !background_job_alive,
        "the real backgrounded job's own pid ({background_pid}) must be gone or departing after \
         a real close, not merely 'kill(pid, 0) failed' -- kill(pid, 0) alone cannot tell a real \
         survivor from a SIGKILLed corpse sitting unreaped for a moment under load"
    );
}

/// Review 656: `decide_gone_or_going`'s own predicate, against the exact
/// real-world reading `test-process-leak.md`'s fifth cluster row
/// captured (run `41210748448`, pid 6915) -- `p_stat=2` (`SRUN`),
/// `p_flag=0x6006` (`P_WEXIT` set, confirmed: `0x6006 & 0x2000 ==
/// 0x2000`). **Deterministic, not a live reproduction**: the real
/// `P_WEXIT`-set-but-not-yet-`SZOMB` window is load-dependent (reviews
/// 625-629 found it under real CI load, not by constructing it to
/// order), so this fixture is the one tool available that proves the
/// predicate's own answer without waiting to catch the window again --
/// "it has not flaked since" is exactly the conclusion this project's
/// own register already found worthless.
///
/// **Proves the fix, not only the property.** Under the pre-review-656
/// shape, `proc_pidinfo` succeeding with a non-`SZOMB` status returned
/// immediately, so `sysctl_reading` here would never have been
/// consulted at all and the old function would have answered `false` --
/// exactly the misread the real run hit. This asserts the corrected
/// answer, `true`.
///
/// **Review 656 round 2: no longer `cfg(target_os = "macos")`.**
/// `decide_gone_or_going` takes a `bool` and a `(u8, u32)` -- nothing in
/// it, or in this test, is platform-specific now that `P_WEXIT` and
/// `SZOMB` are both project-owned constants rather than read from
/// `libc`. Runs, and is watched pass, on this machine.
#[test]
fn decide_gone_or_going_consults_p_wexit_even_when_libproc_already_answered() {
    let libproc_says_not_zombie = Some(false);
    let real_sysctl_reading_from_run_41210748448 = Some((2u8, 0x6006u32));
    assert!(
        super::launch::decide_gone_or_going(
            libproc_says_not_zombie,
            real_sysctl_reading_from_run_41210748448,
        ),
        "a pid libproc reports alive (non-SZOMB) but sysctl reports P_WEXIT-set must still read \
         as gone-or-going -- this is the exact reading that produced run 41210748448's own \
         false failure"
    );
}

/// The companion case: libproc blind (`proc_pidinfo` failed), the shape
/// review 630 originally wrote this predicate for -- still correct after
/// review 656's own change, since removing the early return only widens
/// when `sysctl_reading` is consulted, never narrows what it decides
/// once reached.
///
/// `2u8` is `SRUN` -- a plain literal, not `libc::SRUN`, matching the
/// test above: `libc::SRUN` does not exist in a Linux build either, and
/// the predicate does not care which non-`SZOMB` state this is, only
/// that it is not `SZOMB` and that `P_WEXIT` is set in `p_flag`.
#[test]
fn decide_gone_or_going_still_excludes_on_p_wexit_when_libproc_is_blind() {
    assert!(super::launch::decide_gone_or_going(
        None,
        Some((2u8, 0x2000))
    ));
}

/// The negative case, so the predicate is pinned on both sides rather
/// than only proven to say `true` when it should: a genuinely running,
/// non-exiting process (`P_WEXIT` clear) must not read as gone or going,
/// regardless of which source answered.
#[test]
fn decide_gone_or_going_reports_alive_when_neither_source_shows_departure() {
    assert!(!super::launch::decide_gone_or_going(
        Some(false),
        Some((2u8, 0x0004)),
    ));
    assert!(!super::launch::decide_gone_or_going(Some(false), None));
}

/// Review 656 round 2's own required guard: `SZOMB` became a
/// project-owned constant (`launch.rs`) so `decide_gone_or_going` and
/// the three tests above could run on every platform, not only macOS --
/// this is the platform-only half that move still needs, pinning the
/// project's own value against the real one, the same shape
/// `max_socket_path_len_matches_the_real_platform_limit`
/// (`project_lock::attention::tests`) already uses elsewhere in this
/// project for a project-owned value that must track a platform's own.
///
/// `P_WEXIT` gets no equivalent guard here: `libc` does not expose a
/// Darwin `P_WEXIT` constant to check against at all (only FreeBSD's own
/// copy is exposed, a different platform's ABI), so there is nothing on
/// this target to source one against.
#[cfg(target_os = "macos")]
#[test]
fn project_szomb_matches_the_real_platform_constant() {
    assert_eq!(super::launch::SZOMB, libc::SZOMB);
}

/// Work order item 6 (review 729). **`false` here means "no record", not
/// "alive".** `(None, None)` is libproc not answering and `sysctl` having no
/// record of the pid, which is what is expected of a reaped process. A caller
/// that means "alive" has to establish that the process exists by other means.
/// Production's `live_member_of_session` relies on this answer being `false`:
/// it errs toward "this session is not yet empty".
#[test]
fn decide_gone_or_going_answers_false_when_neither_source_has_a_record() {
    assert!(!super::launch::decide_gone_or_going(None, None));
}

/// Work order item 6 (review 729): the race `process_is_alive` had. The pid is
/// reaped after the first `kill(pid, 0)`, `is_gone_or_going` has no record and
/// answers `false`, and only the second `kill` can tell.
#[test]
fn a_pid_reaped_between_the_two_readings_is_not_alive() {
    use super::launch::{SignalZero, decide_process_is_alive};
    assert!(!decide_process_is_alive(
        SignalZero::Delivered,
        || false,
        || SignalZero::NoSuchProcess,
    ));
}

/// The other side, the direction that must never be lost: a real survivor
/// still answers the second `kill`, whether it accepts the signal or refuses
/// it.
#[test]
fn a_process_that_still_answers_the_second_reading_is_alive() {
    use super::launch::{SignalZero, decide_process_is_alive};
    for second in [SignalZero::Delivered, SignalZero::OtherError] {
        assert!(
            decide_process_is_alive(SignalZero::Delivered, || false, || second),
            "second reading {second:?}"
        );
    }
}

/// A later reading is not taken once an earlier one has settled the answer.
#[test]
fn process_is_alive_takes_no_reading_after_the_answer_is_settled() {
    use super::launch::{SignalZero, decide_process_is_alive};
    assert!(!decide_process_is_alive(
        SignalZero::Delivered,
        || true,
        || panic!("gone or going: no second kill"),
    ));
    assert!(!decide_process_is_alive(
        SignalZero::NoSuchProcess,
        || panic!("no such process: nothing more to read"),
        || panic!("no such process: nothing more to read"),
    ));
    assert!(decide_process_is_alive(
        SignalZero::OtherError,
        || panic!("kill refused: the process exists"),
        || panic!("kill refused: the process exists"),
    ));
}

/// Work order item 6 (review 729): a measurement with no race in it. What the
/// macOS `is_gone_or_going` answers for the two states an exited process passes
/// through: not yet reaped (a zombie), and reaped.
///
/// The readings are printed as well as asserted, and `ci.yml` runs this test
/// again alone with `--nocapture`, because a passing test's output is otherwise
/// discarded.
#[cfg(target_os = "macos")]
#[test]
fn is_gone_or_going_reads_an_unreaped_zombie_and_then_the_same_pid_reaped() {
    let _real_process_slot = crate::test_support::RealProcessLimiter::acquire();
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", "exit 0"])
        .spawn()
        .expect("spawn a child that exits by itself");
    let pid = child.id() as libc::pid_t;

    // SAFETY: `info` is a plain, zeroed `siginfo_t` the call writes into.
    // `WNOWAIT` waits for the exit without reaping.
    let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
    let waited = unsafe {
        libc::waitid(
            libc::P_PID,
            pid as libc::id_t,
            &raw mut info,
            libc::WEXITED | libc::WNOWAIT,
        )
    };
    assert_eq!(
        waited, 0,
        "test precondition: the child has exited and is not reaped"
    );

    // Both readings are taken before either is asserted, so a failure shows both.
    let unreaped = super::launch::is_gone_or_going(pid);
    child.wait().expect("reap the child");
    let reaped = super::launch::is_gone_or_going(pid);
    eprintln!("is_gone_or_going(pid={pid}): unreaped zombie = {unreaped}, reaped = {reaped}");

    assert!(unreaped, "an unreaped zombie must read as gone or going");
    assert!(
        !reaped,
        "a reaped pid is expected to read false: neither source has a record of it"
    );
}

/// Review 683 round 4 (`rfcs/handoffs/release-checklist.md`'s own
/// containment-watch entry): `decide_processes_in_session` against a
/// fixed, constructed reading rather than a live `proc_listallpids`
/// call, the same shape review 656 earned for `decide_gone_or_going` --
/// a pure decision is testable on demand; the real kernel race behind
/// `test-process-leak.md`'s own open row is not.
///
/// **This is the confirmation the release checklist asked for, and the
/// answer is the dangerous one.** A session's bulk pid list (`pids`)
/// that simply never names a genuinely alive, non-leader member --
/// exactly "the enumeration under-reporting a live member," candidate 3
/// -- cannot be recovered by this function: nothing re-checks a pid the
/// bulk list never produced, because only the session leader's own pid
/// is known in advance (see [`super::launch::SessionLeaderState`]'s own
/// doc comment, and the one above
/// [`super::launch::decide_processes_in_session`], for why that
/// asymmetry is deliberate for the leader and unavoidable for everyone
/// else). The scenario below constructs exactly the shape
/// `test-process-leak.md`'s own attempt-1 log is consistent with --
/// the bulk list empty, the leader separately confirmed `Gone` -- and
/// the function returns `Some(vec![])`: a session the enumeration
/// reports as empty, that contains a live process this function was
/// never even asked about.
///
/// **This is not a bug in this function.** `decide_processes_in_session`
/// answers correctly given what it was told; the gap is upstream, in
/// whether `list_all_pids`'s own real `proc_listallpids` call can ever
/// produce exactly this input against a real, non-`P_WEXIT` process --
/// an empirical question about a kernel API this test cannot settle (no
/// live reproduction is available; see the register row's own standing
/// note on that). What this test settles is narrower and does not need
/// one: **if** that input shape is ever possible, containment silently
/// fails, with no test anywhere in this crate catching it before this
/// one. That `if` is exactly what review 683 round 4 asked to stop
/// being invisible. It is now a permanent, named assertion of the
/// system's current behavior under that input -- not a passing test
/// that proves safety, and not a failing one that blocks every commit
/// on an unresolved kernel question either. Changing this assertion to
/// expect anything else requires `decide_processes_in_session` itself
/// to gain a way to answer "I cannot be sure this list was complete,"
/// which does not exist today and is an open question for whoever picks
/// this up next, not a one-line fix.
///
/// **RFC-078 D1: updated, not superseded, to carry this residual
/// forward rather than let the gap read as closed.** This scenario is
/// still unrecoverable *with no recall information* -- a member never
/// named by any earlier enumeration of this same close has no pid for
/// recall to have remembered, which is the Known Limit D1's own
/// acceptance states. See
/// `decide_processes_in_session_recalls_a_previously_seen_pid_the_bulk_list_stops_naming`
/// (below) for the one case recall *does* cover: the identical pid,
/// missing from the same bulk list, but seen by an earlier call in this
/// close.
#[test]
fn processes_in_session_cannot_recover_a_live_member_the_bulk_list_never_named() {
    const SESSION_LEADER_PID: libc::pid_t = 42424;
    const LIVE_BACKGROUND_PID_NEVER_IN_THE_BULK_LIST: libc::pid_t = 99999;

    let bulk_list_omitting_the_live_member: Vec<libc::pid_t> = Vec::new();
    let no_recall_information: Vec<libc::pid_t> = Vec::new();

    let result = super::launch::decide_processes_in_session(
        bulk_list_omitting_the_live_member,
        SESSION_LEADER_PID,
        |pid, session_id| {
            panic!(
                "live_member_of_session must not be called for pid {pid} against session \
                 {session_id} -- the constructed bulk list is empty and recall has nothing \
                 recorded, so there is nothing for the real loop to call this with"
            );
        },
        || Some(super::launch::SessionLeaderState::Gone),
        no_recall_information,
    );

    assert_eq!(
        result,
        Some(vec![]),
        "CONFIRMED, review 683 round 4: a live, non-leader member \
         ({LIVE_BACKGROUND_PID_NEVER_IN_THE_BULK_LIST}) that the bulk enumeration never named, \
         and that no earlier enumeration of this close had recalled either, is not recoverable \
         -- processes_in_session reports a session empty that is not. See this test's own doc \
         comment for what is, and is not, established by that."
    );
}

/// The leader's own fallback, positive case: absent from the bulk list
/// but its own direct check reads `Alive` -- the one case this
/// function's loop adds a pid *not* found through `pids` at all. Pins
/// the happy path the test above's own gap sits next to, so this
/// function's three `SessionLeaderState` outcomes are each exercised by
/// at least one test, not only `Gone`.
#[test]
fn decide_processes_in_session_adds_the_leader_from_its_own_fallback_when_alive() {
    let result = super::launch::decide_processes_in_session(
        Vec::new(),
        42424,
        |_pid, _session_id| {
            panic!("the constructed bulk list is empty; nothing should reach this oracle")
        },
        || Some(super::launch::SessionLeaderState::Alive),
        Vec::new(),
    );
    assert_eq!(result, Some(vec![42424]));
}

/// The leader's own fallback, mid-exit case: `Leaving` is **not**
/// `Alive` and must not be added as a survivor, the same exclusion
/// [`super::launch::is_gone_or_going`]'s own `P_WEXIT` check already
/// gives every other member -- the leader is not held to a looser
/// containment standard than anyone else in the session (see
/// [`super::launch::SessionLeaderState`]'s own doc comment).
#[test]
fn decide_processes_in_session_excludes_a_leader_that_is_only_leaving() {
    let result = super::launch::decide_processes_in_session(
        Vec::new(),
        42424,
        |_pid, _session_id| {
            panic!("the constructed bulk list is empty; nothing should reach this oracle")
        },
        || Some(super::launch::SessionLeaderState::Leaving),
        Vec::new(),
    );
    assert_eq!(result, Some(vec![]));
}

/// RFC-078 D1, scope item 3: the one case recall exists for -- a pid an
/// earlier enumeration of this same close already reported as a member,
/// now absent from the bulk list, is re-checked directly rather than
/// read as departed. The companion to
/// `processes_in_session_cannot_recover_a_live_member_the_bulk_list_never_named`
/// above: same shape (bulk list omits a live non-leader pid), different
/// outcome, because this time the pid was recalled.
#[test]
fn decide_processes_in_session_recalls_a_previously_seen_pid_the_bulk_list_stops_naming() {
    const SESSION_LEADER_PID: libc::pid_t = 42424;
    const PREVIOUSLY_SEEN_NOW_MISSING_PID: libc::pid_t = 99999;

    let bulk_list_omitting_the_recalled_pid: Vec<libc::pid_t> = Vec::new();
    let recalled_from_an_earlier_call_this_close = vec![PREVIOUSLY_SEEN_NOW_MISSING_PID];

    let result = super::launch::decide_processes_in_session(
        bulk_list_omitting_the_recalled_pid,
        SESSION_LEADER_PID,
        |pid, session_id| {
            assert_eq!(
                pid, PREVIOUSLY_SEEN_NOW_MISSING_PID,
                "the only pid the recall re-check should ever ask about is the one recalled, \
                 not an invented one"
            );
            assert_eq!(session_id, SESSION_LEADER_PID);
            Some(true)
        },
        || Some(super::launch::SessionLeaderState::Gone),
        recalled_from_an_earlier_call_this_close,
    );

    assert_eq!(
        result,
        Some(vec![PREVIOUSLY_SEEN_NOW_MISSING_PID]),
        "a pid recalled from an earlier enumeration of this close, absent from this one's own \
         bulk list, and still alive under a direct re-check must still be reported a member -- \
         this is the gap RFC-078 D1 closes"
    );
}

/// RFC-078 D1's own required safety bullet, demonstrated rather than
/// only stated: a recalled pid earns membership through
/// `live_member_of_session`, the same strict, session-identity-checking
/// predicate every other member is checked with -- never granted for
/// free the way the leader's own fallback grants it. A pid that has
/// exited and been reused by an unrelated process on this shared machine
/// answers `Some(false)` here (wrong session, or no longer alive) and
/// must not be signalled.
#[test]
fn decide_processes_in_session_does_not_recall_a_pid_that_fails_the_strict_liveness_check() {
    const SESSION_LEADER_PID: libc::pid_t = 42424;
    const RECALLED_BUT_NO_LONGER_A_MEMBER: libc::pid_t = 99999;

    let result = super::launch::decide_processes_in_session(
        Vec::new(),
        SESSION_LEADER_PID,
        |_pid, _session_id| Some(false),
        || Some(super::launch::SessionLeaderState::Gone),
        vec![RECALLED_BUT_NO_LONGER_A_MEMBER],
    );

    assert_eq!(
        result,
        Some(vec![]),
        "a recalled pid that live_member_of_session reads as no longer a live member of this \
         session -- exited and reused, or departed for real -- must not be recovered just \
         because it was once recalled"
    );
}

/// The leader's own pid must not earn membership twice: once through
/// its own fallback (absent from the bulk list, confirmed `Alive`
/// directly) and again through the recall loop, if it somehow also
/// appears in the recalled set. The recall loop skips it by construction
/// (`decide_processes_in_session`'s own `if pid == session_id { continue
/// }`), not by coincidence of this scenario never arising.
#[test]
fn decide_processes_in_session_does_not_double_count_the_leader_through_recall() {
    const SESSION_LEADER_PID: libc::pid_t = 42424;

    let result = super::launch::decide_processes_in_session(
        Vec::new(),
        SESSION_LEADER_PID,
        |_pid, _session_id| {
            panic!(
                "the recall loop must skip the session leader's own pid, not ask \
                 live_member_of_session about it a second time"
            )
        },
        || Some(super::launch::SessionLeaderState::Alive),
        vec![SESSION_LEADER_PID],
    );

    assert_eq!(result, Some(vec![SESSION_LEADER_PID]));
}

/// Review 657 round 2: `wait_for_child_outcome`'s own choice at timeout
/// (`termination::decide_on_timeout`), exercised against fixed inputs
/// rather than by waiting to catch the real `P_WEXIT` window -- the same
/// shape review 656 earned for `decide_gone_or_going`, and for the same
/// reason: the real `committed_to_exit` reading is a live, load-
/// dependent `sysctl` call this test cannot construct on demand.
/// `#[cfg]`-free, like the function itself: nothing in this decision is
/// platform-specific once `committed_to_exit` has already been reduced
/// to a `bool`. Round 2 moved the shape from "extend once by a fixed
/// duration" to "keep extending while still under a ceiling," per the
/// response: the evidence has no sourced duration, only a condition, so
/// the ceiling is the thing worth asserting against, not a number.
#[test]
fn decide_on_timeout_extends_again_when_committed_and_under_the_ceiling() {
    assert_eq!(
        super::termination::decide_on_timeout(true, Duration::ZERO, Duration::from_secs(30)),
        super::termination::TimeoutDecision::ExtendAgain
    );
}

/// The bound that keeps the extension from becoming the already-rejected
/// "widen the timeout unconditionally" fix: committed-to-exit alone is
/// not enough once the ceiling itself has been reached.
#[test]
fn decide_on_timeout_gives_up_once_the_ceiling_is_reached_even_if_still_committed() {
    assert_eq!(
        super::termination::decide_on_timeout(
            true,
            Duration::from_secs(30),
            Duration::from_secs(30)
        ),
        super::termination::TimeoutDecision::GiveUp
    );
}

/// The negative case: a child that has not committed to exiting gets no
/// extension, regardless of how much of the ceiling remains -- pinning
/// both sides of `extended_by`, not just the one the first test above
/// already covers.
#[test]
fn decide_on_timeout_gives_up_when_not_committed_to_exit() {
    assert_eq!(
        super::termination::decide_on_timeout(false, Duration::ZERO, Duration::from_secs(30)),
        super::termination::TimeoutDecision::GiveUp
    );
    assert_eq!(
        super::termination::decide_on_timeout(
            false,
            Duration::from_secs(30),
            Duration::from_secs(30)
        ),
        super::termination::TimeoutDecision::GiveUp
    );
}

/// Review 657 round 3's acceptance: once [`super::termination::
/// decide_on_timeout`] has already said `GiveUp`, [`super::termination::
/// outcome_for_timeout_giveup`] is the second, equally pure choice about
/// *what to report* -- pulled out for the identical reason, and tested
/// the identical way: by the property (`committed_to_exit`, a plain
/// `bool`), not by platform or by waiting for a real `P_WEXIT` window.
///
/// The property this test pins: `committed_to_exit == true` must not
/// report `None`, and must not report [`super::TerminationOutcome::
/// OrphanedUnknown`] either -- the two shapes this variant exists to be
/// distinguishable from, named in its own doc comment. A regression that
/// folded this case back into either of those would pass every other
/// test in this file (both are already well covered) and be caught only
/// here.
#[test]
fn outcome_for_timeout_giveup_reports_committed_to_exit_not_none_and_not_orphaned_unknown() {
    let outcome = super::termination::outcome_for_timeout_giveup(true);
    match outcome {
        Some(super::TerminationOutcome::CommittedToExit { summary }) => {
            assert!(
                !summary.as_str().is_empty(),
                "the committed-to-exit summary must say something, not be blank"
            );
        }
        other => panic!(
            "committed_to_exit == true must report CommittedToExit, not {other:?} -- a bare \
             None here is the exact bug this variant exists to fix, and OrphanedUnknown would \
             relabel a known commitment as genuinely unknown"
        ),
    }
}

/// The negative case, pinning the other side: a give-up that never
/// observed a commitment to exit must stay a bare `None` -- the ordinary
/// meaning it always had ("not observed", not "will never arrive"), not
/// upgraded into `CommittedToExit` just because this function now exists.
/// Without this test, a careless `if true` typo in the positive case
/// above would not be caught by it alone.
#[test]
fn outcome_for_timeout_giveup_reports_none_when_never_committed_to_exit() {
    assert_eq!(super::termination::outcome_for_timeout_giveup(false), None);
}

/// RFC-043 D2's own opt-out, asserted on purpose rather than merely
/// tolerated: `setsid` is the standard, documented way a user (or a
/// script) says "this should outlive my terminal," by leaving the
/// session entirely. A containment routine that reached it anyway would
/// have a blast radius wider than the RFC's own contract describes --
/// `what-containment-must-not-become.md` §2's own "the opt-out is
/// load-bearing, not a nicety."
#[test]
fn a_job_that_leaves_the_session_via_setsid_survives_a_real_close() {
    // Named precondition, not an inferred one: `perl` is an image-provided
    // tool on the macOS CI runner (confirmed present, `actions/runner-
    // images`'s own `macos-26-arm64-Readme.md` lists it), not an OS
    // guarantee -- Apple has been removing scripting-language runtimes
    // from the base system for several releases, so a developer's own Mac
    // may not have it. Checked here so a missing `perl` is a sentence
    // before the clock starts, not a five-second timeout to explain.
    assert!(
        std::process::Command::new("perl")
            .arg("-e")
            .arg("exit 0")
            .status()
            .is_ok_and(|status| status.success()),
        "this test needs `perl` for `POSIX::setsid()`; `setsid(1)` is util-linux and absent on \
         macOS"
    );

    let root = CleanupOnDrop(test_root("terminate-setsid-survives"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());

    // review 596/609's own macOS triage, item 6: `setsid(1)` is a
    // util-linux command and does not exist on macOS at all -- only the
    // `setsid(2)` syscall does. `perl`'s `POSIX::setsid()` reaches the
    // same syscall directly and ships on both platforms (a core module,
    // present by default on every Linux distribution this project
    // targets and on macOS/the GitHub `macos-latest` runner image),
    // making it the portable replacement rather than a Linux-only one.
    //
    // `fork and exit` before calling it, not a bare `POSIX::setsid()` in
    // the backgrounded process itself: this job is already its own
    // process group leader by the time it runs (bash's own job-control
    // backgrounding put it there), and `setsid(2)` refuses to run on a
    // process that already leads its own group -- the same reason
    // `setsid(1)`'s own `--fork` flag exists, confirmed directly on
    // Linux with the bare form first (it died immediately with no
    // visible error, `setsid`'s own failure message racing past this
    // test's own read). Forking first and calling `setsid` from the
    // child mirrors `--fork` exactly: the child inherits the parent's
    // process group (not its own), so it is not yet a leader and the
    // call succeeds. A failure prints a parseable, distinctly-named
    // marker to the same stream this test reads and exits before
    // `exec`, rather than proceeding to fake a detached job anyway --
    // so a real failure times out at the pid-parse below with a message
    // in the captured output, not a confusing assertion failure further
    // down from a job that was never actually detached. `sh -c 'echo
    // ...; exec sleep 300'` inside the forked child reports its own pid
    // before `exec` replaces it with `sleep`, keeping the same pid
    // throughout, which is the one this test actually needs.
    runtime
        .write_input(
            &handle,
            b"perl -e 'fork and exit; use POSIX; POSIX::setsid() \
              or do { print \"SETSIDFAILED=$!\\n\"; exit 1 }; \
              exec @ARGV' -- sh -c 'echo DETACHEDPID=$$; exec sleep 300' &\n",
        )
        .expect("setsid-detached command should write to PTY");
    let detached_pid = read_until_parsed(&mut runtime, &handle, |output| {
        parse_pid_after(output, "DETACHEDPID=")
    })
    .unwrap_or_else(|output| {
        panic!(
            "real setsid-detached job's own pid should be parseable from PTY output; \
             captured: {}",
            String::from_utf8_lossy(&output)
        )
    });
    assert!(
        crate::runtime::terminal::process_is_alive(detached_pid),
        "test precondition: the real detached job must be alive before the close"
    );

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("setsid opt-out smoke"),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request,
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");

    assert!(
        crate::runtime::terminal::process_is_alive(detached_pid),
        "a process that left the session via setsid is out of scope by design -- D2's own \
         opt-out -- and a real close must not have touched it"
    );
    // RFC-043 PR-043-C: this is `SessionConfirmedEmpty`'s own claim made
    // precise, not merely an unused return value -- the *session* really
    // is empty once the shell itself is gone (the setsid'd job left it),
    // so `confirmed: true` here is correct and honest at the same time
    // `detached_pid` is still alive above. `confirmed` claims the
    // session was re-scanned and found empty; it has never claimed
    // "every process this terminal ever launched is gone" -- D2's own
    // opt-out is exactly the gap between those two readings, and this is
    // the test that proves the field does not quietly close it.
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session itself (minus the process that left it) should be confirmed empty: \
         {events:?}"
    );
    // Not this test's own cleanup responsibility to kill -- proving the
    // survival is the point -- but leaving a real `sleep 300` running
    // for the rest of the test binary's life is its own kind of leak.
    unsafe {
        libc::kill(detached_pid as libc::pid_t, libc::SIGKILL);
    }
}

/// RFC-081 review 738/739: `nohup` and `disown` do **not** leave the session. `nohup` only makes a
/// job ignore the hang-up, and `disown` only removes it from the shell's own job list; the job
/// keeps the terminal's session, so a real close ends it. Only `setsid` (the test above) leaves.
/// The product has said the opposite since `0.15.0`, and RFC-043 D2 rests on the same premise, so
/// this is the permanent evidence either way: the job is read as a **member of the session** by
/// the real enumeration before the close, and is **gone** after it.
///
/// `shell` and `input` are the only things that differ between the two callers. The pid is the one
/// the shell's own `$!` reports, and `nohup` `exec`s its program, so it stays the job's pid.
fn a_nohup_job_is_in_the_session_before_a_real_close_and_dead_after(
    name: &str,
    shell: &str,
    input: &[u8],
) {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, shell);
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    runtime
        .write_input(&handle, input)
        .expect("nohup command should write to PTY");
    let job_pid = read_until_parsed(&mut runtime, &handle, parse_bgpid).unwrap_or_else(|output| {
        panic!(
            "the nohup job's own pid should be parseable from PTY output; captured: {}",
            String::from_utf8_lossy(&output)
        )
    });
    assert!(
        crate::runtime::terminal::process_is_alive(job_pid),
        "test precondition: the nohup job must be alive before the close"
    );
    // The point of the test: read through the same enumeration the sweep uses, not through `ps`.
    let members = super::launch::processes_in_session(session_id, &mut Vec::new())
        .expect("the session must be readable before the close");
    assert!(
        members.contains(&(job_pid as libc::pid_t)),
        "a job started with nohup (and disown) is still a member of the terminal's session; the \
         enumeration read {members:?} for session {session_id}, without {job_pid}"
    );

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("nohup is not an opt-out"),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request,
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");

    let alive_after = crate::runtime::terminal::process_is_alive(job_pid);
    if alive_after {
        // Do not leave a real `sleep 300` behind when the assertion below fires.
        unsafe {
            libc::kill(job_pid as libc::pid_t, libc::SIGKILL);
        }
    }
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty by a real re-enumeration: {events:?}"
    );
    assert!(
        !alive_after,
        "the nohup job ({job_pid}) was a session member, so a real close must have ended it"
    );
}

#[test]
fn a_job_started_with_nohup_alone_is_in_the_session_and_dies_with_a_real_close() {
    a_nohup_job_is_in_the_session_before_a_real_close_and_dead_after(
        "terminate-nohup-alone",
        "/bin/sh",
        b"nohup sleep 300 >/dev/null 2>&1 & echo BGPID=$!\n",
    );
}

/// The form the product's own text named: `nohup ... & disown`. `disown` is a `bash` builtin and
/// the product's `/bin/sh` is `dash` on some systems, so this one asks for `bash` by name.
#[test]
fn a_job_started_with_nohup_and_disown_is_in_the_session_and_dies_with_a_real_close() {
    assert!(
        std::path::Path::new("/bin/bash").is_file(),
        "this test needs /bin/bash for the `disown` builtin"
    );
    a_nohup_job_is_in_the_session_before_a_real_close_and_dead_after(
        "terminate-nohup-disown",
        "/bin/bash",
        b"nohup sleep 300 >/dev/null 2>&1 & disown; echo BGPID=$!\n",
    );
}

/// Shared setup for RFC-028 D5's own standing watch
/// (`rfcs/handoffs/release-checklist.md`), ablation pieces 1 and 2: a
/// live backgrounded job, deliberately immune to `SIGHUP` (`trap ''
/// HUP`), in the same session as the launched shell.
///
/// **Why `SIGHUP`-immunity specifically, and why it matters that this is
/// not the same shape `a_real_backgrounded_job_is_dead_after_a_real_
/// close` already uses**: that test's own backgrounded job is a plain
/// `sleep 300 &`, with no trap. The kernel's own terminal hangup does
/// *not* by itself confound that test -- it goes to the controlling
/// terminal's own *foreground* process group and to the session leader,
/// and a backgrounded job sitting in its own, non-foreground group is
/// not automatically included. **The real confound arrives by a
/// different route: the exiting shell itself may propagate `SIGHUP` to
/// its own jobs** (shell-level job-control behaviour, not a kernel
/// mechanism) -- which `request_terminate`'s own explicit `SIGHUP` to the
/// session leader could trigger just as well as a real, unassisted
/// hangup would. A plain `sleep` dying after a real close does not, by
/// itself, rule out the shell's own propagation having done the killing
/// instead of this project's own containment sweep -- the existing
/// test's own green result is consistent with containment working *or*
/// with that unmeasured shell behaviour producing the same outcome.
/// Trapping `SIGHUP` away removes that confound entirely, by signal
/// semantics rather than by timing: `SIGKILL` cannot be trapped, so once
/// `SIGHUP` is trapped away, the only thing that can still kill this job
/// is this project's own sweep. Ablation pieces 1 and 2, built on this,
/// are the first tests in this project to rule that confound out rather
/// than share it unexamined.
#[cfg(target_os = "macos")]
fn spawn_hup_immune_background_job(
    runtime: &mut TerminalRuntime,
    handle: &TerminalRuntimeHandle,
) -> u32 {
    runtime
        .write_input(handle, b"(trap '' HUP; sleep 300) & echo BGPID=$!\n")
        .expect("backgrounded hup-immune job should write to PTY");
    read_until_parsed(runtime, handle, parse_bgpid).unwrap_or_else(|output| {
        panic!(
            "hup-immune backgrounded job's own pid should be parseable from PTY output; \
             captured: {}",
            String::from_utf8_lossy(&output)
        )
    })
}

/// Ablation piece 1 (RFC-028 D5's own standing watch,
/// `rfcs/handoffs/release-checklist.md`): pins in code what review 628's
/// own libproc-visibility table only showed "in spirit" -- a live,
/// `SIGHUP`-immune backgrounded job is correctly reported as a member of
/// its own session by [`super::launch::processes_in_session`], the exact
/// enumeration `request_terminate`'s own containment sweep depends on.
///
/// No manual cleanup of `background_pid`: this job stays inside its own
/// session (unlike the `setsid`-detached job above), so dropping
/// `runtime` at the end of this function runs `RunningTerminal::drop`'s
/// own real containment sequence (`SIGHUP` the leader, enumerate,
/// `SIGKILL` the remainder) exactly as a real close would -- `SIGKILL`
/// is not something this `trap` can ignore. A bonus of relying on the
/// real drop path rather than a manual `kill`: that `Drop` impl's own
/// guard re-checks the session after its sweep, so this test silently
/// exercises the containment path too, on top of the enumeration this
/// test is actually named for -- if that guard ever panics here, the
/// failure is informative rather than a leak this test's own name gave
/// no warning about.
#[cfg(target_os = "macos")]
#[test]
fn a_live_hup_immune_backgrounded_job_is_reported_as_a_session_member() {
    let root = CleanupOnDrop(test_root("ablation-piece-1-enumeration"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    let background_pid = spawn_hup_immune_background_job(&mut runtime, &handle);
    assert!(
        crate::runtime::terminal::process_is_alive(background_pid),
        "test precondition: the backgrounded job must be alive before the enumeration check"
    );

    let members = super::launch::processes_in_session(session_id, &mut Vec::new())
        .expect("a real enumeration against a live session must not fail");
    assert!(
        members.contains(&(background_pid as libc::pid_t)),
        "processes_in_session must report the live, HUP-immune backgrounded job (pid \
         {background_pid}) as a member of session {session_id}: {members:?}"
    );
}

/// Ablation piece 2 (RFC-028 D5's own standing watch): the real close
/// sequence against the identical live, `SIGHUP`-immune survivor piece 1
/// already proved is enumerated -- containment confirmed working
/// end-to-end on macOS, not merely inferred from the enumeration alone.
/// `SIGHUP` reaches the leader and is trapped away by the backgrounded
/// job (by design, and against the shell's own possible `SIGHUP`
/// propagation to its jobs too -- see
/// [`spawn_hup_immune_background_job`]'s own doc comment for why that
/// confound, not a kernel one, is the one this matters against);
/// the enumeration sees the survivor; `SIGKILL` reaches it anyway,
/// because nothing can trap that; `assert_session_is_empty`'s own guard
/// passes because the sweep genuinely worked, not because nothing was
/// ever really there to sweep or because the shell's own hangup
/// propagation happened to remove it first.
///
/// **This assertion's own trustworthiness depends on reviews 638-640**:
/// before `process_is_alive` was made zombie-aware there, `kill(pid, 0)`
/// alone would have read `true` for a `SIGKILL`ed corpse sitting
/// unreaped for a moment, exactly the false-failure shape those reviews
/// corrected project-wide. This test inherits that correction rather
/// than re-deriving it.
#[cfg(target_os = "macos")]
#[test]
fn a_real_close_kills_a_live_hup_immune_backgrounded_job() {
    let root = CleanupOnDrop(test_root("ablation-piece-2-real-close"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    let background_pid = spawn_hup_immune_background_job(&mut runtime, &handle);
    assert!(
        crate::runtime::terminal::process_is_alive(background_pid),
        "test precondition: the backgrounded job must be alive before the close"
    );

    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new(
            "ablation piece 2: real close against a HUP-immune survivor",
        ),
    };
    let events = runtime
        .request_terminate(
            &handle,
            request,
            Duration::from_secs(2),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");

    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty by a real re-enumeration: {events:?}"
    );
    // Review 683 round 3 (`test-process-leak.md`'s own dated entry): a
    // bare `assert!` here only ever tells a reader "it happened again."
    // Diagnose before panicking, not after a rerun loses the chance to.
    if crate::runtime::terminal::process_is_alive(background_pid) {
        panic!(
            "containment confirmed working on macOS: a live backgrounded job that ignores \
             SIGHUP must still be gone after a real close -- SIGKILL, not SIGHUP or the \
             shell's own possible propagation of it, is what must have reached it. {}",
            diagnose_surviving_background_job(background_pid, session_id)
        );
    }
}

/// Review 683 round 3's own required diagnostic
/// (`rfcs/handoffs/test-process-leak.md`'s dated 2026-11-16 entry): a
/// passing rerun tells "an exit-path read earlier than `P_WEXIT`"
/// (harmless, candidate 1) apart from "a session escape" (candidate 2)
/// or "the enumeration under-reporting a live member" (candidate 3,
/// review 625's own recurring defect class) **not at all** -- both of
/// the latter are the dangerous direction, a survivor the close was
/// supposed to kill. Captured on the test's own failure path, in this
/// order, so each read happens as close as possible to the moment the
/// `process_is_alive` check above actually failed:
///
/// 1. **What `processes_in_session` itself enumerates, right now, next
///    to the pid it is being asked about.** This is a *second*
///    enumeration, not the original one `request_terminate` already ran
///    internally and that this function has no access to -- ordered
///    first, before anything else here can spend time, to stay as close
///    to that original moment as a test-only observer can get. Read with
///    that gap in mind: still missing here too is evidence *against* a
///    one-off timing miss in the original enumeration; reported this
///    time is evidence *for* one, not proof the original enumeration was
///    correct.
/// 2. **`getsid(background_pid)` against the session's own id.**
///    Mismatched is candidate 2, a session escape, and nothing else --
///    `getsid` answers independently of any enumeration.
/// 3. **`background_pid`'s own `ppid`**, via the identical
///    `proc_pidinfo`/`proc_bsdinfo` call production's own
///    `is_gone_or_going` (`launch.rs`) already trusts on this platform --
///    reading one more already-declared field (`pbi_ppid`) on a call this
///    project already relies on, not a new, unmeasured struct offset.
///    Corroborates (2): a ppid outside the session's own process tree is
///    the same finding from a second angle.
/// 4. **A short, bounded re-poll of `process_is_alive`, up to one
///    second** -- the reviewer's own "a second is plenty." Gone within it
///    is candidate 1; still alive after it is not. Deliberately last: it
///    is the one read that spends real wall-clock time, so it must not
///    delay the three reads above.
///
/// Test-only: no production code reads any of this, and nothing here
/// changes what the test asserts -- only what its own failure explains.
#[cfg(target_os = "macos")]
fn diagnose_surviving_background_job(background_pid: u32, session_id: libc::pid_t) -> String {
    let pid = background_pid as libc::pid_t;

    let enumeration_report = match super::launch::processes_in_session(session_id, &mut Vec::new())
    {
        Some(members) => {
            let reported = members.contains(&pid);
            format!(
                "processes_in_session({session_id}) just now enumerated {members:?} -- \
                 {background_pid} {}",
                if reported {
                    "WAS reported this time"
                } else {
                    "was NOT reported this time either"
                }
            )
        }
        None => format!("processes_in_session({session_id}) itself failed to enumerate"),
    };

    // SAFETY: `getsid` has no preconditions beyond `pid` being a plain
    // integer; it is safe to call against a pid that no longer exists.
    let real_sid = unsafe { libc::getsid(pid) };
    let sid_report = if real_sid == -1 {
        format!("getsid failed: {:?}", std::io::Error::last_os_error())
    } else if real_sid == session_id {
        format!("getsid={real_sid}, matches session {session_id} -- not a session escape")
    } else {
        format!(
            "getsid={real_sid} does NOT match session {session_id} -- candidate 2, a session \
             escape"
        )
    };

    // SAFETY: identical to `describe_pid_three_ways`'s own call above in
    // this file -- `info` is a plain, fully-zeroed `proc_bsdinfo` the
    // call writes into, `size` matches its own real size exactly, the
    // buffer `proc_pidinfo` is documented to require.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let proc_pidinfo_result =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size) };
    let ppid_report = if proc_pidinfo_result == size {
        format!("ppid={}", info.pbi_ppid)
    } else {
        format!(
            "proc_pidinfo failed to answer: {:?}",
            std::io::Error::last_os_error()
        )
    };

    let poll_start = Instant::now();
    let mut gone_after = None;
    for _ in 0..20 {
        if !crate::runtime::terminal::process_is_alive(background_pid) {
            gone_after = Some(poll_start.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let liveness_report = match gone_after {
        Some(elapsed) => format!(
            "gone within {elapsed:?} of this diagnostic's own poll starting -- candidate 1, an \
             exit-path read earlier than P_WEXIT"
        ),
        None => format!(
            "still alive after {:?} of polling -- not candidate 1",
            poll_start.elapsed()
        ),
    };

    format!(
        "diagnose_surviving_background_job(pid={background_pid}, session_id={session_id}): \
         {enumeration_report}; {sid_report}; {ppid_report}; {liveness_report}"
    )
}

/// RFC-043 security document §1's own required property: "the session
/// id is re-verified immediately before every signal... if you cannot
/// establish a pid is still in the target session, do not signal it."
///
/// **Not built by winning a real PID-reuse race** -- that race is
/// inherently timing-dependent and would make this test flaky by
/// construction. Instead this calls
/// [`super::termination::signal_candidates`] directly (the re-verifying
/// signal loop, factored out from its own live-enumeration caller
/// specifically so this is possible) with a *controlled* candidate list:
/// a real survivor genuinely in the target session, and a real,
/// completely unrelated process (spawned by this test, in this test
/// binary's own session, never the target's) standing in for exactly
/// the pid a reuse race could hand the enumeration above. The stranger
/// must survive; only the real survivor may be signalled.
#[test]
fn signal_candidates_never_signals_a_pid_outside_the_target_session() {
    let root = test_root("terminate-race-reverification");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();

    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    let mut stranger = std::process::Command::new("sleep")
        .arg("300")
        .spawn()
        .expect("a real, unrelated stranger process should spawn");
    let stranger_pid = stranger.id() as libc::pid_t;
    assert_ne!(
        super::launch::session_id_of(stranger_pid),
        Some(session_id),
        "test precondition: the stranger must genuinely not belong to the target session"
    );

    let signalled = super::termination::signal_candidates(
        session_id,
        vec![session_id, stranger_pid],
        libc::SIGKILL,
    );

    assert_eq!(
        signalled, 1,
        "exactly the one real member of the target session must have been signalled"
    );
    assert!(
        crate::runtime::terminal::process_is_alive(stranger_pid as u32),
        "the stranger, though present in the candidate list, must never have been signalled -- \
         leaving an orphan is a bug, killing a stranger is an incident"
    );

    let _ = stranger.kill();
    let _ = stranger.wait();
    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("re-verification test cleanup"),
    };
    let _ = runtime.request_terminate(
        &handle,
        request,
        Duration::from_secs(2),
        Duration::from_secs(2),
    );
    cleanup_root(root);
}

/// RFC-043 D3, the required negative case: "the grace period expiring
/// produces `false` from step 4, not a hopeful `true`."
///
/// **Not built by racing real `SIGKILL` reaping speed, and not routed
/// through a real `request_terminate` call.** A first attempt gave a
/// `SIGHUP`-ignoring job `Duration::ZERO` grace periods, expecting the
/// enumeration right after `SIGKILL` to still catch it alive -- measured,
/// not assumed, and it did not work: reaping on this machine is close
/// enough to instantaneous that even a zero-length window still observed
/// the session correctly empty. A genuinely unkillable process
/// (uninterruptible I/O sleep is the only real way `SIGKILL` can fail to
/// remove something) is not portable or fast to construct either.
///
/// A second attempt routed a forced enumeration failure through a real
/// `request_terminate` call against a real session -- but
/// `RunningTerminal::drop`'s own PR-043-A guard reads the exact same
/// `confirm_session_empty` this test wants to force `false`, and that
/// `Drop` fires *inside* `request_terminate` itself
/// (`self.sessions.remove` drops the removed value immediately), before
/// this test's own assertion on the returned events ever runs. The
/// override does not stay narrow enough to affect only the return value
/// and not the guard; it panics before returning.
///
/// This instead tests `confirm_session_empty` directly, with no real
/// session or `request_terminate` call at all:
/// [`force_session_enumeration_failure_for_test`] forces
/// `processes_in_session` to return `None` deterministically -- the
/// *other* honest-`false` case `what-containment-must-not-become.md` §4
/// names explicitly ("a `/proc` read that failed"). Found dishonest
/// while writing this very test: an earlier version of
/// the predicate defaulted a failed read to an empty `Vec`,
/// which is precisely the unearned "almost certainly empty" confidence
/// that document forbids.
///
/// RFC-028 D5: platform-neutral since the override moved behind
/// [`force_session_enumeration_failure_for_test`] -- this test exercises
/// the real enumeration-failure path (a never-created directory on
/// Linux, a thread-local flag on macOS, since there is no path to point
/// a `libproc` call at instead) on whichever platform it runs on.
#[test]
fn confirm_session_empty_reports_false_when_its_own_enumeration_fails() {
    let _enumeration_failure_guard = super::launch::force_session_enumeration_failure_for_test();

    assert!(
        !super::termination::confirm_session_empty(1, &mut Vec::new()),
        "a session whose own enumeration could not run at all must report false -- not infer \
         success just because nothing could be observed"
    );
}

fn parse_pid_after(output: &[u8], marker: &str) -> Option<u32> {
    let text = String::from_utf8_lossy(output);
    let (_, after_marker) = text.rsplit_once(marker)?;
    let digits: String = after_marker
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

fn project_session(project_id: ProjectId, root: &Path) -> ProjectSession {
    ProjectSession::new(
        project_id,
        ValidProjectRoot::for_test("Project", root, root),
    )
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

/// `test-process-leak.md` review 480's own addendum: a failing test in this family fails the
/// gate twice -- once on its assertion, once on the fixture it leaves behind -- because
/// `cleanup_root` is an ordinary call at the end of the test body, skipped by any panic before
/// it. Used by the two tests this same disposition pass fixed the marker-wait race in, since
/// those are exactly the ones a flaky assertion above used to be able to skip past. `Deref`
/// to `Path` so a `&CleanupOnDrop` passes anywhere `&root: PathBuf` already did, with no call
/// site needing its own type to change.
///
/// `pub(crate)`, review 527: `audit::tests::first_creation_race` needed the identical
/// drop-guard shape for a different fixture directory, in the same crate -- a reuse, not the
/// cross-crate copy review 524 Required 3 made for `rfc_docs_invariants.rs` (a different test
/// binary, where this type is unreachable regardless of visibility).
pub(crate) struct CleanupOnDrop(pub(crate) PathBuf);

impl std::ops::Deref for CleanupOnDrop {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for CleanupOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn read_until_contains(
    runtime: &mut TerminalRuntime,
    handle: &TerminalRuntimeHandle,
    marker: &[u8],
) -> Vec<u8> {
    let started = Instant::now();
    let mut output = Vec::new();

    while started.elapsed() < Duration::from_secs(5) {
        let (chunk, _) = runtime
            .read_available_bounded_for(handle, Duration::from_millis(50), 16 * 1024)
            .expect("PTY read should succeed");
        output.extend_from_slice(&chunk);
        if contains_subsequence(&output, marker) {
            return output;
        }
    }

    output
}

fn contains_subsequence(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window == needle)
}

/// `test-process-leak.md` review 478's own diagnosis, fixed: `read_until_contains` plus a
/// separate, later `parse_*` call is two steps where the first can succeed on the shell's own
/// echo of the *unexpanded* command (`echo BGPID=$!` itself contains the literal marker text,
/// with no digits after it yet) before the real, digit-bearing line has arrived -- the wait is
/// weaker than the condition the caller actually needs. This polls the *parse* itself, not a
/// substring, so it keeps reading until a real value is extractable or the deadline passes,
/// never returning on a marker that is merely present.
///
/// Review 614: returns the captured output on failure (`Err`), not `None` --
/// a timeout used to drop everything the PTY had produced on the floor, so
/// an unexpected line (a shell error, a missing command, this file's own
/// `SETSIDFAILED=` marker) never reached a human on a platform where
/// nobody can attach a debugger. Every caller must read `Err`'s own payload
/// into its panic message, not merely name the timeout.
fn read_until_parsed<T>(
    runtime: &mut TerminalRuntime,
    handle: &TerminalRuntimeHandle,
    mut parse: impl FnMut(&[u8]) -> Option<T>,
) -> Result<T, Vec<u8>> {
    let started = Instant::now();
    let mut output = Vec::new();

    while started.elapsed() < Duration::from_secs(5) {
        let (chunk, _) = runtime
            .read_available_bounded_for(handle, Duration::from_millis(50), 16 * 1024)
            .expect("PTY read should succeed");
        output.extend_from_slice(&chunk);
        if let Some(value) = parse(&output) {
            return Ok(value);
        }
    }

    Err(output)
}

/// Parses the real pid a shell's own `$!` reported, out of raw PTY
/// output containing a `BGPID=<digits>` marker -- the shell's own
/// authority on what pid it just backgrounded, not a guess derived from
/// this process's own bookkeeping.
fn parse_bgpid(output: &[u8]) -> Option<u32> {
    // The *last* occurrence of the marker, not the first: the shell's
    // own terminal echo of the still-unexpanded command (`echo
    // BGPID=$!`) contains the literal marker text too, before the real,
    // digit-bearing one the command's actual output produces.
    parse_pid_after(output, "BGPID=")
}

/// `test-process-leak.md`'s second cause, shown fixed: the gate's own
/// required "leak happening, then not happening" form, the same shape
/// `test_support`'s `kill_on_drop_child_does_not_leak_across_a_panic`
/// already established for a bare `Child` -- here for a real,
/// `TerminalRuntime`-launched terminal instead. `Drop::drop` runs
/// synchronously during unwinding, so by the time `catch_unwind` returns
/// control here, `RunningTerminal`'s own `Drop` impl has already fired.
///
/// **Ablated**: temporarily removed the `Drop for RunningTerminal` impl
/// in `launch.rs`, re-ran this test alone -- failed, `process_is_alive`
/// still `true`, reproducing the exact defect this fix exists to
/// prevent. Restored, re-ran, green.
#[test]
fn dropping_a_running_terminal_kills_the_real_process_group() {
    let _real_process_slot = crate::test_support::RealProcessLimiter::acquire();
    let root = test_root("drop-kills-process-group");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _events) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let pid = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .child
        .id();
    assert!(
        crate::runtime::terminal::process_is_alive(pid),
        "test precondition: the real shell must be alive before the panic"
    );

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _runtime = runtime;
        panic!("deliberate panic, before this closure's own cleanup would run");
    }));
    assert!(
        panicked.is_err(),
        "test precondition: the closure must actually have panicked"
    );

    assert!(
        !crate::runtime::terminal::process_is_alive(pid),
        "Drop for RunningTerminal must have killed the real process group during unwind, \
         before catch_unwind returned control here"
    );
    cleanup_root(root);
}

/// The five sites that can drop a `RunningTerminal` were enumerated
/// before writing its `Drop` impl (see that impl's own doc comment):
/// both `sessions.insert` sites key on a freshly minted `TerminalId`, so
/// neither can ever evict a session actually stored under it. Proven
/// here against two real, independently launched terminals rather than
/// merely asserted from reading `TerminalId::new_uuid`'s own guarantee
/// -- the second launch's own `insert` must not have killed the first.
#[test]
fn launching_a_second_terminal_does_not_kill_the_first() {
    let _real_process_slot = crate::test_support::RealProcessLimiter::acquire();
    let root = test_root("insert-does-not-evict-a-live-session");
    let project = project_session(ProjectId::for_test(1), &root);
    let mut runtime = TerminalRuntime::new();

    let spec_a = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell A", &root, "/bin/sh");
    let (terminal_a, _events) = runtime
        .launch_project_shell(&project, spec_a)
        .expect("first plain shell launch should succeed");
    let pid_a = runtime
        .sessions
        .get(&terminal_a.id)
        .expect("just-launched session must be present")
        .child
        .id();

    let spec_b = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell B", &root, "/bin/sh");
    let (terminal_b, _events) = runtime
        .launch_project_shell(&project, spec_b)
        .expect("second plain shell launch should succeed");

    assert_ne!(
        terminal_a.id, terminal_b.id,
        "test precondition: the two launches must have received distinct ids"
    );
    assert!(
        crate::runtime::terminal::process_is_alive(pid_a),
        "launching a second, independently-keyed terminal must not kill the first -- both \
         `sessions.insert` sites key on a freshly minted TerminalId, so neither can ever evict \
         a session actually stored under it"
    );

    // Real cleanup through the normal path, not relying on the `Drop`
    // guarantee this test is not the one proving.
    let handle_a = TerminalRuntimeHandle::new(terminal_a.id.clone(), project.id().clone());
    let handle_b = TerminalRuntimeHandle::new(terminal_b.id.clone(), project.id().clone());
    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("insert-does-not-evict test cleanup"),
    };
    let _ = runtime.request_terminate(
        &handle_a,
        request.clone(),
        Duration::from_secs(2),
        Duration::from_secs(2),
    );
    let _ = runtime.request_terminate(
        &handle_b,
        request,
        Duration::from_secs(2),
        Duration::from_secs(2),
    );
    cleanup_root(root);
}

/// The symlink target every PTY master shows under `/proc/<pid>/fd`,
/// regardless of which of possibly many open PTYs it actually is --
/// `openpty(3)` masters and slaves alike are opened against `/dev/ptmx`/
/// `/dev/pts/N` but the master's own fd entry resolves to this fixed
/// target, the same one `pty-master-fd-inheritance.md`'s own measurement
/// on a live survivor used to identify the leaked descriptors.
fn open_fd_targets(pid: u32) -> Vec<PathBuf> {
    std::fs::read_dir(format!("/proc/{pid}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .collect()
}

/// pty-master-fd-inheritance handoff: the property the fix exists to
/// hold. `Command::spawn` only returns `Ok` once the child has already
/// `exec`'d -- libstd's own fork/exec implementation reports a failed
/// `exec` back through a `CLOEXEC` pipe before returning, so a
/// successful return is not a race against the child still being a
/// pre-exec fork of this process; reading `/proc/<pid_b>/fd` immediately
/// after `launch_project_shell` returns observes the child's real,
/// post-exec fd table.
///
/// **Ablated**: temporarily removed the `set_cloexec` calls `OpenPty::new`
/// added -- failed, terminal B's own fd table contained a `/dev/ptmx`
/// entry for terminal A's master, reproducing the exact defect this test
/// exists to prevent. Restored, re-ran, green.
#[test]
fn a_second_terminals_child_inherits_no_descriptor_for_the_first_terminals_pty_master() {
    let _real_process_slot = crate::test_support::RealProcessLimiter::acquire();
    let root = test_root("no-cross-terminal-master-inheritance");
    let project = project_session(ProjectId::for_test(1), &root);
    let mut runtime = TerminalRuntime::new();

    let spec_a = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell A", &root, "/bin/sh");
    let (terminal_a, _events) = runtime
        .launch_project_shell(&project, spec_a)
        .expect("first plain shell launch should succeed");

    let spec_b = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell B", &root, "/bin/sh");
    let (terminal_b, _events) = runtime
        .launch_project_shell(&project, spec_b)
        .expect("second plain shell launch should succeed");
    let pid_b = runtime
        .sessions
        .get(&terminal_b.id)
        .expect("just-launched session must be present")
        .child
        .id();

    let inherited_masters: Vec<_> = open_fd_targets(pid_b)
        .into_iter()
        .filter(|target| target == Path::new("/dev/ptmx"))
        .collect();
    assert!(
        inherited_masters.is_empty(),
        "the second terminal's real child must not hold any descriptor for the first \
         terminal's PTY master -- found {} such descriptor(s) in /proc/{pid_b}/fd",
        inherited_masters.len()
    );

    let handle_a = TerminalRuntimeHandle::new(terminal_a.id.clone(), project.id().clone());
    let handle_b = TerminalRuntimeHandle::new(terminal_b.id.clone(), project.id().clone());
    let request = TerminationRequest {
        source: TerminationRequestSource::TestHarness,
        reason: BoundedRuntimeSummary::new("no-cross-terminal-master-inheritance test cleanup"),
    };
    let _ = runtime.request_terminate(
        &handle_a,
        request.clone(),
        Duration::from_secs(2),
        Duration::from_secs(2),
    );
    let _ = runtime.request_terminate(
        &handle_b,
        request,
        Duration::from_secs(2),
        Duration::from_secs(2),
    );
    cleanup_root(root);
}

/// Review 579: a sibling `fork` on another thread, landing in the window
/// between `posix_openpt`/`open` and this process's own `set_cloexec`
/// (before this fix, between `openpty` and a follow-up `fcntl`), inherits
/// a PTY fd without close-on-exec -- and since the child typically
/// `exec`s immediately, the inherited copy survives that `exec` and
/// persists for the rest of the child's life, crossing RFC-009's own
/// terminal security boundary. Hard-bounded, all of it, after an
/// unbounded first attempt at this same check froze a shared desktop
/// during development: at most 4 concurrent children, each living only
/// 50ms, the whole check capped by **wall clock** (2s) rather than a
/// fixed iteration count that could balloon on a slow machine, and the
/// holder scan narrowed to *only this test's own tracked child pids* --
/// never a scan of the whole system's `/proc`.
///
/// Detection: whether a child's `/proc/<pid>/fd/<n>` readlink target is
/// literally the text `/dev/ptmx`. Not an fd identity check (`fstat`
/// dev/ino) -- every fd ever opened through `/dev/ptmx` reports that
/// device node's own *static* identity regardless of which distinct pty
/// instance it represents, confirmed by hand (`stat -L /dev/ptmx`), so an
/// identity match would report a "leak" on every single sample
/// regardless of whether anything actually leaked. A plain `sleep`
/// binary has no legitimate reason to ever hold a `/dev/ptmx` fd at all,
/// so any match proves inheritance regardless of which instance --
/// **once the child has actually `exec`ed into it**, which is its own,
/// separate check below.
///
/// **Quarantined and un-quarantined the same day, review 583: the CI-only
/// failure was this test's own premise, not the product fix.**
/// `FD_CLOEXEC` is honoured at `execve`, not at `fork` -- a forked-but-
/// not-yet-`exec`ed child's `/proc/<pid>/fd` still lists a properly
/// close-on-exec fd, because nothing has reached the point where the
/// kernel acts on the flag yet. Checking fd presence alone could not tell
/// "leaked" apart from "about to vanish, exactly as intended"; only
/// whether the child has already `exec`ed can, which is what
/// `process_comm` below checks. On a 2-4 vCPU CI runner the fork-to-exec
/// window is wide enough, relative to this test's own scan cadence, to
/// land inside it routinely; on this project's own 32-core development
/// machine it almost never did, which is why this never reproduced
/// locally. The pid-reuse theory raised first was independently
/// disproven (the recorded start time matched across every report), and
/// stays fixed below since it is a real, separate correctness property,
/// orthogonal to this one. **Re-ablated with the comm check in place**,
/// against the real pre-fix `pty.rs`: still fails loudly (2,974 leaks,
/// every one explicitly past its own `exec`), confirming the new gate
/// did not become vacuous and independently re-confirming the original
/// defect really did persist for the child's whole life, not only for a
/// fork-to-exec instant. Full account in
/// `rfcs/handoffs/test-process-leak.md`'s own dated entry.
#[test]
fn no_concurrently_forked_sibling_inherits_a_pty_master_fd() {
    use std::os::fd::AsRawFd;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    const MAX_CONCURRENT_CHILDREN: usize = 4;
    let deadline = std::time::Instant::now() + Duration::from_secs(2);

    let keep_forking = Arc::new(AtomicBool::new(true));
    let fork_count = Arc::new(AtomicUsize::new(0));
    // `(pid, start_time)`, not a bare pid: a bare pid list is vulnerable to
    // a kernel reusing a reaped child's pid for an unrelated process
    // before this test's own scan loop gets back around to it, which
    // would misreport that unrelated process's own, entirely legitimate
    // `/dev/ptmx` fd (e.g. a *different*, concurrently-running test's own
    // real terminal) as this test's leak. `start_time` (the kernel's own
    // per-process monotonic creation tick, `/proc/<pid>/stat` field 22)
    // is recorded the instant this test spawns the child and re-checked
    // at scan time; a mismatch means the pid was recycled, not leaked into.
    let known_children: Arc<Mutex<Vec<(u32, u64)>>> = Arc::new(Mutex::new(Vec::new()));

    let forker_flag = keep_forking.clone();
    let forker_count = fork_count.clone();
    let forker_children = known_children.clone();
    let forker = std::thread::spawn(move || {
        let mut children: Vec<std::process::Child> = Vec::new();
        while forker_flag.load(Ordering::Relaxed) {
            children.retain_mut(|child| !matches!(child.try_wait(), Ok(Some(_))));
            if children.len() < MAX_CONCURRENT_CHILDREN {
                if let Ok(child) = std::process::Command::new("sleep").arg("0.05").spawn() {
                    forker_count.fetch_add(1, Ordering::Relaxed);
                    if let Some(start_time) = process_start_time(child.id()) {
                        forker_children
                            .lock()
                            .unwrap()
                            .push((child.id(), start_time));
                    }
                    children.push(child);
                }
            } else {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        for mut child in children {
            let _ = child.wait();
        }
    });

    let mut leaks = Vec::new();
    let mut iterations = 0usize;
    while std::time::Instant::now() < deadline {
        iterations += 1;
        let pty = super::pty::OpenPty::new(TerminalDimensions::default()).expect("open pty");
        let master = pty.into_master();
        let _ = master.as_raw_fd(); // kept alive only to hold the master open briefly

        let candidates: Vec<(u32, u64)> = known_children.lock().unwrap().clone();
        for (pid, recorded_start_time) in candidates {
            // Re-verify identity before trusting the fd scan at all: if
            // the pid no longer exists, or now belongs to a process with
            // a different start time, it is not the child this test
            // spawned, regardless of what its `/proc/<pid>/fd` shows.
            if process_start_time(pid) != Some(recorded_start_time) {
                continue;
            }
            // Review 583: `FD_CLOEXEC` is honoured at `execve`, not at
            // `fork` -- a forked-but-not-yet-`exec`ed child's `/proc/
            // <pid>/fd` still lists a properly close-on-exec fd, because
            // nothing has reached the point where the kernel actually
            // acts on the flag yet. Checking fd presence alone cannot
            // tell "leaked" apart from "about to vanish, exactly as
            // intended" -- only whether the child has *already* exec'd
            // can. `/proc/<pid>/comm` says so directly: a child still
            // mid-fork carries this test binary's own name, not `sleep`.
            if process_comm(pid).as_deref() != Some("sleep") {
                continue;
            }
            let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
                continue; // already exited
            };
            for fd_entry in fds.flatten() {
                if std::fs::read_link(fd_entry.path())
                    .is_ok_and(|link| link.to_string_lossy() == "/dev/ptmx")
                {
                    leaks.push(format!(
                        "iteration {iterations}: child pid={pid} (start_time={recorded_start_time}, \
                         already exec'd into sleep) fd={:?} is /dev/ptmx -- a plain `sleep` binary \
                         never opens this itself",
                        fd_entry.file_name()
                    ));
                }
            }
        }
        drop(master);
    }

    keep_forking.store(false, Ordering::Relaxed);
    let total_forks = fork_count.load(Ordering::Relaxed);
    forker.join().unwrap();

    assert!(
        leaks.is_empty(),
        "{} forked sibling(s) inherited a PTY master fd across {iterations} iterations against \
         {total_forks} forks: {:?}",
        leaks.len(),
        &leaks[..leaks.len().min(5)]
    );
}

/// The kernel's own per-process creation tick (`/proc/<pid>/stat` field
/// 22, "starttime"), used as a cheap, reliable process identity check: a
/// pid can be recycled by the kernel, but two processes that ever
/// actually coexisted can never share both the same pid and the same
/// start time. Parsed past the last `)` rather than by a fixed field
/// index from the start -- `comm` (field 2) is the one field that can
/// itself contain spaces or parentheses, and `proc(5)` itself recommends
/// this as the robust way to skip past it.
fn process_start_time(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after_comm = stat.rsplit_once(')')?.1;
    after_comm.split_whitespace().nth(19)?.parse().ok()
}

/// `/proc/<pid>/comm` -- the kernel's own record of the executable
/// currently running as `pid`, already trimmed of its own trailing
/// newline by the kernel. Review 583's own discriminator: a process that
/// has `fork`ed but not yet `exec`ed still carries its *parent's* comm,
/// not the name of whatever it is about to become.
fn process_comm(pid: u32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|comm| comm.trim().to_string())
}

/// Review 625's own named experiment, decisive before any repair: review
/// 623's libproc datum (`proc_pidinfo`/`proc_listallpids` both blind to a
/// live, signalable PTY child, uniform across 13 real firings) could mean
/// libproc cannot see *this crate's PTY children specifically* (the
/// difference would then be inside `spawn_pty_child` -- `setsid`,
/// `TIOCSCTTY`, or review 614's own `fcntl` loop), or it could mean
/// libproc cannot see *any child this process spawns*, which is a
/// different repair (the enumeration mechanism itself would need
/// replacing, not debugging). A plain, PTY-less child
/// (`std::process::Command::spawn`, no `setsid`, no `TIOCSCTTY`) and a
/// normal PTY child are queried the identical way, side by side, in the
/// same real run -- not two separate runs that could each be measuring a
/// different moment of CI contention.
///
/// A third, non-libproc view of the same question:
/// `sysctl(CTL_KERN, KERN_PROC, KERN_PROC_PID, pid)`. `CTL_KERN`,
/// `KERN_PROC` and `KERN_PROC_PID` are all in Apple's own `libc` crate
/// (confirmed against real Apple targets the standalone-crate way, the
/// same method this project already uses for every macOS-only syscall
/// this session added); `kinfo_proc`, the struct the real kernel would
/// fill in, is **not** -- confirmed the same way. Review 625 asked for it
/// declared by hand, the `ptsname_r` precedent (`pty.rs`) for a real
/// symbol `libc` omits. This experiment deliberately does **not** declare
/// it: `kinfo_proc`'s own real layout is a large, nested, version-stable
/// but entirely unverified-here struct, and getting a hand-reconstructed
/// field layout wrong (not merely a wrong numeric constant, `ptsname_r`'s
/// own rejected alternative) risks reading garbage silently on real
/// hardware this project cannot reach to check. The question this
/// experiment asks -- *does the kernel have a record of this pid at
/// all* -- does not need any field inside the struct: `sysctl` always
/// writes the same fixed, non-negotiable size for a pid it has a record
/// of, and reports exactly `0` bytes (or an error) when it does not. An
/// oversized, untyped byte buffer as `oldp` answers that question
/// completely, without parsing a single field of a struct this project
/// has no way to verify.
///
/// Proposes nothing. Prints both children's three-way answer; asserts
/// nothing about what they say.
#[test]
#[cfg(target_os = "macos")]
fn libproc_visibility_plain_child_vs_pty_child_and_a_non_libproc_view() {
    /// SAFETY: `kill` with signal `0` delivers nothing; `proc_pidinfo`'s
    /// `info` is a plain, fully-zeroed `proc_bsdinfo` the call writes
    /// into, `size` matches its own real size exactly; `sysctl`'s own
    /// `buffer` is valid and sized as declared for the duration of the
    /// call.
    ///
    /// Review 626's own two required additions: the written length is
    /// reported as its own datum (distinct from an error -- with an
    /// oversized buffer `ENOMEM` cannot occur, so "failed", "0 bytes"
    /// and "N bytes" are the whole outcome space, and a plausible N is
    /// itself a sanity check that this is really talking to the call it
    /// thinks it is); and, for `dump_hex_prefix` callers only, the first
    /// 64 raw bytes are printed as hex -- not parsed as any field, read
    /// back only as opaque bytes, so this is not the struct-layout risk
    /// this function's own doc comment above already declined. If
    /// `is_zombie` ever needs replacing, this dump lets a future reader
    /// learn `kinfo_proc`'s real layout **off the real hardware** instead
    /// of reconstructing it from headers -- the plain child only, which
    /// is expected to have a record; the PTY child may not.
    fn describe_pid_three_ways(pid: libc::pid_t, dump_hex_prefix: bool) -> String {
        let kill_result = unsafe { libc::kill(pid, 0) };
        let kill_label = if kill_result == 0 {
            "exists/signalable".to_owned()
        } else {
            format!("{:?}", std::io::Error::last_os_error())
        };

        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let proc_pidinfo_result = unsafe {
            libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&raw mut info).cast(), size)
        };
        let proc_pidinfo_label = if proc_pidinfo_result == size {
            "found".to_owned()
        } else {
            format!("failed: {:?}", std::io::Error::last_os_error())
        };

        let in_pid_list = list_all_pids().map(|pids| pids.contains(&pid));
        let in_pid_list_label = match in_pid_list {
            Some(true) => "yes".to_owned(),
            Some(false) => "no".to_owned(),
            None => "list_all_pids itself failed".to_owned(),
        };

        let mut mib: [libc::c_int; 4] = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, pid];
        // Generously over the real `struct kinfo_proc`'s own documented
        // size (a few hundred bytes on every Darwin release this
        // project has read about) -- see this function's own doc
        // comment for why the contents are never parsed.
        let mut buffer = vec![0_u8; 4096];
        let mut written_len: libc::size_t = buffer.len();
        let sysctl_result = unsafe {
            libc::sysctl(
                mib.as_mut_ptr(),
                mib.len() as libc::c_uint,
                buffer.as_mut_ptr().cast(),
                &raw mut written_len,
                std::ptr::null_mut(),
                0,
            )
        };
        let sysctl_label = if sysctl_result != 0 {
            format!("failed: {:?}", std::io::Error::last_os_error())
        } else if written_len == 0 {
            "0 bytes written (no record)".to_owned()
        } else {
            format!("{written_len} bytes written (found)")
        };

        let hex_prefix = if dump_hex_prefix && sysctl_result == 0 && written_len > 0 {
            let prefix_len = written_len.min(64);
            let hex = buffer[..prefix_len]
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" ");
            format!("; first {prefix_len} bytes (hex): {hex}")
        } else {
            String::new()
        };

        format!(
            "kill={kill_label}; proc_pidinfo={proc_pidinfo_label}; in_proc_listallpids=\
             {in_pid_list_label}; sysctl(KERN_PROC_PID)={sysctl_label}{hex_prefix}"
        )
    }

    let mut plain_child = std::process::Command::new("/bin/sleep")
        .arg("30")
        .spawn()
        .expect("a plain, PTY-less child should spawn");
    let plain_pid = plain_child.id() as libc::pid_t;

    let root = test_root("libproc-visibility");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    let pty_pid = runtime
        .session(&handle)
        .expect("the just-launched session should still be findable")
        .child
        .id() as libc::pid_t;

    eprintln!(
        "[libproc-visibility] plain child (pid {plain_pid}): {}",
        describe_pid_three_ways(plain_pid, true)
    );
    eprintln!(
        "[libproc-visibility] pty child (pid {pty_pid}): {}",
        describe_pid_three_ways(pty_pid, false)
    );

    let _ = plain_child.kill();
    let _ = plain_child.wait();
    let _ = runtime.write_input(&handle, b"exit\n");
    let _ = runtime.wait_for_exit(&handle, Duration::from_secs(5));
    cleanup_root(root);
}

// RFC-080 slice A: the sweep that repeats, and the two readings behind "confirmed empty".

/// Waits for the line another process writes to `path`, and returns it trimmed.
fn wait_for_line_in(path: &Path) -> String {
    let started = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && text.ends_with('\n')
        {
            return text.trim().to_owned();
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{path:?} never appeared"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// RFC-080 D7 item 1. A member that ignores `SIGHUP` forks a child after the
/// first pass has enumerated the session and before it signals, so that pass
/// cannot reach the child. A later pass must.
#[test]
fn a_child_forked_after_a_pass_enumerated_the_session_is_killed_by_a_later_pass() {
    use std::cell::{Cell, RefCell};
    use std::io::Write;
    use std::rc::Rc;

    let root = CleanupOnDrop(test_root("sweep-late-fork"));
    // A script file, not typed text: macOS's `/bin/sh` is an interactive bash with history
    // expansion.
    let script = root.join("member.sh");
    std::fs::write(
        &script,
        "trap '' HUP\n\
         echo ready > \"$1/ready\"\n\
         while [ ! -e \"$1/go\" ]; do sleep 0.01; done\n\
         sleep 30 &\n\
         echo $! > \"$1/child\"\n\
         wait\n",
    )
    .expect("the member script should be written");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let command = format!("sh '{}' '{}' &\n", script.display(), root.display());
    runtime
        .write_input(&handle, command.as_bytes())
        .expect("the member should start");
    wait_for_line_in(&root.join("ready"));

    // Each pass's number and the members it was about to signal.
    type PassLog = Vec<(usize, Vec<libc::pid_t>)>;
    let passes: Rc<RefCell<PassLog>> = Rc::default();
    let child: Rc<Cell<libc::pid_t>> = Rc::default();
    let hook = super::termination::set_sweep_test_hook({
        let (passes, child, root) = (Rc::clone(&passes), Rc::clone(&child), root.0.clone());
        move |pass, members| {
            passes.borrow_mut().push((pass, members.to_vec()));
            if pass == 1 {
                std::fs::write(root.join("go"), "go\n").expect("cue the fork");
                child.set(
                    wait_for_line_in(&root.join("child"))
                        .parse()
                        .expect("the child's pid"),
                );
            }
        }
    });
    let events = runtime
        .request_terminate(
            &handle,
            TerminationRequest {
                source: TerminationRequestSource::TestHarness,
                reason: BoundedRuntimeSummary::new("a fork between enumeration and signals"),
            },
            Duration::from_millis(100),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");
    drop(hook);

    let child = child.get();
    let passes = passes.borrow();
    // Written to the stream itself, so a passing run's trace reaches the CI log.
    let say = |line: String| {
        let _ = std::io::stderr().write_all(format!("[rfc-080-sweep] {line}\n").as_bytes());
    };
    for (pass, members) in passes.iter() {
        say(format!("pass {pass} signals {members:?}"));
    }
    say(format!("child forked during pass 1: {child}"));
    for event in &events {
        match event {
            TerminalRuntimeEvent::SessionConfirmedEmpty { confirmed, .. } => {
                say(format!("confirmed={confirmed}"));
            }
            TerminalRuntimeEvent::Terminated { outcome, .. } => say(format!("outcome={outcome:?}")),
            _ => {}
        }
    }

    assert!(child > 1, "the hook must have run and made the member fork");
    assert!(
        !passes[0].1.contains(&child),
        "test precondition: the child was forked after pass 1's enumeration"
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the sweep must end with the session confirmed empty: {events:?}"
    );
    assert!(passes.len() >= 2, "one pass cannot be enough: {passes:?}");
    assert!(
        passes[1..]
            .iter()
            .any(|(_, members)| members.contains(&child)),
        "a later pass of the sweep, not `Drop`, must be what signalled child {child}: {passes:?}"
    );
    assert!(
        !crate::runtime::terminal::process_is_alive(child as u32),
        "the child forked during pass 1 must be dead after the close"
    );
}

/// RFC-080 D7 item 2: every pair of readings, with and without a signal
/// between them. One combination confirms.
#[test]
fn only_two_empty_readings_with_no_signal_between_confirm_a_session_empty() {
    let readings: [(&str, Option<&[libc::pid_t]>); 3] = [
        ("failed", None),
        ("empty", Some(&[])),
        ("occupied", Some(&[7])),
    ];
    let mut confirming = Vec::new();
    for (first_name, first) in readings {
        for (second_name, second) in readings {
            for signal_between in [false, true] {
                if super::termination::decide_session_confirmed(first, second, signal_between) {
                    confirming.push((first_name, second_name, signal_between));
                }
            }
        }
    }
    assert_eq!(
        confirming,
        [("empty", "empty", false)],
        "(first reading, second reading, signal between) that confirmed"
    );
}

/// A fresh terminal with one real background job: the runtime, the session id and the job's pid.
fn shell_with_a_background_job(name: &str) -> (CleanupOnDrop, TerminalRuntime, libc::pid_t, u32) {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;
    runtime
        .write_input(&handle, b"sleep 300 & echo BGPID=$!\n")
        .expect("backgrounded sleep command should write to PTY");
    let job = read_until_parsed(&mut runtime, &handle, parse_bgpid).unwrap_or_else(|output| {
        panic!(
            "the job's pid should be parseable; captured: {}",
            String::from_utf8_lossy(&output)
        )
    });
    assert!(
        crate::runtime::terminal::process_is_alive(job),
        "test precondition: the background job is alive"
    );
    (root, runtime, session_id, job)
}

/// Sweeps a real session while its first `failures` enumerations fail.
fn sweep_survives_failed_enumerations(name: &str, failures: usize) {
    let (_root, _runtime, session_id, job) = shell_with_a_background_job(name);

    let forced = super::launch::fail_next_enumerations(failures);
    let report = super::termination::sweep_session(
        session_id,
        Instant::now() + Duration::from_secs(2),
        &mut Vec::new(),
    );
    assert_eq!(
        forced.left(),
        0,
        "test precondition: the sweep met every forced failure"
    );
    drop(forced);

    assert!(
        !crate::runtime::terminal::process_is_alive(job),
        "a failed reading must be retried, not read as an empty session; job {job} survived: \
         {report:?}"
    );
    assert!(
        report.signals_sent >= 1,
        "somebody was signalled: {report:?}"
    );
    assert!(
        report.confirmed,
        "and the session then read empty: {report:?}"
    );
}

/// RFC-080 D7 item 3: the first enumeration fails and the next is real.
#[test]
fn a_sweep_whose_first_enumeration_fails_still_kills_the_survivor() {
    sweep_survives_failed_enumerations("sweep-one-failed-reading", 1);
}

/// RFC-080 D4: two failures in a row. If a failed reading were read as
/// "nobody", these two would be the two empty readings that confirm.
#[test]
fn a_sweep_whose_first_two_enumerations_fail_still_kills_the_survivor() {
    sweep_survives_failed_enumerations("sweep-two-failed-readings", 2);
}

/// RFC-080 D4: if every reading up to the deadline fails, the answer is "not
/// confirmed", and nothing is signalled blind.
#[test]
fn a_session_that_cannot_be_read_before_the_deadline_is_not_confirmed() {
    let (_root, _runtime, session_id, job) = shell_with_a_background_job("sweep-unreadable");

    let forced = super::launch::fail_next_enumerations(usize::MAX);
    let report = super::termination::sweep_session(
        session_id,
        Instant::now() + Duration::from_millis(100),
        &mut Vec::new(),
    );
    drop(forced);

    assert!(!report.confirmed, "{report:?}");
    assert_eq!((report.signals_sent, report.passes), (0, 0), "{report:?}");
    assert!(
        crate::runtime::terminal::process_is_alive(job),
        "nothing was signalled, so the job is still there"
    );
}

/// Review 733: D2 as `request_terminate` uses it. The first reading of the
/// close is forced to say "nobody" while a job is alive. The close must not
/// believe it.
///
/// The shell exits before the close, so that nothing but the second reading
/// stands between that one wrong reading and `confirmed: true`: on macOS a
/// leader that still exists would also have held the close back.
#[test]
fn a_close_whose_first_reading_is_wrongly_empty_still_kills_the_job() {
    use std::cell::RefCell;
    use std::rc::Rc;

    let root = CleanupOnDrop(test_root("close-forced-empty"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;
    let job = spawn_hup_immune_job(&mut runtime, &handle, &root, "job");
    runtime
        .write_input(&handle, b"exit\n")
        .expect("exit should write to PTY");
    // Read while waiting: a macOS shell can wait in `proc_exit` for its output to be taken.
    let started = Instant::now();
    while crate::runtime::terminal::process_is_alive(session_id as u32) {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "test precondition: the shell never exited"
        );
        let _ = runtime.read_available_bounded_for(&handle, Duration::from_millis(10), 16 * 1024);
    }
    assert!(
        crate::runtime::terminal::process_is_alive(job as u32),
        "test precondition: the job outlives the shell"
    );

    let signalled: Rc<RefCell<Vec<libc::pid_t>>> = Rc::default();
    let hook = super::termination::set_sweep_test_hook({
        let signalled = Rc::clone(&signalled);
        move |_, members| signalled.borrow_mut().extend_from_slice(members)
    });
    let forced = super::launch::empty_next_enumerations(1);
    let events = runtime
        .request_terminate(
            &handle,
            TerminationRequest {
                source: TerminationRequestSource::TestHarness,
                reason: BoundedRuntimeSummary::new("a first reading that wrongly finds nobody"),
            },
            Duration::from_millis(100),
            Duration::from_secs(2),
        )
        .expect("termination request should complete");
    assert_eq!(forced.left(), 0, "the forced reading must have been taken");
    drop(hook);

    assert!(
        signalled.borrow().contains(&job),
        "the close's own sweep, not `Drop`, must signal job {job}: {events:?}"
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::TerminationTimedOut {
            handle: handle.clone(),
            after_signal: TerminationSignal::Sighup,
        }),
        "one empty reading must not end the first wait: {events:?}"
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "the session must be confirmed empty, by real readings: {events:?}"
    );
    assert!(
        !crate::runtime::terminal::process_is_alive(job as u32),
        "job {job} must be dead after the close"
    );
}

/// Review 733: D2 as the sweep uses it, with its first reading forced to say
/// "nobody" while a job is alive.
#[test]
fn a_sweep_whose_first_reading_is_wrongly_empty_still_kills_the_job() {
    let (_root, runtime, session_id, job) = shell_with_a_background_job("sweep-forced-empty");
    let forced = super::launch::empty_next_enumerations(1);
    let report = super::termination::sweep_session(
        session_id,
        Instant::now() + Duration::from_secs(5),
        &mut Vec::new(),
    );
    assert_eq!(forced.left(), 0, "the forced reading must have been taken");
    drop(forced);

    assert!(
        !crate::runtime::terminal::process_is_alive(job),
        "one empty reading must not end the sweep; job {job} survived: {report:?}"
    );
    assert!(report.confirmed, "{report:?}");
    assert!(report.signals_sent >= 1, "{report:?}");
    drop(runtime);
}

/// Starts a background job that ignores `SIGHUP`, and returns its pid once the
/// trap is in place.
fn spawn_hup_immune_job(
    runtime: &mut TerminalRuntime,
    handle: &TerminalRuntimeHandle,
    root: &Path,
    name: &str,
) -> libc::pid_t {
    let pid_file = root.join(name);
    // The job writes its own pid after the trap, so no `$!` is needed: macOS's `/bin/sh` expands
    // `!` as history.
    let command = format!(
        "sh -c 'trap \"\" HUP; echo $$ > \"$0\"; exec sleep 300' '{}' &\n",
        pid_file.display()
    );
    runtime
        .write_input(handle, command.as_bytes())
        .expect("the job should start");
    wait_for_line_in(&pid_file)
        .parse()
        .expect("the job's own pid")
}

/// Review 733: the signal cap binds. Two jobs and a cap of one: one signal is
/// sent, and the sweep then only watches until its deadline.
#[test]
fn a_sweep_sends_no_more_signals_than_its_cap_and_does_not_confirm() {
    let root = CleanupOnDrop(test_root("sweep-signal-cap"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;
    // `HUP`-immune, so that the shell's own death, if it takes the one signal, kills neither.
    let jobs = [
        spawn_hup_immune_job(&mut runtime, &handle, &root, "first"),
        spawn_hup_immune_job(&mut runtime, &handle, &root, "second"),
    ];

    let report = super::termination::sweep_session_with_signal_cap(
        session_id,
        Instant::now() + Duration::from_millis(200),
        &mut Vec::new(),
        1,
    );

    assert_eq!(report.signals_sent, 1, "{report:?}");
    assert_eq!(report.passes, 1, "{report:?}");
    assert!(!report.confirmed, "{report:?}");
    let left: Vec<libc::pid_t> = jobs
        .into_iter()
        .filter(|job| crate::runtime::terminal::process_is_alive(*job as u32))
        .collect();
    assert!(!left.is_empty(), "one signal cannot have killed both jobs");
    for job in left {
        // SAFETY: a positive pid this test has just seen alive: its own job.
        unsafe { libc::kill(job, libc::SIGKILL) };
    }
}

// RFC-080 slice B.

/// A terminal whose shell has started a member that ignores `SIGHUP` and, once `go` appears in the
/// returned directory, forks a child and writes that child's pid to `child`.
fn terminal_with_a_member_that_forks_on_cue(
    name: &str,
) -> (CleanupOnDrop, TerminalRuntime, TerminalRuntimeHandle) {
    let root = CleanupOnDrop(test_root(name));
    let script = root.join("member.sh");
    std::fs::write(
        &script,
        "trap '' HUP\n\
         echo ready > \"$1/ready\"\n\
         while [ ! -e \"$1/go\" ]; do sleep 0.01; done\n\
         sleep 30 &\n\
         echo $! > \"$1/child\"\n\
         wait\n",
    )
    .expect("the member script should be written");
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let command = format!("sh '{}' '{}' &\n", script.display(), root.display());
    runtime
        .write_input(&handle, command.as_bytes())
        .expect("the member should start");
    wait_for_line_in(&root.join("ready"));
    (root, runtime, handle)
}

/// Review 733 round 2: the arm of `request_terminate` that follows an unconfirmed sweep. A child
/// is forked after the only pass has enumerated the session, the pass outlasts the deadline, and
/// the final arm's first reading is forced to say "nobody". The child is alive, so the close must
/// not report a confirmed session.
#[test]
fn a_close_that_ran_out_of_time_does_not_confirm_on_one_empty_reading() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    const SIGKILL_TIMEOUT: Duration = Duration::from_millis(100);

    let (root, mut runtime, handle) = terminal_with_a_member_that_forks_on_cue("final-arm");
    let child: Rc<Cell<libc::pid_t>> = Rc::default();
    let forced: Rc<RefCell<Option<super::launch::ForcedReadingsGuard>>> = Rc::default();
    let hook = super::termination::set_sweep_test_hook({
        let (child, forced, root) = (Rc::clone(&child), Rc::clone(&forced), root.0.clone());
        move |_, _| {
            // Once: `Drop`, inside the same call, may sweep this session again.
            if child.get() != 0 {
                return;
            }
            std::fs::write(root.join("go"), "go\n").expect("cue the fork");
            child.set(
                wait_for_line_in(&root.join("child"))
                    .parse()
                    .expect("the child's pid"),
            );
            std::thread::sleep(SIGKILL_TIMEOUT * 3);
            // The sweep has no reading left to take: the next one is the final arm's first.
            forced.replace(Some(super::launch::empty_next_enumerations(1)));
        }
    });
    let events = runtime
        .request_terminate(
            &handle,
            TerminationRequest {
                source: TerminationRequestSource::TestHarness,
                reason: BoundedRuntimeSummary::new("a close that runs out of time"),
            },
            Duration::from_millis(100),
            SIGKILL_TIMEOUT,
        )
        .expect("termination request should complete");
    drop(hook);

    assert!(child.get() > 1, "the hook must have run");
    assert_eq!(
        forced.borrow().as_ref().expect("the hook set it").left(),
        0,
        "the forced reading must have been taken"
    );
    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: false,
        }),
        "child {} was alive, so one empty reading must not confirm: {events:?}",
        child.get()
    );
}

/// Review 733: the final arm is reached two ways, and says which.
#[test]
fn the_final_arm_summary_says_which_of_its_two_events_happened() {
    use super::termination::orphaned_unknown_summary;

    let late = orphaned_unknown_summary(true, false);
    let status_only = orphaned_unknown_summary(true, true);
    assert_eq!(
        late,
        "session confirmed empty only after the grace period had already expired"
    );
    assert_eq!(
        status_only,
        "the sweep confirmed the session empty, but the wait for the leader's exit status then \
         ran out"
    );
    for sweep_confirmed in [false, true] {
        assert_eq!(
            orphaned_unknown_summary(false, sweep_confirmed),
            "session still has live process(es) after SIGKILL and the grace period"
        );
    }
}

/// The first of those two events, through `request_terminate`: the pass outlasts the deadline, so
/// the sweep never confirms, and the session is empty when the final arm reads it.
#[test]
fn a_session_emptied_only_after_the_deadline_is_reported_as_that() {
    let (_root, mut runtime, handle) = terminal_with_a_member_that_forks_on_cue("emptied-late");
    let hook = super::termination::set_sweep_test_hook(|_, members| {
        for &pid in members {
            // SAFETY: members of this test's own session, listed a moment ago.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
        std::thread::sleep(Duration::from_millis(300));
    });
    let events = runtime
        .request_terminate(
            &handle,
            TerminationRequest {
                source: TerminationRequestSource::TestHarness,
                reason: BoundedRuntimeSummary::new("emptied after the deadline"),
            },
            Duration::from_millis(100),
            Duration::from_millis(100),
        )
        .expect("termination request should complete");
    drop(hook);

    assert!(
        events.contains(&TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed: true,
        }),
        "{events:?}"
    );
    assert_eq!(
        events.last(),
        Some(&TerminalRuntimeEvent::Terminated {
            handle,
            outcome: TerminationOutcome::OrphanedUnknown {
                summary: BoundedRuntimeSummary::new(
                    "session confirmed empty only after the grace period had already expired"
                ),
            },
        })
    );
}

/// Review 734: which ids a sweep may target. Pure on purpose: the refusal itself is not exercised
/// with a real id of 1, which would signal real processes if the refusal were ever removed.
#[test]
fn only_a_session_id_above_one_may_be_signalled() {
    use super::termination::session_id_may_be_signalled;

    for id in [libc::pid_t::MIN, -1, 0, 1] {
        assert!(!session_id_may_be_signalled(id), "{id} must be refused");
    }
    for id in [2, 4242, libc::pid_t::MAX] {
        assert!(session_id_may_be_signalled(id), "{id} must be allowed");
    }
}

/// Review 734: `Drop`'s grace ends only on two empty readings. The first reading of the drop is
/// forced to say "nobody" while a `SIGHUP`-immune job is alive; the job must still die, through
/// `Drop`'s own sweep. The guard that `Drop` carries in tests panics if it does not.
#[test]
fn a_drop_whose_first_reading_is_wrongly_empty_still_kills_the_job() {
    let (root, mut runtime, _handle, _session_id, job) =
        shell_with_a_hup_immune_job("drop-forced-empty");
    let forced = super::launch::empty_next_enumerations(1);
    let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.sessions.clear();
    }));
    let left = forced.left();
    drop(forced);
    let alive = crate::runtime::terminal::process_is_alive(job as u32);
    if alive {
        // SAFETY: a positive pid this test has just seen alive: its own job.
        unsafe { libc::kill(job, libc::SIGKILL) };
    }
    drop(root);

    assert_eq!(left, 0, "the forced reading must have been taken");
    assert!(
        dropped.is_ok(),
        "`Drop`'s guard fired: one empty reading ended its grace and nothing swept"
    );
    assert!(!alive, "job {job} must be dead after the drop");
}

/// A terminal with one `SIGHUP`-immune job in its session.
fn shell_with_a_hup_immune_job(
    name: &str,
) -> (
    CleanupOnDrop,
    TerminalRuntime,
    TerminalRuntimeHandle,
    libc::pid_t,
    libc::pid_t,
) {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;
    let job = spawn_hup_immune_job(&mut runtime, &handle, &root, "job");
    (root, runtime, handle, session_id, job)
}

/// Review 734: `Drop` calls the shared sweep, not a pass of its own. A member forks on cue from
/// the sweep's hook, so only the sweep can show it: the hook must run, a later pass must list the
/// child, and the child must be dead.
#[test]
fn a_drop_runs_the_sweep_that_repeats() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    let (root, mut runtime, _handle) = terminal_with_a_member_that_forks_on_cue("drop-sweep");
    let child: Rc<Cell<libc::pid_t>> = Rc::default();
    type PassLog = Vec<(usize, Vec<libc::pid_t>)>;
    let passes: Rc<RefCell<PassLog>> = Rc::default();
    let hook = super::termination::set_sweep_test_hook({
        let (child, passes, root) = (Rc::clone(&child), Rc::clone(&passes), root.0.clone());
        move |pass, members| {
            passes.borrow_mut().push((pass, members.to_vec()));
            if pass == 1 {
                std::fs::write(root.join("go"), "go\n").expect("cue the fork");
                child.set(
                    wait_for_line_in(&root.join("child"))
                        .parse()
                        .expect("the child's pid"),
                );
            }
        }
    });
    let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runtime.sessions.clear();
    }));
    drop(hook);

    let child = child.get();
    let alive = child > 1 && crate::runtime::terminal::process_is_alive(child as u32);
    if alive {
        // SAFETY: a positive pid this test has just seen alive: its own child.
        unsafe { libc::kill(child, libc::SIGKILL) };
    }
    let passes = passes.borrow();
    assert!(
        child > 1,
        "the sweep's hook never ran, so `Drop` did not sweep: {passes:?}"
    );
    assert!(dropped.is_ok(), "`Drop`'s guard fired: {passes:?}");
    assert!(passes.len() >= 2, "one pass cannot be enough: {passes:?}");
    assert!(
        passes[1..]
            .iter()
            .any(|(_, members)| members.contains(&child)),
        "a later pass must list child {child}: {passes:?}"
    );
    assert!(!alive, "child {child} must be dead after the drop");
}

mod activity;
mod exit_deadline;
mod exit_routes;
