---
title: "The leaked-child test flake and flake register — every leak cause fixed; disposition pass complete 2026-10-09"
status: "Leak fixed at the two approval call sites 2026-08-20 (request 282). **The second cause — runtime/terminal/launch.rs — FIXED 2026-08-25** (RunningTerminal now has a Drop impl); measured 3,899 leaked shells before, near-zero (the pre-existing baseline) after, across three clean full-suite runs. **A third, distinct cause found while verifying the second fix**: a backgrounded job inside a terminal gets its own process group that neither this Drop nor the production request_terminate path's process-group signal reaches — request_terminate reports Terminated/KilledAfterTimeout while the job survives, orphaned. Confirmed against both paths directly. **The job-escapes-termination defect itself — FIXED 2026-08-26, RFC-043 PR-043-B** (rfcs/handoffs/043-terminal-process-containment/): request_terminate and RunningTerminal::drop now SIGHUP the session leader first, then enumerate and SIGKILL whatever remains in the session (not the process group); measured 0 leaked processes after the 28-pane benchmark that used to leak 28, every time. **The close-confirmation dialog's wording and the audit field's own rename/rewiring — FIXED, RFC-043 PR-043-C**: the dialog now says, before the `Close` click, that anything a terminal started (including a backgrounded job) ends too; `terminal_process_groups_confirmed_empty` is renamed `terminal_session_confirmed_empty` and now reads `SessionConfirmedEmpty`'s own real, session-wide `confirmed` field directly, rather than inferring it from which `TerminationOutcome` variant the leader itself produced — a backgrounded job surviving inside the session (this document's own third cause) is exactly what that inference could not see and this rewiring now can. **What made it pool exhaustion anyway — FIXED 2026-08-26** (rfcs/handoffs/pty-master-fd-inheritance.md): every PTY master was inherited by every child this process ever spawned, so a leaked shell's blocked write into a PTY another process still held open never got EIO and never exited; masters now close on exec, so the same transient orphan now self-terminates within its own script's deadline instead of surviving indefinitely, and /dev/pts occupancy no longer rises across a run at all. This was also a production security defect (RFC-009's terminal boundary crossed by any process able to read/write another project's terminal via the inherited descriptor), not only a test-harness one. The socket flake is separate and also unfixed. **The shared-audit-store cause — FIXED 2026-08-26** (`rfcs/handoffs/audit-store-test-isolation.md`): every test now opens its own store automatically, so the one-shared-SQLite-database contention this document traced row 3 to (and confirmed rows 4 and 6 also transitively reach) can no longer occur in any test in this binary; five consecutive clean full-workspace parallel runs against a fresh `XDG_STATE_HOME`, plus a serial run, confirmed after. A related, separate, and still-open gap found while verifying this: with `XDG_STATE_HOME` unset, the suite's `transcripts/` (and `approval/`) subtrees under the developer's real state root still receive real writes during a run — the audit subtree itself is confirmed untouched, but the same class of defect exists one directory over, out of the audit-store handoff's own scope. **Test-flake-disposition pass COMPLETE 2026-10-09** (`rfcs/handoffs/test-flake-disposition.md`): eleven already-fixed rows confirmed and retired in place, eight genuinely live rows each given exactly one verdict (4 Fix, 2 Quarantine, 2 Accept), measured rate re-taken at 0 failures in 13 full-workspace runs against a ~18% baseline. See the dated disposition entry at the end of this document."
rfc_file: "none — a test-harness defect, not product behaviour"
target_milestone: "M12"
created: "2026-08-19"
---

# The leaked-child test flake

## Why this is being scheduled now

**The cause was found on 2026-08-16 and has never been fixed.** From `future-work.md`:

> `Child::drop` does not kill the process, so **any test that panics before reaching its own
> cleanup leaks a shell process**

Since then, **five distinct tests** have been reported failing intermittently under the
resulting pressure, each disclosed separately and each moved past:

| test | first reported |
| --- | --- |
| `approval::tests::channel::bind_recovers_from_a_stale_socket_file` | the original, response 213 — **row 1. Verdict, test-flake-disposition pass (2026-10-09): Accept. See the dated disposition entry.** |
| `approval::tests::coordinator::agent_run_queue_limit_is_enforced_and_only_counts_live_entries` | request 260 — **row 2. Same cause as row 5 (a real kernel scheduling gap between `drop(peer)` and the coordinator's own end observing the close), confirmed at the disposition 2026-10-07. Fixed: polls `is_still_answerable` to `false` against a bounded deadline before relying on the freed budget slot, rather than attempting the next receive on the very next line. See the dated disposition entry; retired from active tracking.** |
| `command_approval_family_produces_real_durable_audit_records_through_the_pipeline` | request 276 — **row 3. Closed by the shared-SQLite-audit-store fix (2026-08-26) -- directly observed transitively reaching `open_real_audit_store`, per the "ROOT CAUSE, CONFIRMED" section below. Confirmed by the test-flake-disposition pass (2026-10-09): no recurrence anywhere in this document in the six weeks since the fix, and the test passes in isolation. Retired from active tracking.** |
| `shell::tests::a_real_low_risk_proposal_is_received_mirrored_and_stays_queued_without_promoting` | request 296 (2026-08-24) — **row 4. Same closure as row 3: closed 2026-08-26, confirmed by the disposition pass (2026-10-09), no recurrence since. Retired from active tracking.** |
| `approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` | request 326 (2026-08-25) — **row 5. `drop(peer)` closes the socket locally; the coordinator's own end observes it on the kernel's own schedule, not instantly — a defect in the test's single post-drop assertion, not in the product. Fixed, disposition 2026-10-07: replaced with a bounded poll for `is_still_answerable` to become `false` (seconds, not milliseconds). Retired from active tracking; the recurrence sections below stay as history.** |
| `shell::tests::change_review_surface_renders_a_real_change_set_from_a_real_agent_run` | request 329 (2026-08-26) — **row 6. Candidate confirmed closed by the test-flake-disposition pass (2026-10-09): the same shared-SQLite-audit-store fix (2026-08-26) directly observed reaching it, per the "ROOT CAUSE, CONFIRMED" section's own reachability audit; no recurrence anywhere in this document since. Retired from active tracking.** |
| `shell::tests::change_review_content_view_build_cost_by_line_count_measurement` | review 338 (2026-08-26) — **not this document's own cause; see below. Fixed, `0.29.0`: rewritten as a paired ratio against a reference workload timed in the same run, so load no longer decides it; see the dated entry. Re-confirmed closed by the test-flake-disposition pass (2026-10-09): still passes, no recurrence since the fix.** |
| `shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` | `0.16.0` release gate (2026-08-28) — **row 8, PTY read timing, not process leak or audit store.** The assertion message was captured: *"the marker must be followed by a real, parseable PID"*, with the read having returned only the shell's **echo of the command line** and not yet the `descendant-pid:` line it prints. **Fixed by the test-flake-disposition pass (2026-10-09), the same shape as review 478's two backgrounded-job tests: polls the parse itself (`poll_demo_pane_until_parsed`) instead of a substring followed by a separate parse. See the dated disposition entry.** **Recurred on macOS 2026-10-20 (review 619), with the post-fix poll's *own* message, not the pre-fix one -- so the fix is in place and the poll itself timed out. Recorded as a platform recurrence, not as the Linux row reopening; see the dated entry at the end.** **Disposed, review 649 round 2 (2026-10-29): `#[cfg_attr(target_os = "macos", ignore)]`, kept active on Linux. This test's own property -- a backgrounded descendant dies on a real close -- is covered more rigorously on macOS by `tekstide-core`'s own `a_real_close_kills_a_live_hup_immune_backgrounded_job` (its job traps `SIGHUP`, so only this project's own `SIGKILL` sweep can have killed it); what fails here is this `poll_demo_pane_until_parsed` timing precondition, unrelated to termination. A release decision, revisited each release, not a closure -- see the dated entry at the end.** |
| `transcript::tests::a_live_writer_holds_an_exclusive_lock_until_it_is_dropped` | request 388 (2026-09-13) — **new test; fork-duplicated descriptor keeps an `flock` alive past the drop. Fixed in the test, see the dated entry. Confirmed by the test-flake-disposition pass (2026-10-09): still passes. Retired from active tracking.** |
| `runtime::terminal::reader::tests::local_bounded_marks_capture_failed_and_keeps_reading_when_the_transcript_is_genuinely_unwritable` and `…required_local_bounded_marks_capture_failed_stops_reading_and_stalls_the_child_without_killing_it` | request 388 (2026-09-13) — **caused by PR-050-A, not load: the two tests share `/dev/full`'s lock. First attributed to load, wrongly; see the dated entry's correction. First masked by a test mutex; fixed at response 388 by locking regular files only, and the mutex removed. Confirmed by the test-flake-disposition pass (2026-10-09): both still pass, no test mutex anywhere in the file. Retired from active tracking.** **Recurred on macOS, `…required_local_bounded_marks_capture_failed_stops_reading_and_stalls_the_child_without_killing_it` only, `macos-measurement` run [42308746398](https://github.com/nabbisen/tekstide/actions/runs/42308746398) (2026-11-06, review 660's own push, PR-076-C) — not caused by that push (the diff touched `shell.rs`, `keyboard_help.rs`, locales and docs; nothing in `runtime::terminal::reader`, confirmed by `git log -- crates/tekstide-core/src/runtime/terminal/reader/` against the pushed commit). Verbatim: *"assertion `left == right` failed: RequiredLocalBounded must stop reading entirely on capture failure -- any bytes reaching the channel after CaptureFailed would be unrecorded output making it to the display, exactly what D2's ordering guarantee exists to prevent"*, *left: 43*, *right: 0* (`reader/tests.rs:1315`) — 43 bytes drained from the channel in the 500ms post-CaptureFailed poll window where none were expected. The `gate` (Linux) job passed; only `macos-measurement` failed, and only this one test. Not yet investigated further — this is plausibly the single `tekstide-core` failure review 660's own response disclosed losing the log for one push earlier (same test's own neighborhood, same platform), but that is an unverified guess, not a confirmed match, since neither run's panic text can be compared against the other's. Not disposed; whether the 2026-10-09 "retired" verdict's own confirmation runs included `macos-measurement` or Linux only is not checked here — recorded as a live macOS recurrence either way, needing its own disposition rather than assumed covered by the earlier one.** **Second occurrence, 2026-11-07, on attempt 2 of run [42357157545](https://github.com/nabbisen/tekstide/actions/runs/42357157545) -- the `gh run rerun --failed` of commit `d09970a`, a single markdown edit containing no code at all.** Verbatim text identical to 2026-11-06's, down to the byte count: *left: 43*, *right: 0*, `reader/tests.rs:1315`, same assertion message. The identical `43` is **not** evidence of determinism -- the bytes come from a fixed fixture, so losing the race at all yields the same count; what varies is whether they reach the channel inside the 500ms post-`CaptureFailed` window. Two occurrences on two different code-free commits, both `macos-measurement`-only with `gate` green, is now enough to say this is not caused by any diff under review. **Still not disposed, and it is the one in this window that is not a timing budget**: the property is an ordering guarantee about unrecorded output reaching the display, so a load explanation has to explain how load reorders it, not merely how load makes it slow. That explanation does not exist yet, and until it does this row is open. **DISPOSED, 2026-11-08, response 665 — a named cause, by deduction from the code, not a product defect.** `ReaderTranscriptState::record_write`'s own first line (`if self.failed { return Send; }`) means every chunk read *before* the transcript's first failing write is `Send` -- correctly recorded, correctly forwarded. The loop's `Suppress { stop_reading: true }` arm exits into `wait_for_shutdown_only` on the *first* failure, so nothing can reach the channel between that failure and the test observing `CaptureFailed`. Enumerating every way a byte can reach the channel in `RequiredLocalBounded` leaves exactly one: **the write succeeded.** The 43 bytes were the echo of `write_input`'s own command line, read and successfully recorded in one chunk *before* the transcript's first write ever failed -- correctly-recorded output, not "unrecorded output making it to the display." **The test's own premise was wrong, not the reader**: it assumed the transcript is unwritable *from the first write attempt*, which does not hold on macOS, where the FIFO fixture's write-end can still succeed for a window after the read-end guard drops. Fixed in the test (`reader/tests.rs`): drain and discard whatever is already queued at the moment `CaptureFailed` is observed (legitimately pre-failure output), then assert zero *further* bytes across the 500ms window -- the property the test always meant to hold, stated correctly. **One probe sample taken** (`macos-measurement` run [42440172343](https://github.com/nabbisen/tekstide/actions/runs/42440172343), a dedicated, deliberately-forced-and-reverted test that opened the real FIFO fixture and wrote immediately after the guard dropped): `Err(TranscriptWriteError { reason: WriteFailed, ... })` -- the write failed this time, the expected/common case. **This is reassuring, not dispositive**: a single sample cannot distinguish "the race never happens" from "the race is simply rare," since by construction a race does not fire every run. Not chased further with a looped probe (many samples in one test) -- out of this round's own scope; the mechanism is already settled by deduction (the 43-byte occurrences themselves are the proof a success *can* happen), and a looped probe would only add confidence about *how often*, which this slice does not need to answer. |
| `runtime::terminal::reader::tests::the_wake_notifier_wakes_when_real_pty_output_arrives` | review of request 391 (2026-09-15) — **a race inside the test; mechanism confirmed by measurement and fixed in RFC-050 PR-050-B's first commit (2026-09-16).** The test now holds `exit` back until the first wake is observed. See the dated entries. **Confirmed by the test-flake-disposition pass (2026-10-09): still passes on Linux. Retired from active tracking there.** **Reopened for macOS (2026-10-19): the same test fails deterministically on `macos-measurement` at a different assertion -- `wait_for_exit` returns `None` where `Exited { exit_status: 0 }` is expected (`reader/tests.rs:115`). Not the 2026-09-15 race, not an intermittent. See the dated entry at the end.** **Corrected, 2026-10-21 (review 633's own run): not deterministic after all -- passed on `macos-measurement` in two of the three runs directly checked; the shell-wedged-in-`proc_exit` cause named above is unchanged, only "every run" was wrong.** **Split, review 649 round 2 (2026-10-29): the wake-fires property (this name) is unaffected by the cluster and confirmed passing on macOS; it keeps its name, stays active on every platform, and sends no `exit`. The exit-and-wait property this test used to also assert is now its own test, next row, quarantined there instead. See the dated entry at the end.** **Fourth correction, 2026-10-31: failed once on Linux**, in a local full-workspace `--no-fail-fast` run (load average 20.4 on a 32-core machine), cleared on an immediate rerun with no code change. **Cannot be the shell-wedged-in-`proc_exit` cluster** — per the split above, this name sends no `exit` at all, so there is nothing to wedge; this is the wake-fires property itself, declared fixed 2026-09-16 and retired from active Linux tracking 2026-10-09, failing on the platform it was retired on. **The panic text was not captured before the rerun**, the same gap the containment-guard row's own standing instruction already names and already requires not repeat — a verbatim capture is what would tell a timing race (plausible; `block_until_woken`'s own bounded wait) apart from a real regression in the fix, and a rerun destroyed the only evidence that could have. Recorded as the observation, not a verdict. |
| `runtime::terminal::reader::tests::the_shell_still_exits_normally_after_the_first_wake_is_observed` | split out of the row above, review 649 round 2 (2026-10-29) — **`#[cfg_attr(target_os = "macos", ignore)]`, kept active on Linux. The property (the shell is still responsive and exits normally after the first wake) is a known-intermittent member of the shell-wedged-in-`proc_exit` cluster the row above already tracks for macOS (`P_WEXIT` set, confirmed by direct `sysctl` sampling, 2026-10-21) -- `wait_for_exit` sometimes returns `None` within its 5s budget for a reason unrelated to this property being false. Widening the timeout is explicitly rejected as a fix (see "Reopened on macOS, 2026-10-19" below). A release decision, revisited each release, not a closure -- see the dated entry at the end.** |
| `runtime::terminal::reader::tests::the_wake_notifier_delivers_a_final_wake_and_then_reports_no_more_are_coming` | `macos-measurement`, run 40880445334 (2026-10-29, review 650 round 2) — **a third, previously unnamed member of the two rows above's own shell-wedged-in-`proc_exit` cluster, not caused by anything in that push (the diff touched a new test file, a CI step and a `mod` line -- nothing in `runtime::terminal::reader`).** Verbatim: *"the wake notifier never reported the reader had stopped within 5s after the child exited -- EOF is not reaching the wake signal."* Same shape as the other two rows' own failures: a 5-second budget waiting on the child's exit/EOF to reach something, on macOS specifically, where `P_WEXIT` is already confirmed (2026-10-21 `sysctl` sample) to let a shell sit in `proc_exit` past exactly this kind of deadline. Not confirmed as the same root cause by direct measurement here — recorded as the datum (a third test, same symptom shape, same platform, same budget) rather than merged into either existing row, since neither names this test and a grep for the field/test name is not evidence of absence (the lesson of this very review's `touched_documents` round). **Review 650 round 3: reading this test found the actual cause of the run above's failure was narrower than "the cluster".** It asserted two things -- the notifier's own "no more coming" report (its name), and, redundantly, the same `wait_for_exit` outcome `the_shell_still_exits_normally_after_the_first_wake_is_observed` (row above) already owns and already ignores on macOS. The duplicate assertion is removed (`reader/tests.rs`); this test now asserts only its own named property. Whether that property alone is also a macOS intermittent, making this a genuine fourth row, or whether it was only ever failing on the now-removed duplicate, is answered by the next macOS run -- not yet disposed. **New occurrence, 2026-11-14 (review 675 round 4) -- Linux, not macOS.** An ablation's own workspace-wide `cargo test --workspace --all-targets --no-fail-fast` pass (a second, unrelated ablation inside the same push, `rfcs/handoffs/ablate.sh`, running on this machine's own Linux host) failed this test once, verbatim the same text this row already records: *"the wake notifier never reported the reader had stopped within 5s after the child exited -- EOF is not reaching the wake signal."* Cleared on an immediate, isolated rerun (`cargo test -p tekstide-core --lib runtime::terminal::reader::tests::the_wake_notifier_delivers_a_final_wake_and_then_reports_no_more_are_coming -- --exact`, no code change). **Bears directly on this row's own still-open question above**: every occurrence recorded here before this one is macOS, and the row's whole explanatory frame (the shell-wedged-in-`proc_exit`/`P_WEXIT` cluster) is a macOS-specific kernel mechanism -- a Linux occurrence of the identical symptom argues the underlying cause is not macOS-specific after all, which that frame does not currently account for. Recorded as the datum, not a disposition: the open question stays open, now with evidence that narrows what could still answer it. |
| `runtime::terminal::reader::tests::real_pty_output_reaches_the_channel_end_to_end` | `macos-measurement`, run 41190734667 (2026-10-31, review 653's own push) — **not a fourth member of the cluster, on closer read: a duplicate assertion, the same shape review 650 round 3 already fixed once.** `wait_for_exit` returned `None` where `Exited { exit_status: 0 }` is expected (`reader/tests.rs:48`), with the same `sysctl(KERN_PROC_PID)` signature the three rows above confirm: `p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)` sampled three times over 200ms. **First disclosed here as a candidate for the cluster's own `#[cfg_attr(macos, ignore)]` disposition — wrong, caught the same day: this test's own named property (the reader channel carries real output) passed; only a trailing, redundant `wait_for_exit` check failed, duplicating a property `the_shell_still_exits_normally_after_the_first_wake_is_observed` already owns and already ignores on macOS.** Fixed by removing the duplicate assertion (keeping the `exit` write, per review 650 round 3's own precedent for the identical case) rather than ignoring the whole test, which would have discarded real, passing macOS coverage to silence a check this test did not exist to make. See the dated entry at the end. |
| `audit::tests::purge::purge_reports_deferred_cleanup_while_wal_reader_is_active` | RFC-030 PR-030-B's wiring-layer gate, run 3 of 3 (2026-09-22) — failed once under the third of three consecutive full-workspace runs; passed immediately in isolation (`cargo test -p tekstide-core audit::tests::purge::purge_reports_deferred_cleanup_while_wal_reader_is_active`, 1 passed, 0 failed). The name names its own contention (a WAL reader held open while purge runs); not investigated further this session — flagged as a candidate for the same class of SQLite-under-parallel-load timing sensitivity this document's other rows already describe, not confirmed as the same root cause. **Verdict, test-flake-disposition pass (2026-10-09): Accept. See the dated disposition entry.** |
| `runtime::git::tests::every_failure_to_answer_is_unknown_and_never_none_ignored` | RFC-055 PR-055-C, one ablation run (2026-09-25) — **suspected `ETXTBSY` on a stand-in `git` script; not reproduced; mitigated in the test, see the dated section at the end.** `wait_until_executable` already retries on `errno 26` before handing out the stand-in script. **Confirmed by the test-flake-disposition pass (2026-10-09): mitigation still in place, no recurrence since. Retired from active tracking.** |
| `audit::tests::integration::supervised_launch_does_not_bind_an_approval_endpoint` and `audit::tests::integration::the_store_refuses_a_termination_for_a_run_that_never_started` | review 654, one local full-workspace run (2026-10-31, load average 20.4 on a 32-core machine) — **disclosed as an observation, not a finding: the panic text was not captured before an immediate rerun, which passed, with no code change in between.** Neither assertion has a wall-clock deadline (`approval_endpoint.is_none()`, and a termination-for-an-unstarted-run refusal), so a load-sensitive timing budget is not the obvious explanation the way it is for this document's other accepted rows — load could still explain it indirectly, by panicking one of the two bare `.unwrap()`s this test's own setup calls (`AuditStore::open`, `launch_audited_agent_run`) under process pressure, but that is a materially different finding from the assertion itself being false, and **the only thing that distinguishes them is the text that was not captured.** This document's own standing instruction on the containment-guard row already says so: any further local occurrence must be captured verbatim before it is called known. Not yet disposed; capture the text on the next occurrence before re-running anything. |

| `surface::explorer::tests::drawing_the_largest_tree_builds_only_the_window_and_fits_inside_a_frame` | `macos-measurement`, run 39554122960 (2026-10-21, review 638) — **a load-sensitive timing budget, the same class as `change_review_content_view_build_cost_by_line_count_measurement` above, not this document's own process-leak cause.** Measured `100.922167ms` (best of 5) for a 26-row window of a 10 000-row tree, against its own frame bound. Not chased: the dev team disclosed it, and nothing in reviews 636-638 touches layout. **Its own diagnostic is broken on macOS, which is the part worth fixing:** the panic message says *"while the machine's load average (\"\") is well above its core count"* — the load average prints **empty**, because the mechanism behind it is Linux-only. A message that tells a reader to check a number it could not read is worse than one that says nothing; `getloadavg(3)` is POSIX and in `libc` for both platforms. **Recurred, 2026-10-31, review 655's own `0.38.0` candidate-cut push (run `41209720366`, commit `58bb7e1`).** `85.044ms` (best of 5) against the same frame bound, same test, same empty `("")` load-average string — identical shape, a different number. Not caused by that push: nothing in it touches `surface::explorer`, layout, or timing (version bump, CHANGELOG, RFC move, a `tokio` dependency bump unrelated to any GUI code). A `gh run rerun --failed` on the same commit passed clean (`tekstide` 783/0/9, no `surface::explorer` failure) — the same "re-run when idle" the test's own message already advises, now actually exercised rather than only quoted. The diagnostic is still broken; still not chased this round either. **Recurred a third time, 2026-11-06, review 660's own second push (run [42309582277](https://github.com/nabbisen/tekstide/actions/runs/42309582277), commit `16a108f`, a documentation-only disclosure commit — nothing in it touches `surface::explorer`).** `83.712292ms` (best of 5) against the same frame bound, same empty `("")` load-average string. Notable alongside the row below from the *same run*: two different load-sensitive/P_WEXIT-cluster tests failed in the same `cargo test` invocation, neither overlapping the previous push's own failure (a third, different test again — see the `required_local_bounded…` row above) — three consecutive macOS CI runs, three different load-sensitive tests, none repeating. Consistent with the macOS runner pool being under real, variable load across this whole window rather than any one test's own regression; still not chased, still not a fix for the empty load-average string. **Recurred a fourth time, 2026-11-07, on my own documentation-only push (run [42357157545](https://github.com/nabbisen/tekstide/actions/runs/42357157545), commit `d09970a`, attempt 1) -- the cleanest negative control this row will ever get: that commit is a single markdown edit to `rfcs/handoffs/release-0.38.0.md`, changes no code at all, cannot affect layout or timing, and the same run's Linux `gate` job passed.** `85.519333ms` (best of 5) against the same frame bound, `explorer/tests.rs:1002`, same empty `("")` load-average string. Recorded **before** the rerun, deliberately: `gh run rerun --failed` rewrites a run's own `conclusion`, so a reader checking `gh run list` afterwards sees `success` with no trace of attempt 1. The disposition is no longer deferred -- see the dated section at the end of this document. |

| `agent::tests::local_bounded_agent_run_transcript_capture_attaches_metadata_and_writes_output` | `macos-measurement`, run [42309582277](https://github.com/nabbisen/tekstide/actions/runs/42309582277) (2026-11-06, review 660's own second push, commit `16a108f` — documentation only, nothing in it touches `tekstide-core::agent`). **A fifth, previously undisclosed member of the `proc_exit`/`P_WEXIT` cluster rows 33-36 already track**, same signature: panicked at `agent/tests.rs:1050` on `.expect("transcript AgentRun should exit")`, with a `[wait-for-exit-timeout]` diagnostic immediately before it showing the identical `sysctl(KERN_PROC_PID)` shape — `p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)` sampled three times over 200ms, the same pattern rows 33-36 already confirm is this macOS kernel behavior, not a hang. Not caused by that push (same reasoning as the row above: a documentation-only commit). Failed in the *same* `cargo test` invocation as the `surface::explorer` row above — two different load-sensitive/cluster tests in one run, neither the `required_local_bounded…` row's own test from the *previous* run. Not disposed; grouped here with the cluster by signature match, not formally merged into rows 33-36 since none of those name this test. |

| `runtime::terminal::reader::tests::local_bounded_marks_capture_failed_and_keeps_reading_when_the_transcript_is_genuinely_unwritable` | **New row, 2026-11-08** — `macos-measurement` run [42440152264](https://github.com/nabbisen/tekstide/actions/runs/42440152264) (commit `6bf8316`, the explorer-frame-budget part (2) slice; diff touches only `qa-evidence.md`, the standalone `measurement/` crate and `test-process-leak.md` itself -- nothing under `crates/`, and `gate` passed in the same run). **A sixth member of the `proc_exit`/`P_WEXIT` cluster**, identical signature to rows 33-36 and the `agent::tests` row above: *"assertion `left == right` failed, left: None, right: Some(Exited { exit_status: 0 })"* (`reader/tests.rs:1284`), preceded by `[committed-exit-extension]`/`[wait-for-exit-timeout]` diagnostics showing the same `sysctl(KERN_PROC_PID)` shape (`p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)`). **Not the echo mechanism the row above this document tracks for this test's own sibling** (`required_local_bounded...`, now disposed) -- a different assertion, a different cause, the same test *name's own neighbourhood* only by coincidence. Not disposed; grouped with the cluster by signature match, same as the row above. |

| `runtime::terminal::tests::linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup` | `macos-measurement`, run 41577181943 (2026-11-03, the architect's own RFC-074 acceptance push, commit `57fc983`) — **not this document's `proc_exit`/`P_WEXIT` cluster: the opposite shape.** That cluster is "a process will not finish departing inside the budget"; this test asserts a timeout **must** occur and none did. Verbatim, `tests.rs:574`: *"assertion failed: events.contains(&TerminalRuntimeEvent::TerminationTimedOut { handle: handle.clone(), after_signal: TerminationSignal::Sighup, })"*. **Not caused by that push**: `57fc983` contains no code at all — an RFC moved `proposed/` → `accepted/` plus three documentation tables. **Intermittent, established rather than assumed**: `gh run rerun --failed` on the same commit passed (`tekstide-core` 1168/0/10), and `gate` had the test green in the failing run itself. **The test's own doc comment already describes this exact outcome** as the failure mode it was rewritten once to avoid — an earlier bare-foreground-`sleep` version "found the whole session already confirmed empty after step 1 alone, `TerminatedBySignal { signal: Sighup }`, no timeout, no escalation" — so the defence (`(trap '' HUP; printf …; sleep 30) &`) did not hold on this run. The `hup-ignoring-job-started` marker **was** read before termination, so the subshell ran and the `trap` statement executed; what is unestablished is whether the trap still governed the process that actually received `SIGHUP`. Candidate mechanism, a hypothesis with a cheap probe and **not a verdict**: the trap belongs to the subshell, and macOS's `/bin/sh` is `bash` (RFC-028's own established platform fact), so a shell that lets the subshell be replaced by its last command would leave a bare `sleep` with the default `SIGHUP` disposition. Measurable on the runner by printing the job's own pid and `$$` alongside the marker. **Also worth a decision by whoever next touches this area**: the test is named `linux_runtime_*` and carries no `cfg`, so a test written for one platform's termination semantics runs unchanged on the other — either the name is stale or the `cfg` is missing, and which one it is decides whether this row needs chasing at all. **Second occurrence, 2026-11-15, `macos-measurement` run 43657183130, commit `87d3b3e` (RFC-069 PR-069-B0, a documentation-only commit — no `.rs` file, nothing under `crates/`, so not caused by this push either).** Same test, same shape: `cargo test --workspace --all-targets --no-fail-fast` failed with the identical assertion (`tests.rs:597` this time, the line having moved; same `TerminationTimedOut`/`Sighup` text), `gate` on the same commit had it green. `gh run rerun --failed` on the same run passed outright (`gate` and `macos-measurement` both green, no code change). Twelve days and at least one other intervening commit between occurrences — still too sparse to measure a rate, but twice now on two different code-free pushes is further evidence this is the instrument's own macOS session-enumeration timing, not something a commit can cause or fix. |

| *the containment guard, firing locally* (`assert_session_is_empty`, `runtime/terminal/launch.rs`) | Review 649 round 2 (2026-10-29), on the dev team's own Linux machine, **twice across three full-workspace runs**, cleared on rerun with no code change. **Recorded because it was disclosed as "consistent with a pre-existing disposition in this document" and no such row existed** -- checked, and this is now that row. **The exact assertion text was not captured**, which is the gap: every earlier row here quotes its own message, and this guard's own message names the surviving pids, which is the whole datum. Any further local occurrence must be captured verbatim before it is called known. Why it matters more than an ordinary intermittent: reviews 625-647 established that this guard was *unable to fail* on macOS and then proved it can (piece 3's ablation went red on both platforms), so a firing is either a real leak caught or a load-sensitive re-enumeration race, and the two are told apart by the pids in the message. **Review 650 (2026-10-29), the first verbatim capture**: `shell::tests::activating_accept_writes_the_real_pasted_content_and_closes_the_dialog`, on the dev team's own Linux machine, in a full-workspace `--no-fail-fast` run, cleared on an isolated rerun with no code change. Verbatim, from `runtime/terminal/launch.rs:748`: *"RunningTerminal::drop's own containment sequence for session 1988184 finished, but a real re-enumeration afterward still found: Some([1988184])."* The surviving pid (`1988184`) equals the session id the message itself names, i.e. the session leader's own pid was re-enumerated as a survivor of its own already-finished containment sequence -- consistent with a load-sensitive re-enumeration race (the leader observed mid-exit, not yet reaped) rather than a backgrounded job escaping, but not conclusively narrowed; recorded as the datum, not the verdict, per this row's own standing instruction. **Review 657's own verification run, 2026-11-03, same shape again**: `shell::tests::ablation_polling_only_visible_panes_would_miss_the_hidden_ones_output`, on this same Linux machine, in a full-workspace `--no-fail-fast` run (`TMPDIR=/tmp/t657j`), cleared on an isolated rerun with no code change. Verbatim, from `runtime/terminal/launch.rs:766` (the line moved; review 657 restructured this function to sample survivors before the `assert!`, not the condition itself, which is unchanged): *"RunningTerminal::drop's own containment sequence for session 303057 finished, but a real re-enumeration afterward still found: Some([303057])."* Survivor pid again equals the session id -- the same leader-not-yet-reaped shape as the first capture, not a regression from this review's own edit (the sampling loop review 657 added is a no-op on Linux; the boolean it checks is computed identically to before). **2026-11-08, first macOS capture**: `shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark`, `macos-measurement` run [42440617484](https://github.com/nabbisen/tekstide/actions/runs/42440617484) (commit `74ab17d`, a revert of a temporary diagnostic test -- the file it touches has nothing to do with terminal sessions; `gate` was not run on this `workflow_dispatch`-less push's own macOS-only job). Verbatim, `launch.rs:766`: *"RunningTerminal::drop's own containment sequence for session 31106 finished, but a real re-enumeration afterward still found: Some([31168])."* **Survivor pid (`31168`) does NOT equal the session id (`31106`)** -- the first capture on this platform where the two differ, unlike every Linux capture above. A real, logged `[p-stat-at-assertion]` sample for the survivor shows `P_WEXIT not set`, ruling out this document's own macOS `proc_exit` cluster explicitly (that cluster's own signature is `P_WEXIT set`). Not disposed; recorded as a new datum, not matched to either existing hypothesis (load-sensitive re-enumeration of the leader, or a genuinely different survivor). **2026-11-17, second Linux capture**: `shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark`, on the dev team's own Linux machine, in a full-workspace `--no-fail-fast` run, cleared on an isolated rerun with no code change. Verbatim, `launch.rs:777`: *"RunningTerminal::drop's own containment sequence for session 2685025 finished, but a real re-enumeration afterward still found: Some([2685025])."* Survivor pid (`2685025`) equals the session id -- the same leader-not-yet-reaped shape as the two earlier Linux captures above, recorded during an unrelated commit (RFC-077 review 687's fix to a test-only accessor's return type in `project/session.rs`; the change touches neither terminal sessions nor process containment). **Fired on the runner 2026-12-04, instrumented for the first time: the survivor was runnable with `P_WEXIT` clear. See the dated section at the end (review 731).** |

| `project::watch::tests::reading_a_watched_file_is_not_reported_but_writing_it_is` | **New row, 2026-11-07** — `macos-measurement`, attempt 2 of run [42357157545](https://github.com/nabbisen/tekstide/actions/runs/42357157545) (commit `d09970a`, a markdown-only commit containing no code; `gate` on Linux passed in the same attempt). Verbatim: *"assertion `left == right` failed: reads are not changes"*, *left: 3*, *right: 0* (`crates/tekstide-core/src/project/watch/tests.rs:1156`) — **three** change events reported for a watched file that was only read, where the property is that reads produce none. **Not previously on file**, on any platform. Not caused by the commit, which contains no code. Not yet investigated and deliberately **not** filed as load-sensitive: the assertion is a count of events, not a wall-clock budget, so the shape that explains this row has to explain why *extra* events appear, not why something took too long — macOS file-system notification semantics (coalescing, or an earlier setup write attributed to the read phase) is the first thing to check, and that is a platform-behaviour question rather than a timing one. Recorded as an observation with its text captured, which is all that this first occurrence supports. **First real data, 2026-11-08 — the `[watch-notice-probe]` instrumentation (review 662) fired for the first time, incidentally, on a `macos-measurement` run of an unrelated slice's own commit (`c95cba5`, the macOS-load-diagnostic helper -- no watch-module code in that diff).** Three events reported as `Changed`, matching the `left: 3` exactly: `kind=Create(Folder) paths=["/private/tmp/tci/tekread-watched"]`, `kind=Create(File) paths=[".../note.txt"]`, `kind=Modify(Data(Content)) paths=[".../note.txt"]`. **This contradicts the row's own standing hypothesis, not confirms it.** The hypothesis was that a *read* arrives as `Modify`/`Any` instead of `Access`, because FSEvents may lack `IN_ACCESS`-equivalent fidelity. What the probe actually shows is a folder-create, a file-create, and one content-modify -- the exact three events this test's own *setup* produces (`create_dir_all`, then `std::fs::write(&file, "original\n")`), before the test's own five `std::fs::read(&file)` calls happen at all. No event in this capture corresponds to a read. The more consistent reading: these are **backlogged setup events, delivered late** -- FSEvents reporting filesystem activity that occurred before (or while) the watch was still being established, not a read being misclassified as a write. Not a verdict -- one capture, and the alternative (a read genuinely producing one of these three kinds, coincidentally) is not ruled out -- but the standing hypothesis in this row's own text should not be read as confirmed until it is checked against this capture. **DISPOSED, 2026-11-08, response 664: the hypothesis is REFUTED, not merely contradicted.** Not one of the three captured events is a read; `Access` classification is correct and FSEvents classified every event correctly. The mechanism is backlogged setup events (`create_dir_all`, the initial `write`) arriving inside the read-only counting window, after the watch starts but late. **No production change** -- `owner.rs:62`'s `Access(_)` filter was never wrong. **Fixed in the test** (`watch/tests.rs`): after the listener spawns and `reconcile` starts the watch, a short settle window drains and discards whatever arrives before the read-only phase begins (logged via `[reading-watched-file-settle]` if anything is discarded), so the counting loop only ever sees what the reads themselves produce. Same class as the `left: 43` row above -- **a counting window opened before the previous phase's output had drained** -- not a product defect either time. |

| `project::root::explorer::hostile_tests::a_hundred_thousand_entry_directory_is_a_bounded_scan_not_a_walk_of_all_of_it` | **New row, 2026-11-07** — `macos-measurement` run [42373629865](https://github.com/nabbisen/tekstide/actions/runs/42373629865) (commit `53c0e60`, the macOS-watch-semantics narrow-rule fix; `gate` on Linux passed in the same run, and every `project::watch` test in this same run passed, including the directory-granularity fix and the both-match addition). Verbatim: *"a capped scan's cost must not scale with the real directory's size: 100000 entries took 9.8x as long as 300 entries (77.931333ms vs 7.949208ms)"* (`hostile_tests.rs:315`). **Not caused by that push**: the diff touches `project::watch`, not `project::root::explorer`, and every watch test in the same run passed. Unrelated to this subject, and the same class of load-sensitive ratio assertion `drawing_the_largest_tree_builds_only_the_window_and_fits_inside_a_frame`'s own row already tracks (a wall-clock measurement against a bound, on a shared macOS runner during a window this document's own recent rows already show is noisy) — not merged into that row, since it is a different test with a different bound, but recorded with the same reading rather than chased further. Disclosed and carried past, per the macOS-watch-semantics instruction's own "if `macos-measurement` reds on something unrelated, disclose it with its verbatim text and carry on." **Reviewer's correction, response 662 round 2: this row is UNEXPLAINED, not load-sensitive, and it is not the same class as `drawing_the_largest_tree`'s own row.** That row asserts an **absolute** wall-clock bound, where load crossing it is the obvious reading. This one asserts a **ratio of two best-of-5 measurements**, and its own comment (`hostile_tests.rs:283-288`) documents that design as the defence against precisely this: *"Best-of-N discards both"* directions of noise, because *"one scheduler spike on the big side trips the assertion on its own, and a spike on the small side hides a real regression."* A measurement built to be load-immune failing anyway is a stronger observation than a budget being crossed, and inheriting the budget's disposition erases it. **The small side's own number is the evidence:** `7.949208ms`, against this test's own documented expectation of *"a few hundred microseconds"* with a 1 ms floor called *"a generous margin above that"* (`hostile_tests.rs:309-312`) -- so the trivial 300-entry case ran roughly 8-20x slower than its own stated premise, and the floor never engaged. That says the runner was severely degraded. But under **uniform** degradation a ratio is preserved -- that is the entire reason to use one -- so for the ratio to reach 9.8 against a bound of 8.0 while *both* sides were inflated, the degradation must be **non-uniform**, hitting the 100 000-entry scan harder than the 300-entry one. Plausible (far more syscalls, far more page-cache pressure) and **unmeasured**. By the standard this document set earlier the same day and then applied to the reviewer's own fifth `drawing_the_largest_tree`, a load attribution requires a load measurement and this one has none: **unexplained.** The load-average diagnostic slice's scope is extended to this assertion for that reason. **Reviewer's own correction, appended immediately: the sentence that stood here said "every measurement assertion whose message blames load must print the load it measured", and that rule does not reach this assertion at all** -- its message blames nothing, it states a scaling property (*"a capped scan's cost must not scale with the real directory's size"*). Exactly one assertion message in the workspace mentions a load average, `surface/explorer/tests.rs:1005`, checked by grep. What *attributed* this failure to load was the register row above, not the test. The rule that does reach it: **an assertion the register has had to disposition against load must report the load it measured, or say it could not read one** -- the set is defined by this document's own dispositions, enumerated from it rather than guessed. See the dated section at the end of this document, which found something larger while correcting this. **2026-11-08: `load_average_report()` landed, wired into this assertion's own message, and the first real measurement for this row now exists -- gathered via a deliberate, reverted forced failure (the macOS-load-diagnostic instruction's own required procedure), not a natural recurrence.** Linux (`gate` run [42383556680](https://github.com/nabbisen/tekstide/actions/runs/42383556680)): *"100000 entries took 1.9x as long as 300 entries (9.458545ms vs 5.069606ms) ... load average (1 min): 3.71, 4 core(s)"* -- mild, roughly at core count. macOS (same run's own `macos-measurement`): *"100000 entries took 3.3x as long as 300 entries (20.110875ms vs 6.147042ms) ... load average (1 min): 15.92, 3 core(s)"* -- more than five times the core count. **This supports, without proving, the "severely degraded runner" reading** response 662 round 2 already gave from the small side's own absolute number alone: a real load figure over 5x the core count on the platform where the ratio fails, against a mild figure on the platform where it does not, is the shape a genuinely overloaded macOS runner would produce. It does not by itself confirm *non-uniform* degradation (this run's own ratio, 3.3, did not cross the 8.0 bound at all -- the forced failure came from the threshold, not the ratio), so the open question (why would degradation hit the big side harder) is unresolved by this data point. Still **unexplained** as a verdict, now **measured** rather than inferred. **2026-11-17, a third Linux capture, mild load this time**: on the dev team's own Linux machine, in a full-workspace `--no-fail-fast` run (RFC-077 review 687's fix to a test-only accessor's return type in `project/session.rs`; the change touches neither this test nor its module). Verbatim, `hostile_tests.rs:315`: *"a capped scan's cost must not scale with the real directory's size: 100000 entries took 8.0x as long as 300 entries (12.874951ms vs 1.599957ms) ... load average (1 min): 35.45, 32 core(s)"* -- `35.45` on 32 cores is `~1.1x` core count, squarely in the range this row's own prior reading called "mild, roughly at core count," not the `>5x` reading associated with the macOS reds above. Cleared on an isolated rerun with no code change: *"best of 5, 300 entries = 1.13377ms; 100000 entries = 5.598113ms"*, ratio `~4.9x`. **This is new evidence against the "severely degraded runner" hypothesis as the only explanation**: the ratio reached the bound itself (`8.0x`, not merely crossed it) under load this row's own standard already calls mild -- the prior pattern of reds only under load several times core count does not hold here. Recorded as a new datum, not forced into either existing reading. **2026-11-19, first capture under the rederived comparison (review 693's `SUPRA_LIMIT_BREADTH` vs `BREADTH_ENTRIES`, bound `2.5`, not the old 300-vs-100000/`8.0` shape every reading above was taken against)**: `macos-measurement` run [44528777455](https://github.com/nabbisen/tekstide/actions/runs/44528777455), commit `2219a10` (RFC-077 D7.4, `watch` out of `project`). Verbatim, `hostile_tests.rs:409`: *"two directories that both exceed OMITTED_COUNT_LIMIT should cost the same ... but 100000 entries took 2.95x as long as 20000 entries (66.71475ms vs 22.642167ms), against a bound of 2.5 ... load average (1 min): 14.32, 3 core(s)"* -- `14.32` on 3 cores is `~4.8x` core count, squarely in the range this row's own prior readings associate with macOS reds. **Not caused by that push**: `git show 2219a10 --stat` touches module declarations and the gate's own doc/bound file, nothing under `root::explorer` or its scan cost. Cleared on an isolated rerun with no code change (`gate` and `macos-measurement` both green). Recorded as the first datum for the new comparison shape, not merged into the old-shape readings above. |

| `runtime::terminal::tests::a_real_close_kills_a_live_hup_immune_backgrounded_job` | **New row, 2026-11-16** — `macos-measurement` run [43779370314](https://github.com/nabbisen/tekstide/actions/runs/43779370314), attempt 1 (commit `8a9da38`, a doc-comment-only edit to `crates/tekstide-core/tests/capability_graph_gate.rs`; `gate` on Linux passed in the same attempt). Verbatim, `tests.rs:1244`: *"containment confirmed working on macOS: a live backgrounded job that ignores SIGHUP must still be gone after a real close -- SIGKILL, not SIGHUP or the shell's own possible propagation of it, is what must have reached it"*. **Not caused by that push**: the commit's only change is to a doc comment in an integration test file under `tests/`, naming `approval`/`agent`/std types; nothing under `runtime::terminal` is touched, confirmed by `git show 8a9da38 --stat` (one file, `capability_graph_gate.rs`). This is the same test RFC-028 D5 ablation pieces 1-2 (above) confirmed green on the real runner, and the same test row 8's own disposition (above) cites as covering that row's property *more rigorously* on macOS. No prior row names this test's own first-reported failure; it is part of the established SIGHUP-timing-sensitive family this document already tracks at length (the `linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup` row above is the closest sibling in shape: a real backgrounded job, a real signal race, macOS-only, code-free push). **`gh run rerun --failed` on the same run passed outright** (`gate` and `macos-measurement` both green, no code change) -- intermittent, established rather than assumed, same method as the sibling row. Not chased further: a single occurrence with a clean rerun and no touched code is exactly this document's own threshold for "disclose and carry on," not "stop the ratchet." **Recurred 2026-11-21, `macos-measurement` run [44900377283](https://github.com/nabbisen/tekstide/actions/runs/44900377283) (commit `4e22286`, the 0.42.0 candidate cut -- `gate` on Linux passed in the same attempt).** Same assertion message verbatim. **This time the push does touch code this test exercises** (RFC-078's recall threading through `termination.rs`/`launch.rs`, landed two commits earlier at `475ae1d`/`be8cd3e`) -- checked rather than waved off: the diagnostic's own re-enumeration (`diagnose_surviving_background_job`, which calls `processes_in_session` with a fresh, recall-free `Vec::new()`, unaffected by RFC-078) found the job already gone (`getsid`/`proc_pidinfo` both `ESRCH`) within 1.167µs of its own poll starting -- the same "candidate 1, an exit-path read earlier than P_WEXIT" shape this row's own sibling investigation already named. The assertion that actually panicked is a direct `process_is_alive(background_pid)` read, a code path RFC-078 never touches (no `processes_in_session` call, no recall state) -- and it ran *after* `SessionConfirmedEmpty { confirmed: true }` had already been asserted true via the production containment path moments earlier, which **does** carry RFC-078's recall logic and reported correctly. So the failing read is downstream of a path that already succeeded, through code RFC-078 does not reach. `gh run rerun --failed` on the same run, no code change: **passed outright**, `gate` and `macos-measurement` both green. Read together: a second, independent occurrence of the same pre-existing race, not a new one RFC-078 introduced. **Recurred 2026-12-03, run 47114896001; a candidate explanation inside `process_is_alive` that round 8 did not consider: see the dated section at the end.**

**Required correction, review 683 round 3: the conclusion above outran the evidence, in the dangerous direction.** A passing rerun establishes *non-reproducibility*, not *harmlessness* -- the two are equally consistent with a rare real defect, and this occurrence has two features the sibling-family attribution above did not account for. **The assertion that failed is the second one; the first (`SessionConfirmedEmpty { confirmed: true }`) passed** -- the attempt-1 log shows the enumeration positively confirming the session empty (`"done, 0 member(s) found"`) while the backgrounded process was still alive, after the session leader was found absent from `list_all_pids`'s own bulk output and checked directly (the review 630 fallback, doing its job). **The two ordinary test-artifact explanations are already excluded by code written to exclude them**: `process_is_alive` already consults both `SZOMB` and `P_WEXIT` (reviews 625-629), so "it was just mid-exit" is not available as a general explanation here the way it is for the sibling row. Three candidates remain open, a clean rerun distinguishes none of them, and two of the three are the dangerous direction (a survivor the close was supposed to kill, not a redundant signal to one already departing):

1. An exit-path read even earlier than `P_WEXIT` -- a narrower version of the 625-629 family. Harmless.
2. A session escape -- the job reparented out of the session before the sweep enumerated, so the sweep never signalled it, and the session was then *truthfully* reported empty.
3. The enumeration under-reporting a live member -- review 625's own defect class (`session_confirmed_empty` returning `true` whenever libproc could not enumerate the session, which made the guard inoperative and turned review 608's "42 containment failures cleared" into a guard that had lost the ability to fail), recurring in a narrower form.

**So: not established** that this is the same family as `linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup`'s own row -- that attribution above is a hypothesis, not a finding, and the safe-direction framing it carries ("same shape: a real backgrounded job, a real signal race") is exactly what made candidates 2 and 3 easy to file past rather than notice. **What is established**: not caused by `8a9da38` (confirmed by diff); not reproducible on an immediate rerun with no code change (confirmed by `gh run rerun --failed`). Which of the three candidates this was is not established and the rerun cannot establish it.

**Fixed forward rather than re-litigated**: the test's own failure path (`runtime/terminal/tests.rs`) now captures, before panicking, a second `processes_in_session` enumeration next to the missed pid, `getsid(background_pid)` against the session's own id, that pid's own `ppid` (via the same `proc_pidinfo`/`proc_bsdinfo` call production's own `is_gone_or_going` already trusts on this platform), and a bounded one-second re-poll of liveness -- see `diagnose_surviving_background_job`'s own doc comment. Test-only, no production change. The next natural occurrence now answers which candidate it was instead of arriving as ambiguous as this one did; this row stays open until one does.

**Required correction, review 683 round 7: candidate 3 (bulk omission) is REFUTED for this run, by the full log -- not merely unconfirmed.** Round 3's twelve-line excerpt showed only the final enumeration. The full attempt-1 log has **66 enumerations**, and across all of them `list_all_pids` never returned a short or empty list (~137 pids throughout, never near `MAX_ENUMERATED_PIDS`). Members were found *within* that bulk list for 62 consecutive reads, then stopped on the final three (reads 64-66, each `0 member(s) found`) -- so the zero came from a bulk-visible pid ceasing to satisfy `live_member_of_session`, not from the bulk list ceasing to name it. **Candidate 3 as stated (the enumeration under-reporting a live member because the bulk list omitted it) did not happen here.** `RFC-078`'s `decide_processes_in_session`/session-member-recall work (`62febe9`, `cfde309`, `4ae4741`) is still worth having as a precautionary closure of a confirmed-reachable logic gap in the abstract -- it is not the fix for this specific red, and must not be read as one.

**What remains open, narrowed further still, review 683 round 8: candidate 1 does not survive either, so candidate 2 (session escape) stands alone.** `live_member_of_session` returns `Some(false)` on exactly three conditions -- `ESRCH`, `getsid != session_id`, or `is_gone_or_going`. The tracked pid was provably not exiting: the assertion failing means `process_is_alive` returned `true`, which means `is_gone_or_going` was `false` -- a process mid-exit but not yet `SZOMB`/`P_WEXIT`-flagged still satisfies `live_member_of_session` and is counted as a member, not dropped, so candidate 1 cannot explain a member-to-non-member transition at all; it was only ever an explanation for a false *assertion*, never for the *enumeration* going from 62 consecutive reads finding the member to three reads not finding it. With `ESRCH` and `is_gone_or_going` both excluded for a pid confirmed alive and unflagged, **a `getsid` mismatch is the only surviving mechanism.** The round-4 diagnostic's `getsid` capture is accordingly a *confirmation* instrument now, not a discriminator between two live candidates -- if a recurrence shows `getsid` matching after all, that falsifies candidate 2 too and the question reopens from scratch. One further hypothesis was checked and killed rather than left to recur: whether the comparison runs against the wrong session at all (`session_id` being `child.id()`, equal to the session id only *by construction*). It is not an unverified assumption -- `setsid()` failing in `pre_exec` aborts the spawn, so there is no path to a live child whose session id is not its own pid.

**Cheapest fix that would have shortened this to one round, done now rather than deferred again**: `processes_in_session`'s own `"done, {} member(s) found"` log line discarded `members` after measuring its length. Changed to print the pids themselves (`"done, {} member(s) found: {members:?}"`, `launch.rs`) so a future red names *which* member was present on read 62 and absent by read 64, not only how many.

**Fourth occurrence, 2026-11-18**, `macos-measurement` run
[44308685213](https://github.com/nabbisen/tekstide/actions/runs/44308685213), attempt 1 (commit
`c680102`, the D7.1 `ValidProjectRoot`/`ProjectSession` constructor-shape fix). **Not caused by that
push**: `git show c680102 --stat` touches `runtime/terminal/tests.rs` and `runtime/terminal/reader/
tests.rs`, but only `project_session`'s own fixture helper (swapping four raw constructor arguments
for `ValidProjectRoot::for_test(...)`, same values, same behaviour) -- nothing under
`containment`/`launch.rs`/the session-enumeration path. `gate` (Linux) passed in the same attempt.
Verbatim, the panic plus the round-4 diagnostic's own capture (`tests.rs:1364`):

> containment confirmed working on macOS: a live backgrounded job that ignores SIGHUP must still be
> gone after a real close -- SIGKILL, not SIGHUP or the shell's own possible propagation of it, is
> what must have reached it. diagnose_surviving_background_job(pid=8249, session_id=8247):
> processes_in_session(8247) just now enumerated [] -- 8249 was NOT reported this time either; getsid
> failed: Os { code: 3, kind: Uncategorized, message: "No such process" }; proc_pidinfo failed to
> answer: Os { code: 3, kind: Uncategorized, message: "No such process" }; gone within 11.083µs of
> this diagnostic's own poll starting

**Recorded as a new data point, not forced into round 8's standing verdict** (candidate 2, session
escape via a `getsid` mismatch, stands alone): this capture shows `getsid` answering `ESRCH`
("No such process"), not a mismatched session id -- the pid was fully gone by the time the
diagnostic polled, not merely alive under a different session. Round 8's own refutation of candidate
1 was specifically that a process mid-exit but not yet `SZOMB`/`P_WEXIT`-flagged still satisfies
`live_member_of_session` and cannot explain the enumeration's member-to-non-member transition; this
capture's "gone within 11.083µs" is a different shape again -- full departure (`ESRCH`) within
microseconds of the diagnostic's own poll, not a live-but-unflagged process. Whether that is
consistent with candidate 2, a narrower variant of candidate 1 round 8 did not consider, or something
else is left to the next review round rather than decided here. Cleared on an isolated rerun with no
code change (`gh run rerun` on the same commit, both `gate` and `macos-measurement` green) -- this
document's own established "disclose, don't chase" threshold for a single occurrence, same method as
every prior recurrence in this row. |

| *(unknown -- no test could be named)* | **New row, 2026-12-01 (review 720)** -- `macos-measurement`, run 46608786772 on `a0c60e0` (comment-only). `cargo test --workspace --all-targets --no-fail-fast` hung for 32 min 41 s until the 30-minute job timeout cancelled it; the job's log was not kept, so the stuck test is unknown. Not attributed to the commit. **Open: watch for a second occurrence; a step-level timeout should keep the log that names the test.** See the dated section at the end. **2026-12-04: the second occurrence came and its log names `a_bound_listener_receives_a_real_knock` (next row). That this first one was the same test is not known.** |
| `a_bound_listener_receives_a_real_knock` (`project_lock::attention::tests`) | **New row, 2026-12-04** -- `macos-measurement`, run 47223223529 on `1582711` (documents only): hung until the test step's 15-minute timeout. 1210 passed and 10 ignored of 1221; this was the one test that never finished. Candidate cause, read in the source and not reproduced: on macOS its socket path is shared with `binding_over_a_stale_socket_file_still_succeeds`. **Test fixed in `9c99a77` (work order item 7): own socket id, and the `accept` has a 5 s deadline, so a lost knock now fails by name instead of hanging.** See the dated sections at the end. |

## 2026-11-07, later the same day -- the `left: 43` is the input line's own echo, and that is a mechanism, not a load story

**Third occurrence of
`runtime::terminal::reader::tests::required_local_bounded_marks_capture_failed_stops_reading_and_
stalls_the_child_without_killing_it`**, `macos-measurement` run
[42358236195](https://github.com/nabbisen/tekstide/actions/runs/42358236195), commit `17c6d91` --
again a markdown-only commit containing no code, again `gate` (Linux) green in the same run, again
verbatim *left: 43*, *right: 0*, `reader/tests.rs:1315`. Three occurrences inside about 24 hours
(`16a108f`, `d09970a` attempt 2, `17c6d91`), on three code-free commits.

**And the identical `43` has an explanation that is not load.** The test writes exactly one line of
input before it starts counting (`reader/tests.rs:1291`):

```rust
.write_input(&handle, b"yes never-drained-because-reading-stopped
")
```

That is **42** bytes written; the payload without its newline is **41**; and a PTY in its default
mode echoes the line back with CRLF translation, which is **41 + 2 = 43** -- the observed number,
exactly, on all three occurrences. Nothing in `runtime/terminal/` sets `termios`/`ECHO`, so the
default applies on both platforms.

So the 43 bytes are almost certainly **the test's own input echo**, produced by the PTY when
`write_input` was called -- *before* `CaptureFailed` -- and drained after it. That hypothesis
explains every feature of this row that "load-sensitive" does not:

- **Why the count is identical every time.** It is a fixed line, not a variable amount of `yes`
  output. `yes` flooding the channel would be far more than 43 bytes and would differ run to run.
- **Why `yes`'s own output never appears.** The reader really did stop; the property it names holds.
- **Why it is timing-dependent at all.** The only variable is whether the echo is drained before or
  after `CaptureFailed` is observed, and Linux's faster PTY/scheduler path usually wins that race.

**What this does to the disposition.** The "load-sensitive, re-run when idle" framing is wrong for
this row: load only decides who wins the race, it is not the cause. The real question is a product
one and it is still open -- *should bytes read before a capture failure be delivered after it?* By
the assertion's own words they are unrecorded output reaching the display, and a real user's
keystroke echo would produce the same bytes as this fixture does. So the test may be right and the
product may have a small ordering hole, or the assertion's window may simply be wider than the
property it means to state. **That is a decision, and it needs the measurement before it, not
another rerun.** Investigation instruction issued.

**One more thing both of this document's open diagnostics have in common.** This assertion reports
`drained_total` as a *length* and never the bytes. Had it printed the content, this would have been
answered on the first occurrence instead of the third -- the same shape as the explorer row's empty
load-average string: an instrument that reports a number without the one detail that would identify
it. Two rows, two reds made uninterpretable by their own messages. Worth treating as a pattern when
writing the next measurement assertion, not as two coincidences.

## 2026-11-07 -- the probe this document asked for on 2026-11-03 came back, and it found a production defect, not a flake

`macos-measurement` run
[42358814225](https://github.com/nabbisen/tekstide/actions/runs/42358814225), commit `460f78d` --
again markdown only, again `gate` green. One failure,
`project::watch::tests::a_real_change_is_fed_to_the_batcher_and_drains_as_a_scan_request`
(`watch/tests.rs:877`), and this time the message carries the probe the 2026-11-03 section demanded:

```
the change is waiting on its window -- review 657: this alone cannot tell "no notice arrived"
from "a notice arrived and was dropped"; reported paths: ["/private/tmp/tci/tekfeed-real"],
watched root: "/private/tmp/tci/tekfeed-real"
```

**The recorded candidate mechanism is refuted.** That section's hypothesis was two spellings of the
root -- `$TMPDIR` via `/var` against the canonicalized `/private/var` -- dropping a notice silently.
The two strings in this message are **byte-identical**. Canonicalization is not the problem.

**What the message actually shows, read against the code.** The reported path **is** the watched
directory, not a file inside it. `WatchOwner::record_changed_paths`
(`crates/tekstide-core/src/project/watch/owner.rs:155-167`) records a notice against the reported
path's **parent**, and only if that parent is watched:

```rust
for path in paths {
    let Some(parent) = path.parent() else { continue; };
    if self.scope.is_watched(parent) {
        self.batcher.record(parent.to_path_buf(), at);
    }
}
```

Its own doc comment states the assumption out loud: *"a non-recursive watch reports changes in its
own directory, so the parent of a real event is always watched."* That is **inotify's** contract --
Linux reports `watched_dir/filename`, whose parent is the watched directory. For the reported path
in this failure, `parent()` is `/private/tmp/tci`, which nothing watches, so the notice is dropped
without a trace. The code is doing exactly what it says; what it says is only true on Linux.

**So this is not a test-reliability row any more.** The backend is
`notify::RecommendedWatcher` (`watch/backend.rs:44`), which on macOS is FSEvents, and FSEvents
reports directory-granularity events and coalesces them. In production that means: **a file change
inside a watched directory, reported at directory granularity, produces no scan request at all on
macOS** -- the watcher silently does nothing. Shipped in `0.38.0`. The intermittency is the
symptom, not the bug: when FSEvents happens to name the file, the path's parent is the watched
directory and everything works; when it coalesces to the directory, the change is lost. A busy
machine makes coalescing likelier, which is why this looked like load for four days.

**A second, related hypothesis -- explicitly not confirmed.** The other `project::watch` failure in
this window, `reading_a_watched_file_is_not_reported_but_writing_it_is` (*left: 3*, *right: 0*,
2026-11-07, run 42357157545 attempt 2), is the mirror image: three events where none were expected.
`WatchOwner` filters reads at `owner.rs:62` with `matches!(event.kind,
notify::EventKind::Access(_))`, which again encodes inotify's fidelity (`IN_ACCESS`). If FSEvents
reports a read as `Modify` or `Any` instead, that filter cannot catch it and reads become changes.
**Not measured** -- the probe is to print the event *kinds* alongside the paths, the same way the
path probe was added here. Recorded as a hypothesis with a named probe, not as a finding.

**Priority, restated.** This outranks the `left: 43` echo row I put first an hour ago, and both
outrank the load-average diagnostic and RFC-076 D3. It is a functional defect in a shipped
platform's support, found because someone insisted the message print its evidence. That is the
second time today a disclosed number turned out to carry its own answer once the content beside it
was printed -- the first being the echo arithmetic. **Write the probe into the assertion, not into
the review response.**

**2026-11-07, later the same day -- step 1 reproduced, step 3 instrumented, not yet captured.**
Per the macOS-watch-semantics instruction: `project::watch::tests::a_change_reported_as_the_
watched_directory_itself_is_dropped` (new, `watch/tests.rs`) reproduces the directory-granularity
drop on **Linux**, platform-independently, by constructing the notice directly rather than
depending on what any one kernel reports -- confirming the defect is in `record_changed_paths`'s
own matching rule, not the backend, exactly as this section's own reading already concluded.
Verbatim, before any fix:

```
a change reported at the watched directory's own granularity (FSEvents' coalesced shape) must
still produce a scan request for that directory -- the reported path is
"/dev/shm/tek-directory-granularity", the watched directory is "/dev/shm/tek-directory-granularity",
and the current matching rule treats only a path whose *parent* is watched as a change, so this
one is dropped
```

Left `#[ignore]`d rather than fixed: which rule replaces the dropped match (accept the reported
path itself when it is watched, narrow; or walk up to the nearest watched ancestor, wide) is the
owner's own call -- `record_changed_paths_drops_a_grandchild_of_an_admitted_directory` exists
specifically to keep the "never recurses" boundary the wide option would put real pressure on, so
this is not a free choice between two equivalent fixes. Both readings and a recommendation are in
review request 662.

The sibling's own probe (`[watch-notice-probe]`, `owner.rs`'s `wait_for_notice`) is committed and
live -- confirmed working on Linux (reads print `Access(Open(Any))` and are filtered, the one
write prints `Modify(Data(Any))` and is reported, exactly as expected) -- but **two macOS CI runs
since committing it** (`42368241443`, a push; `42368714835`, a manual `workflow_dispatch` retry)
both came back fully green, so `reading_a_watched_file_is_not_reported_but_writing_it_is` did not
fail on either and there is no real macOS event-kind message yet to report. Not chased further
with more retries -- the probe is in place and will capture the real message automatically the
next time this test fails naturally on macOS; forcing more CI runs to go looking for an
intermittent is the load-sensitivity mistake this same document spent four days correcting,
applied to a different row.

## 2026-11-07, FIXED -- response 662: narrow, with both-match recording both

**The rule is decided and implemented.** `record_changed_paths` (`owner.rs`) now checks two
branches independently, recording both when both match rather than choosing one:

- `self.scope.is_watched(path)` -- the reported path is itself a watched directory (FSEvents'
  coalesced shape, the defect this row names).
- `self.scope.is_watched(path.parent())` -- the reported path's parent is watched (inotify's own
  contract, the rule this module originally shipped with, and what macOS reports whenever FSEvents
  does name the file).

**Why narrow, not the wide ancestor-walk**, decided by the owner rather than picked unilaterally:
this project's own backend already recurses at the kernel level on macOS
(`the_hostile_tree_is_watched_only_where_the_policy_admits_and_never_recurses`'s own doc comment),
and `record_changed_paths_drops_a_grandchild_of_an_admitted_directory`'s `is_watched(parent)` check
is what enforces RFC-028 D2's "never recurses" guarantee at the *application* level against that
backend. Walking up to the nearest watched ancestor for every report would convert a grandchild
event into a scan of its watched ancestor -- the shape that test exists to keep out -- so a defect
fix does not get to retire a documented RFC guarantee by itself. (Correction to the recommendation
that led here: the risk is redundant *scans* of watched ancestors, not reads of unwatched data --
every value `record_changed_paths` can record is watched by construction under either rule. The
conclusion stands; the stated reason was overstated and the correction is on the record.)

**The required addition, found by the case the narrow framing itself missed**: `root` is always
watched (`WatchedDirectory`'s own doc: "the root, the expanded folders and the folders of open
documents"), so a watched directory nested inside another watched directory is the *ordinary*
state once any folder is expanded, not a corner case. For a report of `root/sub` where both are
watched, `is_watched(path)` and `is_watched(parent)` answer different questions -- "something
inside `root/sub` changed" versus "`root/sub` itself changed as an entry of `root`" -- and a path
alone cannot tell them apart. Recording only one silently drops the other's own class of change, so
both branches are checked and both are recorded when both match. Safe (both values are watched by
construction) and cheap (`ScanBatcher`'s own `BTreeMap` collapses a directory recorded twice into
one pending entry with an extra coalesced-event count, not a duplicate).

**On the record, not fixed, not in this slice**: today's rule (either version) is already one
level porous for directory-granularity reports in one specific sense -- a coalesced report of
`root/unwatched_sub` has parent `root`, which is watched, so it already records `root` and already
produces a scan, before any of this slice's own changes. Benign (the scan reads `root`, which is
admitted, and never descends) and not fixable from the path alone (nothing distinguishes "FSEvents
coalesced a change from inside `unwatched_sub`" from "`unwatched_sub` was created in `root`," which
`root` genuinely should be rescanned for). Recorded so the grandchild test's own name is not read
as a stronger guarantee than the code actually gives on macOS.

**Tests**: `a_change_reported_as_the_watched_directory_itself_is_dropped` un-`#[ignore]`d, now
green under the real fix. New:
`a_report_of_a_watched_directory_nested_inside_another_watched_directory_records_both` proves the
both-match case specifically -- the one part of the rule no prior test covered.
`record_changed_paths_drops_a_grandchild_of_an_admitted_directory` needed no change (checked by
hand, confirmed by the test suite): its own grandchild path is neither equal to a watched directory
nor has one as its parent, so neither new branch fires.

**The probe, gated**: `[watch-notice-probe]` (`owner.rs`'s `wait_for_notice`, for the sibling row
immediately above) is now `#[cfg(test)]`-only via a `watch_notice_probe` helper, the same shape
`runtime::git::git_gate_probe_origin_for_key` already establishes -- a no-op in a shipped binary
(confirmed directly: `strings` on a `--release` build of `libtekstide_core.rlib` finds the doc
comment's own text but not the `eprintln!` format string itself), not an unconditional print on
every watch notice in a hot path. Still live for the next natural recurrence on macOS; the sibling
row above stays open.

**This row moves to FIXED.** Four days misattributed to load, the dates left on the record above
rather than tidied away. Full gate green, both platforms, confirmed directly via `gh run view
--exit-status`, not a piped command's own exit code.

## 2026-11-07 -- a fifth `drawing_the_largest_tree`, recorded as UNEXPLAINED, and the reviewer did not read his own push's CI

**Fifth occurrence**, `macos-measurement` run
[42359486070](https://github.com/nabbisen/tekstide/actions/runs/42359486070), commit `d47fe9b` --
the reviewer's own push, the one that wrote the macOS-watch production-defect section above.
Documentation only; `gate` green in the same run. Verbatim:

```
the windowed view of a 10000-row tree took 101.724375ms (best of 5). A number just over the
bound while the machine's load average ("") is well above its core count points at load, not a
regression: re-run when it is idle.
```

`explorer/tests.rs:1002`, same empty `("")` load-average string as all four before it.

**Recorded as UNEXPLAINED, not as load.** This is the disposition made earlier the same day
applying to itself: *"Until it is fixed, no further occurrence of this row may be dispositioned as
load -- a fifth occurrence with an empty string is recorded as unexplained, not as more of the
same."* The diagnostic is still broken, so there is still no measurement, so this datum says only
that the assertion failed at `101.724375ms`. It is the largest of the five (`100.922167`, `85.044`,
`83.712292`, `85.519333`, `101.724375`), which is worth nothing without the load number beside it.

**And the method failure, which is mine.** I pushed `d47fe9b`, announced it, and did not read its
CI. The red sat undisclosed until the dev team's own request 662 listed the run history and I saw
it there. This is the same failure I have corrected in review responses repeatedly -- a push is not
finished until its CI has been read -- committed by the person who wrote the rule, one commit after
writing it. Disclosed here rather than quietly appended to the row above, because the gap in the
record is the part worth remembering: for roughly two hours this document was missing a data point
about the very row whose disposition it had just tightened.

## 2026-11-07 -- the `drawing_the_largest_tree` row has been citing its own cure as a diagnosis since 2026-10-21

Found while correcting a sentence of my own on the `hostile_tests` row above. It is the more
important of the two.

**The citation.** That row opens by filing itself as *"a load-sensitive timing budget, the same
class as `change_review_content_view_build_cost_by_line_count_measurement` above."* Read that row
(row 29 of the table):

> **Fixed, `0.29.0`: rewritten as a paired ratio against a reference workload timed in the same
> run, so load no longer decides it** [...] Re-confirmed closed by the test-flake-disposition pass
> (2026-10-09): still passes, no recurrence since the fix.

So the test `drawing_the_largest_tree` was filed as "the same class as" **stopped being that class
in `0.29.0`**, by a shape change, and has not recurred since. The row cited the cure and read it as
a diagnosis. Five occurrences later, the shape change has still not been applied to the test that
cited it.

**The project has already written the rule down, in code.** `hostile_tests.rs:283-288`:

> a ratio is a *scaling* assertion, not a *budget* one (the budget lives in qa-evidence.md and the
> measurement harness, which do use worst-of-N -- what a user can suffer)

and `shell/tests.rs`'s change-review assertion says the consequence out loud:

> Both sides of this ratio were measured back to back, so machine load affects them almost equally
> -- this is a real slowdown in the view-build path, not noise.

**The split this implies, which two of three rows already follow.** A *budget* -- what a user can
suffer -- belongs in the measurement harness and `qa-evidence.md`, worst-of-N. A *suite assertion*
belongs in a ratio measured in the same run, which load scales on both sides. `hostile_tests`
follows it. The change-review test was converted to follow it and stopped flaking.
`drawing_the_largest_tree` does not: it carries an **absolute** bound (80 ms debug / 8 ms release)
in the suite, which is the shape this codebase abandoned once already for this exact reason.

**And it is redundant with its own second assertion.** That test already measures a reference
workload -- `whole`, building all 10 000 rows -- and already asserts `windowed * 10 < whole`
(*"virtualisation must be worth it"*). That assertion is a ratio, measured in the same run, and it
has **never** failed across five occurrences; every one of the five was the absolute bound. The
load-robust half of this test has been quietly doing its job the whole time.

**So the recommendation changes.** The load-average diagnostic stays worth doing -- a measurement
that cannot report its own conditions is a bad instrument regardless -- but it is no longer the
answer for this row. The answer is the one this project already validated: **move the user-facing
budget to where budgets live, and let the suite assert the scaling property it can actually hold.**
That is a design decision, it is mine, and it is now written as its own instruction rather than
bolted onto the diagnostic slice.

**What this says about the four days.** Every disposition on this row traced back to a precedent
that was itself a record of a fix. Nobody followed the citation. I did not follow it either, through
five occurrences, a disposition I wrote, and a correction I wrote to that disposition -- I only
followed it today because I had to go and read a sibling assertion's message to correct a different
mistake of mine. The lesson is not "check citations"; it is that a register row citing another row
should quote what it is relying on, so a stale precedent cannot be inherited silently.

## 2026-11-07, later still -- the shape change landed: the absolute bound is gone, the ratio carries the test

Per `tekstide-start-explorer-frame-budget-shape.md`. `drawing_the_largest_tree_builds_only_the_
window_and_fits_inside_a_frame` no longer asserts `windowed < bound` (the 80ms debug / 8ms release
absolute budget, and the `eprintln!` of `/proc/loadavg` that only ever printed `("")` on macOS,
both removed together). `windowed * 10 < whole` is now the test's only assertion -- the same-run
ratio that has never failed across all five prior occurrences, exactly the shape `0.29.0`'s own
fix for `change_review_content_view_build_cost_by_line_count_measurement` already validated, and
exactly what `hostile_tests.rs:283-288`'s own rule asks for.

**Not a red-silencing change**: the reasoning is unchanged by whether this test ever fails again --
the assertion removed was the wrong shape for a suite run on shared, variable-load hardware, and
was redundant with an assertion already in the same test that has never once needed a rerun.

**The budget is not deleted, only moved — and the move is proposed, not yet landed**, per the
instruction's own "bring me the proposal before you implement it": see review request for the
home proposal (a dedicated release-build, worst-of-N measurement) and the owner's own decision
before that measurement exists anywhere. Until then, the user-facing property this bound protected
(a window of the largest tree costs well under half a frame in a release build) is checked nowhere
in CI -- a real, acknowledged gap for the span between this commit and whichever follow-up lands
the new measurement, not an oversight.

**Every dated entry above, including the four misattributed recurrences and the full disposition
section, is left exactly as written.** That history is the evidence this change is justified by,
not something to tidy away now that it is resolved.

**Row 7 is a different cause, added deliberately rather than by accident.** Every row above shares
the process-leak (later, audit-store) pressure this document investigates; row 7 does not -- it is
a wall-clock view-build measurement (`suite-assumes-it-owns-the-machine.md`, item 2) asserting a
500ms budget, and it failed 6 of 7 red runs in review 338's own gate at a load average of 59.7 on
a 32-core box, produced by this project's own repeated full-suite runs, not by anything leaked. Its
own message used to claim a failure "would indicate a real regression, not measurement noise" --
every observed failure was noise, and the message could not tell the two apart. Fixed to report
what was crossed and the load average alongside it, rather than claim which cause it hit; kept in
the default suite rather than `#[ignore]`d, matching this table's own precedent -- a recorded,
honestly-worded flake still runs and still catches a real regression the day one lands, where an
ignored test stops running at all. Recorded here for the same reason the other six are: so the
next person who meets it under load spends a lookup, not a day.

**Rows 3, 4, and 6's cause closed 2026-08-26** — `rfcs/handoffs/audit-store-test-isolation.md`'s fix isolates every test's own audit store, removing the one-shared-SQLite-database contention the "ROOT CAUSE, CONFIRMED" section below traced row 3 to. Checked reachability rather than assuming it: rows 1, 2, and 5 live in `tekstide-core`, which has no access to `open_real_audit_store` at all -- that function, and the `update()` write call sites that reach it, are defined entirely in the `tekstide` binary crate, so those three rows are **categorically not** caused by this (row 5's own text above already said as much speculatively; this confirms it structurally, not just as an unconfirmed guess). Rows 3, 4, and 6 all live in `tekstide`'s `shell/tests.rs`, and all three were directly observed transitively reaching `open_real_audit_store` (each panicked against an intermediate, over-strict version of this fix that required every reaching test to opt in -- see that handoff's own write-up for why that version was wrong and was replaced). Row 3 additionally had its pre-fix flake reproduced directly (3 of 4 quick repro runs failed, 2-3 failures each, against a fresh `XDG_STATE_HOME`) immediately before the fix, then 5 consecutive clean full-workspace parallel runs confirmed after. Rows 4 and 6 were not individually reproduced as standalone flakes the way row 3 was, so their closure rests on reachability plus the same structural fix, not on a matching before/after reproduction each.

**The fourth was added 2026-08-24 and the count above was edited with it**, because "three
distinct tests" is a count, and `ARCHITECTURE.md` records counts as state-asserting text that a
reference sweep cannot find. This document would otherwise have gone on saying three while
naming four, which is the failure it exists to describe, in the document describing it.

The fourth arrives through the same machinery as the others — `launch_real_managed_agent_run`
and `poll_approval_channels_until`, i.e. a real adapter process over a real socket — so it is
not a new cause. It was disclosed by the implementer with the correct reasoning attached: their
change touched only `rfc_docs_invariants.rs`, a separate test binary, so it cannot be the
source. **Not reproduced by the reviewer**, deliberately: this document's own instruction is not
to chase the symptoms individually, and a 3-in-150 event is not worth a sampling run to
re-observe what is already diagnosed.

**The fifth, added 2026-08-25, is a different shape than the first four**: it never calls
`launch_real_managed_agent_run` at all — `is_still_answerable_reflects_the_real_connection_state`
uses `ApprovalCoordinator::receive` directly with a real socket peer, `drop`s that peer, and
checks connection state immediately afterward, with no process spawn anywhere in the test itself.
Disclosed with the same reasoning applied honestly rather than assumed: the change under review
touched `change_detection.rs`, `changeset.rs`, `session.rs`, and `shell.rs`'s change-review
rendering — nothing in the approval/coordinator/socket path — so it cannot be the source. What
plausibly connects it to the same underlying pressure is the assertion's own shape: it depends on
the OS delivering a socket-close notification promptly enough for an immediate next check to
observe it, which is exactly the kind of timing this document's diagnosed process-leak pressure
(leaked shells, leaked PTYs, orphaned process groups) would perturb. Not confirmed as the same
root cause, only consistent with it — recorded rather than asserted.

Every one of those disclosures was the right individual call — reported rather than re-run
past, confirmed non-deterministic in isolation, not attributed to the slice that saw it.
**Collectively they are the problem**: a diagnosed defect is being re-observed instead of
repaired, and each new symptom costs a reviewer and an implementer the time to establish it is
the same old thing.

Measured rate, from the sampling already recorded: **3 failures in 150 full-suite runs.** Not
enough to block work. Enough that every contributor will meet it. That figure is from the
original sampling and has not been re-measured since; treat it as a floor rather than a current
rate, given that the number of distinct tests observed failing has grown from three to four
without anyone re-running the sample.

## A second, distinct cause: the production spawn path (added 2026-08-24)

Everything above concerns two `approval::tests` call sites, which the original fix covered.
**`runtime/terminal/launch.rs` — the real shell-spawn path the product itself uses — was never
given the same treatment**, and has the identical defect: `RunningTerminal` holds a `Child` with
no `Drop` impl, and nothing calls `.kill()`.

Found during RFC-038 PR-038-C (request 299) when a test run hit `PTY exhaustion (os error 28)`
and cascaded into roughly seventy unrelated failures. Investigation found **4023 orphaned idle
`/bin/sh` processes** (`PS1=tekstide$`, reparented to `systemd --user`, ages up to ~2.5 hours),
with the PTY pool at 4096/4096. They ignored `SIGTERM` — confirmed via `SigIgn` in
`/proc/<pid>/status` — and cleared only under `SIGKILL`.

The implementer stopped before killing anything, confirmed via `/proc/<pid>/environ` and
`/proc/<pid>/fd` that these were genuinely orphaned Tekstide artifacts rather than the owner's
real terminals, and asked for authorization first. That was the right call at that scale.

**This document's title and original framing invited the reading that the leak was fixed.** It
was fixed at two call sites. The path that spawns a shell for a real user was not among them,
so any panicking terminal test still leaks its shell.

**Not yet fixed.** `runtime/terminal/launch.rs` needs the `KillOnDropChild` treatment the
approval call sites already have. Deliberately not folded into a UI slice.

**Whether the shipped application can trigger this is unknown and worth determining** — on
ordinary exit the PTY master closes and a shell normally takes `SIGHUP`, which is likely why no
user has reported it. That is a plausible mechanism, not a verified one, and it is stated here
as unverified rather than as reassurance. What is certain: RFC-039 PR-039-C adds a
user-triggered close path, which is exactly the shape that would make it reachable. That slice
is required to call `request_terminate` before closing — see
`039-interaction-model-and-visible-affordances/what-closing-a-project-must-not-lose.md` §6.

## The fix for the second cause — SCHEDULED 2026-08-25, ahead of RFC-040 PR-040-C's re-gate

Authorised by the human owner after a **second incident**: 3,899 leaked shells, `/dev/pts` at
4096, ~80 tests failing in 0.24 seconds because no PTY could be allocated. Everything leaked was
under 3.3 hours old — one working session, not accumulated debt.

**Its own slice, its own commit, its own review.** Not folded into a UI slice; RFC-040 PR-040-C
is complete and waiting, and it re-gates *after* this lands, because three more full-suite runs
against an unfixed leak recreate the problem the runs are meant to detect.

### What to build

`RunningTerminal` (`runtime/terminal/launch.rs`) holds a bare `Child` with **no `Drop` impl**.
`KillOnDropChild` — the fix the two `approval::tests` call sites already have — lives in
`test_support.rs`, which is `pub(crate)` and compiled in production, so it is reachable; whether
to reuse it or give `RunningTerminal` its own `Drop` is yours, with one constraint below.

### The constraint that makes this dangerous, and is not obvious

**Today, dropping a `RunningTerminal` means nothing. After this change it means killing a user's
running shell.** Every existing drop site was written when drop was harmless, and none of them
was reviewed against the consequence you are about to give it.

The sessions map (`HashMap<TerminalId, RunningTerminal>`) has **three `remove` and two `insert`
sites**. An `insert` over an existing key drops the old value; a `remove` whose result is
discarded drops it there.

**Required before writing the `Drop` impl:** enumerate every one of those five sites and state,
per site, whether a drop there means "this terminal is finished" or "this value is moving". If
any is the second, a naive `Drop` kills a live terminal the user is still using — a far worse
defect than the leak, and one no existing test would catch, because no existing test asserts that
a terminal *survives* an unrelated map operation.

That is the reachability discipline applied to a destructor: before making a drop consequential,
name every place it happens.

### The process group, not just the child

`RunningTerminal` carries `process_group_id`, and this product's real termination path
(`request_terminate`) signals the **group**, SIGTERM escalating to SIGKILL, guarded against
signalling a group id ≤ 1. A `Drop` that kills only `child` leaves the rest of the group.

Drop is a **last-resort safety net, not the normal path** — RFC-039 PR-039-C made
`request_terminate` the normal one. Decide deliberately what Drop does when the normal path has
already run (it must be idempotent and must not block), and say what you decided.

### Evidence

- **Show the leak happening, then not happening**, per this document's own standing instruction:
  process count before and after a deliberately panicking terminal test. `test_support.rs`'s own
  `KillOnDropChild` tests are the shape.
- A test that a live terminal **survives** an unrelated sessions-map operation, if any of the
  five sites turns out to be a move.
- Ablate by removing the `Drop` impl and confirming the leak test fails.

## Evidence, 2026-08-25: the second cause fixed, and a third found

**The five sites enumerated before writing the `Drop` impl**, per this document's own required
discipline. `self.sessions.remove`/`.insert` in `runtime/terminal/launch.rs` and
`termination.rs`: exactly three `remove`, two `insert` — grepped, not assumed. Both `insert`
sites key on a freshly minted `TerminalId::new_uuid()` (`TerminalSession::new`'s own
construction), so neither can ever evict a session actually stored under that key. All three
`remove` sites are reached only after the child has exited on its own
(`wait_for_child_outcome`, a real `try_wait` confirms it) or the process group is confirmed
gone or given up on after a full SIGTERM/SIGKILL escalation
(`wait_for_process_group_outcome`, `request_terminate`'s own final give-up arm). None removes a
session the caller still expects to keep running — every one of the five is "this terminal is
finished," never "this value is moving." No sixth site found (`grep -rn "\.sessions\b"` across
the module returns exactly these seven references, the other two being read-only `get`/`get_mut`
borrows).

**The `Drop` impl.** `RunningTerminal::drop` signals `-process_group_id` (not just `child`) with
`SIGKILL` directly — no SIGTERM grace period, since a destructor that blocks on a timeout is
unacceptable and `request_terminate` is the normal path this is a last-resort net under, not a
replacement for — guarded by the same `<= 1` refusal `send_signal_to_process_group` already
applies, then reaps this value's own direct child (`child.wait()`, harmless/`Err` if already
reaped). Idempotent by construction: fires on every one of the five sites above, not only a
leak, and a signal to an already-dead group or a `wait` on an already-reaped child both no-op
harmlessly.

**Leak shown happening, then not happening — ablated.**
`dropping_a_running_terminal_kills_the_real_process_group`
(`runtime::terminal::tests`): launches a real shell through `LinuxTerminalRuntime`, panics inside
`catch_unwind` before any explicit cleanup, asserts the real process is dead by the time
`catch_unwind` returns. Temporarily removed the `Drop` impl's body, re-ran this test alone:
failed, `process_is_alive` still `true` — the exact defect this fix exists to prevent,
reproduced on demand. Restored, re-ran, green.

**Insert-does-not-evict, proven against two real terminals.**
`launching_a_second_terminal_does_not_kill_the_first`: launches two real shells in the same
runtime, asserts the first is still alive after the second's own `insert`. Real cleanup via
`request_terminate`, not relying on the guarantee this test is not the one proving.

**Measured, the gate's own required form.** Before this fix (the incident that authorised it):
3,899 leaked `/bin/sh` processes, `/dev/pts` at its 4,096 limit, ~80 tests failing in
0.2–0.8 seconds — too fast to have run, meaning no PTY could be allocated at all. After: three
consecutive `cargo test --workspace --all-targets --all-features` runs, all clean (404 tekstide +
736 tekstide-core, the two new tests included), with the leaked-process count settling at a
small, **constant** 32 after every run (2 pre-existing/unrelated + a consistent 28 from one
specific test, not a growing pool) — see the third-cause finding below for what that 28 actually
is. `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --all-features -- -D
warnings` both clean throughout. `git diff --check` clean.

**Do not chase symptoms individually — not done.** No change to
`terminal_session_limit_headless_n_pane_wake_throughput_benchmark` or any other test that happens
to trigger the third cause below; the harness/runtime defect enumerated and fixed here is
`RunningTerminal`'s missing `Drop`, not any individual test's own shape.

### A third, distinct cause, found while verifying the second fix was complete

**Not fixed by this response. Disclosed, not chased into a fix, per this document's own standing
instruction not to scope-creep a UI/harness slice into a deeper redesign.**

Isolating `cargo test -p tekstide` alone (clean, 404/404, zero panics) still left 28 processes
behind — the fix above only accounts for zero. Bisecting by test name found the source:
`terminal_session_limit_headless_n_pane_wake_throughput_benchmark` alone leaks exactly 28
(matching its own `1+3+6+8+10` pane counts across five loop passes) — every one confirmed, via a
temporary diagnostic, to have had `Drop for RunningTerminal` actually fire and its `kill(-pgid,
SIGKILL)` return success. The 28 processes still alive afterward are a **different** set of pids
from every one that `Drop` signalled.

**CORRECTED 2026-08-26 — the reason below is wrong; the conclusion is right.** A backgrounded job
does get its own process group, but **not** because the shell has a controlling terminal.
Measured twice (no tty, and with a controlling tty via `pty.fork`): a *non-interactive* shell
keeps its `&` job in its own process group, `monitor` off. What actually does it is that this
application launches `/bin/sh` **with no `-c`**, reading from the PTY — which makes bash
*interactive*, which enables monitor mode, which is job control. The distinction decides the fix:
every job group lives **inside the shell's session**, so containment is reachable. See
`rfcs/proposed/043-terminal-process-containment.md` and, for the descriptor half — the actual root
cause of the leak's persistence — `rfcs/handoffs/pty-master-fd-inheritance.md`.

**The descriptor half — FIXED 2026-08-26.** `OpenPty::new` now sets `O_CLOEXEC` on both the PTY
master and slave, plus a belt-and-brace `close_range` in `spawn_pty_child`'s own `pre_exec` (both
independently verified against a real, ablated test —
`rfcs/handoffs/pty-master-fd-inheritance-qa-evidence.md`). **This does not fix the backgrounded job
escaping termination** — that is still RFC-043's job, undone below — but it closes the mechanism
that made the escape *self-sustaining*: measured directly, before this fix the 28 leaked shells
from `terminal_session_limit_headless_n_pane_wake_throughput_benchmark` stayed alive indefinitely
(`state=S`, blocked on a `printf` into a PTY another process still held the master of); after, the
same 28 moved to `state=R` (running, hitting `EIO` instead of blocking) and were gone within
`FLOOD_SCRIPT`'s own 30-second deadline, and `/dev/pts` occupancy never rose above baseline during
the run at all. The orphan still exists, briefly; it no longer holds a PTY slot hostage while it
does.

**Original text, retained:**

**Root cause: a backgrounded job gets its own process group.** `FLOOD_SCRIPT` (this test's own
helper, and `TerminalFlood`'s measurement path) ends its loop with `&`, "so the shell stays
interactive." `/bin/sh` on this machine is `bash`, and bash places a background job into its own
new process group when it has a controlling terminal — which every terminal this runtime launches
does (`spawn_pty_child`'s own `TIOCSCTTY`) — regardless of whether the shell is "interactive" in
the traditional sense. The leaked processes are each their own session/group leader (`PID ==
PGID`), consistent with being the backgrounded job, not the original shell (which the `Drop`
above did successfully kill, by pid, confirmed).

**This is not new, and not specific to `Drop`.** `send_signal_to_process_group` — the
already-reviewed, production `request_terminate` path — signals the identical single
`-process_group_id`. Verified directly: launched a real shell, wrote a backgrounded loop into it,
called `request_terminate` with real timeouts. It returned `Terminated { outcome:
KilledAfterTimeout { .. } }` — **reporting success** — while the backgrounded job was still alive
half a second later, orphaned to `systemd --user`. **The production termination path can report a
terminal terminated while a process it launched keeps running.** Whether a shipped Tekstide can
reach this (a user's own terminal running any command that backgrounds a job — `sleep 30 &`, a
long build with `make -j &`, and so on — inside a session the user then closes) is not yet
determined; this response only confirms the mechanism, against a synthetic script, not real usage
patterns.

**Why not fixed here:** the fix requires deciding what "closing a terminal" *should* mean for a
job the user backgrounded inside it — kill it too (a bigger blast radius than today's contract
describes), or leave it running by design (the way a real terminal emulator's own "close tab"
often works, and `nohup`'s entire reason to exist) — a product decision, not a mechanical one,
and out of a leak-fix response's own scope. A `cgroup`-based or PTY-session-wide (`kill(-sid)` /
rely on `SIGHUP` reaching the whole session rather than one process group) approach would need its
own investigation into whether it over-reaches (killing things the current single-group signal
correctly leaves alone).

**Practical effect on this document's own gate:** RFC-040 PR-040-C's re-gate is not blocked by
this — 28 leaked processes per run of one specific benchmark test is a bounded, understood cost,
not the unbounded pool-exhaustion cascade the second cause produced. Anyone re-running the full
suite repeatedly (as gates in this project require) should expect the leaked-process count to
climb by ~28 per run until something cleans them up, and should not mistake that for a
regression in this fix.

**The job-escapes-termination mechanism itself — FIXED 2026-08-26, RFC-043 PR-043-B.** The
product decision this section said was needed got made (RFC-043's own D1/D2: kill, but only
within the session -- see that RFC's "Decided on acceptance"), and `request_terminate`/
`RunningTerminal::drop` both now `SIGHUP` the session leader first, then enumerate and `SIGKILL`
whatever remains in the *session* (not the process group `send_signal_to_process_group` used to
target). Measured directly against this exact document's own repro shape (a real backgrounded
loop, a real close): **0** leaked processes after the 28-pane benchmark, not 28. The "practical
effect" paragraph above -- expect ~28/run to accumulate -- **no longer describes this suite**;
left in place above as history rather than deleted, since the number this document's own gate
users should now expect is zero, and knowing what changed matters more than a smaller number by
itself. **The close-confirmation dialog's wording, and
`terminal_process_groups_confirmed_empty`'s own rename/rewiring in `shell.rs` -- FIXED, RFC-043
PR-043-C.** The dialog names the consequence before the `Close` click is pressed (RFC-034 D4's
rule), and the field -- renamed `terminal_session_confirmed_empty` -- now reads
`SessionConfirmedEmpty`'s own real field directly; see the "Reviewer addition" section below for
why that specifically closes the `KilledAfterTimeout` question it left open.

**Reviewer addition, 2026-08-25 — this reaches the audit trail, which the finding as filed did
not say.**

RFC-039 PR-039-C's close path computes `fully_confirmed` from the termination outcome
(`shell.rs:3740`):

```rust
let confirmed = matches!(
    outcome,
    TerminationOutcome::Exited { .. }
        | TerminationOutcome::TerminatedBySignal { .. }
        | TerminationOutcome::KilledAfterTimeout { .. }
);
```

`KilledAfterTimeout` counts as confirmation — and `KilledAfterTimeout` is exactly what the
investigation above observed `request_terminate` returning **while the backgrounded job was still
alive**. So `SafeCloseDecision::Closed { fully_confirmed: true }` can be written to the durable
audit store while a process that terminal launched keeps running.

RFC-013 anticipated half of this and does **not** cover this half. Its rule — *"a safe-close
`applied` outcome means Tekstide issued the selected terminate/abandon action; it does not mean
the process exited"* — makes the *outcome kind* honest. `fully_confirmed` is a separate, stronger
field added later by RFC-039 PR-039-C, and its name and meaning assert that termination **was**
confirmed. That assertion can be false.

This is the class this project treats most seriously: a durable record claiming more than it
knows, like the transcript privacy claim and restricted mode's blocked-feature count. Bounded —
it needs a backgrounded job — and not urgent, but not cosmetic either.

**The question to answer, not decided here:** is `KilledAfterTimeout` confirmation at all? It
means the escalation ran and observation was given up on, which is weaker than `Exited` or
`TerminatedBySignal`. Narrowing `confirmed` to exclude it, re-checking group emptiness after the
kill, or renaming the field to what it can support are three answers with different costs.
Whoever takes the third cause takes this with it.

**Answered, RFC-043 PR-043-C: none of the three, directly.** The field no longer asks "was this
outcome variant one of the confirmed-looking ones" at all -- it reads `SessionConfirmedEmpty`'s
own `confirmed` field, D3's real, independent re-enumeration of the *whole session*, taken
immediately before `request_terminate` returns. `KilledAfterTimeout` (or any other outcome) no
longer has anything to do with the computation; a `KilledAfterTimeout` paired with a real
`confirmed: true` correctly reports `true`, and a clean `Exited` paired with a real
`confirmed: false` (session re-check failed) correctly reports `false` -- proven in both
directions by `terminated_outcome_and_session_confirmation_does_not_infer_true_from_a_clean_exit`/
`..._does_not_infer_false_from_an_orphaned_outcome` (`shell/tests.rs`). This is closer to
"re-checking [session] emptiness after the kill" than to a narrowed match or a bare rename -- it
replaces the inference with the actual re-check RFC-043 D3 already performs, rather than trying to
approximate that re-check from a different signal.

**The sixth row is a candidate and is marked as one.** Observed **once in ten** full-workspace
runs by the reviewer, in the same run as `command_approval_family_...` — the co-occurrence is the
main evidence that it shares their cause rather than being a regression in the slice that
surfaced it. Not reproduced in nine further workspace runs, four `-p tekstide` runs, or five runs
in isolation.

**The reviewer did not capture its assertion message**, so what it actually failed on is unknown.
That is a weaker record than the other five and is stated as such rather than dressed up: if it
recurs, capture the message first — that is the difference between a sixth symptom and a sixth
guess.

## Recurrence, 2026-08-26 — response 329's required re-gate

Response 329 (RFC-041) required three consecutive full-workspace runs, recorded against this
table, after an earlier single-run gate was judged insufficient. Run 1: clean. **Run 2:
`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed** —
row 5 above, recurring, not a new test. Run 3: clean.

**The assertion message was not captured here either**, for the same reason as row 6: the run was
filtered to `test result:|FAILED` lines only, so the panic detail scrolled past uncaptured before
the omission was noticed. Fifteen further full-workspace runs immediately afterward, each logged
in full this time, did not reproduce it — consistent with the low, intermittent rate already
recorded for this row rather than a new or worsening cause. Whoever next hits this: redirect to a
file first (`cargo test ... > run.log 2>&1`), not a live grep, so the message survives.

*(Both this section and row 6 were first dated 2026-08-25 for work done on 2026-08-26; corrected
in RFC-041's closeout commit. The reviewer wrote the first wrong date and the dev team followed
it. In a table whose only purpose is correlating an intermittent failure over time, the date is
the data.)*

## Recurrence, 2026-08-26 — RFC-042 response 331's required re-gate

Response 331 required re-verifying the gate after three required fixes. Redirected every run to a
file this time, per this document's own standing advice. Runs 1 and 2 (of six total run) both
failed `command_approval_family_produces_real_durable_audit_records_through_the_pipeline` — row 3,
its first captured assertion message:

```
expected a real CommandRequest record for this agent run: [DurableAuditRecordV1 { ...,
family: CommandApproval, outcome: Applied, ... }, DurableAuditRecordV1 { ..., family:
CommandApproval, outcome: Authorized, ... }]
```

Two `CommandApproval` records present (`Authorized` then `Applied`) but the expected
`CommandRequest` record for the same operation absent — consistent with contention/ordering under
load, not a logic defect in this row's own already-diagnosed class. Runs 3 through 6, immediately
after, all clean. Unrelated to RFC-042 (no approval/audit code touched by that slice). Two
consecutive failures is more than the historically recorded ~2% rate would predict for one pair,
but not enough of a sample to revise the rate on -- recorded as an observation, not a new finding.

## ROOT CAUSE, CONFIRMED 2026-08-26 — one shared SQLite audit store, accessed in parallel

**This section replaces a wrong hypothesis published earlier the same day.** That version blamed
`AuditQuery::latest(50)` truncation. **It was wrong**, and the experiment that would have
confirmed it refuted it instead. What is below is measured, not reasoned.

### What was measured

Every run against a **fresh** `XDG_STATE_HOME`, so nothing depends on accumulated history:

| Condition | Result |
| --- | --- |
| Parallel (default), fresh store | **6 failures** |
| Parallel, `latest(50)` raised to `latest(100000)` — three runs | **17, 23, 17 failures** |
| **Serial (`--test-threads=1`), fresh store** | **444 passed, 0 failures** |

A full suite run appends **111–130 records** to the store — comfortably past the 50-record
window. **Serial passes anyway.** So a test's own record is found without difficulty when nothing
else is writing concurrently, and the window size is not the cause.

Raising the window made things **worse**, not better — consistent with longer-held read locks
under contention, and flatly inconsistent with truncation.

### The actual cause

**Every test that calls `open_real_audit_store` shares one SQLite database, and they run in
parallel.** `AppStatePathProvider::linux_default()` resolves `$XDG_STATE_HOME`, falling back to
`$HOME/.local/state/tekstide`. One path, 23 call sites, no per-test isolation —
`temp_audit_state_dir` exists and is used by other tests, but not on this path.

Two distinct failure signatures, both from that one cause:

1. **`the real audit store must open`** — `open_real_audit_store` returns `None`. The store could
   not be opened at all under concurrent access.
2. **`left: 0, right: 1` / `[]`** — the store opened, and the query returned nothing for this
   test's project.

Both are intermittent, both are load-dependent, and both vanish serially.

### What this explains

**Every audit-store row in the table above, including row 3** — on this list since request 276,
never reproduced in isolation, cause never established. It was never reproducible in isolation
because **isolation is the condition under which it passes.** Every attempt to chase it,
reviewer's and implementer's alike, was made under the one condition that hides it.

### The second problem, unchanged and independent

With `XDG_STATE_HOME` unset — the ordinary case — the suite reads and writes **the developer's
real audit store**. `shell/tests.rs`'s own comment on `fresh_state_root_dir` says a test state
root "must never be the developer's real `$XDG_STATE_HOME`"; that discipline was applied to the
transcript root and not to this path. Running the suite has been appending to a real user's audit
store for the life of this project.

### What a fix must do, and what it must not

**Isolate the store per test.** Not query tuning: the measurements above rule that out directly,
and a suite whose correctness depends on a query limit is wrong even when it passes.

**Do not "fix" this by serialising the tests.** Serial execution is the diagnostic that found the
cause, not the remedy — it trades a 5-second parallel suite for a 25-second serial one and leaves
the shared-real-store problem in place.

See `rfcs/handoffs/audit-store-test-isolation.md`.

### Fixed 2026-08-26

Isolated per test, automatically, with no per-test opt-in required (see that handoff's own
closeout for why an opt-in-only first attempt was insufficient: 58 unrelated tests transitively
reach `open_real_audit_store` through production write call sites inside `update()`, not just the
23 read call sites the handoff had counted). A belt-and-suspenders runtime assertion also panics
loudly if a test's resolved directory ever coincides with the real one, ablated and restored
during that fix's own review. Verified: 5 consecutive clean full-workspace parallel runs plus a
serial run, all against a fresh `XDG_STATE_HOME`; a real-`$HOME` run before/after diff confirmed
the audit subtree itself untouched (a separate, still-open gap in the adjacent `transcripts/`
subtree was found during that same diff -- see the status field above and that handoff's own
closeout for the reason it is not fixed here).

### This document's name no longer matches its contents

It began as a process-leak investigation. It is now the project's flake register: three leak
causes, six symptom rows, and this — most of which are audit-store, not process-leak. Worth
renaming when someone next touches it.

The affected area is **the command-approval and socket path** — the security-critical machinery
RFC-021 and RFC-022 built. A suite that fails intermittently there trains everyone to re-run
rather than investigate, which is precisely the habit that hides a real regression in that code
the first time one appears.

## What to build

A guard that kills a spawned child on drop, applied to the test helpers that spawn real
processes, so a panicking test cannot leak one. `std::process::Child::kill` plus `wait`, in a
`Drop` impl on a wrapper the helpers return instead of a bare `Child`.

Find every test helper that spawns a real process and returns it. The reachability-audit
technique applies: enumerate them mechanically rather than by reading.

## The gate

- **Measure before and after, the same way.** The existing figure is 3/150 full-suite runs. A
  fix claimed without a comparable post-measurement is a fix claimed on hope — and this
  project's own convention is to measure bounds rather than estimate them.

  **Corrected 2026-08-20, at acceptance: this gate item pointed the measurement at the wrong
  quantity, and it is mine.** The 3-in-150 baseline measures the *ambient* rate of the
  `bind_recovers_from_a_stale_socket_file` flake. This fix does not target that. It prevents a
  **panicking** test from leaking a process — so in a run where nothing panics, which is every
  passing run, the fix cannot have an effect and a before/after comparison of passing runs
  measures load, not the change. The implementer ran the comparison anyway (27/200 vs 29/200),
  recognised it did not discriminate, and said so instead of reporting the number. The property
  this fix actually has is **cascade reduction**: after any first failure, a leaked process no
  longer contends with tests still running in the same binary. The direct leak-then-no-leak
  demonstration proves the mechanism; no run-rate comparison can, without seeding a panic, and
  nothing is being sized by the number.
- **Show a leak happening, then not happening.** A test that panics deliberately, with the
  process count observed before and after. Without that, "no leaks" is unfalsifiable.
- **Do not chase the three symptoms individually.** If the cause is fixed and one still flakes,
  that is a *second* finding and worth having — but fixing the tests rather than the harness
  would hide it.

## What this does not establish — and the one that matters most

**That the socket flake is fixed. It is not.**
`approval::tests::channel::bind_recovers_from_a_stale_socket_file` has its own, separate cause
and will still fail intermittently. This handoff's title and the three tests listed above
invited the reading that repairing the leak repairs the flakes; it does not. The leak makes a
bad run *worse* by cascading after a first failure — it is not why the first one happens.
**Anyone reading a green suite after this and concluding the flake is gone will be wrong**, and
the next disclosure of it is not a regression.

That the product leaks processes. This is a test-harness defect: `Child::drop`'s documented
behaviour, met by helpers that assume otherwise. Nothing here says a shipped Tekstide leaks
anything, and the closeout must not imply it does.

## Evidence, 2026-08-20

**The guard.** `KillOnDropChild` (`crates/tekstide-core/src/test_support.rs`, alongside the
existing `RealProcessLimiter` this crate's real-process tests already share): `Drop::drop` kills
and reaps the wrapped `Child`, swallowing any error from an already-exited process (`let _ =`).
`kill`/`wait` proxy directly (`&mut self`, matching `Child`'s own signatures), so a caller that
already kills and reaps manually before this fix
(`reference_adapter.rs`'s `deciding_a_proposal_whose_real_adapter_process_has_already_exited_is_undeliverable`)
needed no change beyond the return type. `wait_with_output` takes `self` by value; the wrapped
`Child` is `Option`-held and `.take()`n there specifically, since a type implementing `Drop`
cannot have a field moved out of it directly.

**Every real-process-spawning test helper in the workspace found and wired**, mechanically: `grep
-rn "\.spawn()"` across `crates/` returned exactly three call sites total. One is production code
(`runtime/terminal/launch.rs`, out of scope — this is a test-harness fix). The other two are both
in `approval::tests`: `reference_adapter.rs`'s `spawn_adapter` helper (7 call sites reached through
it) and one inline spawn in `channel.rs`
(`a_real_process_presenting_the_wrong_token_over_a_separate_connection_is_rejected` — the exact
test name grep found it in). Both now return/hold `KillOnDropChild` instead of a bare
`std::process::Child`.

**Show a leak happening, then not happening** — the gate's own required form, in
`test_support.rs`'s own test module:

- `a_bare_child_leaks_across_a_panic_this_fix_exists_to_prevent`: a bare `Child` moved into a
  closure that panics; `catch_unwind` contains the panic; the real process (checked via
  `libc::kill(pid, 0)`, mirroring `runtime::terminal::termination::process_group_exists_by_id`'s
  own technique) is still alive afterward. Manually killed at the end, since this test's whole
  point is that nothing else would have.
- `kill_on_drop_child_does_not_leak_across_a_panic`: the identical scenario, `KillOnDropChild` in
  place of the bare `Child`. The process is gone — killed *and* reaped, not merely signalled —
  by the time `catch_unwind` returns, since `Drop::drop` runs synchronously during unwinding.
- `kill_on_drop_child_cleans_up_on_ordinary_drop_too`: the non-panicking path, proven separately,
  since a `Drop` impl exercised only via the panic path is not proven for the ordinary one.
- `wait_with_output_returns_the_real_exit_status`: the guard does not break the happy path —
  real exit status, real stdout, still correct after passing through it.

All four go through `RealProcessLimiter::acquire()` themselves, as the first local, matching
every other real-process test in this crate — an early version of this work omitted that and
measurably worsened contention on `approval::tests::channel::bind_recovers_from_a_stale_socket_file`
(see below) before the slot was added.

**Measured, and the measurement needed a correction along the way.** The originally-planned
"before vs after, the same way" comparison — repeated `cargo test`/direct-binary runs of
`approval::` — was run at N=200 both ways (this session's own machine, heavily loaded from a long
session of back-to-back builds and test runs): **27/200 (13.5%) unfixed, 29/200 (14.5%) fixed** —
statistically indistinguishable, both far above the historically recorded 3/150 (~2%) baseline.

**That comparison does not actually test what this fix changes, and it would have been dishonest
to present it as if it did.** Each of the 200 iterations invokes the compiled test binary as a
*fresh, independent OS process* — `approval::`-filtered, so none of the new `test_support::tests`
panic-and-leak tests run inside it. No test in a normal, passing `approval::` run panics at all,
so the leak this fix prevents never has an opportunity to occur during either the "before" or
"after" loop. Both loops necessarily measure the *ambient* rate of the pre-existing,
already-disclosed `bind_recovers_from_a_stale_socket_file` flake under this session's own current
system load — a real and useful number, but not a measurement of this fix's effect. The mechanism
this fix addresses only matters *within* a single, longer-lived test-binary invocation where an
unrelated test's real panic leaks a process that then contends with others still running in that
same process — which is what `RealProcessLimiter`'s own doc describes ("wall-clock overlap between
different test functions' real processes... within a single test binary run"), not something a
loop of independent, single-filter process invocations can reproduce.

**What was actually proven, stated precisely**: the causal mechanism — `Child::drop` leaks, this
guard does not — is proven directly and unambiguously by the four tests above. Whether that
translates into a lower *observed* full-suite flake rate depends on how often a real, unrelated
panic happens to occur near in time to `bind_recovers_from_a_stale_socket_file` (or either of the
other two historically-affected tests) within the *same* test-binary process — a condition this
session cannot control or reproduce cleanly in a short loop, and the recorded 3-in-150 baseline
itself was almost certainly gathered the same way: incidentally, across ordinary development
activity, not a tight synthetic repeat. The correct claim is the direct one; the loop comparison
is disclosed rather than presented as if it settled the question either way.

**Do not chase the three symptoms individually — not done.** No change to any of the three
named tests (`bind_recovers_from_a_stale_socket_file`,
`agent_run_queue_limit_is_enforced_and_only_counts_live_entries`,
`command_approval_family_produces_real_durable_audit_records_through_the_pipeline`) — the harness
defect is fixed at its source, not any individual symptom.

**Gates run**, 2026-08-20: `cargo fmt --all --check` clean. `cargo clippy --workspace
--all-targets --all-features -- -D warnings` clean. `cargo test --workspace --all-targets
--all-features` run three times, all fully clean, after both this fix and the separate,
same-session RFC-023 PR-023-E work were in the tree together: `tekstide` 311 passed,
`tekstide-core` 713 passed (this fix's own four new `test_support` tests are 699 of the count
increase from the last-recorded 695; PR-023-E's own fourteen account for the rest — the two were
not gated in isolation from each other, only combined, since both landed the same session before
either was reviewed), `reference_adapter` 0 tests. `git diff --check` clean. Committed as
`f0c5055`, staged by explicit path, separately from the unrelated RFC-023 work (`855d063`).

## Recurrence, 2026-08-27 — RFC-044 PR-044-C's required re-gate

RFC-044 PR-044-C required three consecutive full-workspace runs. Run 2 of the first pass failed
one test in the `tekstide-core` binary (**745 passed, 1 failed**, `tekstide`'s own 456 and
`rfc_docs_invariants`'s 4 both clean the same run). Runs 1 and 3 of that pass were clean.

**The assertion message was not captured** — the same mistake this document already names as the
difference between a sixth symptom and a sixth guess (see the row 6 section above): the run was
piped through `grep "test result:"` rather than redirected to a file, so the panic detail scrolled
past before the omission was noticed.

Failing in `tekstide-core` rules out rows 3, 4, and 6 categorically, the same reachability
argument this document already makes for rows 1, 2, and 5: `tekstide-core` has no access to
`open_real_audit_store`, so this is not that fix's own already-closed cause recurring. Consistent
with row 1, 2, or 5 instead, but not identifiable further than that without the message.

Twelve further runs immediately after, this time redirected to a file per this document's own
standing advice, were all clean (four `cargo test --workspace`, eight more of the same). One
failure in thirteen total runs (~7.7%) is within the range this document already records for this
class of flake and is not itself new information — recorded so a future recurrence in
`tekstide-core` with a captured message can be checked against this one by binary and count alone.
**Whoever next hits this in `tekstide-core`: redirect to a file first, and check whether it names
one of the three tests already tied to rows 1, 2, or 5** — that comparison is what turns this row
from a guess into a match.

Unrelated to RFC-044 (no `tekstide-core` code touched by that slice — the whole slice is
`tekstide`-crate-local: `keyboard_help.rs`, `en.ftl`, `shell.rs`, and their own tests).

## Recurrence, 2026-08-28 — RFC-047 PR-047-A's own gate

`bind_recovers_from_a_stale_socket_file` failed once in three full-workspace runs during PR-047-A's
gate (run 1 of 3; runs 2 and 3 clean, 460 + 4 + 738 both times). Assertion message captured this
time: `second bind must clear the stale file and succeed: ApprovalChannelError { reason: Io,
source: None }` — the same test and shape this document's own historical ~2% baseline already
covers, not a new cause. Unrelated to RFC-047 (no `approval::channel` code touched by that slice —
the whole slice so far is `shell.rs`, `main.rs`, `tests.rs`, and `AuditHealth::record_failure`'s
own visibility in `tekstide-core/src/audit/integration.rs`).

## Recurrence, 2026-08-28 — RFC-047 PR-047-A, again, third run of the same three-run gate

`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`
failed once, in the third and final of three full-workspace runs (the first two clean; the first
of the three, separately, hit the unrelated stale-socket recurrence logged just above). Same row
this document already carries (`0.16.0`'s own release gate, table row 8) — same assertion message,
captured again: *"the marker must be followed by a real, parseable PID"*, the read returning only
the shell's echo of the command line, not yet the `descendant-pid:` line. Not a new cause; recorded
so the row's own "once in three runs" rate has a second data point rather than resting on one.
Unrelated to RFC-047 — no terminal-termination code touched by this slice.

## Recurrence, 2026-08-28 — RFC-047 PR-047-A, third gate attempt

`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed once
(row 5's own test, first reported request 326), the only failure in that run's 737/738. Assertion
message: *"once the peer closes its end, the same request must no longer be answerable"* — the same
shape row 5 already names. Two further full-workspace runs immediately after, clean (460 + 4 + 738
both times). Three known, already-disclosed flakes recurring across this slice's own gate attempts
in one session (this row, the stale-socket row, and the backgrounded-descendant row above) is more
than usual, plausibly load from this same session's own repeated `cargo build`/`cargo test`
invocations rather than a new cause — consistent with this document's own prior observation that
its recorded rates were measured "incidentally, across ordinary development activity." Not treated
as a new finding; each recurrence is dated and message-captured per this document's own standing
rule, and none touches code this slice changed.

## Recurrence, 2026-09-05 — PR-047-C response 361's review gate (reviewer's run)

`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed once,
in run 2 of a three-run full-workspace gate. Row 5's recurring intermittent, unchanged in shape and
consistent with its existing low rate.

**Two caveats specific to this observation, recorded so it is not read as stronger evidence than it
is.** First, that same gate's run 3 also reported a failure —
`shell::tests::trust_grant_dialog_degraded_notice_does_not_imply_unsafe_or_fixable` — which was
**not a flake and not a defect**: the reviewer was running an `en.ftl` ablation against the same
working tree while that background gate was compiling, so run 3 built against a deliberately
corrupted catalog string. A mutating ablation and a background gate must not share a working tree;
the gate result is void, not merely noisy.

Second, the clean re-run immediately afterwards (tree untouched, nothing else running) was **476 + 4
+ 741 green three times**, so this row records the `is_still_answerable` occurrence only, and the
release-relevant gate for PR-047-C is the clean one.

## Recurrence, 2026-09-10 — RFC-046's close gate (reviewer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once in run 1 of a
three-run full-workspace gate on the closed tree; runs 2 and 3 clean at 487 + 4 + 746. The same
test and shape this document's ~2% historical baseline already covers.

**Rate, measured rather than impressionistic:** this is **one failure in roughly twenty-seven
full-workspace runs** by the reviewer across responses 365–373 — consistent with the existing
baseline, not elevated.

**One thing changed in this window that touches the same resource, recorded without claiming it is
the cause.** RFC-046 PR-046-B added `managed_launch_carries_a_real_bound_approval_endpoint`, which
binds a **real Unix domain socket** — the first test outside `approval::tests::channel` to do so. It
runs in the same binary, in parallel, and derives its directory from the test process's own PID
(`$TMPDIR/tk<pid>`), so every test in that binary shares the one path.

**No evidence links the two**, and a single observation at the baseline rate is not evidence. It is
recorded here only so that if this row's rate ever does climb, the next reader has the one candidate
that was introduced in the same window, instead of re-deriving it. Do not treat this paragraph as a
finding.

## Recurrence, 2026-09-10 — `0.17.0`'s release gate, and a reviewer mistake made for the third time

`shell::tests::change_review_content_view_build_cost_by_line_count_measurement` failed once in run 3
of the release gate's three runs. Runs 1 and 2 were green at 487 + 4 + 746.

**Evidence it was load, not a regression** — circumstantial, and labelled as such:

- Run 3's `tekstide` suite took **9.00s** against 5.85s and 6.24s for runs 1 and 2 on the same tree.
- `uptime` shortly afterwards showed a 5-minute load average of **5.63** and a 15-minute of 6.36.
- The test passes in isolation (0.25s), and **three further full-workspace runs immediately after
  were green** — including one where the load average reached **14.25**, higher than during the
  failure. A budget that holds at load 14 did not fail at load ~6 because of a code change.

**The test itself is exemplary and should be left alone.** Its assertion reads `/proc/loadavg` and
its own failure message says: *"This is either a real regression or this machine was under load when
it ran… A number well above the core count points at load, not a regression — rerun on an idle
machine before treating this as one."* That is precisely the correction made after the earlier
wall-clock assertion whose message claimed a failure **could not** be load.

**And the reviewer threw that away.** The gate was run as
`cargo test --workspace 2>&1 | grep -E "^test result:|FAILED|^error"`, which discards the panic body
— so the `elapsed_ms` and the load figure the test had gone to the trouble of measuring **were never
captured**. This document already records the same mistake twice (rows 5 and 6, both noting the run
was filtered to `test result:|FAILED` only). **This is the third time**, and the first two were the
dev team's while this one is the reviewer's, which makes it a property of the habit rather than of
the person.

**The rule, stated so it is not relearned a fourth time: a gate run whose output is filtered cannot
report a flake.** Redirect the full output to a file and grep the file. `0.17.0`'s re-run did that
(`.git-exclude/release-evidence/0.17.0/gate-full-output.txt`), which is why its three green runs are
worth more than the first attempt's two.

## Recurrence, 2026-09-12 — RFC-045 PR-045-A's gate, and what a self-inflicted load average buys

**Four failures in thirty full-workspace runs on the PR-045-A tree**, across three already-recorded
tests and one member of the same load-sensitive family:

| Test | Runs | Register row |
| --- | --- | --- |
| `approval::tests::channel::bind_recovers_from_a_stale_socket_file` | twice | row 1 |
| `approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` | once | row 5 |
| `surface::terminal::tests::resize_makes_the_pty_the_emulator_and_the_render_path_agree` | once | new here — PTY timing, the same shape as row 7's cause, not process leak |

**13% is well above this document's ~2% baseline, and the load was the implementer's own.** Every
failure landed while running suites back to back — `uptime` read 4.65 at the first, 7.42 and 11.82
during the middle rounds, and **28.18** by the end, on a machine whose ordinary gate runs sit near
5. Twenty consecutive `-p tekstide-core` runs alone were **green**; eight consecutive
full-workspace runs in the quietest stretch were **green**. The failures cluster with load, not
with the change.

**The change itself has no mechanism here.** PR-045-A is a TOML parser in `tekstide-core`: no
sockets, no PTY, no processes, no audit store. The only contact with these tests is that it adds
nine net tests to the same binary, which is a 1.2% increase in that binary's parallel test count.
Recorded as the one candidate introduced in the same window, per the 2026-09-10 entry's own
convention — **not** as a finding.

### A controlled before/after was attempted twice and is not possible this way

Both attempts compared the working tree against a `git worktree` checked out at `HEAD`, and both
produced a baseline that failed **every** run for reasons that are properties of worktrees, not of
the code:

1. `cargo test --workspace` in the worktree ran before its own `[[bin]]` targets were built —
   23 deterministic failures per run, all `expected the reference_adapter binary at …`.
2. After `cargo build --workspace --bins` fixed that, the baseline still failed every run:
   **a worktree's `.git` is a file, not a directory**, so
   `project::tests::change_detection::real_repository_filesystem_scan_cost_headless_benchmark`
   refuses to run there — *"must be measuring a real repository with a real .git/, found none"*.

**So there is no controlled baseline for the numbers above, and they must not be read as one.**
The next person wanting one should use a second full clone, not a worktree, and should not run the
two trees back to back on one machine — doing so is what produced the load that this entry is
mostly about. Recorded so the attempt is not repeated a third time.

## Recurrence, 2026-09-12 — RFC-045 PR-045-C's review gate (reviewer's run), message captured

`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed once,
in run 3 of three full-workspace runs on `072c5df`; runs 1 and 2 green at 507 + 4 + 758. Row 5's
recurring intermittent, at its baseline rate. One-minute load average after the run: ?.

**The assertion message, captured this time** — the gate was run with output redirected to a file,
per the rule this document added on 2026-09-10 after losing it three times:

```
thread 'approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state' (2271980) panicked at crates/tekstide-core/src/approval/tests/coordinator.rs:350:5:
once the peer closes its end, the same request must no longer be answerable
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```

Recorded so row 5 finally has one verbatim message on file. No new candidate: PR-045-C touches
configuration, a modal, and the audit producers; nothing near `approval::channel`.

## Recurrence, 2026-09-12 — RFC-045's close gate (reviewer's run), row 3's message captured

`approval::tests::coordinator::agent_run_queue_limit_is_enforced_and_only_counts_live_entries`
failed once in run 1 of three full-workspace runs on `0b72679`; runs 2 and 3 green at 507 + 4 + 758.
**Row 3** of the table above — first reported at request 260 — not a new test.

**The assertion message, captured** (gate output redirected to a file, per the 2026-09-10 rule):

```
an expired entry must not continue occupying the live budget: QueueLimitExceeded { scope: PerAgentRun, limit: 2 }
```

**Same mechanism as row 5, stated because the two rows have never been connected here.** The test
does `drop(first_peer)` and then requires the coordinator to see that entry as expired on the very
next receive. Row 5's `is_still_answerable_reflects_the_real_connection_state` requires the same
observation — *"once the peer closes its end, the same request must no longer be answerable"*, the
message captured on 2026-09-12 one entry above. **Both are a socket-close observation race**: the
close is initiated locally, and the coordinator's view of it is not instantaneous under load. They
are one cause with two names, and a future attempt to chase either should treat them as one.

**No mechanism from the change.** RFC-045's commits touch `config/*`, `navigation.rs`, and the
`tekstide` crate's shell — no `approval` code in either crate. Recorded as a known intermittent at
its baseline rate, not as a candidate.

## Recurrence, 2026-09-12 — `0.18.0`'s release-candidate gate (reviewer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once in run 2 of three
full-workspace runs on candidate `45aeb7b`; runs 1 and 3 green at 507 + 4 + 758. **Row 1** — the
original, response 213.

```
second bind must clear the stale file and succeed: ApprovalChannelError { reason: Io, source: None }
```

Same message as the 2026-08-28 occurrence, so this row's shape is now confirmed across three weeks
rather than asserted.

**Load was 18.18, and the reviewer's own back-to-back gate runs drove it** — the same self-inflicted
pattern the PR-045-A entry above documents, this time on the reviewing side. Worth stating plainly:
a three-run gate on one machine *is* a load generator, so a flake observed during one is observed
under conditions the release itself will never see.

**Row 1 is not rows 3 and 5.** Those two are a socket-close *observation* race, connected in the
entry above. This is a **bind against a stale socket file** — a different mechanism, and it must not
be folded into them by a future reader tidying the register.

**No mechanism from the candidate.** `0.18.0` carries RFC-045 (configuration, navigation, shell) and
a dependency bump; no `approval` code changed in either.

## Two observations, 2026-09-13 — RFC-050 PR-050-A, both under load I generated

**1. `transcript::tests::a_live_writer_holds_an_exclusive_lock_until_it_is_dropped` — a new test, and a
mechanism no row above has.** Its second assertion — the lock is free straight after the writer drops
— failed once during an ablation run. Measured afterwards in a loop:

| Run alongside | Runs | Release assertion failed |
| --- | --- | --- |
| the two PTY-spawning launch tests | 40 | **1** |
| nothing else | 40 | **0** |

The first assertion (the lock is held while the writer lives) never failed, and could not fail this
way: the race only makes a lock look held for longer.

**Mechanism — inferred from that measurement and from `flock` semantics, not observed directly.** A
concurrent `fork` copies every open descriptor into the child until its `exec` closes them, and an
`flock` lasts until the last copy of the open file description closes. So for the width of another
thread's fork-to-exec window, a dropped writer's lock is still held.

**Fixed in the test, not tolerated as a flake**: release is asserted within a 5 s bound. A writer that
genuinely never releases still fails it, and that is ablated. **Product consequence, for PR-050-B**:
the load-time probe can briefly read a writer that has just finished as live. That errs toward
keeping, which is the direction RFC-049 §1 requires.

**2. The two `/dev/full` reader tests — first recorded here as load-induced. That was wrong; corrected
2026-09-15.**

`local_bounded_marks_capture_failed_and_keeps_reading_when_the_transcript_is_genuinely_unwritable`
and `required_local_bounded_marks_capture_failed_stops_reading_and_stalls_the_child_without_killing_it`
both time out with:

```
transcript_write_summary did not reach CaptureFailed within 5s (last seen: None)
```

**The original entry said the load was mine and the change had no part in it.** Both halves were
wrong. The next ablation run showed these tests failing inside ablations that do not touch them, and
under the ablation that refuses a launch on `LockUnavailable` the failure named the cause directly:
`transcript write failed: LockUnavailable … agent-run-…/transcript.log`, on a path symlinked to
`/dev/full`.

**Mechanism, confirmed from the fixture.** Both tests go through
`launch_with_unwritable_transcript_capture`, which symlinks the transcript path to `/dev/full` — the
**same device inode** for both — and `RealProcessLimiter` admits six concurrent real-process tests.
Since PR-050-A the writer takes an `flock` on its file. When the two overlap, the second cannot take
the lock, its launch correctly starts **without capture** (RFC-050 D3), and it then waits for a
`CaptureFailed` that cannot come. Alone, each passes every time, which is why 5 isolated runs of 5
proved nothing about the cause.

**First fixed with a test-only mutex, and that fix was wrong in kind.** Both tests held a shared mutex
for their whole duration, so they could not overlap. **Response 388 removed it and narrowed D3
instead: only regular files are locked.** The loader only ever loads regular files (D7), so a lock on
a FIFO or a device protects nothing, and on a shared device it serialises unrelated writers — which is
exactly what the mutex was hiding rather than fixing. One `fstat` on the opened handle now decides
both the lock and the truncate, and the two tests run concurrently again with no mutex.

**The lesson, stated so it is not repeated:** a failure that passes in isolation was treated as load
without checking whether *my* change made concurrent tests interact. Isolation shows a test is not
broken on its own; it does not show the change is innocent.

## Recurrence, 2026-09-15 — RFC-050 PR-050-A's ablation run

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once, in the whole-library
run under ablation L8 (which removes UUID parsing from `from_persisted`). **Row 1** — the original,
response 213.

**Not the ablation, and not the slice.** L8 changes id validation; this test binds an approval socket
over a stale socket file and uses no persisted id. PR-050-A touches no `approval` code. Every other
run this slice made, before and after, passed it.

**The machine was not quiet.** Another project's `cargo build --release`, a wasm build, and a
`cargo test --all-features` were running throughout — none of them mine. Stated because a failure
observed during unrelated heavy load is observed under conditions this test's own runs never set.

## Recurrence, 2026-09-15 — RFC-050 PR-050-A's review (reviewer's run)

`approval::tests::coordinator::agent_run_queue_limit_is_enforced_and_only_counts_live_entries` failed
once, in a `-p tekstide-core` run under the reviewer's ablation M1, which treats every found-on-disk
transcript as not live. **This is the row first reported at request 260.**

**Not the ablation.** M1 changes one match arm in retention's liveness predicate. This test exercises
the approval coordinator's queue limit and touches no transcript. Afterwards it **passed 20 of 20 runs
alone**, and passed in all three of the reviewer's consecutive full-workspace runs on the restored
tree. The five-minute load average was 7.18 just after that gate, from the reviewer's own runs.

## Recurrence, 2026-09-15 — RFC-050 PR-050-A follow-up's review (reviewer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once, in a `-p tekstide-core`
run under the reviewer's ablation G4, which truncates a regular transcript file before taking its
lock. **This is row 1, the original from response 213.**

**Not the ablation.** G4 changes one line in `BoundedTranscriptWriter::create`. This test binds an
approval socket over a stale socket file, and no transcript writer is involved. The other three
ablation runs in the same batch passed it, and so did all three of the reviewer's consecutive
full-workspace runs on the restored tree, immediately afterwards. The load at the failure itself was
not measured; the one-minute load average was 7.77 just after that gate, from the reviewer's own runs.

## New intermittent, 2026-09-15 — `the_wake_notifier_wakes_when_real_pty_output_arrives` (reviewer's run)

**Failed once**, in run 3 of the reviewer's three-run gate on the RFC-050 PR-050-A second-follow-up tree
(`21e6892`). Runs 1 and 2 passed it. The message: *"the first wake from real PTY output should report
more wakes may still come, not that the reader has already stopped"* (`reader/tests.rs:88`).
Afterwards: **20 of 20 passed alone.** The one-minute load average was 4.91 just after the gate.

**Not the change under review.** The test launches a plain shell with no transcript configuration, so
`prepare_transcript_writer` returns at its first line, exactly as the inline block it replaced did.

**Mechanism: inferred from reading the test, not observed.** The test writes
`printf 'tekstide-wake-ok\n'` and `exit` to the shell **before** it spawns the thread that calls
`block_until_woken`. If the shell prints, exits, and the reader reaches end of file before that thread
first blocks, the notifier's first observable state is *stopped*. It reports that truthfully, and the
assertion fails. The product behaviour is correct; the race is in the test's ordering.

**Proposed fix, test-only:** spawn the waiting thread, and let it block, before writing the input.
Assigned to the next commit that touches `tekstide-core` tests.

## Fixed, 2026-09-16 — `the_wake_notifier_wakes_when_real_pty_output_arrives`

The 2026-09-15 entry inferred the mechanism from reading the test. **It is now measured, and the test
is fixed.**

**Why "start the waiter first" was not enough.** `WakeNotifier::block_until_woken` returns
`reader_alive` as it stands **when it reads the eventfd**, not when the wake was signalled. A waiter
already blocked can be woken by the output and still read after the shell has run `exit`. Starting the
waiter first narrows the window without closing it.

**The fix: hold `exit` back.** The test starts the waiter, writes the `printf` alone, waits for the
first wake, and only then writes `exit`. The shell is still waiting for input when that wake is read,
so the reader is alive. It is ordering, not timing.

**Measured with a throwaway probe**, which put a 500 ms sleep in the waiter before its read and was
removed afterwards, with the file's hash checked:

| Order | Runs | Failed with *"…not that the reader has already stopped"* |
| --- | --- | --- |
| old: `printf; exit` before the waiter starts | 10 | **9** |
| new: waiter, `printf`, first wake, then `exit` | 10 | **0** |

The one old-order pass under a 500 ms head start is itself a reason to fix the order rather than tune
a delay.

## New intermittent, 2026-09-16 — one I wrote, in RFC-049 PR-049-C's first commit

`shell::tests::the_reset_notice_keeps_the_boot_figure_after_the_live_one_changes` failed in **run 3 of
its own first three-run gate**; runs 1 and 2 passed. **Mine, and not a product fault.**

The test moves the live disk figure to `12` and asserts the notice still renders the boot figure
`777`. Its negative assertion was `!lines[1].contains("12")` — but the same line carries the state
root, whose per-run temporary name is `/tmp/tekstide-run-<pid>-<n>/transcripts`. That run's pid was
`554612`, which contains `12`, so the assertion matched the path and failed.

**Fixed by comparing the rendered figure, not a bare digit string**: Fluent's isolate marks are
stripped and the assertions read `777 bytes` and `!… 12 bytes`. A path cannot contain the unit.
**Five consecutive full-workspace runs afterwards: green.**

The lesson is narrow and repeatable: a substring assertion against a line that also contains a
generated path is a test that fails on about one pid in three, and only sometimes.

## Recurrence, 2026-09-16 — RFC-049 PR-049-C's first gate (my run)

`approval::tests::coordinator::agent_run_queue_limit_is_enforced_and_only_counts_live_entries` failed
once, in the same run 3 above, with *"an expired entry must not continue occupying the live budget:
QueueLimitExceeded { scope: PerAgentRun, limit: 2 }"*. **This is the row first reported at request
260.**

**Not this slice.** The commit touches config parsing, retention marking, the audit record's
actor/source pairing and the local-data summary's limits. This test exercises the approval
coordinator's queue expiry and touches none of them. It passed in runs 1 and 2 of that gate and in
**all five runs** of the gate that followed, on the same tree.

## Recurrence, 2026-09-16 — RFC-049 PR-049-C's second commit, ablation B5 (my run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once, inside ablation B5
(the launch confirmation's verdict recomputed after the click). **This is row 1, the original from
response 213.**

**Not the ablation.** B5 changes which boolean one GUI launch path passes; this test binds an approval
socket over a stale socket file and reaches no launch path at all. It passed in the other ten
ablation runs of the same batch and in the gate on the restored tree.

## Recurrence, 2026-09-16 — RFC-049 PR-049-C's review (reviewer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once, in the reviewer's
ablation T1 (a partially failed policy cleanup records `Completed`). **Row 1**, the original from
response 213.

**Not the ablation.** T1 changes one `if` in the audit producer. This test binds an approval socket
over a stale socket file and touches no audit record. The reviewer's other three ablations and all
three gate runs on the restored tree passed it. The five-minute load average was 5.37 shortly after.

## Unidentified single failure, 2026-09-16 — RFC-048 PR-048-A's first gate (my run)

**One test failed in the `tekstide` binary and I cannot say which.** The run reported
`537 passed; 1 failed` where the suite has 538. The core binary and the docs invariants were green in
the same run.

**The name was lost to my own mistake.** I piped that `cargo test` invocation through `grep` for the
result lines only, then ran the suite *again* to look for the failure — so the failing log never
existed, and the second run passed. **Read the failing log; do not re-run to inspect it.** The same
lesson as the filtered-gate rule at the top of this file, in a new disguise.

**What is known:** it was the first workspace run after the PR-048-A ablation batch restored the tree
and `cargo fmt` rewrote two files; the only new real-process test in that binary is
`a_real_agent_run_that_exits_records_its_termination_through_production`, which launches a real
process and writes to a real audit store.

**Not reproduced:** 6 consecutive `-p tekstide --bin tekstide` runs and 5 consecutive full-workspace
runs afterwards, all green at 538 + 9 + 823. Recorded rather than dropped, so a later recurrence has
something to attach to.

## Recurrence, 2026-09-22 — RFC-030 PR-030-B's R-a/R-b review (reviewer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed once, in the reviewer's
second batch of full-workspace runs on the restored tree (`563 + 9 + 863`, one failure). **Row 1**,
the original from response 213. Passed immediately in isolation, and the three other runs of the same
batch were clean at `563 + 9 + 864`.

**Not the slice.** R-a adds a `trigger_git_summary_refresh` call in two terminal-termination branches
and touches no approval socket.

**A reviewer's own mistake worth recording, because it looked like a flake and was not.** In the batch
before this one, `tests::trigger_git_summary_refresh_is_called_from_every_expected_site` failed at
"5 times, expected 6". That was not an intermittent: a gate run was still in flight when the reviewer
started an ablation, and that test **scans the source tree**, so it read `shell.rs` with the ablated
line removed. Source-scanning tests make the working tree a shared resource — a gate run and a tree
mutation must never overlap, and a failure of one of these tests is worth checking against `git
status` before it is called flaky.

## Recurrence, 2026-09-22 — RFC-030 PR-030-C's per-file-status gate (implementer's run)

`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` failed
once, in run 2 of a three-run full-workspace gate (`565 + 9 + 868`, one failure; runs 1 and 3 both
clean at `566 + 9 + 868`). **Row 8**, the same `0.16.0`-release-gate row this document already
carries, recurring in its already-documented shape. Passed immediately in isolation. Not the slice:
this response's changes are confined to `runtime::git`'s status parsing and `ProjectGitSummary`'s new
`file_statuses` field; nothing here touches terminal termination or process-close code.

## Recurrence, 2026-09-23 — RFC-030 PR-030-D's symlink-fix gate (implementer's run)

`approval::tests::channel::bind_recovers_from_a_stale_socket_file` failed twice across this
response's own gate attempts: once in run 1 of the first three-run attempt (`570 + 9 + 875`, one
failure; runs 2/3 clean), and again in run 3 of the restarted attempt (`570 + 9 + 875`, one failure;
runs 1/2 of that attempt clean). **Row 1**, the original from response 213 — same assertion message
both times: *"second bind must clear the stale file and succeed: ApprovalChannelError { reason: Io,
source: None }"*. Passed immediately in isolation both times. Two occurrences in one session is above
row 1's own documented ~2% baseline, but this document's own prior observation already covers it:
several of its recorded rates were "measured incidentally, across ordinary development activity," and
repeated `cargo build`/`cargo test` invocations in one sitting are plausible load, not a new cause.
Not the slice either time: this response's changes are confined to `runtime::git`'s
executable-location fallback (`resolve_git_from_inherited_path`/`directories_are_the_same_or_nested`),
nothing here touches the approval socket.

## Recurrence, 2026-09-24 — RFC-052 PR-052-A's gate (implementer's run)

`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` failed
once, in run 3 of a three-run full-workspace gate (`592 + 9 + 885`, one failure; runs 1 and 2 both
clean at `593 + 9 + 885`). **Row 8**, in its already-documented shape: the marker matcher read the
echoed command line (`(trap '' TERM; …) & echo "descendant-pid:$!"; wait`) instead of the output line.
Passed in isolation. Not the slice: this slice adds two `#[cfg(test)]` modules under
`project/root/explorer` and touches no terminal or process-close code.

**An environment note, since it cost a run:** `/tmp` was a full tmpfs (30 GB, 100 %, other projects'
scratch), so the gate ran with `TMPDIR` elsewhere. A `TMPDIR` under the repository made **47 tests fail
deterministically** with `Bind(SocketPathTooLong)` — the approval socket lives under the temp directory
and a Unix socket path is limited to 108 bytes. That is a property of the environment, not a flake and
not a regression; `TMPDIR=/dev/shm/…` (short) ran clean. A gate that must move its temp directory needs
a *short* one.

## Recurrence, 2026-09-24 — RFC-052 PR-052-C's gate (implementer's run)

Two already-registered intermittents, one in each of two runs of a three-run full-workspace gate (`625 + 9 + 902`; the middle run clean at `626 + 9 + 902`): `shell::tests::change_review_content_view_build_cost_by_line_count_measurement` (the load-sensitive timing budget, its own panic message says to check the load average) and, in the other run, `shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` (**row 8**, same shape as before). Both passed in isolation. Not the slice: this response's changes are the explorer's row text, the Project Board's cards and a wider sidebar; nothing touches terminal termination or the change-review view. The gate was redone, not counted.

## Recurrence, 2026-09-25 — RFC-055 PR-055-C, a new test of RFC-055 PR-055-A's own

`runtime::git::tests::every_failure_to_answer_is_unknown_and_never_none_ignored` (added in PR-055-A, gated green three
times at that slice) failed **once**, in a full-workspace ablation run (`ablate.sh`, a surface-only change that cannot touch
it) at load ~9. Passed alone 8/8 straight after, and **40 of 40 with 24 busy-loops pushing the load average past 33** — so
this is **not reproduced**, and the cause below is a hypothesis, not a measurement. The failure output was not captured (the
ablation script filters it), which is itself a lesson for the script.

**Hypothesis: `ETXTBSY`.** The test writes eight stand-in `git` scripts and executes each immediately. Tests in this binary
run in parallel and fork; a child forked by another thread while this one held the script open for writing inherits that
descriptor until it execs, and executing the script in the window fails with `Text file busy`, which the module reports as
`NotFound` — so a case that asserts `Unknown(QueryFailed)` would see `Unknown(GateRefused)`. That is the mechanism this
project has already met for `flock` (row `transcript::tests::a_live_writer_holds_an_exclusive_lock_until_it_is_dropped`, a
fork-duplicated descriptor) and it fits a once-in-hundreds failure that vanishes when the tests run alone.

**Mitigation, in the test:** `fake_git_with_config` now runs the script once with retries on `ETXTBSY` before handing it out
(`wait_until_executable`). Whether that closes it can only be learned by not seeing the failure again; **if it recurs,
capture the assertion message** (`cargo test … --no-fail-fast > file`, not through the ablation script's filter) before
anything else. The other tests that write executable scripts (`marker_script`) have the same exposure and were not changed.

## Recurrence, 2026-09-25 — RFC-056 PR-056-B's gate (implementer's run)

`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` (**row 8**) failed once in run 1 of a three-run full-workspace gate (`670 + 16 + 1014`, load 2.35 at the start, well under the loads of the earlier recurrences). The assertion message was captured: *"the marker must be followed by a real, parseable PID"*, with the pane holding only the echoed command line `(trap '' TERM; while :; do sleep 1; done) & echo "descendant-pid:$!"; wait` and no `descendant-pid:<digits>` line yet — the same shape as every earlier row-8 recurrence. Runs 2 and 3 were clean. Not the slice: PR-056-B touches run records, the Project Board's notices and the AgentRun Report, and nothing on terminal termination. **The gate was redone, not counted.** Worth recording: it recurred at a *low* load (2.35), so this row should not be read as a load-only failure; and the machine had a full `/tmp` throughout (another project's session scratchpad), which this test does not use (`TMPDIR` was `/dev/shm`).

## Recurrence, 2026-09-29 — RFC-057 PR-057-D's gate (implementer's run), plus a sharper reading of the `SocketPathTooLong` trigger

**A new trigger for the already-documented `SocketPathTooLong` class (2026-08-24's environment note), not a new cause.** The first two attempts at this response's three-run gate used `TMPDIR=$(mktemp -d /dev/shm/tekgate.XXXXXX)` — visibly under `/dev/shm`, the guidance that note already gives — and **every** approval/agent-run-adjacent test failed en route (22–34 of them per run, reproduced identically against a clean `git worktree` at this response's own base commit, so confirmed not-the-slice before anything else was tried). The captured message was the same one the 2026-08-24 note names: `Runtime(AdapterApproval(Bind(SocketPathTooLong)))`. The difference from that note's own case: this `TMPDIR` was never repo-relative, and `/dev/shm` was exactly the fix it recommends — but `mktemp`'s own `XXXXXX` suffix (six extra characters) was enough, once a project label and a run id nest under it, to cross the 108-byte `AF_UNIX` limit anyway. **The actual guidance is narrower than "short": a fixed, short literal (`/dev/shm/tk1`, as used successfully here) leaves more of the 108 bytes to the path segments the product itself controls than a `mktemp -d` pattern does, even one that looks short at a glance.**

With a fixed short `TMPDIR` per run, two of three runs were clean outright (`712 + 16 + 1045`). The middle run failed once: `approval::tests::channel::bind_recovers_from_a_stale_socket_file` — **row 1**, the original. Passed immediately in isolation. Redone once more under the same fixed `TMPDIR` and it recurred a second time, back to back — above row 1's own ~2% baseline for two single-run occurrences in a row, but the 2026-08-23 entry already anticipated exactly this ("repeated `cargo build`/`cargo test` invocations in one sitting are plausible load, not a new cause") and a third attempt came back clean. **The gate was redone, not counted** (final accepted runs: `712 + 16 + 1045`, `712 + 16 + 1045` after the row-1 redo, `712 + 16 + 1045`). Not the slice either time: PR-057-D's changes are confined to `content::document`/`content::undo`/`content::snapshot`, `surface::editor`'s edit/undo functions, and the `UndoActiveDocument`/`RedoActiveDocument` keybinding wiring — nothing here touches the approval socket or its stale-file recovery path.

## 2026-09-30 — `change_review_content_view_build_cost_by_line_count_measurement`, the reviewer's `0.28.0` gate

Failed once, in run 3 of a three-run verification gate on the `0.28.0` candidate (`fcdeda0`):
**503 ms against the 500 ms budget at 50,000 lines — a 0.6 % overshoot** — with machine load climbing
14.81 → 16.13 → **21.48** across the three runs, most of it the gate's own parallelism. Its own
message names load as the likely cause and it is right.

**Redone, not counted.** The repeat was clean three times running (1,774 each, 0 fixture entries) at
loads **25.73 / 20.68 / 19.92 — higher than the run that failed**, which is what a marginal
wall-clock threshold looks like rather than a load cliff.

**This test has now cost a gate attempt in three separate releases** (`0.26.0` per the row above,
the implementer's own `0.28.0` attempt, and this one). It measures the machine, and the fix recorded
in `delivery-plan.md` — assert a **ratio against a reference workload timed in the same process** —
is still unscheduled. RFC-057 PR-057-A's `#[ignore]`d baseline and snora 0.52.0's CI ratio are both
worked examples of the two halves.

## Recurrence, 2026-10-06 — RFC-026 PR-026-A's review-450 gate (implementer's run)

`shell::tests::change_review_content_view_build_cost_by_line_count_measurement` (the load-sensitive
500 ms build-cost budget, registered at review 338) failed in **two of the first three** full-workspace
runs of this gate, both at machine load about 25 (other sessions' builds on the shared machine). It
passed immediately in isolation at load 25 and in all three runs of the accepted gate at loads 22–25.
Not the slice: the change touches `project/watch` only, which nothing in the change-review view reads.
The failure message was not captured in the first two runs, which is the cost of filtering the gate's
output; the next attempt kept the full logs. **The gate was redone, not counted.** This is the test
that has now cost a gate attempt in three releases; the ratio fix is still unscheduled.

## Recurrence, 2026-10-07 — RFC-026 B2 steps 3–5's first gate, load ~16

**One failure in three full-workspace runs**, on the tree that adds the watcher's event feed, the
drain tick and the stopped sentence:

| Test | Runs | Register row |
| --- | --- | --- |
| `surface::terminal::tests::resize_makes_the_pty_the_emulator_and_the_render_path_agree` | once more (`stty size` did not parse) | row 787's entry, now a second occurrence |

**The same test passed in isolation five times in a row** straight after (`uptime` 10.4), so the
failure is the load-sensitive PTY timing already recorded, not the watcher. The other two runs
were green with the same tree: 1808 passed, 0 failed, 5 ignored each.

**What to watch.** The new watcher tests wait on real kernel events within 300 to 400 ms windows
(`the_hostile_tree_is_watched_only_where_the_policy_admits_and_never_recurses` and
`a_real_change_is_fed_to_the_batcher_and_drains_as_a_scan_request`). They passed under this load, but a
future flake in them should be recorded here with its load, not absorbed into a longer timeout.

## Recurrence, 2026-10-07 — RFC-026 review 459's floor fix, load ~16 to ~19

**One failure in four full-workspace runs**, on the tree that moves the row floor into one function:

| Test | Runs | Register row |
| --- | --- | --- |
| `shell::tests::change_review_content_view_build_cost_by_line_count_measurement` | once, 892 ms against 500 ms, load 19.04 | the `0.29.0` ratio item, already scheduled |

The test's own message names load as the likely cause. The same tree then passed three full runs in a
row at load 22 to 28. This is the known absolute-budget test the `0.29.0` ratio fix is for; no new
row is needed, and this entry is the dated record of its recurrence.

## 2026-10-07 — `change_review_content_view_build_cost_by_line_count_measurement`, fixed for `0.29.0`

**The absolute budget is gone.** Four episodes of the same failure shape — `0.26.0`, the `0.28.0`
candidate, the architect's own `0.28.0` verification, and RFC-026 PR-026-A's review 451 — each
fixed by reporting the load average beside the 500 ms budget it crossed, which explains a red run
after the fact and prevents none. Scheduled into `0.29.0` at review 451 rather than recorded a
fifth time (the implementer's own call, and the right one).

**The fix: a paired ratio, not a bigger or looser absolute number.** The test now times a
10,000-line reference workload and a 100,000-line one (ten times the work) back to back, in the
same process, in the same run, and asserts the larger costs under thirty times the smaller's own
time — RFC-026's own paired control (review 462), applied to a view-build cost instead of a
watched burst. An ambient load spike lands on both sides of the ratio at very nearly the same
moment, so it moves the absolute numbers without moving the ratio much; a real regression (an
accidental allocation per line, a quadratic pass) would move the ratio itself and nothing else can.

**Verified under artificial load.** Run quiet: reference ≈16 ms, scaled ≈162 ms, ratio ≈10.1x.
Run under 32 concurrent `yes` processes (load average 25, on a 32-core machine): reference ≈44 ms,
scaled ≈394 ms, ratio ≈9.0x — both comfortably inside the 30x budget, and the ratio barely moved
while the absolute numbers nearly tripled. The full per-line-count curve is still printed every
run, unchanged in spirit from before, but it no longer decides pass or fail.

**This closes the row.** No further entries are expected for this test; a future failure here
would mean the ratio itself moved, which is what the fix exists to catch.

## Recurrence, 2026-10-07 — RFC-065 PR-065-A's gate, load unmeasured

**One failure in run 3 of a three-run full-workspace gate**, `TMPDIR=/dev/shm/tk065g3` (fixed, short,
per the 2026-09-29 entry's own guidance): `approval::tests::channel::bind_recovers_from_a_stale_socket_file`
failed; runs 1 and 2 both clean (`731 + 16 + 1079`, both runs). **Row 1, recurring in its own
already-documented shape** -- nothing in this response touches the approval channel, the socket
directory, or anything near it: the whole diff is `ProjectContentWorkspace`'s open set
(`crates/tekstide-core/src/project/content.rs`), its own tests, and one new shell-level test in
`crates/tekstide/src/shell/tests.rs`. Re-run once, isolated, and passed. **The gate was redone, not
counted**, per the same convention the 2026-09-29 entry used: the final accepted three runs are
`731 + 16 + 1079`, `731 + 16 + 1079`, `731 + 16 + 1079`.

## Recurrence, 2026-10-07 — RFC-065 PR-065-B's review-469 fix gate, load unmeasured

**One failure in run 2 of a three-run full-workspace gate**, `TMPDIR=/dev/shm/tk065g2` (fixed, short):
`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`
failed; runs 1 and 3 both clean (`734 + 16 + 1083`, both runs). **Row 8, recurring in its own
already-documented shape** -- the whole diff this response adds is the delivery-work ratio fix in
`shell/tests/editor_baseline.rs` (a test-only file, the paired-control harness), nothing touching
terminal termination. Re-run once, isolated, and passed. **The gate was redone, not counted**:
the final accepted three runs are `734 + 16 + 1083`, `734 + 16 + 1083`, `734 + 16 + 1083`.

## Recurrence, 2026-10-07 — RFC-065 review 472's documentation-fix gate, load unmeasured

**One failure in run 2 of a three-run full-workspace gate**, `TMPDIR=/dev/shm/tk065r2` (fixed, short):
`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed; runs 1
and 3 both clean (`736 + 16 + 1085`, both runs). **Already-registered intermittent, recurring in its
own documented shape** -- the whole diff this response adds is CHANGELOG.md, two book pages and one
doc comment (the `[open]` meaning-widened fixes required at review 472), nothing near approval or its
connection state. Passed in isolation. **The gate was redone, not counted**: the final accepted three
runs are `736 + 16 + 1085`, `736 + 16 + 1085`, `736 + 16 + 1085`.

## Recurrence, 2026-10-07 — RFC-065 review 473's documentation-fix gate, load unmeasured

**One failure in run 2 of a three-run full-workspace gate**, `TMPDIR=/dev/shm/tk065r2` (fixed, short):
`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` failed again --
the second recurrence of this same row today, in the previous response's own gate as well. Runs 1 and
3 both clean (`736 + 16 + 1085`, both runs). The whole diff this response adds is `en.ftl`, two doc
comments and one evidence `README.md` (the four fixes required at review 473), nothing near approval.
Passed in isolation. **The gate was redone, not counted**: the final accepted three runs are
`736 + 16 + 1085`, `736 + 16 + 1085`, `736 + 16 + 1085`.

## Disposition, 2026-10-07 — review 474: row 5 stops being recorded and gets fixed

**Ruling by the reviewer. This register has done its job and the answer has not changed in six
weeks; that is now the problem.**
`approval::tests::coordinator::is_still_answerable_reflects_the_real_connection_state` has been
registered since **2026-08-25** (request 326) and appears in twelve places in this file. It failed
**twice on 2026-10-07 alone**, in two consecutive gates whose entire diffs were documentation and
doc comments. Each occurrence costs a redone three-run full-workspace gate. The disposition has
been "known intermittent, redo the gate" every single time.

A register exists to make an intermittent visible so that someone decides about it, not to
accumulate rows. Eight-plus recurrences is a decision that was never taken.

**The cause is already diagnosed here and I confirmed it in the test.** At
`crates/tekstide-core/src/approval/tests/coordinator.rs:374`, the body ends:

```rust
drop(peer);
assert!(
    !coordinator.is_still_answerable(&agent_run_id, &proposal_id),
    "once the peer closes its end, the same request must no longer be answerable"
);
```

`drop(peer)` closes the socket locally; `is_still_answerable` asks the coordinator's own end whether
the peer is gone. Between the local close and the coordinator's end observing it there is a kernel
scheduling gap, and the assertion requires that gap to be exactly zero. Under load it is not.
**This is a defect in the test, not in the product**: nothing in the design promises the close is
observed instantaneously, and the product behaves correctly when it is observed.

**The fix, and it closes two rows.** Poll `is_still_answerable` to `false` against a bounded
deadline rather than demanding it on the first call. That keeps what the test is actually for —
that the connection state is genuinely consulted and not cached — and drops the impossible
instantaneity. The 2026-09-12 entry above already establishes that
`an expired entry must not continue occupying the live budget` is *the same cause with a second
name*; the same pattern fixes it, and both rows should be retired in one change.

**Scheduled: before the `0.30.0` candidate**, because what it taxes is the candidate's own
three-run gate. It is test-only, so it does not open a second RFC in the release.

**Owner: the dev team — added at review 475, because the entry above did not say so and was read,
reasonably, as "not mine to action".** A scheduled fix with no name against it is the same failure
this disposition was written to end: recorded, agreed, and never done. The reviewer rules on
intermittents and does not write the code. Concretely, what is wanted:

- Replace the single post-`drop` assertion with a bounded poll — `is_still_answerable` must *become*
  `false` within a deadline generous enough to survive a loaded machine (seconds, not milliseconds),
  failing with the same message if it never does.
- Apply the same shape to `an expired entry must not continue occupying the live budget`, the second
  name for this cause.
- Retire both rows from the register in that change, and say in the commit that the register's
  recurrence sections stay as history.
- No product code. If the fix appears to need any, that finding outranks the fix: say so instead.

## Verification, 2026-10-07 — review 476: the fix is accepted on reasoning, not on measurement

**I could not reproduce rows 2 and 5 at all, with or without the fix.** Recorded in full, because an
ablation that found nothing is itself a finding, and because the next person to chase this cause
should not repeat the three attempts below.

| What was run | Result |
| --- | --- |
| Both tests, 60 iterations, **fixed** code, 16 `yes` spinners on 32 cores (load avg ~16) | 60 passed |
| Both tests, 60 iterations, **ablated** to the pre-fix single assertion, same contention | 60 passed |
| Full workspace, 8 runs, **ablated** | row 5 failed 0 times; no test failed at all |

The second line is the one that matters. **The ablated run passing is what makes the first line
worthless**: a harness that cannot fail with the bug present proves nothing when it passes with the
bug removed. Had I stopped at 60/60 on the fixed code I would have reported the fix as verified.

**So the fix is accepted on inspection, not evidence.** It is correct in form — bounded 5s poll,
10 ms sleep, original assertion message preserved — and it is strictly *weaker* in what it demands
than the code it replaces (it waits for a condition instead of requiring it already hold), so it
cannot fail where the old code passed. What is missing is any demonstration that it fails *less*.
The evidence will be the absence of recurrence across the coming gates. **If either row reappears,
this disposition reopens**; the rows are retired from active tracking, not declared solved.

**Method notes, for whoever chases this cause next.**

- **CPU contention alone does not reproduce it.** 68 attempts under deliberate load produced
  nothing, while the dev team's two occurrences on 2026-10-07 came out of ordinary gate runs on
  this same machine. Whatever the trigger is, it is not simply a loaded scheduler.
- **A detector that greps the test's name matches a passing run too.** My first full-workspace
  attempt reported "reproduced in 8 of 8" because `cargo test` prints the test's name whether it
  passes or fails. Match `^test .* FAILED`, never the name.
- **`error: test failed` is not a compile error.** My second attempt classified two runs as
  "DID NOT COMPILE" on that string and `continue`d past the row-5 check, so "0 of 8" was really
  "0 of the 6 runs I looked at". Match `^error\[E…\]` or `could not compile` for compilation.
- **Loose end, unidentified.** Those same two runs had a genuine test failure under
  `-p tekstide --bin tekstide`, and my filter discarded the names before I read them. The third
  attempt's 8 runs were completely clean, so it did not recur. Recorded so that a failure seen on
  2026-10-07 is not simply lost; it is not a new register row, because nothing names it yet.

## New rows, 2026-10-08 — review 478: two terminal PTY tests, diagnosed, not yet fixed

**Found in the reviewer's own gate run on review 478's tree, not by the dev team's** — their three
runs were clean, mine failed once in two. Load-dependent, as the cause below explains.

| Test | First seen |
| --- | --- |
| `runtime::terminal::tests::a_real_backgrounded_job_is_dead_after_a_real_close` (`tests.rs:553`) | review 478 (2026-10-08) |
| `runtime::terminal::tests::a_job_that_leaves_the_session_via_setsid_survives_a_real_close` (`tests.rs:627`) | review 478 (2026-10-08) |

Both failed together, in the same run, with the same shape of message:

```
real backgrounded job's own pid should be parseable from PTY output
```

**Cause, confirmed in the test code — the same class as rows 2 and 5, waiting on a weaker
condition than the one actually needed.** The test writes `sleep 300 & echo BGPID=$!` to the PTY
and then calls `read_until_contains(&mut runtime, &handle, b"BGPID=")`, which returns as soon as
the byte sequence `BGPID=` appears. But `parse_bgpid` needs the marker **followed by digits**, and
`parse_bgpid`'s own comment already records why those are different things: the shell echoes the
still-unexpanded command text, `echo BGPID=$!`, which contains the literal marker with no digits
after it. So the wait can be satisfied by the echo alone. Normally the echo and the command's real
output land inside the same 50 ms read and nothing is noticed; under load the read returns holding
only the echo, `parse_bgpid` finds no digits, and the test panics.

The author knew about the echo — it is why the parser takes the *last* occurrence — but the wait
condition was never given the same knowledge.

**Fix shape, and it is the row 2/5 pattern again.** Wait for the condition the test actually needs
rather than a proxy for it: poll until `parse_bgpid(&output).is_some()` against the existing
5-second deadline, and the same for the setsid test's own marker. No product code; both causes are
in the tests' own waiting.

**Owner: the dev team.** Not a blocker for the `0.30.0` candidate unless it fails a gate run, in
which case the run is redone and recorded as usual. Naming the owner here because the row 2/5
disposition had to learn that lesson at review 475.

**Possibly, but not provably, the pair referred to in "Verification, 2026-10-07" above**, where two
of eight ablated runs failed under a target I did not name because my filter discarded the names.
Those logs are gone, so this is a resemblance, not an identification.

## Addendum, 2026-10-08 — review 480: review 478's two rows also leak their fixture directory

Found while verifying the `0.30.0` candidate's own "0 fixture entries left" criterion. A reused
`TMPDIR` held exactly three entries, and two of them were these:

```
tekstide-terminate-real-backgrounded-job-677412-1791413026620745216
tekstide-terminate-setsid-survives-677412-1791413026620725036
```

Same process id, and it is the id of the failing run recorded at **New rows, 2026-10-08 — review
478**. A fresh short `TMPDIR` over a passing run leaves 0, so the criterion itself is sound.

**Why they leak:** the fixture is removed by `cleanup_root(root)`
(`runtime/terminal/tests.rs:821`), an ordinary call at the end of the test body rather than a drop
guard. Any panic before it — including the PTY-parse panic those two rows *are* — skips the removal.
This is the shape this whole register was opened for, so it is worth saying plainly: **these two
tests fail the gate twice, once on the assertion and once on the leak.**

**Fix it with the wait, in one change.** Whoever polls `parse_bgpid` to `Some` should also make the
fixture clean itself on unwinding, the way `test_support`'s own
`kill_on_drop_child_does_not_leak_across_a_panic` already establishes for a `Child`. Owner: the dev
team, with the rows above.

## New row, 2026-10-08 — RFC-027 PR-027-B gate

| Test | Runs | Register row |
| --- | --- | --- |
| `surface::terminal::tests::resize_makes_the_pty_the_emulator_and_the_render_path_agree` | once | row 787's entry, now a third occurrence |

Full workspace run otherwise clean (`743 + 16 + 1107`, 1 failed, 0 entries left); passed in
isolation on the immediate rerun. The load-sensitive PTY timing already recorded at row 787 and its
second occurrence above, not a regression in this response's own recovery-record work -- nothing
this response touches is anywhere near `surface::terminal`. Gate redone, not counted, per this
register's own convention.

## New row, 2026-10-09 — review 494: a terminal reader drain test, and a leak with it

Found in the reviewer's own gate run while closing RFC-027 PR-027-C. **Unregistered until now.**

| Test | First seen |
| --- | --- |
| `runtime::terminal::reader::tests::drain_available_never_blocks_the_caller_even_under_sustained_production` (`reader.rs`) | review 494 (2026-10-09) |

**Observed once** in a full-workspace run, then **5 of 5 clean in isolation and 2 of 2 clean in
further full-workspace runs**. Load-sensitive, like the rows above it.

**It leaks its fixture when it fails**, the same second symptom the review 478 rows have: the
failing run's `TMPDIR` held
`tekstide-reader-nonblocking-drain-1212031-1791505138300035978` afterwards, while every passing run
left 0. Whatever fixes the wait should make the fixture clean itself on unwinding, as
**Addendum, 2026-10-08 — review 480** already says for the other two.

**The assertion message was not captured, and that is the reviewer's own fault.** My gate filter
matched `^test .* FAILED` and `^test result:` but not `panicked at`, so the one run that could have
explained it printed the name and discarded the reason. **This is the third time this session a
filter has dropped the message it existed to find** — the ablation detector at review 476, the
`error: test failed` misclassification in the same review, and now this. The filter for any gate run
that might fail must include `panicked at`.

**Owner: the dev team**, with the rows above. Not a blocker for `0.31.0`: it recurs rarely and
passes on rerun, and the candidate's own three-run gate is where it would have to be redone if it
appears again.

## Disposition, 2026-10-09 — review 497: the register now costs release attempts, and that is the finding

**Not a new row. A statement about all of them, written because the cost has become measurable.**

At review 497 the dev team's three-run gate failed its first run on the review-478 PTY pair, and
**my own three runs, taken immediately after on the same tree, failed run 1 on a different
registered row** — `shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`,
on file since the `0.16.0` gate. Two independent three-run gates, two different registered
intermittents, same afternoon.

**The rate, from runs I watched across reviews 494–497 rather than from memory:** about **3
failures in 17 full-workspace runs** (~18%), across both the dev team's machine and mine. The gate
rule is *three consecutive green*. At that rate a three-run gate passes first attempt roughly
**half** the time.

**So the register has stopped being a record and become a tax.** `0.31.0`'s candidate will likely
need its gate redone at least once, and every redo is a full three-run cycle. Nineteen rows are on
file; rows 2 and 5 were fixed at review 476 because somebody decided about them, and nothing has
been decided about the rest.

**What I am not asking for:** fixing nineteen tests before `0.31.0`. That would trade a release for
tidiness.

**What I am scheduling:** a disposition pass over the register **after `0.31.0` ships**, on the
same terms as the rows 2/5 ruling — for each row, fix, quarantine, or accept with a reason, rather
than carry it. The cause is the same in most of them and already diagnosed twice in this file: *the
wait is weaker than the condition it is waiting for.* The rows 2/5 fix is the worked example, and
review 480's addendum adds the second half: the fixture must clean itself on unwinding, or a
failing run fails the gate twice.

**Owner: the dev team**, after the release. Named here because the rows 2/5 disposition had to
learn at review 475 that a decision without a name against it does not happen.

## New row, 2026-10-09 — RFC-066 PR-066-B, review 503's required fix: a shared desktop under real load

| Test | First seen | Register row |
| --- | --- | --- |
| `surface::terminal::tests::resize_makes_the_pty_the_emulator_and_the_render_path_agree` | once | row 787's entry, now a fourth occurrence |
| `shell::tests::terminal_poll_handler_cost_under_a_real_wake_driven_flood_headless_benchmark` | once | **new here** |

Both failed in the same run (run 1 of 3), otherwise clean (`756 + 17 + 1119`, 2 failed, 0 entries
left); both passed immediately on an isolated rerun. This session's own desktop was independently
confirmed busy at the time — a live GUI capture taken earlier the same session (for this slice's
own D3 evidence) found Chromium playing video and several other agents' terminals already running
on the same real desktop — so this is exactly the load-sensitive PTY-timing shape row 787 and its
siblings already describe, not a regression from this response's own work (nothing here touches
`surface::terminal` or the poll loop).

**The new one's own assertion message claims more than it can support**, the same overconfidence
row 7 (`change_review_content_view_build_cost_by_line_count_measurement`) used to have before its
fix: `"a single wake-driven poll() cost blew past a sane bound: max={max_micros}us -- this is a
real regression, not measurement noise"` — stated unconditionally, with no load figure alongside it
to let a reader tell the two apart, which is exactly what happened here: a failure that was noise,
asserted as not noise. Not fixed in this response (out of this slice's own scope), but worth
pairing with row 7's own fix as a second instance of the identical wording defect if the dev team's
scheduled disposition pass reaches wall-clock-budget benchmarks generally.

## Disposition pass, 2026-10-09 — `rfcs/handoffs/test-flake-disposition.md`

**The pass this document scheduled, executed.** Every row in the register was read in full,
against the actual current test code, not only against this document's own account of it —
several already-fixed rows were only ever documented as "fixed," never explicitly retired, and
three more turned out to already be closed by the 2026-08-26 audit-store fix without anyone having
confirmed it. Both are corrected below.

### Scope count

**Nineteen distinct test names appear in this register.** Eleven were already fixed and are now
retired in the top table above (confirmed, not assumed, against the real current code for every
one). **Eight were genuinely live** and each now carries exactly one verdict:

| Test | Verdict |
| --- | --- |
| `bind_recovers_from_a_stale_socket_file` | Accept |
| `every_failure_to_answer_is_unknown_and_never_none_ignored` | Accept (already mitigated; retired above) |
| `purge_reports_deferred_cleanup_while_wal_reader_is_active` | Accept |
| `a_real_backgrounded_job_is_dead_after_a_real_close` | Fix |
| `a_job_that_leaves_the_session_via_setsid_survives_a_real_close` | Fix |
| `resize_makes_the_pty_the_emulator_and_the_render_path_agree` | Fix |
| `closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close` | Fix (retired above) |
| `terminal_poll_handler_cost_under_a_real_wake_driven_flood_headless_benchmark` | Quarantine |
| `drain_available_never_blocks_the_caller_even_under_sustained_production` | Quarantine |

(`every_failure_to_answer_is_unknown_and_never_none_ignored` is listed here because the handoff
pack named it as live; direct inspection found its mitigation already shipped, so it moved
straight to retired in the top table rather than needing new work.)

### Fix — one shared defect behind four tests, not two separate causes

**The handoff pack's own grouping treated "wait weaker than condition" (its Group A) and "PTY read
timing" (its Group B) as different causes. Direct inspection of all four tests' current code found
they are the identical defect**, the one review 478 already diagnosed for the first two: a wait
that returns as soon as a *marker substring* appears, with the actual parse attempted as a
*separate step afterward* — so a read that lands on the shell's own echo of the still-unexpanded
command (which contains the marker text with no real value after it yet) satisfies the wait and
fails the parse a moment later.

- `runtime::terminal::tests::a_real_backgrounded_job_is_dead_after_a_real_close` (`BGPID=`)
- `runtime::terminal::tests::a_job_that_leaves_the_session_via_setsid_survives_a_real_close`
  (`DETACHEDPID=`)
- `surface::terminal::tests::resize_makes_the_pty_the_emulator_and_the_render_path_agree`
  (`RESIZE_CHECK_017E:`) — this document's own row 787 and its four prior occurrences never named
  this cause; it was treated as a separate, undiagnosed "PTY timing" class until this pass read the
  actual code
- `shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`
  (`descendant-pid:`, row 8) — same shape, same fix

**Fix, identical in all four**: poll the *parse* itself against the existing deadline, not a
substring. `read_until_parsed`/`poll_until_parsed`/`poll_demo_pane_until_parsed` (one per call
site's own existing helper family, not a shared crate-spanning function, since
`tekstide-core`/`tekstide` are separate crates and each site's own polling helper already existed
locally) loop the real read, re-attempt the caller's own parse function against the growing buffer
each iteration, and return only once the parse actually succeeds or the deadline passes. The
existing `rsplit`/`rsplit_once`-last-occurrence logic (already correct — it is *why* the parse
fails cleanly on the echo instead of silently matching it) is unchanged, just no longer reachable
only after the wait has already ended.

**Ablation attempted, and it did not reproduce — recorded in full, the same honesty rows 2/5's own
disposition (2026-10-07) required of itself.** The resize test has four prior real occurrences, the
most of any row in this family, so it was chosen as the representative case: `git checkout` back to
a staged pre-fix version, 16 `yes` spinners (load ~9), 25 runs, 0 failures; 40 more spinners (load
~18), 20 more runs, 0 failures. **45 runs at the pre-fix code, under real contention, produced
zero reproductions.** This matches rows 2/5's own finding exactly: "CPU contention alone does not
reproduce it... whatever the trigger is, it is not simply a loaded scheduler." All four historical
real occurrences (this row's own four, plus row 8's own two) happened on gate runs under ordinary,
not deliberately synthetic, load.

**So the fix is accepted on reasoning, the same standard rows 2/5 were held to, not on a forced
reproduction.** It is strictly *stronger* than what it replaces, not merely different: the new wait
demands everything the old one did (the marker must appear) *plus* the one thing missing (it must
parse), so there is no condition under which the new code returns earlier than the old one did —
it can only wait longer for the identical final correctness property. A wait that only ever waits
*at least as long* cannot be the cause of a *new* failure; it can only remove the old one. Whether
it does is the evidence to watch for across coming gates, exactly as rows 2/5's own disposition
said of itself: **if any of these four recurs, this disposition reopens.**

### Fix — fixture cleanup moved to a drop guard, ablated directly (not probabilistically)

Unlike the marker-wait race, this half **is** mechanically forceable, and was forced. Review 480's
own addendum: a failing test in this family fails the gate twice, once on its assertion and once on
the fixture it leaves behind, because `cleanup_root(root)` is an ordinary call at the end of the
test body, skipped by any panic above it.

Applied to the two `tekstide-core` tests whose own `root` previously relied on that ordinary call
(`a_real_backgrounded_job_is_dead_after_a_real_close`,
`a_job_that_leaves_the_session_via_setsid_survives_a_real_close`): `CleanupOnDrop`, a `PathBuf`
newtype with `Deref<Target = Path>` (so it passes anywhere `&root: PathBuf` already did, no other
call site needing its own type to change) and a `Drop` impl that removes the directory
unconditionally. The two `tekstide`-crate tests in this same family
(`resize_makes_the_pty_the_emulator_and_the_render_path_agree`,
`closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`) needed no
equivalent change: the first already cleans up via `ScratchPane`'s own existing `Drop` impl, and
the second uses shared fixture state with its own cleanup elsewhere in `shell::tests`, not a
per-test temp directory.

**Ablated directly, both directions, on the real filesystem**: a forced `panic!()` inserted
immediately after constructing `root`, first with `CleanupOnDrop` in place — the directory was
gone immediately after the panicking run, confirmed by checking the exact path the test itself
printed. Reverted to the pre-fix bare `PathBuf` with the identical forced panic — the directory
**survived**, reproducing the leak directly rather than by inference. Restored; the real test
(no forced panic) passes.

### Quarantine — two wall-clock latency ceilings, not correctness properties

`terminal_poll_handler_cost_under_a_real_wake_driven_flood_headless_benchmark`
(`tekstide::shell::tests`) and `drain_available_never_blocks_the_caller_even_under_sustained_
production` (`tekstide-core::runtime::terminal::reader::tests`) both assert a single real-PTY
call's own wall-clock duration stays under an absolute ceiling (50ms, 20ms) across many samples
under sustained production. Both `#[ignore]`d, with a reason string and a doc comment naming this
pass, rather than deleted or left flaky; both still compile and run on demand with `-- --ignored`.

**The handoff pack grouped the second of these with the BGPID family ("the same family"). Direct
inspection shows it is not** — there is no marker/substring race anywhere in it, only a latency
budget under real flood pressure, the identical shape `terminal_poll_handler_cost...` already has.
Recorded as a correction to the handoff's own grouping, not silently reclassified.

**Why quarantine rather than the ratio-based fix `change_review_content_view_build_cost_by_line_
count_measurement` already established, and whose own doc comment explicitly argues against
`#[ignore]`** ("a budget that cannot be crossed by load at all is the better fix, which this is"):
that fix works because its property is *relative* — cost must scale linearly with line count, so a
paired reference measurement in the same run cancels out ambient load on both sides of a ratio.
Both of these tests assert something structurally different — a *single call's own absolute
latency ceiling* — which has no natural reference workload to divide by; there is nothing for a
ratio to be *of*. This is a considered departure from that precedent, not an oversight: the
precedent's own reasoning does not transfer to this property's shape, and quarantining a benchmark
that cannot be made load-invariant is exactly what the handoff pack itself asks this pass to decide
honestly rather than attempt to re-stabilise again.

`terminal_poll_handler_cost...`'s own failure message (already found overconfident at RFC-066
PR-066-B review 503 — *"this is a real regression, not measurement noise"*, stated unconditionally)
is softened in the same change: it now says the ceiling could be a real regression or could be
this machine under load, and names that this test is quarantined from the gate for exactly that
reason, rather than asserting which one it is.

### Accept — three rows, three different reasons, none of them scheduling

- **`bind_recovers_from_a_stale_socket_file`.** A single, synchronous bind attempt against a staged
  stale-socket condition — there is no wait loop anywhere in the test to strengthen the way the Fix
  rows above had. Historically ~2% across dozens of recurrences over two months, stable, never
  isolated to a more specific cause despite sustained attention from both the dev team and the
  reviewer. Accepted: the shape offers no actionable fix, and the rate has not moved.
- **`purge_reports_deferred_cleanup_while_wal_reader_is_active`.** One occurrence ever, in a run
  whose own third pass showed SQLite-under-parallel-load contention — the same class this register
  already documents extensively elsewhere (the shared-audit-store cause, fixed 2026-08-26, was
  exactly this shape before isolation). Never re-investigated past that single occurrence. Accepted
  at its current, very low rate rather than opening a fresh investigation into one data point.
- **`every_failure_to_answer_is_unknown_and_never_none_ignored`.** Already carries a bounded retry
  on `ETXTBSY` (`wait_until_executable`, `runtime/git/tests.rs`), confirmed in place and confirmed
  passing. Functionally already a Fix, by a prior response; recorded here as Accept-the-existing-
  mitigation and retired in the top table rather than redone.

### The measured rate, re-taken on the same basis

**Before**, from this document's own repeated sampling: ~3 failures in 17 full-workspace runs
(~18%), the figure reviews 494–497 converged on.

**After, 13 full-workspace runs, `--no-fail-fast`, fresh short `TMPDIR` each run: 0 failures.**

**One honestly-disclosed mistake inside this same measurement, corrected before the number was
trusted.** The first attempt at this re-measurement used a long `TMPDIR` path
(`/dev/shm/gflake-remeasure/runN`) and produced 7 of 7 runs "failing" — but every failure was
`Runtime(AdapterApproval(Bind(SocketPathTooLong)))`, a Unix-domain-socket path-length limit this
project's own established convention already exists to avoid (short literal `TMPDIR`s, the lesson
this register itself and several RFC handoffs already carry). Not a flake, not a regression: a
harness mistake in the measurement itself, caught by actually reading the panic message rather than
trusting the "FAILED" count — recorded here, not discarded, as a second instance of the exact
"count what actually happened, do not infer it" discipline rows 5/6's own captured-message lessons
already established for this file. Re-run correctly (short `TMPDIR`, e.g. `/dev/shm/gfrN`): clean
every time.

**13 is a smaller sample than the original 17**, stated plainly rather than rounded up to sound
more conclusive than it is. 0/13 against a ~18% baseline is still a strong result, and the honest
comparison is the same one every fix in this document has had to make do with: a post-fix count,
not a controlled before/after on the identical tree.

### Gate

- `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `rfc_docs_invariants`: unaffected (this pass touches no RFC document).
- `cargo test --doc --workspace`: clean.
- Three consecutive full-workspace runs, part of the fix commit's own required gate, then 10 more
  as the re-measurement above: 13 total, 0 failures, 0 fixture entries left each time, fresh short
  `TMPDIR` every run.
- 2 tests now `#[ignore]`d (quarantined); both confirmed to still pass when run with `-- --ignored`.

## New row, 2026-10-09 — review 507: a second `runtime::git` script-execution failure, the disposition pass's own next run

**Found in the reviewer's gate run taken immediately after the disposition pass reported 13 clean
runs.** Not a criticism of that pass — it is the evidence that 13 runs could not settle the question
it was asked to settle.

| Test | First seen |
| --- | --- |
| `runtime::git::tests::a_second_call_with_the_same_verified_executable_does_not_respawn_version` (`tests.rs:1357`) | review 507 (2026-10-09) |

Failed once in a full-workspace run; **5 of 5 clean in isolation** afterwards. The assertion is
`check_git_available(...).is_ok()` on a stand-in `git` script the test has just written.

**Almost certainly the `ETXTBSY` cause this document already describes** for its sibling
`every_failure_to_answer_is_unknown_and_never_none_ignored` (the 2026-09-25 hypothesis above): the
test writes a script and executes it immediately, tests in this binary run in parallel and fork, and
a child forked by another thread while this one holds the script open for writing inherits that
descriptor until it execs — `Text file busy` in the window between. Same module, same
write-then-exec shape, same parallel binary.

**Verdict: Fix.** Not, as speculated here, an inheritance of its sibling's verdict — checked
directly at the RFC-029 PR-029-A disposition below, and the inheritance assumption turned out to
be wrong: the sibling's own mitigation does not reach this test's actual code path at all. See
that entry for what was actually found and fixed.

## New row, 2026-10-10 — RFC-058 PR-058-B: a second `flock`-outlives-its-drop flake, same cause and same fix as the `transcript` row above

| Test | First seen |
| --- | --- |
| `tekstide_core::project_lock::tests::dropping_the_lock_releases_it_for_a_later_acquire` | PR-058-B's own development, 2026-10-10 |

Failed once in dev: a plain `drop(lock)` followed immediately by a second `acquire_project_lock`
on the same project saw `HeldByAnother` instead of `Acquired`. **The exact fork-pressure hazard
`transcript::tests::a_live_writer_holds_an_exclusive_lock_until_it_is_dropped`'s own comment
already documents** (row above, request 388): a sibling test in the same binary spawning a real
child process between this test's `fork` and `exec` can inherit a duplicate of the lock's file
descriptor, keeping the kernel-level `flock` held past the Rust-level `drop` for long enough that
an immediate re-acquire sees it as still taken.

**Fixed before the flake could recur in CI, not after**: read first, applied the identical
precedent — poll for `Acquired` against a 5s/10ms-interval deadline instead of asserting on the
very next line after `drop`. No separate investigation needed; the cause and the fix were both
already on record in this document. Confirmed clean across RFC-058's own three-slice gate (ten-plus
full-workspace runs across PR-058-A/B/C's review cycles, 0 recurrence). **Retired from active
tracking at the same time it was added** — fixed at first disclosure, the same shape as the
`transcript` row's own resolution.

## Cost tally, 2026-10-11 — review 533: row 1 again, one run in two

Not a new row and not a new disclosure — **row 1**
(`approval::tests::channel::bind_recovers_from_a_stale_socket_file`, verdict **Accept**) failed the
reviewer's first full-workspace run on PR-059-C's own tree, and the immediately following run on
the same tree was clean (`779 + 22 + 1135`). Isolated, it passed 5 of 5.

Recorded only to keep review 497's own cost argument current as `0.35.0` approaches its candidate:
an accepted row is accepted *because* re-running is cheaper than fixing it, and that trade only
stays true while someone is counting. This is one more re-run spent.

## New row, 2026-10-11 — RFC-059 review 527: `a_blocked_second_process_names_the_real_holder_and_its_knock_is_received`, 8 failures then 20 passes

**Disclosed by the reviewer, found while verifying a different slice.** Not caused by PR-059-A —
it fails at the commit before that slice too, which was checked in a worktree rather than assumed.

**The shape.** `BLOCKED <correct-pid> NO-KNOCK` — the second process names the real holder
correctly, and then `request_attention`'s own `UnixStream::connect` fails, so the test's
`ends_with("KNOCKED")` assertion fails. The pid assertion above it passes, so both processes agreed
on the project id and therefore on the socket path.

**What was measured, in order:**

| condition | result |
| --- | --- |
| `cargo test -p tekstide-core --lib <this test>`, main at `822265f` | **5 of 5 failed** |
| same, worktree at `e45f760` (before PR-059-A), bins freshly built | **3 of 3 failed** |
| full `cargo test -p tekstide-core --lib` (1134 tests) | passed |
| same filtered invocation, immediately after that full run | 10 of 10 passed |
| same filtered invocation, 4 busy cores of competing load | 10 of 10 passed |

**No cause established, and none is guessed here.** One ordinary explanation was checked and ruled
out: `bind_attention_listener` is called in `app.rs` inside the open path, so the holder has bound
its listener *before* it prints `ACQUIRED`, which is what the test's own spawn waits for. A naive
bind-after-announce race is therefore not it.

**Worth noticing about the assertion itself, for whoever dispositions this.** The product documents
this knock as **best-effort** — `request_attention`'s own doc says it "returns whether the holder
was reached, never blocks", RFC-058 D9 says the same, and
`docs/src/users/what-works-today.md` tells users "the request for attention is best-effort and may
do nothing visible". The test asserts `KNOCKED` **unconditionally**. A test that asserts a stronger
property than the product promises will fail whenever reality exercises the gap, and that may be
exactly what the five-then-three failures were. The disposition is therefore a real question rather
than a bug hunt: either the test synchronises on something that makes the strong assertion true, or
it is asserting more than RFC-058 ever claimed.

**Verdict: Accept.** See the PR-029-A disposition entry below.

## New row, 2026-10-12 — RFC-060 PR-060-C gate, third of three: `real_output_wraps_at_the_new_column_count_not_the_old_one`, 1 failure then 5 passes

**Disclosed while gating PR-060-C**, which added one new test
(`shell::tests::the_decided_approval_is_visible_through_the_real_audit_view`) and nothing else
touching `surface::terminal`. The first two of three full-workspace runs were clean (`781 + 22 +
1140`, `781 + 22 + 1140`); the third failed one test, unrelated to this slice's own change:

```
assertion `left == right` failed: the same 30-character line must now wrap at the new 20-column
width, not the old 80-column one -- proving the emulator is actually using the resized grid, not a
stale one
  left: 18
 right: 20
```

**The shape is category A from `test-flake-disposition.md`** ("the wait is weaker than the
condition it waits for"), not a new cause. The test's own poll loop
(`crates/tekstide/src/surface/terminal/tests.rs:472`) breaks on
`longest_run_in_any_row('Q') <= 20`, but the assertion below it demands exactly `== 20` — so a
transient render state where the 30-character marker has only partly arrived (visible as a shorter
run, 18 here) satisfies the loop's own weaker condition and lets it proceed to an assertion the
render had not actually settled into yet. The same family `resize_makes_the_pty_the_emulator_and_
the_render_path_agree` (disposition doc, category B, "PTY read timing," four prior occurrences) is
already filed under.

**What was measured:** isolated re-run, `cargo test -p tekstide --bin tekstide
surface::terminal::tests::real_output_wraps_at_the_new_column_count_not_the_old_one`, 5 of 5
passed. Consistent with a full-workspace-load-only timing gap, not a per-test defect.

**Not fixed here** — out of PR-060-C's own scope (approval/audit-view reachability, not terminal
resize timing), and `test-flake-disposition.md`'s own rule 4 forbids reporting an unablated fix.
Disclosed per this register's own standing rule that a disclosure is not complete without a row.

**Verdict: Fix.** See the PR-029-A disposition entry below — the fix shape taken is exactly the one
predicted here: poll the exact condition the assertion checks (`== 20`), not a weaker stand-in
for it.

## Disposition, 2026-10-13 — RFC-029 PR-029-A: the three rows live since the last disposition pass

**D1's own prerequisite**: `test-flake-disposition.md`'s open verdicts land before PR-029-B's
blocking CI job. Three rows were live going into this pass — the two "Verdict: none yet" rows
above, plus one (review 507's `runtime::git` row) whose own text speculated a verdict rather than
stating one. Each is read against the real, current code below, not against this document's own
prior account of it, matching the 2026-10-09 pass's own discipline.

### Fix — `a_second_call_with_the_same_verified_executable_does_not_respawn_version`

**Review 507's own note guessed the existing `wait_until_executable` mitigation already covered
this test**, "almost certainly the `ETXTBSY` cause... same module, same write-then-exec shape."
**That guess was checked, not inherited, and it was wrong.** `fake_git_with_config`
(`runtime/git/tests.rs`) calls `wait_until_executable(&path)` right after writing and `chmod`ing
its script, and its script's own template begins `[ "$1" = --tekstide-warmup ] && exit 0` so that
warmup call is side-effect-free. `marker_script` — the constructor this test actually calls,
through `Fixture::marker_script` — writes and `chmod`s an equivalent script with **no warmup guard
and no call to `wait_until_executable` at all**. The two constructors only look alike; the
mitigation review 507 pointed at does not reach the one this test uses.

**Fixed**: `marker_script`'s generated script gained the identical warmup-guard first line
`fake_git_with_config`'s already has, and `marker_script` now calls `wait_until_executable(&path)`
before returning, exactly mirroring its sibling constructor. The guard matters specifically for
this test: its own script body (`echo x >> counter; echo 'git version 2.99.0'`) is not idempotent
— without the guard, a bare warmup invocation would have appended an extra line to the same
counter file the test's own assertion counts, corrupting the property under test rather than only
closing the race. Verified directly: `cargo test -p tekstide-core --lib
runtime::git::tests::a_second_call_with_the_same_verified_executable_does_not_respawn_version`
still asserts exactly one counted invocation after the change, and the whole `runtime::git::tests`
module (62 tests) passes unchanged. Re-run 15 times under synthetic load (16 `yes` spinners, load
~19–28): 15 of 15 clean.

### Accept — `a_blocked_second_process_names_the_real_holder_and_its_knock_is_received`

**Re-investigated, not merely re-read.** Review 527's own measurement already ruled out a
bind-after-announce race by reading `app.rs`; this pass confirmed the same thing independently by
reading `add_project_from_path_protected` directly — `bind_attention_listener` is called and
returns before `ACQUIRED` is printed, synchronously, on the holder's own main thread, so the
attention socket is genuinely already listening by the time a second process can start at all.
`UnixStream::connect` to an already-`listen()`ing Unix socket succeeds independent of whether
`accept()` has been called yet (the connection queues), so the accept-side thread's own timing —
spawned by `project_process_probe` *after* its two status lines print — cannot be what makes
`request_attention`'s `connect()` itself fail, which is the specific call the test's own `KNOCKED`
assertion depends on.

**No plausible mechanism was found**, the same conclusion review 527 reached. This pass added its
own fresh measurement rather than resting on that one: 10 of 10 clean in plain isolation, 5 of 5
clean under synthetic load (16 `yes` spinners, load ~46–50), run today against the current tree —
**20 additional clean runs, 0 recurrence**, on top of review 527's own 10/10 and 10/10-under-load,
and the reviewer's own 10/10 plus four full-workspace runs at review 542. The only failures on
record for this row are the two from before PR-059-A existed (`5 of 5` and `3 of 3`).

**Review 542's own check, worth stating plainly rather than letting "before PR-059-A existed" imply
otherwise**: `git diff --stat 822265f..HEAD -- project_lock.rs project_lock/
bin/project_process_probe.rs app.rs` is **empty**. Every file in the path under test is unchanged
since the two failures. **Nothing was superseded, and nothing was fixed sideways — this is a
genuine unreproducible, not a defect that quietly went away.** A future reader who hits a
recurrence should know that, not wonder what regressed.

**The `connect()`-queues argument above also answers review 527's own open question directly**:
whether the test synchronises on something that makes its strong `KNOCKED` assertion true, or
asserts more than RFC-058 ever claimed. It is the former — `connect()` to an already-`listen()`ing
socket does not depend on the best-effort, may-do-nothing-visible half of D9 at all (that half
governs whether the *holder* ever calls `accept()` and reports `ATTENTION_RECEIVED`, a separate
assertion this test also makes and which the two historical failures did not touch). The `KNOCKED`
assertion is not over-asserting; the failure, whatever it was, is something else.

**Accept.** Same shape as row 1 (`bind_recovers_from_a_stale_socket_file`): sustained attention
from two independent investigators across two machines found no actionable cause, against code
that has not changed since the only two failures on record. Re-opens if it recurs.

### Fix — `real_output_wraps_at_the_new_column_count_not_the_old_one`

Disclosed above (PR-060-C gate), diagnosed there as category A — the loop's own break condition
(`longest_run_in_any_row('Q') <= 20`) is weaker than the assertion it leads into (`== 20`), so a
transient render of the second marker line (partially landed, read as a shorter run — 18 in the
one real recurrence) satisfies the wait and lets the assertion run against a grid that has not
actually finished settling.

**Fixed**: the loop's own break condition now requires `== 20` — the identical value the assertion
checks — so the wait and the assertion can no longer disagree about what "done" means. **Ablation
was attempted and, as with this family's three prior members (the 2026-10-09 disposition pass's
own "Fix — one shared defect behind four tests" section), did not reproduce the failure under
synthetic load either before or after the change** (16 `yes` spinners, 15 runs each). The same
reasoning that pass already used applies here without modification: the new condition is strictly
*stronger* than the old one (`== 20` implies `<= 20`, never the reverse), so the fixed wait can
only wait at least as long as the old one for the identical final correctness property — there is
no condition under which it returns earlier. A wait that only ever waits at least as long cannot
be the cause of a new failure; it can only remove the old one. Verified directly: 15 of 15 clean
under the same synthetic load this document's own precedent used to justify accepting reasoning
over a forced reproduction.

### Gate

`cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`: clean.
Three consecutive full-workspace runs, fresh short `/dev/shm` `TMPDIR` each — recorded in
`rfcs/handoffs/029-ci-and-distribution/qa-evidence.md`'s own PR-029-A section, not repeated here.

**Live rows remaining after this pass: zero.** Every row this register has ever opened now carries
exactly one verdict — fixed (with its fix verified, and ablated where the family's own precedent
showed ablation could reproduce anything at all), quarantined with a reason, or accepted with a
reason that is not scheduling. RFC-029's own D1 — the prerequisite PR-029-B's blocking job depends
on — is satisfied.

**Corrected below, 2026-10-14: this is no longer true for one row.** The Accept two sections above
recurred, and is re-verdicted to Quarantine. Nothing above this note is rewritten, per this
register's own rule against deleting a row's history — read the row below for the current state.

## Re-opened, 2026-10-14 — RFC-029 candidate-cut gate: `a_blocked_second_process_names_the_real_holder_and_its_knock_is_received`, 3 of 3 failed

**The Accept above says "Re-opens if it recurs." It recurred — 3 of 3**, on three fresh
full-workspace runs gating the `0.37.0` candidate cut, disclosed rather than re-run to green.

**What was added to the picture, not just the recurrence itself:**

| condition | result |
| --- | --- |
| full-workspace runs, real contention (load 3.63/5.61/10.33; a CPU-pinned `qemu-system-riscv64`; six other sessions on this shared desktop) | **3 of 3 failed** |
| the same test, run alone (`-- --exact`), same machine, same moment | passed |
| full-workspace runs, moderate load (~1.1) | 3 of 3 green |
| the same test alone, under **96 `yes` spinners on 32 cores** (load 14.7) | 10 of 10 green |

**Synthetic CPU load does not reproduce it — now established twice**, by this pass's own 96
spinners and by review 527's original 16. So the trigger is not CPU contention as such, which the
Accept's own investigation had already suggested by ruling out a bind-after-announce race; what is
new here is that *real* machine contention (whatever its actual shape — six concurrent sessions,
not a synthetic spinner load) produces a result synthetic load of either size does not.

**The shape is the finding, not the rate.** Across every measurement on record — review 527's own
8 consecutive failures, then 40-plus clean runs since, now this pass's 3 consecutive failures — this
is not well modeled as a per-run probability. It reads as **bimodal**: under some machine state it
fails deterministically for the whole session, and otherwise it does not fail at all. A test with a
small constant failure rate and a test that is reliably red for an entire sitting look identical to
whoever reads one CI run, but they are different things to act on, and only the second one is
indistinguishable from a real regression to that reader.

### Quarantine — supersedes the Accept above

**D1 is RFC-029's own premise: a gate is trustworthy only once every live row has a verdict that
holds up under blocking use**, not under the looser standard of a human occasionally re-running a
local gate by hand. Accept was written and defensible against the latter. It does not survive the
former: `test-flake-disposition.md`'s own quarantine criterion is "the test does not belong in a
correctness gate," and a test that can run red for an entire session is exactly that gate's failure
mode from the outside — indistinguishable from the thing D1 exists to make trustworthy again.

**Moved out of the three-run gate.** `#[ignore]`d in
`crates/tekstide-core/src/app/tests.rs`, with the reason recorded in the attribute itself, matching
the convention this register's own category-C quarantines (`terminal_poll_handler_cost_under_a_
real_wake_driven_flood_headless_benchmark` and its sibling) already use. Still runs with
`-- --ignored`; its coverage of RFC-058 D10 (the real knock, over a real socket, between two real
processes) is not deleted, only taken out of the blocking set.

**No cause is claimed.** This disposition is about where the test runs, not why it sometimes fails
— the Accept's own investigation (the `connect()`-queues argument, ruling out a bind-after-announce
race) stands unchanged; nothing here contradicts it or claims to have found what actually happened
under real contention.

### Gate

`cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`: clean.
`cargo test -p tekstide-core --lib` with the attribute in place: the test is skipped by default and
passes under `-- --ignored` (1 of 1). No other test's behavior changed.

### Correction, same day — "real contention" was the wrong variable too

**The reviewer did not take the row above on trust, and found it names the wrong cause.** Four
distinct reproduction attempts now on record, two of them new:

| condition | runs | result |
| --- | --- | --- |
| 16 synthetic spinners (review 527) | 15 | green |
| 96 synthetic spinners, 32 cores, load 14.7 (this row, above) | 10 | green |
| isolated, real load 18.39 — real concurrent builds and other sessions, no synthetic load | 8 | green |
| **in-suite, `#[ignore]` ablated away in a throwaway `git worktree`, real load 15.02/11.40/8.84** | **3** | **green — passed all three, full workspace** |

The last row is the one that matters: the reviewer removed the attribute this row just added, in a
disposable worktree, and ran the full suite three times across the middle of the load range my own
three failures sat in (3.63–10.33). **It passed 3 of 3 under the condition this row names as the
cause.** Contention — real or synthetic — is therefore **not sufficient on its own**, and remains
unreproduced by every attempt on record; nor does suite-context alone reproduce it, the reviewer's
own next hypothesis, killed by that same ablation. Neither is shown irrelevant — only that neither
alone is the trigger.

**The trigger is unidentified, not "real machine contention."** This row's own framing above is
wrong and is left in place rather than rewritten, per this register's standing rule — read it as
superseded by this section, not as the current account. A future reader checking the load and
finding it low must not conclude the test is fine: eighteen isolated runs and three in-suite runs
with the attribute ablated away all passed, at loads spanning the entire range this register has on
record. **That shows load is not sufficient, and so far unreproduced — not that it is ruled out.**
The three failures on record all occurred under load; what the ablation establishes is that load
alone does not reproduce them, not that load is irrelevant. Whether load is a necessary condition
remains untested either way.

**This strengthens the quarantine rather than weakening it.** A test that failed 8 consecutive times
in one session and 3 consecutive in another, with no identified trigger after four attempts, is
exactly what must not sit in a blocking gate — the verdict stands; only the stated reason changes.

**One more thing the reason string got wrong, now fixed alongside it**: "run with `-- --ignored` for
its own number" implied that number describes the property that broke. It does not — eighteen
isolated runs have never once failed, which is the one condition on record under which this test has
never been seen to fail at all. The `#[ignore]` attribute's text is corrected to say so, so a clean
`-- --ignored` run is not misread as the row being closed.

## Cost tally, 2026-10-14 — review 554: row 1 again, and its "no actionable fix" is no longer true

**Row 1** (`approval::tests::channel::bind_recovers_from_a_stale_socket_file`, verdict **Accept**)
failed run 2 of the reviewer's own three-run gate on the `0.37.0` candidate at `9037aee`, at load
5.03, with 0 fixture entries left. Runs 1 and 3 were clean, and a fresh three-run gate on the same
commit was **3 of 3 green** (loads 0.93 / 2.81 / 2.83) — so the candidate's gate is satisfied, and
this is the fourth re-run spent on this row since review 497 started counting.

**The panic, in full:**

```text
panicked at crates/tekstide-core/src/approval/tests/channel.rs:170:10:
second bind must clear the stale file and succeed: ApprovalChannelError { reason: Io, source: None }
```

### What `source: None` now narrows this to — and why that contradicts the Accept

The Accept above reads: *"never isolated to a more specific cause despite sustained attention … the
shape offers no actionable fix."* **`source: None` is a specific cause, or rather it excludes
almost everything else.** `clear_stale_socket` (`approval/channel.rs`) has exactly three failure
arms, and response 231 already fixed the third one to preserve its `io::Error` — with a comment
naming *this test's own flake panic* as the reason for that fix:

| arm | error | can produce `source: None`? |
| --- | --- | --- |
| the path exists and is **not a socket** | `new(Io)` | **yes** |
| `connect()` returns **`Ok`** — something is really listening | `new(Io)` | **yes** |
| any other `connect()` error (`EPERM`, `EMFILE`, …) | `io(error)`, response 231 | no — carries errno |

Every other `Io` in `bind()`'s chain goes through the source-preserving `::io` as well. **So this
occurrence came from one of the two arms response 231 left indistinguishable from each other**, and
the fix that was made specifically so a future occurrence of this flake would carry evidence
produced an occurrence carrying none.

**Three mundane explanations were checked and ruled out** rather than assumed:

- *Two tests colliding on one socket path.* No: `rand_seed()` is a process-wide monotonic
  `AtomicU64` counter, and `temp_state_root` already includes the pid, so every test's directory and
  socket path are unique.
- *An errno-bearing failure whose source was dropped.* No: that is the arm response 231 fixed, and
  it would print `source: Some(..)`.
- *`/proc/self/fd/<n>` resolving into another thread's directory after fd reuse.* No: `bind()` holds
  `dir_fd` as an `OwnedFd` across the whole `clear_stale_socket` call, so that fd number cannot be
  reused while the magic path is in use.

What is left is two conditions that should both be impossible in this test — a staged socket file
that is not a socket, and a dropped raw listener that still accepts a connection — and a panic that
cannot say which one happened.

### The actionable step the Accept said did not exist

**Give those two arms their own `ApprovalChannelErrorReason` variants.** `SocketPathTooLong` and
`ProcMagicPathUnavailable` are already in that enum for exactly this reason, both distinguished from
a bare `Io` on the argument that an identifiable condition must not be indistinguishable from any
other bind failure — and both are in this same function's own call path. The two arms here are the
remaining exception.

This is **core-only and needs no user-facing string**: the test's panic prints the error's `Debug`,
so distinct variants alone make the next occurrence self-diagnosing. Whether either condition also
deserves its own refusal symbol in `agent_run_launch_refusal_symbol` is a separate question for
whoever takes it — today both fall into the `Runtime(_) => "error"` catch-all, so a user who hits
either sees the generic *"Couldn't start an agent run."*, which is the same shape RFC-060 D4 fixed
for `SocketPathTooLong`.

**Not done here, and not a `0.37.0` blocker**: the flake predates this release, nothing in the
release touches that code, and the measured rate has not moved. Recorded so the next occurrence is
evidence rather than one more tally mark, and so the Accept is re-decided against what is now known
rather than left standing on a premise this entry contradicts.

## New row, 2026-10-14 — gating the `--licenses`/NOTICE fix: two `reference_adapter` tests, 1 failure each, not since

Disclosed rather than silently redone. Gating the NOTICE-embedding fix (`main.rs`, `release.yml`,
two new invariants; no change anywhere near `approval::tests`), one full-workspace run at load
~21.9 (this shared machine, heavily contended at the time — `uptime` read `21.94, 10.08, 7.84`)
failed two tests together: `approval::tests::reference_adapter::deciding_a_proposal_whose_real_
adapter_process_has_already_exited_is_undeliverable` and `approval::tests::reference_adapter::
a_real_adapter_process_refuses_to_run_without_a_token`. Both spawn a real `reference_adapter`
child process.

**Not reproduced since.** Both, isolated immediately after alongside their five siblings in
`reference_adapter::tests`: 7 of 7 passed. Three further full-workspace redos, same commit: 2 of 3
clean (the third hit row 1 above, `bind_recovers_from_a_stale_socket_file`, already an open Accept
— not these two). No cause investigated beyond confirming they are not a regression from the
commit being gated: neither test nor anything it calls was touched by this change, and the isolated
pass rules out a logic defect this specific run introduced. **Accept, carried as load noise** on a
machine shown contended at the time, consistent with this register's existing pattern for
real-process-spawning tests under genuine (not synthetic) load -- re-opens if either recurs with
enough frequency to investigate.

**Review 556's own correction, worth carrying forward rather than filing this as noise-shaped and
leaving it there**: load explains *a* failure, but these two failed together, in the same run, and
both spawn a real `reference_adapter` child process -- that correlation is not noise-shaped, it
points at a shared mechanism (process-spawn limits, the shared `RealProcessLimiter`, fd or PID
pressure), the same way the shared-audit-store cause this register already resolved once looked
"exactly this shape before isolation." A future occurrence should start from that correlation, not
from re-checking `uptime`.

## New row, 2026-10-14 — the `0.37.0` release gate: `linux_runtime_terminates_session_leader_with_sighup`, 1 in 6

**A new disclosure, not previously in this register.** Found by the reviewer's own release gate for
`0.37.0`, run in a **fresh clone** (see `release-checklist.md`'s own new note on why the gate ran
there), at commit `96cdc94`, load 16.25:

```text
panicked at crates/tekstide-core/src/runtime/terminal/tests.rs:365:5:
assertion `left == right` failed
  left:  Some(Terminated { ..., outcome: Exited { exit_status: 1 } })
  right: Some(Terminated { ..., outcome: TerminatedBySignal { signal: Sighup } })
```

**The shape**: the test asserts `request_terminate` reports the session leader as *killed by
SIGHUP*. It reported a *normal exit with status 1* instead. The product did terminate the leader
either way — what differed is which of the two ways `waitpid` saw it end, which is a race between
the signal arriving and the shell exiting of its own accord under load.

**1 failure in 6 runs** at the same commit: run 3 of the first clone gate failed; the three-run gate
re-run immediately after was **3 of 3 green at loads 27.11 / 28.53 / 26.94** — every one of them
*higher* than the 16.25 the failure occurred at, which is the second time today that a higher load
has failed to reproduce a contention-correlated failure. That failing run also left **1 fixture
entry**, consistent with this register's established pattern that a failing run leaks one; the three
green runs left 0.

**Verdict: Accept, as a first occurrence, with the family named.** No investigation beyond
establishing it is not a regression from anything in `0.37.0`: the release's own diff touches
`main.rs`, `release.yml`, two invariants and documentation — nothing in `runtime::terminal` or
anything it calls. Re-opens if it recurs.

### The family is now worth more than any of its rows

**Three distinct real-process tests failed today, each under genuine multi-agent contention on this
shared desktop, and none of them under synthetic load**: the knock test (the dev team's gate, 3 of
3, quarantined), the `reference_adapter` pair (the `--licenses` gate, failing *together* in one
run), and this one. Against that, every synthetic reproduction attempt on record has failed — 16
spinners at review 527, 96 spinners on 32 cores at review 552, and the in-suite ablation at review
553 that passed 3 of 3 at the load its row blamed.

What distinguishes the real condition from the synthetic one is **not CPU load** — the numbers above
rule that out directly, with failures at 16 and clean runs at 28. The untested variable is what
*other* processes on this machine are doing to the resources these tests actually contend for:
process-spawn slots, PTY devices, fds, PID pressure, scheduler latency on a signal delivery. Six
concurrent agent sessions building and testing different projects is a different load *shape* from
96 spinning CPUs, not merely a different magnitude.

**That is the one hypothesis this register has never tested**, and it is cheaper to test than another
spinner run: measure what the machine's `/dev/pts` occupancy, fd count and fork rate are doing during
a failing run, rather than its load average. Recorded here as the next thing to try for any member of
this family, in place of a fourth synthetic-load attempt that the first three predict will be green.

## Row 1 re-verdicted, 2026-10-14 — the diagnostic gap review 554 found is closed

**Row 1** (`approval::tests::channel::bind_recovers_from_a_stale_socket_file`, verdict **Accept**)
had its premise falsified at review 554: *"never isolated to a more specific cause … the shape
offers no actionable fix"* stopped being true the moment `source: None` narrowed the panic to one
of two indistinguishable arms in `clear_stale_socket`. That review named the actionable step —
distinct `ApprovalChannelErrorReason` variants for the two arms — and left it for this slice.

**Done**: `BindTargetNotASocket` (the bind path exists and is not a socket) and
`BindTargetAlreadyListening` (`connect()` returned `Ok` — something is genuinely listening) added
to `ApprovalChannelErrorReason`, replacing the bare `Io` both arms of `clear_stale_socket`
previously returned. Core-only, no user-facing string, exactly as review 554 scoped it — whether
either arm also deserves its own refusal symbol in `agent_run_launch_refusal_symbol` is left as a
separate, later question; today both still fall into that match's own `Runtime(_) => "error"`
catch-all, confirmed by reading the match itself rather than assumed, so adding the variants needed
no change there.

**Proven by two deterministic tests, not by waiting for the race to recur.** The existing
`stale_socket_clearing_refuses_a_non_socket_file` gained the `BindTargetNotASocket` assertion (it
already forced that arm, just never checked which reason it produced); a new
`a_live_listener_at_the_bind_path_is_refused_as_already_listening` forces the second arm by keeping
a raw listener alive through the second bind attempt, instead of the original flaky test's
drop-then-rebind race. **Ablated both**: reverted each new variant back to the bare `Io` both
replaced, confirmed both tests fail naming the exact mismatch (`left: Io, right:
BindTarget{NotASocket,AlreadyListening}`), restored, confirmed green again.

**Verdict: Accept stands, now instrumented rather than unactionable.** This does not fix the
underlying race — what makes the staged "stale" socket sometimes still look like a live listener,
or sometimes fail the socket-type check, immediately after its raw listener was dropped, remains
unexplained, and no cause is claimed here. What changes is that the *next* occurrence of this flake
will panic naming one of these two reasons instead of a bare `Io` with no source — turning a dead
end into a lead, which is the property review 554 found missing and asked this slice to restore.

### Gate

`cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -D warnings`: clean.
`cargo test -p tekstide-core --lib approval::tests::channel::`: 24/24.

**Required correction, review 570: the first draft of this gate line said "0 failed … did not
recur in any of the three," which was false and never re-checked against what those three runs
actually printed.** Three full-workspace runs **in this working tree** each failed exactly one
test, every time: `real_repository_filesystem_scan_cost_headless_benchmark`. Nothing else failed in
any of the three runs; 0 fixture entries left each time, approval-channel tests included.

**Second correction, review 571: `.git-exclude/` itself was the wrong set to blame.** The first
correction above named `.git-exclude/`'s own raw entry count (4,373) as what exceeds the 4,096 cap.
It does not — the scanner excludes `target`/`node_modules`/`.git` by name at any depth, and
`.git-exclude/`'s own scanner-visible share (after the same exclusion) is **~2,908, well under the
cap on its own**; most of its raw count sits inside two stray `target/` directories
(`.git-exclude/tmp/audit-open-probe/target`, `.git-exclude/tmp/pubcheck/target`) the scanner never
counts at all. **What is actually over the cap is the whole repository tree, and only just**: 4,067
scanner-visible entries against the 4,096 limit, roughly **1% over**, confirmed by running the test
directly (`excluded_status: Partial { limit: 4096 }` against the required `Complete`). That margin
means the right prediction is not "a stable, structural failure" but **"this comes and goes with a
few dozen files"** — a handful of review letters pushes the tree over; cleaning up unrelated scratch
files pulls it back under. A future reader measuring a tree that happens to pass is not evidence
the cap stopped being a real concern; the margin itself is why `release-checklist.md`'s own fix
(measure the repository's *tracked* content, not the working directory) matters even for a fresh
clone eventually, not only for this one. Gating this slice in a fresh clone, per that section's own
remedy, would show 0 failures today — not attempted here, since the working-tree result above is
the one that needed correcting, not replacing.

## Recurrence, 2026-10-14 — `linux_runtime_terminates_session_leader_with_sighup`, 2nd occurrence, and the first with a *different* outcome value

**Its own row said "re-opens if it recurs." It recurred, in the reviewer's own verification run for
review 575**, a single full-workspace run in the working tree at `df6a405`
(`TMPDIR=/dev/shm/tk575`, `--workspace --all-targets --all-features --no-fail-fast`):

```text
panicked at crates/tekstide-core/src/runtime/terminal/tests.rs:365:5:
assertion `left == right` failed
  left:  Some(Terminated { ..., outcome: Exited { exit_status: 0 } })
 right: Some(Terminated { ..., outcome: TerminatedBySignal { signal: Sighup } })
```

`1140 passed; 1 failed; 4 ignored` — this test and nothing else.

**What is new, and it is the first real discriminator this row has had**: the first occurrence
showed `Exited { exit_status: 1 }`; this one shows `Exited { exit_status: 0 }`. The shell did not
merely lose a race against `SIGHUP` in the same way twice — in one case it ended with a failure
status, in the other it exited **cleanly**. A clean exit is much harder to explain as "the signal
arrived a moment late and `waitpid` saw the other ending first": `exit_status: 0` is what a shell
reports when it reached end-of-input and left of its own accord, which points at the PTY master
side being closed (or the shell seeing EOF) before the signal was ever delivered, not at signal
timing alone. Two occurrences, two different exit statuses, is the shape that argues the row's own
"race between the signal arriving and the shell exiting of its own accord" has **two distinct
causes** behind it rather than one.

**Load context, since this row's family note turns on load shape rather than magnitude**:
`/proc/loadavg` immediately after the run read `2.15 10.90 17.63` on 32 cores — so the run itself
sat in the 11-18 range, in the same band as the first occurrence's 16.25 and well below the 27-29
at which three consecutive runs were green. Nothing new for the shape hypothesis: it was still not
instrumented, which is this family's standing next step and remains untested. **Said plainly: a
second occurrence happened under direct observation and the `/dev/pts`/fd/fork-rate measurement
the family note asks for was not attached, so that hypothesis is no better tested than it was this
morning.**

**One fixture entry left behind, and it is this test's own**:
`/dev/shm/tk575/tekstide-terminate-sighup-1435340-1791988447183316779`, an empty directory named
for the fixture the failing test creates. Consistent with this register's established
one-leak-per-failing-run pattern, and worth stating explicitly so a future reader does not read
the non-zero fixture count as an independent leak: when this row fires, the `0 fixture entries`
gate assertion fails with it, for this reason.

**Rate, updated: 2 failures in 7 recorded runs** at two different commits (`96cdc94`, `df6a405`),
all in the 11-18 load band, none reproduced under synthetic load.

**Verdict: Accept stands, re-opened as predicted, and promoted to the family's primary subject.**
No cause claimed. What changed is that this row now has two observations that differ in a way the
single-cause explanation does not cover, which makes it the cheapest member of the family to
investigate next: the next occurrence should capture the *child's* own exit path (whether the PTY
master was closed before the signal was sent) rather than only the load average. That is a
narrower, more answerable question than the family note's own `/dev/pts` measurement, and it does
not need the failure to be reproducible on demand — only for the next run that fails to carry the
instrumentation.

## Recurrence, 2026-10-15 — row 1, the first real occurrence since instrumentation, and it names an arm

**Row 1** (`approval::tests::channel::bind_recovers_from_a_stale_socket_file`) fired again, in my
own gate for review 575's two required edits, the third of three full-workspace runs
(`cargo test --workspace --no-fail-fast`) in this working tree at the new follow-up commit:

```text
thread 'approval::tests::channel::bind_recovers_from_a_stale_socket_file' panicked at
crates/tekstide-core/src/approval/tests/channel.rs:170:10:
second bind must clear the stale file and succeed: ApprovalChannelError { reason:
BindTargetAlreadyListening, source: None }
```

`1140 passed; 1 failed; 4 ignored` — this test and nothing else. Load at the time: `2.23 1.49 1.86`
on this machine, far below every load figure recorded for the SIGHUP-race family above — this row's
own race is not sharing that family's load sensitivity, at least not on this one occurrence.

**This is the first time the instrumentation added for the row-1 re-verdict above has actually
fired**, and it answers the question that re-verdict left open: the arm is
**`BindTargetAlreadyListening`** — `clear_stale_socket`'s connect probe against the staged bind path
returned `Ok`, i.e. something looked like a live listener, immediately after the raw listener that
was staged there had already been dropped. Not `BindTargetNotASocket`. That rules out one of the
two previously-indistinguishable arms outright, for this occurrence, and narrows the open question
from "which of two arms" to "why does a dropped `UnixListener`'s socket still answer `connect()`" —
a kernel-timing question (socket backlog/`SO_REUSEADDR`-shaped), not a file-type question.

No fixture leak: `temp_state_root`'s `remove_when_this_test_ends` guard ran despite the panic;
checked directly (`find /tmp -maxdepth 1 -name 't*-*'`) immediately after, nothing left.

**Verdict: Accept stands.** No fix attempted or claimed here — recording the first real data point
the instrumentation was built to produce is the whole contribution of this entry. The next
occurrence should capture whether `SO_REUSEADDR` or an in-flight (not yet accepted) connection on
the old listener's backlog explains a dropped listener still answering `connect()`.

### Correction, 2026-10-15, review 576 — neither `SO_REUSEADDR` nor backlog can explain this

The closing line above sent the next investigator at two mechanisms that turn out not to apply:

- **`SO_REUSEADDR` has no meaning for an `AF_UNIX` pathname socket on Linux.** It is not consulted
  when binding a filesystem socket; rebinding a path that still exists fails with `EADDRINUSE`
  regardless, which is exactly why `clear_stale_socket` has to `unlink` before binding at all. The
  option cannot make a `connect()` succeed or fail.
- **A backlog entry cannot make a *new* `connect()` succeed.** When a listening `AF_UNIX` socket is
  closed, queued-but-unaccepted connections are reset and subsequent connects to that path get
  `ECONNREFUSED`. Backlog state affects connections already queued, not the next one.

Two other hypotheses, ruled out in review rather than guessed at, worth recording so nobody
re-treads them:

- **Path collision between concurrent tests: impossible.** `rand_seed()` is a process-wide
  `AtomicU64` counter and `temp_state_root` includes `std::process::id()`, so two tests in one
  binary cannot land on the same socket path, and two binaries cannot share a pid.
- **`bind()` probing a path it had already bound: impossible.** There is no retry loop —
  `clear_stale_socket` runs once, strictly before the single `UnixListener::bind`.

That leaves the actual question open: something answered that connect, and neither of the two
mechanisms first guessed at explains it.

## New instruments, 2026-10-15, review 576 — and the staging-side one fired live, repeatedly, in the gate that added it

Review 576 commissioned two small instruments rather than a fix: capture the peer's `SO_PEERCRED`
(pid/uid/gid) on `clear_stale_socket`'s `Ok(_)` arm, attached to `BindTargetAlreadyListening`'s
`source` without changing the refusal itself; and, in `bind_recovers_from_a_stale_socket_file`,
assert the test's own unverified precondition — that connecting to the path right after
`drop(raw_listener)` returns `ConnectionRefused` — before the real second `bind()` call runs.

**Both landed and were ablated as specified**: the product-side instrument confirmed against
`a_live_listener_at_the_bind_path_is_refused_as_already_listening` (a deterministic, same-process
listener) — the diagnostic source names `pid=<this test process's own pid>`, proving the mechanism
correctly identifies an in-process answerer. The test-side precondition assert was ablated by
staging a listener that is deliberately *not* dropped (`std::mem::forget` in place of `drop`,
reverted immediately after, never committed) — confirmed it panics naming exactly the precondition
it is supposed to guard, then restored.

**Then, while re-running the gate on the restored, un-ablated file, the precondition assert fired
for real** — not the ablation, the committed code, run honestly:

```text
thread 'approval::tests::channel::bind_recovers_from_a_stale_socket_file' panicked at
crates/tekstide-core/src/approval/tests/channel.rs:176:18:
precondition failed: connecting to the path left by a dropped UnixListener should be refused, got
Ok(UnixStream { fd: FileDesc(OwnedFd { fd: 20 }), local: (unnamed), peer: "/tmp/t384545-3/approval/
agent-run-00000000-0000-0000-0000-000000000006.sock" (pathname) }) -- the staging itself, not
clear_stale_socket, is where this occurrence's phenomenon lives
```

**This answers review 576's own framing directly**: *"If it ever fires, the phenomenon lives in the
staging — a dropped `UnixListener` whose path still answers — and `clear_stale_socket` is merely the
messenger, which is a different investigation from the one the row currently describes."* It fired.
The peer in every capture below is a real, successfully-connected `UnixStream` at exactly this
test's own socket path, confirmed by the `peer:` field each time — not a different test's path, not
a stale directory collision.

**Measured rate, same afternoon, same machine (32 logical CPUs, `cargo test`'s default thread
count)**:

| Run shape | Failures | Total runs |
|---|---|---|
| `bind_recovers_from_a_stale_socket_file` alone (`--exact`, necessarily single-threaded) | 0 | 30 |
| Full `approval::tests::channel::` module (24–32 tests concurrently) | 6 | 31 |

Six occurrences, all with the same shape (`Ok(UnixStream { .. })` where `ConnectionRefused` was
expected), captured across two batches:

```text
run — pid     — fd  — agent_run_id suffix
   1 — 384545 — 20  — ...006   (first, found re-running the gate after `cargo fmt`)
   2 — 387155 — (location captured, message not — grep pattern missed the detail line)
   3 — 406585 —  5  — ...008
   4 — 412064 — 21  — ...008
   5 — 428632 —  7  — ...00b
   6 — 428811 — 13  — ...005
```

**Zero reproductions in 30 single-test runs, six in 31 concurrent-module runs — roughly 19%, and it
took minutes, not months.** This is the opposite experience from every other row in this document:
this one is cheap to reproduce on demand, which makes it the easiest flake in this entire register
to actually root-cause, if someone attaches the right instrumentation next. The correlation itself
is the finding — not a claimed mechanism. A plausible shape (Linux's `AF_UNIX` socket teardown on
`close()` is not required to be instantaneously visible to a concurrent `connect()` from another
thread in the same process, under heavy concurrent socket churn from sibling test threads) is
offered here as a hypothesis worth testing, explicitly **not** as a conclusion — nothing above rules
out an application-level explanation either, and none was tested.

No fixture leak in any of the runs that failed (same drop-guard mechanism as every other row above;
checked after each batch).

**Verdict: Accept stands, and row 1 is promoted ahead of the SIGHUP family as the cheapest flake in
this register to actually solve.** What the next investigator gets for free that no prior row in
this document has had: a ~1-in-5 reproduction rate, on demand, in under a minute
(`for i in $(seq 1 20); do cargo test -p tekstide-core --lib approval::tests::channel:: -- --test-threads=24; done`
— no synthetic load generation needed, unlike every attempt at the SIGHUP family above). The
product-side instrument (peer pid/uid/gid on the `Ok(_)` arm) has not yet fired on a real
occurrence — only on the deterministic same-process test — so whether a *real* stale-recovery path
ever shows a peer pid other than its own test process remains the open half of the question.

## Row 1 solved, 2026-10-15 — review 577's three-part slice: mechanism confirmed, staging fixed, a security property added

Review 577 named the mechanism (a sibling `Command::spawn` in this same test binary forks; the
child briefly holds a duplicate of whatever fd this process's own `UnixListener::bind` just
created, until the child reaches `exec`, where `CLOEXEC` closes it) and commissioned three ordered
parts. All three done, in order.

### Part 1 — confirm the window, name the holder

Instrumented `bind_recovers_from_a_stale_socket_file`'s precondition check so that when it finds
the path still answering, it measures how long the path keeps answering and attempts to identify
the holder via `/proc/net/unix` → inode → `/proc/*/fd` scan → `/proc/<pid>/comm`.

**A real measurement bug, caught and fixed before relying on the numbers**: the first version read
`/proc/net/unix` (and potentially scanned every process's `/proc/*/fd`) *before* starting the
timer, which is not free — doing so attributed the lookup's own latency to the window being
measured, producing readings of 7-9 **microseconds** that undersold how long the window really is.
Moving the timer to start first (the lookup still runs, now timed honestly, inside the loop)
produced the real figures: **1.9ms, 5.1ms, 5.3ms, 5.3ms** across the first four live catches that
afternoon, widening to **1.5ms-6.5ms** across eight catches total once review 578's own
verification gate ran the suite further — low single-digit milliseconds throughout, not
microseconds, and never approaching the 500ms budget below, but still squarely inside "the
hypothesis predicts a window that closes," not "never closes." The exact bound is not load-bearing
for the fix (`wait_for_path_to_stop_answering`'s own doc comment and failure message say
"single-digit milliseconds" rather than quote a specific range, deliberately, so neither drifts out
of date as more samples arrive).

**A second real finding, this one about the kernel rather than this test's own code**:
`/proc/net/unix` can list a socket still bound to its path with `Inode` printed as literal `0` —
confirmed as a genuine kernel-reported value, not a parsing bug, by checking the field alignment
against a real `/proc/net/unix` sample by hand. This happens when the socket is already mid-
teardown and has lost its inode association; no `/proc/*/fd` scan can find a holder past that
point, because no fd can reference inode `0`. The fix was not to treat this as "not found" silently
but to collect every line matching the path (not just the first) and prefer any non-`0` inode over
a `0` one, since both can appear for the same path while one is mid-teardown and a genuine live
listener also exists. Verified against a deterministic same-process ablation (a leaked, never-
dropped listener): before the fix, 1 of 2 ablation runs reported `inode=0, no holder found` for a
listener that was certainly still open and certainly held by this exact process; after the fix,
5 of 5 ablation runs correctly reported `pid=<this process> comm=tekstide_core-e`.

Final honest holder results on the four *real* (non-ablated) catches: two reported `inode=0`
(genuinely too transient for even the fixed lookup to catch a live fd, consistent with a window
this short), one reported an inode number but still no `/proc/*/fd` holder (the fd closed between
the `/proc/net/unix` read and the `/proc/*/fd` scan — the scan itself, iterating every process on
the system, is not fast enough for a sub-6ms window), and none positively named the forked child's
pid. **The mechanism is confirmed by the timing (consistently low-single-digit milliseconds,
exactly the shape a fork/exec window predicts) and by the deterministic ablation proving the lookup
code itself works — not by catching the actual child in the act, which this approach is
structurally too slow to do.**

### Part 2 — fix the staging, not the product

Per review 577's explicit instruction, `clear_stale_socket` was not touched. The test's
precondition (`wait_for_path_to_stop_answering`) now accepts the measured window explicitly: checks
once, cheaply, with no `/proc` work on the common path; only if that first check finds the path
still answering does it poll (with the holder-lookup attempt riding along) for up to 500ms before
failing. **Verified this actually removes the flake**: 60 consecutive runs of the full
`approval::tests::channel::` module, 0 failures (previously ~19% per the measured rate above) — and
separately, the ablation above proves a genuinely-never-closing listener still fails loudly, so the
tolerance is bounded, not a blanket pass.

### Part 3 — the security property this investigation earned

Added `the_approval_listener_is_close_on_exec`: binds a real `ApprovalChannelEndpoint`, reads
`fcntl(fd, F_GETFD)` directly against the kernel, asserts `FD_CLOEXEC` is set. This is independent
of parts 1-2 and was true before this slice (std sets it), but nothing had verified it for this
codebase's actual bind path until now — and the property is exactly what keeps the mechanism found
in part 1 from being a real vulnerability: a spawned AI CLI agent process inheriting the approval
channel's listening socket past its own `exec` could accept connections on the channel meant only
for the real adapter, without needing to connect or know the token at all. Ablated (inverted the
assertion, confirmed it fails naming the real risk, reverted).

### Gate

`cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean.
`approval::tests::channel::`: 25/25 (one more test than before — the new `close-on-exec` check).
`rfc_docs_invariants`: 23/23. Three full-workspace runs: 0 failed each (1142 passed in
`tekstide-core`'s own suite, one more than the prior gate's 1141).

### Verdict: row 1 closed as a flake, open as a documented, accepted, bounded race

This is the first row in this entire document to go from "recurring, unexplained" to "mechanism
confirmed, staging fixed, verified not to recur across 60 runs" in a single slice. What remains
genuinely open, stated plainly rather than implied fixed: the holder was never positively named on
a live occurrence, only inferred from timing and a deterministic stand-in.

**Production reachability, review 578's own sharpening**: the race needs two conditions to
coexist, not one -- a stale socket *file* that outlives its own listener, **and** a sibling process
holding a duplicate of that listener's fd at the moment something else connects to the path. In
production, `ApprovalChannelEndpoint::drop` removes the socket file as part of the endpoint's own
teardown; the only way a file survives past that is an *ungraceful* exit, which takes the whole
process down -- and every forked child holding a duplicate of its fds goes with it. The two
conditions are not independent: the one way to get a surviving stale file (the process dies) is
also the one way to guarantee no sibling fork is still around to answer for it. This is a stated
structural reason the real launch path does not share this test's timing, not an unexamined
assumption -- still not investigated further, because nothing above changes that conclusion.

## A real `CLOEXEC` window found while chasing the SIGHUP row -- not its cause, review 579's required correction

Review 578 handed the SIGHUP row the method that just closed row 1 -- triangulate first (free),
then instrument the failing path -- and named a specific hypothesis: a sibling fork holding a
duplicate of the **PTY master** would explain both observations (`exit_status: 1`, then
`exit_status: 0` -- the session leader ending some way other than the signal this test expects).
**That hypothesis is wrong, and review 579 corrected it before this section first went out: a real,
independent `CLOEXEC` defect was found along the way (kept below, in full), but it is not this
row's mechanism, and an inherited master would actually mask the row's real cause, not produce it.**
The row's real mechanism and its fix are in the next section; what follows here is the experiment
that found the (separately real) defect.

### Triangulation: did not reproduce locally, and that is itself informative

Unlike row 1 (which reproduced at ~19% within the first few dozen runs), the SIGHUP row did not
fire once across 70 local runs in three shapes: the test alone (30 runs, `--exact`, necessarily
single-threaded), the full `runtime::terminal::tests::` module alone (30 runs, ~23 tests, most of
which open a real PTY), and the full `tekstide-core` lib suite (10 runs, 1142 tests). This is
consistent with, not evidence against, the hypothesis: this row has only ever fired twice in this
project's entire history, both during an actual release-candidate gate (a different load shape --
`cargo build` and `cargo test` running together, cold caches, a genuinely different machine state
-- than a warm, already-compiled, isolated loop on an otherwise idle box). A rate this low does not
triangulate the cheap way row 1 did; the mechanism needed a direct, synthetic test instead.

### A direct experiment, run twice -- the first run was unsafe and is why this section exists at all

**First attempt (not committed, caused real harm): a background thread spawned `sleep` child
processes in an unbounded, unthrottled loop while the main thread opened 3000 PTYs, each iteration
scanning *every process on the machine's* `/proc/*/fd`.** This machine is shared with other agents'
live sessions (confirmed via `ps aux` showing concurrent `cargo test` runs for unrelated projects
at the time). The spawn loop had no cap and no rate limit; if the (expensive, full-system) scan per
iteration took longer than a single `sleep` child's lifetime, new children could accumulate faster
than old ones exited, with nothing bounding the total. This froze the shared desktop's console
window -- confirmed by the user directly, not inferred. No lasting damage was found afterward (no
stray processes, no OOM-kill entries in the journal, working tree and build both verified clean),
but the experiment itself was the failure, independent of what it would have shown.

**Second attempt, hard-bounded this time**: at most 4 concurrent children (a retained-and-reaped
pool, not an unbounded `Vec`), each living 50ms, the whole experiment capped by **wall clock** (3
seconds) rather than an iteration count that could balloon on a slow machine, and the holder scan
narrowed to *only this experiment's own tracked child pids* -- never a scan of the whole system.
Verified safe before trusting any result from it: process count was 588 before, 587 after: no leak.

**A real methodology bug, caught before trusting the result, the same discipline as review 577's
own two bugs**: the first pass at the corrected experiment used `fstat()` dev/ino matching to prove
a forked child held *the same* pty instance this iteration had just opened -- and found "leaks" on
every single iteration against the same child, which was itself the tell. Checked by hand:
`stat -L /dev/ptmx` on this machine reports a fixed `dev=7 ino=186`, and **every fd ever opened
through `/dev/ptmx` reports that same static identity, regardless of which distinct pty instance it
represents** -- confirmed with a throwaway Python check opening `/dev/ptmx` twice and comparing
`fstat()` results. `TIOCGPTN` gives the real per-instance pty number, but there is no safe way to
run that ioctl against a *different* process's fd from outside it; re-opening
`/proc/<pid>/fd/<n>` for a ptmx-derived fd was also checked by hand and allocates a **new** pty
instance rather than reconnecting to the original one (ptmx's own `open()` method always allocates
afresh, regardless of the path used to reach it -- unlike most file types, for which
`/proc/<pid>/fd/<n>` is a magic symlink that reconnects to the exact same open file).

**Fixed by checking something simpler and just as conclusive**: whether a child's fd
*readlink target* is literally the text `/dev/ptmx` at all. A plain `sleep` binary has no
legitimate reason to ever hold such a descriptor, so any match proves inheritance regardless of
which specific pty instance it is.

### Result: the `CLOEXEC` window is real, confirmed deterministically in 3 seconds

**7,470 leaked-fd observations across 46,143 sampling checks, against 236 total forked children.**
Most forked children that landed in the window kept the leak for their entire lifetime (one child,
pid 1541025, held `/dev/ptmx` open at fd 3 across at least ten consecutive sampling iterations) --
not a microsecond flicker, a persistent handle for as long as that unrelated `sleep` process ran.

**Mechanism, confirmed rather than inferred**: `pty.rs`'s `OpenPty::new` calls `libc::openpty`
(which does not accept `O_CLOEXEC` -- glibc's convenience wrapper has no flag parameter for it),
then applies `FD_CLOEXEC` afterward via a separate `fcntl(F_SETFD, ...)` call once `set_nonblocking`
has also run. Any fork on *any other thread in the process* that lands between `openpty()` returning
and that `fcntl` call completing inherits the not-yet-protected fd; because `CLOEXEC` is a
per-descriptor flag copied at fork time, setting it afterward in *this* process has no effect on a
copy a sibling fork already took before that point -- and because the child typically `exec`s
immediately (as `Command::spawn` does), the inherited copy, lacking `CLOEXEC` at fork time, survives
that `exec` and persists for the rest of the child's life. This is the same defect class as row 1's
own fork/exec window (a gap between resource creation and `CLOEXEC` application, raced by a
concurrent fork), but structurally worse: row 1's window closed in low single-digit milliseconds
once the forked child reached its own `exec`; this one does not close at `exec` at all, because
`CLOEXEC` was never set on the inherited copy to begin with.

### Not the SIGHUP row's mechanism -- but a standing, narrow production concern on its own

`pty.rs`'s own comment on `set_cloexec` already names the defect class this guards against: *"every
child this process ever spawns inherited every PTY master already open at that moment, crossing
RFC-009's terminal security boundary."* That fix closes the case where a PTY is already fully open
(cloexec applied) before a *later* spawn happens. It does not close -- cannot close, with
`openpty()` plus a follow-up `fcntl` -- the case demonstrated here: a spawn on *another thread*,
anywhere in the process, racing into the brief window *while* a PTY is being opened. Tekstide opens
new terminals and spawns other subprocesses (git operations via `runtime::git`, among others)
routinely and concurrently in real use, not only in this synthetic test. A short-lived, unrelated
subprocess (a `git` helper, for instance) landing in this window would inherit a live, functional
handle to a *different* terminal's PTY master, persisting for that subprocess's own lifetime --
exactly the boundary RFC-009 states it closes, not closed in this one specific case.

**Fixed, authorized by review 579 as its own bounded change** (not an RFC -- inside RFC-009's
existing boundary, the same shape as row 1's own fix): `OpenPty::new` now calls `posix_openpt(O_RDWR
| O_NOCTTY | O_CLOEXEC)` for the master, `grantpt`/`unlockpt`/`ptsname_r` to find the slave path,
then `open(slave_name, O_RDWR | O_NOCTTY | O_CLOEXEC)` for the slave -- both flags requested
atomically at their respective `open()` calls, the same reason `std::os::unix::net::
UnixListener::bind` was never susceptible to row 1's own mechanism (`SOCK_CLOEXEC` at its own
`socket()` call). `set_cloexec` is kept, renamed `assert_cloexec`, as a **postcondition check** --
reads the flag back and errors loudly if it is somehow unset, so a future refactor that drops
`O_CLOEXEC` from either `open()` call is caught here rather than silently reopening this window.
`ptsname_r`, not the non-reentrant `ptsname` (which writes into a single process-wide static buffer
with no thread safety at all -- exactly the kind of race concurrent terminal creation, the thing
that surfaced this defect, would hit directly).

**`duplicate_slave` verified still works, not assumed**: `dup(2)` does not copy `FD_CLOEXEC` onto
the new descriptor (POSIX, by design), which is what lets a spawned child's stdin/stdout/stderr/
ctty copies survive its own `exec` even though the slave fd this process holds is itself
close-on-exec. The full `runtime::terminal::` module (69 tests, including every test that spawns a
real shell and reads its output) passes unchanged after the fix.

**A committed, bounded regression test**: `no_concurrently_forked_sibling_inherits_a_pty_master_fd`
-- the same shape as the experiment above, shrunk to the review's own spec (≤4 concurrent children,
a 2s wall-clock cap, a `/proc/<pid>/fd` scan over only its own tracked pids), asserting no child's
fd readlink is `/dev/ptmx`. **Ablated against the pre-fix code** (temporarily restored via `git show
HEAD:...pty.rs`, not hand-edited): failed exactly as expected -- `2866 forked sibling(s) inherited a
PTY master fd across 36272 iterations against 160 forks` -- then the fix was restored and the test
passes again, 0 leaks.

**Other `openpty` callers**: none. `grep -rn "openpty\b"` across the workspace, excluding comments,
finds `pty.rs` as the only call site this codebase has ever had; now migrated entirely. Nothing else
needed touching.

**RFC-028 D5 updated** (the draft, not a slice -- still with the owner, no implementation started):
`openpty` was scoped there as "already portable, only needs its link target confirmed." That was the
wrong property to scope it on -- atomicity of `CLOEXEC`, not mere portability, is what this defect
turned on, and macOS's own `posix_openpt` has not always honoured `O_CLOEXEC` the way Linux's
`/dev/ptmx` open does. PR-028-D now carries a requirement to verify this on the real `macos-latest`
runner with this same regression test's shape, not infer it from the call succeeding.

### Gate

The scratch experiment was never committed -- `git status`/`git diff` confirmed clean both times,
before and after, including during the ablation (restored via `git show`, never hand-edited).
`cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean.
`runtime::terminal::`: 69/69. `rfc_docs_invariants`: 23/23.

## The SIGHUP row's actual mechanism, review 579 -- found in the code, not the experiment

**Verdict: Fix -- in the test's own expectation, not product code.** `request_terminate`
(`termination.rs:86,93`) does, in this exact order:

```rust
self.session_mut(handle)?.close_master();                            // line 86
if self.signal_session_leader(handle, TerminationSignal::Sighup)? {  // line 93
```

This row's own test launches `/bin/cat`, not a shell. `cat`'s blocking read on the PTY slave can
return **EOF** the instant the master closes (a clean read-end-of-file, `cat` exits 0) or **EIO**
(the master closed mid-read, `cat` reports exit 1) -- both **before** the `SIGHUP` on the very next
line is ever sent. The two `TerminationOutcome::Exited` values this row's two occurrences showed
(`exit_status: 0`, then `exit_status: 1`) are exactly those two cases, not a timing coincidence and
not load-dependent -- which is also why no amount of synthetic load, and no amount of local
triangulation, ever reproduced it: the race is deterministic in *shape*, just rare in which side
wins, and nothing about CPU contention moves that.

**The `CLOEXEC` window above would mask this, not cause it.** If a sibling fork held a duplicate of
the master, `close_master()` would not actually hang up the line -- `cat` would see neither EOF nor
`EIO`, and the `SIGHUP` a moment later would win by default, which is the test's *original*
(currently-wrong) expectation. The CLOEXEC hypothesis predicts the opposite of the two failures
actually observed.

**The fix is the test asserting its own documented contract, not a tighter one.**
`request_terminate`'s own doc comment already states it (D3): outcomes are reported *"as `waitpid`
reports... never inferred from which signal was sent or which `TerminationOutcome` the session
leader itself produced."* The test used to assert exactly that forbidden inference -- pinning the
session leader's own exit to `TerminatedBySignal { Sighup }`. Fixed: the deterministic parts of the
contract (`TerminationSignalSent { Sighup }`, `SessionConfirmedEmpty { confirmed: true }`) stay
asserted unconditionally; the session leader's own outcome now accepts any of its three real shapes
-- `TerminatedBySignal { Sighup }`, `Exited { exit_status: 0 }` (EOF), or `Exited { exit_status: 1 }`
(EIO) -- with a comment at the test's own definition explaining why, quoting D3 directly so a future
reader does not re-tighten it back into the same violation.

**Gate**: `linux_runtime_terminates_session_leader_with_sighup` passes. No product code changed for
this row -- `request_terminate`'s own ordering is correct as documented; the test was asserting more
than the contract promises.

## New row, 2026-10-15 -- `no_concurrently_forked_sibling_inherits_a_pty_master_fd` fails in CI, not locally, and the product fix's completeness is genuinely unconfirmed

**This is a new, open flake, logged honestly as unresolved rather than as a settled disposition.**
The regression test PR-028-A's own first push brought to real CI (`ubuntu-latest`, GitHub Actions)
failed the blocking `gate` job twice, on two separate pushes, both after the `CLOEXEC` fix above
had already landed:

```text
# Run 1 (commit 67c8539, "Complete 690c2a5")
5 forked sibling(s) inherited a PTY master fd across 11824 iterations against 156 forks:
["iteration 1682: child pid=13373 fd=\"5\" is /dev/ptmx ...", "iteration 1683: child pid=13373 ...",
 "iteration 2618: child pid=13422 fd=\"4\" ...", "iteration 2619: ...", "iteration 2620: ..."]

# Run 2 (commit c6b8a87, "PR-028-A")
15 forked sibling(s) inherited a PTY master fd across 5506 iterations against 150 forks:
["iteration 668: child pid=13177 fd=\"4\" is /dev/ptmx ...", "iteration 669: ...",
 "iteration 1660: child pid=13191 ...", "iteration 2058: child pid=13199 ...", "iteration 2059: ..."]
```

**Never reproduced locally**: many dozens of runs of this exact test, on this exact machine, both
against the pre-fix and post-fix `pty.rs`, across this entire investigation -- 0 failures outside
CI, ever.

### The pid-reuse hypothesis, raised and disproven

The test's own `known_child_pids` list was never pruned and carried only bare pids (review 580's
own flagged, "not worth a commit" cosmetic note). On a 2-4 vCPU CI runner (confirmed via GitHub's
own published hardware specs for `ubuntu-latest`), scheduling is far tighter than this project's own
32-core development machine, and a kernel reusing a reaped child's pid for an unrelated, legitimately
-running process (e.g. a *different*, concurrently-executing test that also opens a real pty) could
make this test misattribute that process's own entirely legitimate `/dev/ptmx` fd as its own leak.

**Fixed and tested** (commit `719bece`): each spawned child's kernel-assigned start time
(`/proc/<pid>/stat` field 22) is now recorded at spawn and re-verified to still match before any fd
scan is trusted -- a reused pid always carries a different start time. Verified the parsing against
a real `/proc/self/stat` line by hand before trusting it (field 19 after the last `)`, matching
`proc(5)`'s own recommended parsing discipline). Re-ablated against the real pre-fix `pty.rs`:
still fails loudly and correctly (4,561 leaks across 30,704 iterations) -- the identity check does
not hide a real defect, only a reuse-shaped false positive.

**Pushed, and the CI failure recurred anyway** (commit `719bece`'s own CI run), this time *with* the
recorded start time printed in the failure and matching across all three repeated reports in that
run (`child pid=13240 (start_time=69279)`, three consecutive iterations). **This disproves the
pid-reuse theory for this occurrence**: the start time match confirms the leaked fd genuinely
belongs to the process this test itself spawned, not a different process that reused its pid. The
identity-verification fix is a real, independent correctness improvement (keep it), but it is not
what was causing these two failures.

### What remains genuinely unknown

Two possibilities, neither confirmed:

1. **The `posix_openpt`/`O_CLOEXEC` atomicity this fix relies on does not hold in whatever
   environment GitHub's `ubuntu-latest` runner actually provides.** Checked directly, not assumed,
   on this project's own development machine: a standalone C program calling
   `posix_openpt(O_RDWR | O_NOCTTY | O_CLOEXEC)` and reading the flag back via `fcntl(F_GETFD)`
   confirms it is honoured atomically here (glibc 2.44). Whether the same holds on the CI runner's
   own glibc/kernel combination has **not** been verified directly on that runner -- it is the
   single most important unverified claim in this whole investigation, and the next step is to
   verify it there, not to assume parity with this machine.
2. **Some other mechanism, not yet identified**, specific to that runner's environment (lower core
   count changing scheduling in a way that exposes a window this investigation has not found;
   something about how GitHub's runner images configure `/dev/pts` or container/VM isolation;
   something else entirely).

**Quarantined, not Fixed, not Accepted, and not silently weakened**: `#[ignore]`d with a comment
stating plainly that this is unresolved, pointing back here, and warning explicitly against reading
the ignore as confirmation the underlying question is settled. `CHANGELOG.md`'s own entry for the
`CLOEXEC` fix corrected the same way -- it no longer claims the regression test "passes," only that
it passed in local testing, with the CI-only failure and its unresolved status stated plainly.

### Resolved, review 583, same day: the CI-only failure was this test's own premise, not the product fix

**`FD_CLOEXEC` is honoured at `execve`, not at `fork`.** A forked-but-not-yet-`exec`ed child's
`/proc/<pid>/fd` still lists a properly close-on-exec fd, because nothing has reached the point
where the kernel actually acts on the flag yet. This test's own detection checked fd *presence*
alone, which cannot distinguish "leaked" from "about to vanish, exactly as the fix intends" -- only
whether the child has already `exec`ed can tell the two apart. On a 2-4 vCPU CI runner, `fork`-to-
`exec` is slow enough, relative to this test's own scan cadence, that the scan routinely lands
inside that window; on this project's own 32-core development machine it almost never did, which is
why this never reproduced locally across many dozens of runs.

**Fixed**: a new `process_comm` check (`/proc/<pid>/comm`) requires the child to already show
`sleep`'s own name, not this test binary's, before counting any fd match as a leak -- a process
still mid-fork carries its *parent's* comm, not the name of whatever it is about to become. The
pid-reuse identity-verification fix (start time) stays; it is a real, separate correctness property,
orthogonal to this one, not the thing that was wrong.

**Re-ablated with the comm check in place, against the real pre-fix `pty.rs`**: still fails loudly
-- 2,974 leaks across 26,299 iterations, every single one explicitly reported with "already exec'd
into sleep." This does two things at once: proves the new gate did not become vacuous, and
independently re-confirms the original defect really did persist for the child's *whole life*, not
only for a fork-to-exec instant -- the severity claim already in this register and in
`CHANGELOG.md` stands, now re-proven under a corrected test rather than merely restated.

**Un-quarantined** (`#[ignore]` removed) and pushed for the real runner to confirm: a green `gate`
on `ubuntu-latest` with this test live is both the verification neither of us could do locally and
the direct `O_CLOEXEC`-on-the-real-runner check this register asked for two sections up -- if the
fd is gone after `exec` there, the flag genuinely works there. `CHANGELOG.md`'s own wording is held
until that run is confirmed green, then stated once, per review 583's own instruction not to flip it
a third time before the ground has actually stopped moving.

## New row, 2026-10-16 -- `a_transcript_from_an_earlier_run_is_counted_and_purged_after_a_real_restart`, found in CI, not caused by the commit it rode in on

PR-028-D's own gate (commit `e192847`, a doc-comment-only fix on macOS-`cfg`'d code -- no behaviour
change on any platform this runs tests on) failed the blocking `gate` job:

```text
thread 'agent::tests::a_transcript_from_an_earlier_run_is_counted_and_purged_after_a_real_restart'
panicked at crates/tekstide-core/src/agent/tests.rs:916:5:
assertion `left == right` failed
  left: 0
 right: 1
```

`project.purgeable_transcript_count()` read `0` where the test expects `1`, immediately after
`project.load_transcripts_from_disk(&state_root)` -- a real shell launch (`write_input`/
`wait_for_exit` against an actual PTY), a real transcript file write, a simulated restart
(`AppState::default()` plus `restore_recent_projects`), then a real disk read-back. Checked against
this register's own standing suspects before writing it up: no existing row names this test.

**Not caused by the commit it rode in on**: that commit only reworded a comment attached to a
`#[cfg(target_os = "macos")]` `extern "C"` block, which the Linux `gate` job never even compiles --
there is no mechanism by which it could change this test's own, Linux-only behaviour. **Not
reproduced locally**: 5/5 runs of this exact test, same machine, same binary shape. Consistent with
this register's own established pattern for real-process/real-file tests landing on a CI runner
under different timing than local -- a transcript write or a disk read racing the restart sequence
in a way neither this test nor its production code has been shown to handle wrong, only shown to be
sometimes slower than the test's own sequencing assumes.

**Re-verdicted, review 591: `Accept, pending a second occurrence` was wrong -- the mechanism was
identifiable from the code at the time, not actually unknown.** The panic is at line 916; line 915
(`assert_eq!(loaded.loaded, 1)`) passed, meaning the loader found and loaded the transcript and the
very next call said nothing was purgeable. Two methods on one object, single-threaded between them,
disagreeing is not what an environment-timing flake looks like -- it is what a filter looks like:

```rust
// session.rs:2555
fn transcript_is_purgeable(transcript: &Transcript) -> bool {
    !transcript.is_tombstone()
        && !matches!(transcript.origin,
            TranscriptOrigin::FoundOnDisk { writer_held_lock_at_load: true })
}
```

fed by a real probe (`transcript/loading.rs:212,234`: `probe_locks && lock_is_held(&path)`, which is
`file.try_lock().is_err()`). **The CI run loaded the transcript and observed the writer's lock still
held, and `transcript_is_purgeable` excluded it exactly as RFC-050 D3 intends** (`session.rs:1942`:
"purge obeys the lock"). The product behaved correctly; the test's own premise did not hold --
`drop(first)` does not synchronously guarantee the earlier session's transcript writer (a capture
thread) has released its file lock, and nothing enforces that it has by the time the test loads.
`File::try_lock` is per-open-file-description (`flock`), so a still-open writer handle in the same
process is enough to trip it, and that thread's own shutdown can lag `drop` by a few schedules, more
so under a 2-vCPU CI runner's own contention than locally.

**Verdict: Fix -- in the test's own precondition**, the third instance of one pattern in this
register (row 1's staging, the PTY test's fork→exec window, now this): a test asserting a
post-condition whose precondition it never established. Fixed the same shape as row 1's own
`wait_for_path_to_stop_answering`: a bounded wait (`wait_until_transcript_lock_is_released`,
2s budget) for the lock to actually be released before loading, failing loudly naming the budget if
it never is -- not an unconditional wait, so a genuine stuck lock (a real defect) still surfaces as
a clear panic rather than hanging the suite. **Ablated**: a throwaway test holding a real lock on a
real file confirmed the wait panics at the right message once its budget elapses and does not
return early; removed after confirming, never committed.

**Recorded, not acted on**: the identical window exists in real use -- a user closing a project and
immediately reopening it could, briefly, have its transcript read as still-being-written rather than
purgeable. The product already distinguishes those two states deliberately
(`transcripts_still_being_written_count`), so this is behaviour, not a defect; the only open
question is how long the window is in practice, and nobody needs to answer that today.

## Containment's own guard is blind to departures on macOS, 2026-10-21 (reviews 625-629) -- narrower than this entry first claimed

`assert_session_is_empty` (`runtime/terminal/launch.rs`), the PR-043-A guard that makes a leaked
process **red**, asserts `session_confirmed_empty`, which is
`processes_in_session(..).is_some_and(|s| s.is_empty())`. On macOS, review 625 measured a live PTY
child that `kill(pid, 0)` can signal and `waitid` tracks, which libproc cannot see at all: absent
from a complete 138-pid `proc_listallpids` list, and `ESRCH` from both `proc_pidinfo` flavours, while
`proc_pidinfo(getpid())` succeeds. A blind-but-successful enumeration returns `Some(vec![])`, so the
predicate is **true** and the guard cannot fail there. `RunningTerminal::drop`'s `SIGKILL`
escalation, gated on the same predicate, does not run either.

**Corrected the same day, by review 628's own measurement.** This entry first said the guard "cannot
fail" on macOS and that review 608's "~42 cleared" were vacuous passes. Both were too strong. A PTY
child that is alive and *not* exiting is **fully visible** to libproc -- `proc_pidinfo` found it,
`proc_listallpids` listed it, measured side by side with a plain child. The blindness is confined to
the `P_WEXIT` window, which reviews 625-629 then explained: an exiting shell sits inside `proc_exit`
while its PTY master is open and unread, and `proc_find` -- which both `proc_pidinfo` flavours use --
refuses a process in that state.

**So the honest size of the gap:** a real survivor, the live backgrounded job RFC-043 exists to
catch, **is** visible and the guard **would** fire. What the guard cannot distinguish, during the
window `RunningTerminal::drop` runs in, is "the session is empty" from "the session holds only
processes on their way out". Unverifiable for departures; not inoperative for survivors. Whether
608's cleared failures were genuinely-empty sessions or mid-exit ones is unmeasured either way.

**Consequence for this document:** a macOS run showing no containment failure is weaker evidence than
the same run on Linux, and the way to settle it is the ablation in `release-checklist.md`'s standing
watch -- a live `trap '' HUP` survivor, guard must go red -- not an argument from either direction.
RFC-028 D5 carries the dated correction.

## Reopened on macOS, 2026-10-19 -- `the_wake_notifier_wakes_when_real_pty_output_arrives`

Row 33 said "still passes. Retired from active tracking." That was true of Linux and is **false on
macOS**, so the row is corrected rather than left standing. Found by the dev team on the real
`macos-measurement` runner at `afdf687`, and disclosed as a correction to their own RFC-028 596
triage assumption that every reader-module failure there was downstream of the containment bug.

**Not an intermittent.** It fails every run on that job, and at a different place from the
2026-09-15 race: `reader/tests.rs:115`, `left: None / right: Some(Exited { exit_status: 0 })`. It
is recorded here only because this document claimed the test was closed.

**Established by reading the code (review 608), not measured on Apple hardware:**

- `wait_for_exit` -> `wait_for_child_outcome` (`termination.rs:173-201`) is a bare
  `child.try_wait()` + 10 ms sleep loop capped at the caller's timeout. No session enumeration is
  involved, so `None` means the direct child was neither reapable nor errored for 5 s.
- The assertion above the failing one *passed*, so the write path, the shell and the reader were
  all live seconds earlier: the `printf` marker reached the slave, ran, and woke the notifier.
- `write_input` (`launch.rs:169-192`) is `write_all` + `flush` with both errors surfaced, and the
  test's `.expect` on the `exit\n` write did not fire, so those bytes were accepted in full.
- `try_wait` did not error either (its own `.expect` message is absent), so it returned `Ok(None)`
  throughout: the child exists, is unreaped, and is not a zombie.

**Falsified before it cost a run:** the reviewer's first hypothesis -- that a macOS master `read()`
after slave close returns `EIO` rather than `Ok(0)`, leaving the reader's EOF arm unfired -- cannot
be the cause. `reader.rs:562-565` ends in `Err(_) => return stop_reading(...)`, the same stop path
as EOF, and the reader does not reap the child in any case.

**Open hypothesis, with the probe named:** the child may be in `SSTOP`, not running. `try_wait`
passes no `WUNTRACED`, so a stopped child is indistinguishable from a live one and yields
`Ok(None)` forever -- exactly the signature above. A shell stopping on its way out (a tty
operation raising `SIGTTOU` during exit, where macOS job control diverges from Linux's) would
explain why `printf` worked and `exit` did not: the first needed the shell to read, the second
needed it to terminate. The existing `is_zombie` (`launch.rs:918-926`) already reads `pbi_status`
via `proc_pidinfo(PROC_PIDTBSDINFO)`, and `libc::SSTOP` exists on Apple in the same enum
(`SSTOP = 4`, `SZOMB = 5`), so one `cfg(test)` diagnostic at the timeout settles it in a single
run.

**Standing constraint on the fix:** widening the 5 s timeout is not a fix and is not accepted as
one unless a probe shows a real exit arriving late *and* how late. A stopped child never arrives.

**The named probe, implemented 2026-10-20 (review 608/615/616) -- not yet run on Apple hardware.**
`report_child_status_at_timeout` (`launch.rs`, `#[cfg(all(test, target_os = "macos"))]`, a no-op
everywhere else) wraps `is_zombie`'s own `proc_pidinfo(PROC_PIDTBSDINFO)` call and reports
`pbi_status` directly rather than testing it against one value, called from
`wait_for_child_outcome` (`termination.rs`) at the exact moment it gives up and returns `None`.
The pid is read once, before the loop, not inside the timeout branch -- review 616's own required
correction, since reading it there added a second, fallible call to a path that is otherwise
infallible on every platform but a `#[cfg(test)]` macOS build: a diagnostic must not be able to
change the result it is diagnosing. The failure message prints the real `io::Error::last_os_error()`
rather than guessing the cause, the same correction 607/608 already forced once this round.

**The verification gap closed further than believed, by the reviewer's own method (review 616).** A
dependency-free standalone crate (`libc` only, no native build step) with the function body copied
verbatim type-checks cleanly against Apple's real libc with `cargo check --target
aarch64-apple-darwin --tests` (and `x86_64-apple-darwin`) -- no cross toolchain needed, since `libc`
is pure Rust. Every *shape* risk in this FFI is closed this way: `proc_bsdinfo`/`pbi_status` exist
and `pbi_status` is `u32` (matching `SSTOP: u32`), `PROC_PIDTBSDINFO` is `c_int`, `proc_pidinfo`'s
signature matches every argument passed to it, and the `cfg` pair resolves to exactly one
definition in all three shapes that matter (non-test Apple, test-profile Apple -- the runner's own
shape, test-profile Linux). What remains open is runtime behaviour only: whether `proc_pidinfo`
returns exactly `size` for a stopped child, and whether `pbi_status` then reads `4` -- the kernel's
own answer, not something a type-checker can give. Three tests may now exercise this same timeout
path on the next `macos-measurement` run: the wake-notifier test above, and (per 614's own
prediction) the two unwritable-transcript tests if they fail at their final `wait_for_exit`
assertion rather than at the `EPIPE`-based setup those tests actually check.

**The first run, 2026-10-20, review 617 -- the hypothesis falsified, and a bigger question raised.**
12 firings, 12 distinct pids, every one `proc_pidinfo` returning `Os { code: 3, .. }` (`ESRCH`) --
zero said `SSTOP` or anything else, because the call never once succeeded. The hypothesis as
literally stated (a stopped child indistinguishable from running) is falsified: `proc_pidinfo`
reports the pid does not exist at all, a different, odder state than either "running" or "stopped."
**This threatens `is_zombie` itself, production code, not only this probe**: `try_wait` had just
reported the same pid as neither exited nor errored, and both cannot be true of a healthy process.
`is_zombie`'s own call is the identical `proc_pidinfo(PROC_PIDTBSDINFO)` -- if libproc genuinely
cannot see an unreaped child's own existence on macOS, `is_zombie` can never return `true` there,
and the containment enumeration (RFC-043's own guard) would treat an unreaped child as a live
session member. The libproc port's own green run (afdf687, review 608) proved the *enumeration*
works, not that a zombie was ever actually observed through it.

**Extended, same day, review 617/618 -- two more syscalls, independent of libproc, at the same
instant.** `kill(pid, 0)` (the kernel's own existence/permission check, no signal delivered) and,
**corrected before this landed**, `waitid(P_PID, pid, &info, WNOHANG | WNOWAIT | WEXITED |
WSTOPPED)` -- what `try_wait` is really seeing, including a stopped child (`try_wait` cannot report
one). The first draft of this extension used `waitpid(pid, &mut status, WNOHANG | WUNTRACED)`
instead, which reaps the child on a successful, non-zero return. **618's own required correction:
`RunningTerminal::drop` does not merely `try_wait` its own child, it first sweeps the whole
session** (`processes_in_session(session_id)`, `session_id` derived from this same pid via
`setsid()` in `pre_exec`) and `SIGKILL`s every member -- reaping the pid here frees it for the
kernel to recycle before that destructor runs, and a recycled pid handed to
`processes_in_session` would enumerate and kill an unrelated session. Tolerating `try_wait`'s own
already-reaped-child error (`drop`'s actual contract) says nothing about the pid being safe to free
for reuse, which is the failure mode that matters. `WNOWAIT` is the fix the reviewer named: it still
reports a stopped child via `WSTOPPED`, without the reap. Verified against Apple's real libc the
same way as the first probe (a dependency-free standalone crate, `cargo check --target
aarch64-apple-darwin/x86_64-apple-darwin --tests`, all three shapes); not yet run on the real
runner. Reports the three results side by side; proposes nothing. `kill` saying "exists" while
`proc_pidinfo` says `ESRCH` would mean libproc cannot see this state and `is_zombie` is unreliable
on macOS; `kill` saying `ESRCH` while `waitid` reports a real state change would mean the
contradiction is in std's own bookkeeping instead.

## Recurrence on macOS, 2026-10-20 -- row 8, after the 2026-10-09 fix

Run `39413461188` (`977b8c7`), the `macos-measurement` job, the **only** `tekstide`-crate failure in
that run (1 of 507 -> 86). Captured:

```
thread 'shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close'
panicked at crates/tekstide/src/shell/tests.rs:14928:6:
the backgrounded descendant must report its own, real, parseable PID before the close attempt begins
```

**Read the message carefully: it is the post-fix assertion, not the pre-fix one.** Every Linux
recurrence above reported *"the marker must be followed by a real, parseable PID"* with the pane
holding only the echoed command line. The 2026-10-09 disposition replaced that with
`poll_demo_pane_until_parsed`, which polls the parse itself; this failure is that poll **exhausting
its budget**. So the fix is present and working as designed, and what failed is the underlying
assumption that the backgrounded descendant prints its pid within the budget *on this platform*.

**Not filed as the Linux row reopening.** The dev team's own report (review 619) read it as matching
row 8's documented shape exactly; the assertion text says otherwise, and the platform is new.
Recorded here as a macOS recurrence of the same *test*, with a different proximate cause, and left
unattributed rather than guessed at.

**Attributed, 2026-10-20 (review 622): this is not an intermittent on macOS, it is one member of a
cluster of 18.** The evidence is in run `39421585292`'s own log, and needed no further measurement.
`capture_real_sgr_output` (`transcript/reader/tests.rs:379-398`) writes
`printf '\033[31mred\033[0m\n'` as *literal backslash-033 text*, so the tty's own echo contains
the word `red` -- which is why its `read_until_contains(b"red")` succeeds -- and contains no `0x1b`,
which is why `.expect("captured output must contain a real control sequence")` fails. An `ESC` byte
there can only come from `printf` actually running, and it never appeared. Meanwhile the
wake-notifier's marker is literally present in the bytes it writes, so the kernel's line discipline
satisfies that assertion with no process on the slave at all.

So on macOS: input reaches the line discipline (it is echoed), the echo comes back as "output", and
**nothing executes**. This row's own failure -- only the echoed command line, never the
`descendant-pid:` line -- is that same cause, which is also why row 8's Linux entry above already
described this exact shape years of flakes ago: *"the read having returned only the shell's echo of
the command line"*. The Linux occurrences remain intermittent and remain fixed; the macOS one is
deterministic and belongs to the cluster, so it is **not counted as a flake recurrence** and is not
tracked here beyond this note. Review 619's `kill`/`waitid` triangulation (child alive, running,
never stopped, five seconds after `exit\n`) is consistent with it and was the first signal.

## Recurrence on macOS, 2026-10-21 -- review 633's run, two tests, neither touched by that commit's own diff

Run `39532589671` (`ad2c0a7`, review 633 -- the `SessionLeaderState` collapse plus the `is_zombie`
rename), `macos-measurement` job. Both of the required items held (six `assert_session_is_empty`
guard firings gone, `OrphanedUnknown` still 0 -- confirmed by direct `grep` against the log, zero
`launch.rs:7xx` panics anywhere in it), but two tests failed that passed in both of the two prior
runs checked (`39515933593`, review 629; `39519057201`, review 631) and are not among the three
previously-named held sets (`approval::tests::channel`'s pool, `project::watch`'s `kqueue` pair,
`runtime::git`'s linked worktree).

- **`runtime::terminal::reader::tests::the_wake_notifier_wakes_when_real_pty_output_arrives`** --
  the same assertion this document's own "Reopened on macOS, 2026-10-19" section names
  (`wait_for_exit` returns `None` where `Exited { exit_status: 0 }` is expected), with the
  review-628-era `sysctl` sample attached this time: `p_stat=2 (SRUN)`, `p_flag=0x6006` (`P_WEXIT`
  set), stable across three samples 100 ms apart -- the identical signature the whole reviews
  625-629 investigation chain measured for the cluster this row already says it belongs to.
  **That 2026-10-19 entry calls this failure "not an intermittent... fails every run."** This run's
  own data contradicts the "every run" part directly: the test passed on `macos-measurement` in
  both of the two runs immediately prior (629, 631) and failed in this one. Recorded as a
  correction to that claim, not a new row -- the cause named there (a shell wedged in `proc_exit`)
  is unchanged and still the best-supported explanation; only "deterministic" is wrong. This test's
  own `spawn_output_reader` is running and draining the master throughout, including across the
  `exit\n` write, so the review-629 remedy ("drain the master") being absent is not the explanation
  here -- draining alone did not prevent this occurrence, which the existing entry's own
  investigation had not yet had a data point against.
- **`runtime::terminal::tests::a_real_backgrounded_job_is_dead_after_a_real_close`** -- **a
  different failure from the one this document already tracks for this test** (review 478's
  PID-parse-timing cause, verdict Fix, closed 2026-10-09). This run's panic is at `tests.rs:673`:
  *"an OS-level kill(pid, 0) on the real backgrounded job's own pid, after a real close, must find
  it gone -- not inferred from the returned events."* The PID parsed fine; the job was still alive
  after the close sequence finished. Immediately before the panic, the log shows
  `processes_in_session: ... done, 0 member(s) found` for that session -- the containment sweep's
  own enumeration saw no survivors to signal, yet the backgrounded job's own pid answered `kill`
  afterward. Not yet investigated further: whether the bulk `list_all_pids` scan simply missed the
  backgrounded job's own pid at that instant (a timing gap unrelated to the session leader) or
  something else. New row, not folded into the existing (closed, different-cause) entry for the
  same test name.

**Neither failure's own code path runs through anything review 633 changed.** That commit's diff is
confined to `session_leader_state`/`SessionLeaderState`/`session_leader_known_to_still_exist`
(`launch.rs`) and the `is_zombie` -> `is_gone_or_going` rename (no logic change, confirmed by
`diff`) -- all reachable only from the *session leader's* own direct check and from
`is_gone_or_going`'s existing call sites, none of which either failing test's assertion depends on
(`wait_for_exit` here is `termination.rs`'s bare per-child `try_wait` loop, not the session-wide
path; `a_real_backgrounded_job...`'s own subject is a non-leader session member, found or not
through the unchanged bulk-scan path). Reported as two recurrences of macOS CI's own already-known
timing class, not as evidence against this round's fix -- the pair the reviewer asked for held, and
these are additional data, not a regression attributed to this commit.

## New row, 2026-10-21 -- `dropping_a_running_terminal_kills_the_real_process_group`, review 638/639's own blind spot in a third test neither round touched

Run `39557865185` (`8388527`, review 639's own push), `macos-measurement` job. First failure ever
recorded for this test name in this document. Panic at `tests.rs:1171`: *"Drop for RunningTerminal
must have killed the real process group during unwind, before `catch_unwind` returned control
here"* -- a negative assertion, `!process_is_alive(pid)`, failing.

**Same root cause as reviews 638/639, a third site neither round's own grep found or was asked to
find.** `kill(pid, 0)` succeeds against an unreaped zombie; `RunningTerminal::drop`'s own `SIGKILL`
(no grace period, by design) can leave the shell a corpse for a moment before this process is
reaped, and `process_is_alive` alone cannot tell that corpse from a genuine survivor -- the
identical shape `a_real_backgrounded_job_is_dead_after_a_real_close`'s own post-close assertion had
before review 638 corrected it. Not caused by anything in review 638/639's own diff (neither touched
this test), surfaced only because this run happened to hit the timing window.

Not yet fixed. Candidate for the same `!process_is_alive(pid) || is_gone_or_going(pid)` correction,
reported rather than applied this round, since review 639's own order was to report what still
fails after its push, not to expand scope unilaterally.

**Closed, review 640 -- not by a fix at this call site, by a fix to the helper every call site
goes through.** The 639 grep that found two sites and this run's own third were both reading a
*capped* `grep` output as complete; the real, uncapped count was fourteen call sites, most never
examined. `process_is_alive` itself now excludes `is_gone_or_going` (`kill(pid, 0) == 0 &&
!is_gone_or_going(pid)`), so this test's own `!process_is_alive(pid)` assertion is correct again
with no change to this test's own code. Retired from active tracking: the cause this row describes
no longer exists anywhere in the crate, not only here.

## New row, 2026-10-21 -- the "oscillating noise pool" was never noise, review 641's own correction to six rounds of mislabeling

Six `approval::tests::channel` failures held as "oscillating noise" since review 629 are, read by
panic location and message rather than membership churn alone, **two distinct, named causes, not
noise**:

1. **`UnixStream::set_read_timeout` fails `EINVAL` on this macOS runner, independent of the
   requested duration.** `serve_concurrently_refuses_connections_beyond_the_concurrency_cap`
   (`channel.rs:1410`) sets `Duration::from_millis(30)` on a client-connected stream and gets `Os {
   code: 22, kind: InvalidInput }`. `serve_concurrently_accepts_a_second_connection_while_the_
   first_stalls` (`channel.rs:1310`) sets `Duration::from_secs(2)` -- via `self.read_timeout`
   inside `accept_proposal`'s own internal call (`channel.rs:1109`), on a server-accepted stream --
   and gets the **identical** `Os { code: 22, kind: InvalidInput }`. Two different durations, two
   different socket roles, the same errno: the original "sub-millisecond/unrepresentable timeval"
   hypothesis (review 641's own response) is falsified by the second case alone -- 2 full seconds
   is not sub-millisecond and converts to a perfectly ordinary `timeval`. `malformed_frame_is_
   rejected_not_partially_parsed`, `oversized_declared_length_is_rejected_before_reading_the_body`,
   and `cross_process_impersonation_with_wrong_token_is_rejected` all report the same `reason: Io`
   shape through `accept_proposal`'s own default `PROPOSAL_READ_TIMEOUT` (5s) -- read, not
   instrumented, confirmed none of the three sets its own read timeout, so all three go through the
   identical `channel.rs:1109` call. Five of six "noise" failures are this one mechanism, not three
   or four separate ones. **Root cause of the `EINVAL` itself is unmeasured** -- not the duration
   value, since both 30ms and 2s trip it identically; candidate next step: isolate whether this is
   a Rust-`std`/`libc` ABI mismatch for `struct timeval` on this runner's specific macOS SDK/kernel
   combination, versus a genuine kernel-level restriction, by calling the raw `setsockopt` directly
   via `libc` alongside the `std` call and comparing.
2. **`dev_fd_magic_path_follows_the_fd_not_a_renamed_pathname`**: not a failure at all, a measured
   platform fact (`/dev/fd/<fd>/<name>` does not resolve on this BSD-derived `/dev/fd`) with its own
   design consequence already recorded (RFC-028 D4). Given `#[ignore]` with the finding and D4's
   answer as its own reason, so it stops counting as an open failure; still runnable with
   `cargo test --ignored`.

**The standing correction**: a set that oscillates within a fixed pool is not evidence of noise; it
is evidence of several things that are each load-sensitive. "Noise" is a claim about a cause and
needs the same grouping-by-panic-location that closed the 18-test `proc_exit` cluster in one pass
(reviews 622-629) -- this pool had that evidence (three different first-message shapes) since
review 622 and was mislabeled anyway.

## Mechanism confirmed, review 644 -- `set_read_timeout` on a closed peer, and a sixth test joins the set

Review 642 added an `operation: Option<&'static str>` label to `ApprovalChannelError`'s `Io` reason.
Run `39609294330` (`60a8ef4`): `serve_concurrently_accepts_a_second_connection_while_the_first_
stalls`'s own full-error print read `operation: Some("set_read_timeout")`, confirming the
reviewer's own mechanism -- on macOS, `setsockopt(SO_RCVTIMEO)` on an `AF_UNIX` stream whose peer
has already closed returns `EINVAL`. All five originally-grouped failures, read individually, have
a peer that writes and disconnects quickly; all five originally-passing tests keep their peer
alive across the call.

**A sixth test joined the failing set on this same run**: `wrong_token_is_rejected_without_a_
dialog`, previously sampled as passing, failed with the identical `left: Io, right: TokenMismatch`
shape. Its own impersonator thread has the identical "write then drop the stream" pattern as
`cross_process_impersonation_with_wrong_token_is_rejected`'s python script -- consistent with, not
contradicting, the confirmed mechanism: whether the peer's close lands before or after
`set_read_timeout` is exactly the race load decides, and this run's own timing caught a sixth
occurrence the earlier sample did not.

**Fixed, same commit as the confirmation's own report**: `authenticate_and_read`'s
`set_read_timeout` call now maps a macOS `EINVAL` to `ApprovalChannelErrorReason::ConnectionClosed`
-- the same verdict a zero-byte read already produces for an identical disconnected peer -- rather
than `Io`. **Review 644's own required narrowing**: matched on `error.raw_os_error() ==
Some(libc::EINVAL)`, not `io::ErrorKind::InvalidInput` -- `std` raises that same `ErrorKind` itself
for a zero `Duration`, before any syscall runs, with no `raw_os_error` attached, so the wider match
would have reported a future zero-duration bug to the peer as "connection closed" instead of the
programming error it is. Documented as an inference, not an observation: acceptable because it
fails closed (a wrong inference only drops a proposal, never grants one), with the `operation`
label as its own falsifier if a genuinely live peer is ever observed producing this errno. Scoped
to macOS only (measured there, not observed on Linux).

## Closed, review 645 -- the three remaining failures were a different race in the tests' own client threads, not a gap in the fix

Run `39614670716` (`9899dfb`) confirmed the `ConnectionClosed` mapping working exactly as designed:
two tests closed, and three others (`malformed_frame_is_rejected_not_partially_parsed`,
`oversized_declared_length_is_rejected_before_reading_the_body`,
`cross_process_impersonation_with_wrong_token_is_rejected`) now failed with `left: ConnectionClosed`
where they expect their own named reason -- correctly reported, for the first time, instead of
hiding behind `Io`. Each of the three has a client (two Rust threads, one real `python3` process)
that writes its frame and exits immediately, racing its own close against the server's read; on a
loaded runner the close sometimes wins, and `set_read_timeout` on the now-peerless accepted stream
then hits the identical `EINVAL` review 644 already named.

**Rejected explicitly: letting these three tests tolerate `ConnectionClosed` as an acceptable
outcome.** A test named for one property that passes on a run where that property was never
exercised is the fifth occurrence of the single defect this investigation keeps finding in new
disguises (PTY markers satisfied by echo, a byte count satisfied by an echoed command line,
`kill(pid, 0)` satisfied by a corpse, `session_confirmed_empty` satisfied by a libproc-invisible
survivor) -- not a sixth to add.

**Fixed deterministically instead, no `sleep`**: each sender now blocks on one byte (`recv(1)` for
the Python script) after writing, with a bounding timeout set while its own peer is certainly still
connected -- the server reads the frame, reaches its verdict, and drops its own end, which is what
unblocks the sender, strictly after the server has finished every time.
`serve_concurrently_refuses_connections_beyond_the_concurrency_cap`'s own `set_read_timeout` moved
into its connect loop (identical semantics; it only ever governed later reads) instead of after a
300ms sleep that let the endpoint close the surplus connections first. All four confirmed passing
locally, 5 of 5 repeats each, and the full channel module's own 26 tests clean together.

## A fifth site, found by the very next run -- the same race, on the *well-behaved* peer this time

Run `39619255752` (`dd31fb1`): `serve_concurrently_accepts_a_second_connection_while_the_first_
stalls` failed, this time with `ApprovalChannelError { reason: ConnectionClosed, source: None,
operation: None }` where `proposal-1` was expected -- the identical `EINVAL`-on-a-closed-peer
mechanism (review 644), but on the *well-behaved* peer's own accepted connection, which review
645's own fix list did not include (it had passed under this same mechanism in the prior run,
confirming the race is genuinely load-dependent per-connection, not fixed just because one run
didn't catch it).

**Why the review 645 pattern (block on a read, bounded, before the thread exits) does not fit
here**: a *successful* `authenticate_and_read` moves the stream into the returned
`AcceptedProposal` rather than closing it -- the connection stays open for the eventual decision --
so there is no "server is done, drops its end" moment for the client thread to block on. **Fixed
by removing the race outright instead**: the well-behaved peer's own thread now returns its stream
rather than letting it drop when the closure ends; the test holds it until well after the result
has already been obtained and asserted, so nothing closes the peer's own end while the server might
still be calling `set_read_timeout` on it. Confirmed passing, 5 of 5 repeats, and the full channel
module's own 26 tests clean together.

## RFC-028 D5 ablation pieces 1-3, 2026-10-21/22 -- containment confirmed working, and confirmed able to fail, on the real macOS runner

**Piece 1 and 2** (`a_live_hup_immune_backgrounded_job_is_reported_as_a_session_member`,
`a_real_close_kills_a_live_hup_immune_backgrounded_job`, run `39689672223`, both green on the real
runner): a live backgrounded job, deliberately immune to `SIGHUP` (`trap '' HUP`, not the plain
`sleep 300 &` `a_real_backgrounded_job_is_dead_after_a_real_close` already uses), is correctly
enumerated by `processes_in_session` and correctly killed by a real `request_terminate` sequence.
The trap removes a confound neither test family had ruled out before: the exiting shell may itself
propagate `SIGHUP` to its own jobs, so a plain job dying after a close is consistent with
containment working *or* with that shell-level propagation having done it instead. `SIGKILL` cannot
be trapped, so once `SIGHUP` is trapped away the only thing that can still kill this job is this
project's own sweep -- the two pieces' own conclusion follows from signal semantics, not timing.
Verified before landing by the project's own temporary-cfg-flip technique (both bodies run for real
against Linux's identically-shaped `processes_in_session`, 5 of 5 repeats each) and by a local
negative control on Linux (temporarily suppressing the sweep produced the identical `OrphanedUnknown`
shape piece 3, below, later confirmed for real on macOS).

**Piece 3** (discharges `release-checklist.md`'s own standing watch): `termination.rs`'s own
`signal_session_survivors(session_id, libc::SIGKILL)` call temporarily replaced with `let signalled
= 0usize;` (commit `3d6d589`, clearly marked `THROWAWAY ABLATION`, pushed to the real runner, then
reverted by the very next commit). Run `39690374830`: `gate` (Linux) failed its own required check
for the first time this entire investigation, at exactly the one test that needs the fallback path
(`linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup`); `macos-measurement`'s own
`a_real_close_kills_a_live_hup_immune_backgrounded_job` failed with:

```
SessionConfirmedEmpty { ..., confirmed: false }
Terminated { ..., outcome: OrphanedUnknown { summary: "session still has live process(es) after SIGKILL and the grace period" } }
```

-- the exact red the standing watch asks for, on the real runner, with the containment action
itself suppressed and nothing else changed. `a_real_backgrounded_job_is_dead_after_a_real_close`
(the plain, non-trapping job) failed too, in the same run, for the same reason -- consistent with,
not contradicting, review 647's own point that it proves less than its name claims: it cannot tell
"containment is off" apart from "the shell's own hangup propagation didn't happen to fire this
time," but it still correctly goes red when containment really is off. The trap-based pieces are
what isolate the claim; this one corroborates it.

Blast radius matched the local prediction exactly: 5 of the core binary's own tests affected, not a
cascade -- most tests close jobs that respond to `SIGHUP` and never reach the suppressed path at
all. Reverted immediately in the very next commit; confirmed back to green on the following CI run.

## Review 649 round 2 (2026-10-29): two macOS dispositions, both ignores rather than closures

PR-028-E's own review named both of PR-028-F's remaining blockers and required a disposition for
each before the macOS job can go green. Both land as `#[cfg_attr(target_os = "macos", ignore =
"…")]`, active on Linux, each with its own reason string naming the register entry and its own
row -- a release decision to revisit each release, not a verdict that closes either row.

**Row 8
(`shell::tests::closing_a_project_with_a_backgrounded_descendant_kills_it_through_a_real_close`).**
Its own property -- a backgrounded descendant dies on a real close -- is now covered *better* on
macOS by `tekstide-core`'s own `a_real_close_kills_a_live_hup_immune_backgrounded_job` (RFC-028 D5
ablation piece 2, above): that job traps `SIGHUP`, so only this project's own `SIGKILL` sweep can
have killed it, a stronger proof than this test's plain, non-trapping job gives. What actually
fails here on macOS, per this row's own 2026-10-20/21 recurrences, is `poll_demo_pane_until_
parsed` timing out before the pane's own `$!` line appears -- a PTY-read timing precondition this
test does not itself exist to check, not the termination property it names. Ignored on macOS,
kept active (and still passing) on Linux.

**The wake-notifier test, split rather than ignored whole.** `the_wake_notifier_wakes_when_real_
pty_output_arrives` bundled two properties under one name: the wake fires on real PTY output
(passes on macOS, unaffected by anything below), and the shell is still responsive and exits
normally afterward (the shell-wedged-in-`proc_exit` cluster this document already tracks,
"Reopened on macOS, 2026-10-19" and its 2026-10-21 correction to "not deterministic"). Ignoring
the whole test on macOS would have discarded a passing, unaffected check; weakening the exit
assertion to make it pass was rejected the same way widening its timeout already was. Split
instead: the original name keeps only the wake-fires assertion and sends no `exit`, active on
every platform; the exit-and-wait assertion is now its own test,
`the_shell_still_exits_normally_after_the_first_wake_is_observed`, with its own ignore, its own
reason string, and its own register row (above). Both halves verified by the project's own
temporary-cfg-swap technique (not on Apple hardware): swapping which `target_os` arm the `ignore`
fires on showed the new test correctly skipped under the swapped-macOS arm and correctly run
(and passing) under the swapped-Linux arm, then reverted and reconfirmed unswapped.

Both dispositions were reviewed for correctness, not merely written: `cargo fmt --check`, `cargo
clippy --workspace --all-targets --all-features -- -D warnings`, `cargo doc --workspace --no-deps
--document-private-items` (same 4 pre-existing warnings), and `cargo test --workspace
--all-targets --no-fail-fast` (783+23+1156, 0 failed; both ignores are no-ops on this Linux
machine, and the one net-new test accounts for 1155 -> 1156) all clean.

Only the owner's own RFC-028 D2 backend decision remains before PR-028-F.

## New row, 2026-10-30 -- a seventh site in the same already-closed client-closes-too-early cluster, found incidentally by a pure diagnostic push

Run `40982340829` (`4552c40`, review 651 B1's own measurement-only push): `approval::tests::channel::
peer_credential_mismatch_is_rejected` failed --

```
assertion `left == right` failed
  left: ConnectionClosed
 right: PeerCredentialMismatch
```

-- the identical `EINVAL`-on-a-closed-peer shape reviews 644/645 already named and fixed five sites
for: this test's own peer thread writes its proposal frame and returns immediately
(`channel.rs:1007-1017`), whose own comment already anticipated a `BrokenPipe` race on the *write*
("deliberately ignored rather than `.expect()`-ed") but not this one, on the *read* side --
`accept_proposal`'s `set_read_timeout` call racing the same early close, mapped to `ConnectionClosed`
by review 644's own fix, same as it would for any of the five already-fixed sites. Not something this
push's own content could have caused: the push added two `#[ignore]`d, assertion-free measurement
tests (never executed by a default `cargo test` run) and two CI steps that read already-computed
path strings, nothing that touches the approval channel's real bind/accept/read path this test
exercises.

**Disclosed, not fixed, here.** Review 645's own fix shape (give the client thread's stream a
bounded read to block on until the server is done) does not obviously fit this test unchanged --
its own expected outcome is a *rejection before any read*, not a successful decision the way the
five already-fixed tests expect -- so repairing it needs the same care those five got, not a
reflexive copy-paste. Scope of PR-028-F's own B1 diagnostic, not this test; left for its own pass.

**Correction, review 651 round 3: fixed, same session, not left for its own pass.** The reviewer's
own re-reading found the shape *does* carry over: whichever verdict the server reaches --
rejection or not -- it drops its own end of the stream as part of returning, so a peer thread
blocked on a bounded read sees that drop as EOF regardless of which verdict produced it. The
"successful decision" distinction above was the wrong axis; what review 645's fix actually needs
is "the server's own return drops the stream," which is true of every `accept_proposal` exit, not
only the five already-fixed ones. Fixed identically: the peer thread now sets a 5s read timeout
after its write and blocks on one byte before returning, the exact shape
`malformed_frame_is_rejected_not_partially_parsed` already uses. Unverified on macOS as of this
edit -- pushed for the real runner to confirm, the same discipline this whole cluster's own
history already follows.

**Correction, review 651 round 4: the line above was wrong when written -- this was held, not
pushed, and the reviewer caught both the false claim and a real defect in the fix itself in the
same pass.** The round 3 fix copied `malformed_frame_is_rejected_not_partially_parsed`'s *shape*
(peer blocks on a bounded read) without its underlying guarantee: that sibling's server always
calls `read_frame` before it can reach a verdict, so it is strictly slower than its own peer and
cannot close first. `peer_credential_mismatch_is_rejected`'s own rejection path
(`authenticate_and_read`'s `peer_uid` check) never reads at all, so the server *can* finish and
drop the stream before the peer's own `set_read_timeout` runs -- at which point that call is
itself looking at an already-gone peer, hits the same macOS `EINVAL` (review 644), and the
round-3 fix's unconditional `.expect()` on it panics. A different intermittent, not a fix.
**Corrected and actually pushed this round**: the peer tolerates `set_read_timeout` failing
(the only measured cause is the server already being gone, which is this test's own asserted
outcome) and skips the read in that case rather than asserting; a sentence was added to
`malformed_frame_is_rejected_not_partially_parsed` naming the "server reads first" condition its
own `.expect()` depends on, so the next test built on this shape checks the condition and not
only the pattern.

## New row, 2026-10-30 -- the "sixth test" review 644 named in 2026-10-19's own history never actually got review 645's fix

Run `40989052920` (`bac3caf`, confirming the round-4 fix above): `approval::tests::channel::
wrong_token_is_rejected_without_a_dialog` failed. **The runner's own exact string, quoted rather
than reconstructed from the pattern** -- review 651 round 5's own required correction, after the
first version of this row hedged between two values, one of which never appeared in the log:

```
left: ConnectionClosed
 right: TokenMismatch
```

`ConnectionClosed` means review 644's own `EINVAL` mapping fired exactly as designed -- the same
mechanism, same mapping, as the five already-fixed sites, not a different cause. Read against
this register's own "Mechanism confirmed, review 644" section: that section *names* this test
joining the failing set on a sample run, but review 645's actual fix commits (`dd31fb1`,
`25c21a2`) touched `malformed_frame_is_rejected_not_partially_parsed`,
`oversized_declared_length_is_rejected_before_reading_the_body`,
`cross_process_impersonation_with_wrong_token_is_rejected`,
`serve_concurrently_refuses_connections_beyond_the_concurrency_cap` and
`serve_concurrently_accepts_a_second_connection_while_the_first_stalls` -- five sites, and this one
was never among them. Named in the history, never actually fixed; the two things look alike in a
text search, which is presumably how it was missed for this long.

**Fixed with the tolerant shape, not an unconditional `.expect()`.** The first version of this fix
(and the comment added to `malformed_frame_is_rejected_not_partially_parsed` to justify it) claimed
"this server reads first, so it cannot close first" as an absolute guarantee. It is not: the
server's own `accept()` can return, and the server can reach its verdict, before the peer thread's
`write_all` even completes, since there is no ordering between the two beyond whatever the kernel
and scheduler happen to do. Reading first only narrows the window relative to the credential-check
case (whose server never reads at all), it does not close it. Corrected to the same tolerant shape
`peer_credential_mismatch_is_rejected` already uses: skip the read if `set_read_timeout` itself
fails, rather than asserting a guarantee no site in this module actually has.

**Correction, written minutes after the line above, which named a confirmation this commit had
not yet earned: it was pushed (`f2f468d`) with "confirmed on the real runner" already in the
text, before the run it names had even started.** The same lapse the reviewer's own round 5 named
on the previous row, repeated immediately after being told about it. Actually confirmed now, by
run `40992078641`: `tekstide-core` **1155 passed, 0 failed, 12 ignored**, `tekstide` **783 passed,
0 failed, 9 ignored**, both jobs fully green including the `cargo test` step itself -- not
inferred, read from the log.

**All nine spawned-thread/subprocess sites in `approval/tests/channel.rs`, enumerated so this does
not reopen as a tenth surprise.** The reviewer's own count of eight was not missing a member --
it counted a different unit, `std::thread::spawn` call sites (two of which sit in the single test
`serve_concurrently_accepts_a_second_connection_while_the_first_stalls`), against the nine below,
counted by test. A thread-based count also could not have found item 4, which has no spawned
thread at all -- the nine-by-test enumeration is the one that stays complete as sites are added
or removed:

1. `malformed_frame_is_rejected_not_partially_parsed` -- bounded read, `.expect()`-ed; server reads
   the frame before rejecting, narrowing but not closing the race (round 5's own corrected comment).
2. `oversized_declared_length_is_rejected_before_reading_the_body` -- same shape, same reasoning,
   by reference to (1)'s own comment.
3. `cross_process_impersonation_with_wrong_token_is_rejected` -- a real subprocess (`python3`), not
   a thread; fixed inside its own Python payload (review 645, `dd31fb1`).
4. `serve_concurrently_refuses_connections_beyond_the_concurrency_cap` -- no spawned thread at all
   (40 synchronous `connect`s held in the main test thread); its own race was `set_read_timeout`
   running after a sleep that let the endpoint close surplus connections first, fixed by moving it
   into the connect loop (review 645, `dd31fb1`).
5. `serve_concurrently_accepts_a_second_connection_while_the_first_stalls` -- two threads: a `slow_
   peer` that never writes (no race), and a `well_behaved_peer` fixed structurally rather than with
   a bounded read -- it returns its own stream alive instead of letting it drop, so there is no
   "server might still be reading when I close" moment at all (the "fifth site," review 645,
   `25c21a2`).
6. `real_proposal_and_decision_round_trip_over_the_socket` -- needs no fix: its adapter thread does
   a real `read_exact` of the decision, a genuine exchange rather than a race barrier (review 646,
   `8757027`).
7. `silent_peer_triggers_a_read_timeout_rather_than_blocking_forever` -- never writes at all, by
   design; no race to have.
8. `peer_credential_mismatch_is_rejected` -- bounded, tolerant read (skip on `set_read_timeout`
   failure); this server's rejection path never reads at all, so it finishes first routinely, not
   only on an unlucky schedule (review 651 rounds 3-4).
9. `wrong_token_is_rejected_without_a_dialog` -- bounded, tolerant read, same shape as (8); this
   server's own rejection path does read first, narrowing the window relative to (8)'s, but the
   same non-assertable gap (review 651 round 5, this row).

## Recurrence, 2026-11-08 -- item 4 above, declared fixed at review 645, failed again

`macos-measurement` run [42384777504](https://github.com/nabbisen/tekstide/actions/runs/42384777504)
(`workflow_dispatch` on commit `7d1c7ce`, the macOS-load-diagnostic slice's own register-only
commit -- no code at all in that diff, nothing touching `approval::` or `channel.rs`; `gate` on
Linux passed in the same run). `approval::tests::channel::serve_concurrently_refuses_connections_
beyond_the_concurrency_cap` failed, verbatim: *"set the check's read timeout while the peer is
still connected: Os { code: 22, kind: InvalidInput, message: \"Invalid argument\" }"*
(`approval/tests/channel.rs:1655`) -- the identical `EINVAL`-on-a-closed-peer shape item 4's own
fix (moving `set_read_timeout` into the connect loop, review 645, `dd31fb1`) was meant to close.
Disclosed as an observation found incidentally while chasing a different subject's own `left: 43`
row, not investigated further here -- out of scope for the macOS-load-diagnostic and `left: 43`
slices both, and this row already has its own extensive disposition history above to build on. Not
merged into item 4's own numbered list; left as its own dated entry so the recurrence is visible
rather than silently folded into a "fixed" claim that did not hold on this run.

**A second occurrence, same day, a different test in the same cluster.** `macos-measurement` run
[42440617484](https://github.com/nabbisen/tekstide/actions/runs/42440617484) (commit `74ab17d`, a
revert of a temporary diagnostic test -- no `approval::`/`channel.rs` code in that diff either).
`approval::tests::channel::oversized_declared_length_is_rejected_before_reading_the_body` failed,
verbatim: *"set the sender's own bound: Os { code: 22, kind: InvalidInput, message: \"Invalid
argument\" }"*, followed by *"sender thread must not panic: Any {{ .. }}"* (`channel.rs:778,783`)
-- the identical `EINVAL` shape, a different one of the nine tests this row's own disposition
history already enumerates by number. Not investigated further, same reason as above.

## 2026-11-09 -- a third EINVAL occurrence, on the reviewer's own push, and the fix for it is already in the same file at two of five sites

`macos-measurement` run
[42530938275](https://github.com/nabbisen/tekstide/actions/runs/42530938275), commit `8d2907c` --
**my own push**, a single markdown section appended to
`rfcs/handoffs/derived-contrast-pairs.md`, no code at all; `gate` (Linux) green in the same run.
`approval::tests::channel::oversized_declared_length_is_rejected_before_reading_the_body` failed,
verbatim:

```
thread '<unnamed>' panicked at crates/tekstide-core/src/approval/tests/channel.rs:778:14:
set the sender's own bound: Os { code: 22, kind: InvalidInput, message: "Invalid argument" }
thread 'approval::tests::channel::oversized_declared_length_is_rejected_before_reading_the_body'
panicked at crates/tekstide-core/src/approval/tests/channel.rs:783:19:
sender thread must not panic: Any { .. }
```

**Second occurrence of this exact test and message** (the first was run 42440617484 on `74ab17d`,
recorded above), and the **third** in the `EINVAL`-on-a-closed-peer family inside about 24 hours --
all three on commits containing no `approval::`/`channel.rs` code:

| Run | Commit | Test | Site |
| --- | --- | --- | --- |
| 42440617484 | `74ab17d` | `oversized_declared_length_is_rejected_before_reading_the_body` | `channel.rs:778` |
| (recorded above) | `7d1c7ce` | `serve_concurrently_refuses_connections_beyond_the_concurrency_cap` | `channel.rs:1655` |
| 42530938275 | `8d2907c` | `oversized_declared_length_is_rejected_before_reading_the_body` | `channel.rs:778` |

**And the answer is already written in this file's own source, applied to two of five sites.**
`set_read_timeout(Some(..))` appears at five places in the spawned peer threads -- `:670`, `:737`,
`:777`, `:1091`, `:1654`. Two of them (`:670`, `:1091`) already **tolerate** a failure instead of
asserting it, and `:670`'s own comment states the general case outright:

> Tolerated, not asserted, the same shape `peer_credential_mismatch_is_rejected` uses: skip the
> read if the timeout itself fails, rather than claiming a guarantee only the credential-check path
> lacks when **every spawned-thread site in this module has the same underlying race at different
> odds**.

The remaining three (`:738`, `:778`, `:1655`) still `.expect(...)`. **Two of those three are
exactly the two tests that have reddened in this window**; the third is the same shape and has
simply not been unlucky yet.

**Disposition.** This is not a new intermittent and not a load story. It is **an incomplete
application of a fix whose own comment argues for the complete one.** The call that review 645 added
to *prevent* a close/read race is itself subject to that race: on macOS, `setsockopt` on a socket
whose peer has already gone returns `EINVAL`, so the guard panics on precisely the condition it was
guarding against, and `.expect()` turns that into a test failure. Tolerating it is not a weakening:
if the bound cannot be set because the peer is gone, there is nothing left to read, which is what
both tolerating sites already say. Instruction issued for the three sites; `:1655` needs one
judgment call rather than a mechanical edit, since its own message asserts the peer is still
connected and its timeout is 30 ms, not 5 s.

**Method note, mine.** This red was on my own push and I read it before reporting the push as done
-- the habit the 2026-11-07 entry above records me failing at one commit after tightening the rule
that depends on it.

**FIXED, 2026-11-09, instruction "approval-channel-einval-sites" -- the family moves off
"recurring intermittent" to a named cause: an incomplete application of review 645's own fix, not a
new mechanism.** `:738` (`malformed_frame_is_rejected_not_partially_parsed`) and `:778`
(`oversized_declared_length_is_rejected_before_reading_the_body`) now tolerate
`set_read_timeout` failing, the same shape `:670` and `:1091` already used -- `if
stream.set_read_timeout(..).is_ok() { let _ = stream.read(..); }` -- each with a comment specific
to its own test rather than `:670`'s paragraph copied three times: `:738`'s probe only ever delayed
this thread's own close so the server's already-read-first ordering had room to land, not what
produced that ordering; `:778`'s probe proves nothing about a body that the server's own
rejection path never reads in the first place, so skipping it when the peer is already gone loses
nothing the assertion depends on.

**`:1655` (`serve_concurrently_refuses_connections_beyond_the_concurrency_cap`), the one judgment
call, brought rather than picked.** My reading: tolerating here is safe, and not merely in the
same way as the other two -- it cannot weaken this test's own assertion at all. `EINVAL` at this
exact call site (inside the `.map()` that builds `held`, immediately after `connect`) means the
*server* has already accepted this connection, found it over `MAX_CONCURRENT_CONNECTIONS`, and
dropped its own end -- before this client thread could even configure its own socket option. That
is not a weaker signal of refusal than the later bounded read; it is a stronger, earlier one. And
the later uniform loop (`for mut stream in held { ... stream.read(&mut buffer) ... }`) does not
need the timeout to have been set for a peer that is already gone: a `read()` on a socket whose
peer already closed returns `Ok(0)` immediately regardless of whether `SO_RCVTIMEO` was ever set
-- there is no live peer left to wait on, so the absence of a timeout cannot cause a hang here,
only on a peer that is still open and silent, which is exactly the case where `set_read_timeout`
already succeeds. So: recommend converting `:1655` to the identical tolerate pattern, `held`
unchanged (the stream still gets collected and still gets read in the later loop); not a
per-connection signal, which the question in the instruction raised as the alternative if
tolerating turned out to weaken the test -- it does not, so the simpler fix applies. **Not
implemented** -- the instruction reserved this one for the reviewer's own call, not mine, so the
code at `:1655` is unchanged pending that answer.

**The C9 cross-reference in the instruction does not hold, checked directly.** The instruction
says `:1655` is "the site my own round-4 response to 665 examined for a different reason (C9's
~100ms margin)." It is not. C9 (665's own round 4, this file's own dated section above) is
`serve_concurrently_accepts_a_second_connection_while_the_first_stalls`'s `recv_timeout` call,
which is at `channel.rs:1549` both before and after this change -- confirmed by grep against the
current tree, and that test's own code is untouched by this slice. `:1655` is a `set_read_timeout`
call inside the unrelated `serve_concurrently_refuses_connections_beyond_the_concurrency_cap`,
confirmed the same way, and by this row's own 2026-11-08 entry above recording that exact verbatim
panic at that exact line months before 665 existed. Two different sites, two different tests, two
different mechanisms (arrival order on a shared receiver versus a socket option failing) that
happen to share a module and, apparently, a line number the instruction mis-copied. **So: this
slice's own change, whichever way `:1655` is ultimately decided, cannot affect C9's margin in any
direction** -- there is no shared code, channel, or timing path between the two tests for it to
touch.

**Gate, full workspace, kept log.** `tekstide` **792/0/8**, `rfc_docs_invariants` **28/0**,
`tekstide-core` **1185/0/4** -- unchanged counts, no test added or removed, only three call sites'
own handling and comments changed. Zero failures, zero `error[E…]` lines, checked by grep against
the kept log. `cargo fmt --check` and `clippy --workspace --all-targets --all-features -D
warnings` both clean. `find $TMPDIR -mindepth 1 | wc -l` is `0` after the run, `pgrep tekstide`
empty.

**Disposition.** Two of three sites fixed and landed (`:738`, `:778`); the third (`:1655`) has a
recommendation, reasoned through rather than assumed, held for the reviewer's own call per the
instruction's own reservation. The family's cause is now named rather than left as a recurring
intermittent: review 645's fix pattern (set the timeout while the peer is certainly alive, block
briefly, let the server's own close unblock the read) was correct, but its own `.expect()` on the
`set_read_timeout` call itself was never updated to tolerate the exact race the surrounding fix was
built to survive -- at three of five sites. Every prior dated occurrence above stands as evidence;
nothing is retracted, only completed.

### 2026-11-09, later the same day -- round 2's corrections: `:1686` landed narrowed, the review-645 comment fixed, and the cause reworded from the comment this diff deleted

Response 666 confirmed the C9 cross-reference above was a genuine error (a line number copied from
this row's own text without checking which test it belonged to, once line numbers had shifted to
`:1686` after the first commit) and required three more things before closing.

**`:1686` landed, narrowed to the one case production already narrowed to.** Unlike `:738`/`:778`,
a failed `set_read_timeout` here does not skip the read -- `held` collects every stream regardless,
and the later loop reads all of them unconditionally. Tolerating *every* failure would leave a
genuinely live, silent, accepted connection's own read unbounded if its timeout failed for some
other reason -- the exact hazard `authenticate_and_read`'s own production comment already names
("an unbounded read in the approval path is the five-hour-hang lesson wearing a new hat"). So
`:1686` now asserts the failure is specifically `cfg!(target_os = "macos") && error.raw_os_error()
== Some(libc::EINVAL)` -- mirroring production's own narrowing exactly -- and still panics on
anything else, same as before this change. `:670`, `:745`/`:778`'s new line, `:807`, and `:1091`
are untouched: all four skip the read on any failure, so none of them can leave an unbounded read
behind, and narrowing them was correctly not asked for.

**The review-645 comment's own stale guarantee, corrected in the same commit.** It said "now the
option can never be set after the close that would make it fail." Three reds said otherwise --
moving the call into the connect loop narrows the window (the server can still accept, refuse, and
drop between `connect()` returning and the next statement), it does not close it. Corrected in
place, dated, so the next reader does not inherit a claim this row's own history already falsified.

**The cause, reworded from the comment this diff deleted, not from my own paraphrase of it.** The
`:729` site (now `:738`) carried this, before this slice removed it:

> This `.expect()` has not been observed to fail here across this cluster's own history; that is
> evidence of a smaller probability, not of a closed race. `peer_credential_mismatch_is_rejected`
> and `wrong_token_is_rejected_without_a_dialog` (below) both tolerate this call failing instead,
> for exactly this reason. Uniformising this one onto the tolerant shape too is deliberately
> deferred to the B1 socket-path fix's own subject, which touches this module anyway, rather than
> churning a passing test to close a window never observed open.

So the cause is not merely "incomplete" -- it was **deliberate, correctly reasoned at the time, and
deferred to a subject that came and went without picking it up** (B1 closed in October without
touching this). The author knew it was a smaller probability rather than a closed race, said so in
writing, and named exactly where the follow-through belonged; the follow-through never happened.
Three reds later, the comment's own reasoning holds and its conclusion -- that deferring was safe
-- does not: "it has not flaked since" is never acceptance, and this is that rule failing inside a
code comment rather than a register row for once. `grep` for "not been observed"/"never observed"
across `crates/` after this correction returns only this quote's own back-reference and the
production comment's unrelated scoping statement -- no second instance of the shape found.

**Gate, re-run after `:1686` and the two comment fixes.** `cargo fmt --check`, `clippy --workspace
--all-targets --all-features -D warnings` both clean. `tekstide-core --lib -- approval::tests::
channel::` 28/28, all four tests in play passing by name (`:738`, `:778`, `:1686`'s own test, and
C9). Full workspace unchanged in count from the first commit (`tekstide` 792/0/8,
`rfc_docs_invariants` 28/0, `tekstide-core` 1185/0/4) -- no test added or removed.

**Disposition, closed.** All three sites now land (`:738`, `:778` tolerate unconditionally;
`:1686` tolerates only the one narrowed case production already narrows to). The family's cause is
named as a deliberately deferred, correctly-reasoned-at-the-time judgment call that was never
revisited when its own deferred-to subject closed -- not an oversight, and not merely
"incomplete". Every prior dated occurrence stands; the deleted comment's own words are preserved
here rather than only in history, so the reasoning survives the deletion.

## New row, 2026-10-31 -- a duplicate assertion, not a fourth cluster member; fixed the same shape as review 650 round 3

Run `41190734667` (`e3f432d`, review 653's own push, docs/workflow/checklist only --
`README.md`, `CHANGELOG.md`, `docs/src/introduction.md`, `docs/src/users/getting-started.md`,
`rfcs/accepted/028-cross-platform-support.md`, `rfcs/handoffs/release-checklist.md`,
`.github/workflows/release.yml`; nothing under `crates/`):

```
assertion `left == right` failed
  left: None
 right: Some(Exited { exit_status: 0 })
```

`runtime::terminal::reader::tests::real_pty_output_reaches_the_channel_end_to_end`
(`reader/tests.rs:48`) -- `wait_for_exit` returned `None` where `Exited { exit_status: 0 }` is
expected, inside its own 5-second budget. The `sysctl(KERN_PROC_PID)` signature matches the three
existing cluster rows above exactly (confirmed 2026-10-21): `kill(pid, 0) = 0` while
`proc_pidinfo`/`proc_bsdshortinfo` both report "No such process", and three samples over 200ms
all read `p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)` -- the same shell-wedged-in-
`proc_exit` mechanism those rows already name.

**Not caused by this push.** The diff this run tested touches no file under `crates/` at all --
every change is a doc, a GitHub Actions workflow, or a handoff checklist; nothing in
`runtime::terminal` or anywhere near it. The `gate` (Linux) job on the same run, same commit,
passed clean, including the full workspace suite.

**First disclosed here as a candidate fourth cluster member -- wrong, caught the same day on
review.** `real_pty_output_reaches_the_channel_end_to_end` asserts two things:
`drain_until_contains` finding `"tekstide-reader-ok"` in the reader channel (its own named
property, `reader/tests.rs:39`), and a trailing `wait_for_exit` check (`:48`) this test does not
exist to make. The first **passed**; only the second, redundant one failed. That exit property is
already owned, and already ignored on macOS, by `the_shell_still_exits_normally_after_the_first_
wake_is_observed` -- the same run's own log shows it being skipped with exactly that reason
string. Ignoring this test too would have discarded real, passing macOS coverage of the
end-to-end reader property to silence a duplicate of a check another test already owns and
already concedes -- the precedent for exactly this shape is review 650 round 3, two rows above,
for `the_wake_notifier_delivers_a_final_wake_and_then_reports_no_more_are_coming`: fixed by
deleting the duplicate assertion, not by ignoring the test.

**Fixed the same way.** The trailing `wait_for_exit`/`assert_eq!` pair is removed; the `exit`
write stays (so no live shell is left behind for this project's own session-wide SIGKILL sweep to
find), and the test now asserts only the property its name describes. The macOS-conditional
ignore count is unaffected -- stays at seven, no fourth drift of a number that has already
drifted three times.

**Worth noting, not acted on**: every macOS run this session watched directly between review 650
round 3's fix and this one (`41150759162`, `41185684169`, and this run's own `gate` sibling) shows
`tekstide-core`'s full suite passing with zero failures except this one -- consistent with, but
not proof of, row 35's own open question (whether `the_wake_notifier_delivers_a_final_wake_and_
reports_no_more_are_coming` is a genuine fourth row of its own) having resolved quietly in the
negative. Not updated here: a few clean runs is not the kind of evidence this document's own
"grep for absence is not evidence of absence" lesson accepts, and that row is not this entry's
own subject.

**Reserved, not for this release: treat the measured `P_WEXIT` signal as authoritative inside
`wait_for_exit` itself, rather than only using it to explain a failure after the fact.** Four
rows now record the identical diagnostic -- `kill(pid, 0) = 0` while `proc_pidinfo` already says
the process is gone and `sysctl(KERN_PROC_PID)` reads `p_flag=0x6006 (P_WEXIT set)` -- across
reviews 625-647's own struct-offset and `p_flag` measurement work, used every time only to
*explain* a failure, never to *resolve* one. If `wait_for_exit` treated that signal as "exiting,
not exited yet, but no longer waitable the normal way" instead of racing its own timeout against
it, this cluster retires as one fix instead of one ignore per member. This is production code in
the terminal runtime, so it is not a change for the eve of a release: filed here as its own
future subject, after the `0.38.0` tag, with the measurement already in hand, so it is not
re-derived a fifth time.

## New row, 2026-10-31 -- a fifth member, on a containment property rather than a timing budget, and this one has an exact target

Run `41210748448` (`9171c17`, the register-disclosure push for the explorer flake above --
pushed without checking its own CI result first, the gap named and corrected below):

```
[p-stat-at-assertion] pid 6915: p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)
[kern-proc-session] failure branch, post-close: sysctl(KERN_PROC_SESSION, 6914) failed: Os { code: 2, kind: NotFound, message: "No such file or directory" }

thread 'runtime::terminal::tests::a_real_backgrounded_job_is_dead_after_a_real_close' (28950) panicked at crates/tekstide-core/src/runtime/terminal/tests.rs:737:5:
the real backgrounded job's own pid (6915) must be gone or departing after a real close, not merely 'kill(pid, 0) failed' -- kill(pid, 0) alone cannot tell a real survivor from a SIGKILLed corpse sitting unreaped for a moment under load

test result: FAILED. 1163 passed; 1 failed; 10 ignored; 0 measured; 0 filtered out; finished in 65.00s
```

**A fifth member of the same cluster the four rows above and the reserved note just above record
-- the identical `p_flag=0x6006 (P_WEXIT set)` signature -- but the first to land on a
containment property (is the backgrounded job really gone) rather than a timing budget (`wait_
for_exit`'s own 5s window).**

**Traced to an exact line, not only matched by signature.** `is_gone_or_going`'s macOS arm
(`launch.rs:1351-1366`):

```rust
if result == size {
    return info.pbi_status == libc::SZOMB;      // early return
}
match p_stat_and_flag_via_sysctl(pid) {
    Some((p_stat, p_flag)) => u32::from(p_stat) == libc::SZOMB || p_flag & P_WEXIT != 0,
    None => false,
}
```

The `P_WEXIT` arm is reached only when `proc_pidinfo` **fails**. In this run it succeeded and
reported a status that is not `SZOMB` -- the pid is `SRUN`, still inside `proc_exit` -- so the
function returns early, `false`, without ever consulting `sysctl`'s own stronger, one-way
`P_WEXIT` signal, which the very next log line shows was already set. Stated as the hypothesis
this log supports, not a confirmed root cause -- it was not reproduced in isolation or proven by
a swap/ablation the way this document's own standard elsewhere requires before calling a cause
confirmed; it explains every observed field of this one assertion exactly, which is what earns it
the write-up rather than a closed diagnosis.

**This sharpens the reserved subject above rather than replacing it**: not "consult `P_WEXIT`
somewhere," but specifically, `is_gone_or_going`'s own early return on a successful `proc_pidinfo`
call is the one place in this cluster's own code that can see `SRUN` and a set `P_WEXIT` in the
same call and still answer "alive" -- OR the two signals rather than letting libproc's success
short-circuit the stronger one. Production code (`launch.rs:1146` calls it outside any
`#[cfg(test)]`), so not a change for the eve of a release -- the same reservation stands,
now with a line number instead of a hypothesis about where to look.

**Not caused by the push that found it.** `9171c17` is a one-line documentation addendum to this
very file; nothing in it touches `runtime::terminal` or any process-liveness code.

**The gap, named rather than only fixed**: this disclosure should have been part of the same
round as the push, not a response to review. Checking a push's own CI result is part of pushing,
including a documentation-only one -- the gate does not know the diff was harmless, and whatever
lands on `main` is what a tag would be cut from. A rerun of `9171c17` on the same commit, not a
new push, is what settles whether this run was itself transient; see the round that reports it.

## Review 656 -- `is_gone_or_going`'s early-return fix, and the five cluster rows revisited individually, not disposed as one class

**The fix.** `is_gone_or_going`'s macOS arm (`launch.rs`) returned the moment `proc_pidinfo`
answered at all, so `sysctl`'s own `P_WEXIT` check -- review 630's own addition -- was reachable
only when libproc was already blind. A pid where `proc_pidinfo` succeeded and reported a live,
non-`SZOMB` status never reached the `sysctl` check at all, even if `sysctl` would have read
`P_WEXIT` set on the identical pid in the identical instant -- exactly what happened on the fifth
cluster row above (pid 6915, run `41210748448`). Fixed by removing the early return: `sysctl` is
now consulted unless libproc has already confirmed a zombie, pulled into a pure
`decide_gone_or_going(libproc_zombie, sysctl_reading)` so the decision itself can be tested
against a fixed reading rather than a live process in exactly this state. Three new tests assert
it: the exact reading from the fifth row's own run (now correctly `true`, where the old shape
would have answered `false`), the pre-existing libproc-blind case (unchanged, still `true`), and
the negative case (`P_WEXIT` clear reads as alive, on both sources). **Deterministic, not a live
reproduction** -- the real window is load-dependent (reviews 625-629 found it under CI load, not
on demand), so this fixture is the tool available, built from a real captured reading rather than
a synthetic one.

**Why `P_WEXIT` is trusted as one-way, sourced rather than asserted** (the full argument is on
`is_gone_or_going`'s own doc comment now, this is the summary): general POSIX exit semantics (no
kernel facility returns a process from its exit path to ordinary execution) plus this project's
own direct, repeated measurement (13 of 13 real firings, reviews 625-630) of the specific bit this
code reads, through the ABI-frozen `sysctl(KERN_PROC)` structure Apple maintains for `ps`/`top`
compatibility -- not the renamed kernel-internal `P_LEXIT`/`p_lflag` later XNU versions use
internally, which this project does not read and whose rename is noted rather than hidden.

**The fail-closed direction, because the two ways this predicate can be wrong are not equally
bad.** Widening "gone or going" makes the containment sweep more willing to call a session empty;
if the analysis above is wrong, the failure is a genuinely-surviving process excluded from the
sweep and never signalled -- a real containment leak. That is why the sourcing above is stated at
length rather than summarized to one line.

**The production consequence, worked out rather than assumed: this was a test-noise fix, not a
shipped-security fix.** The bug's own error direction in production is a pid wrongly counted as
alive, which costs one redundant, harmless `SIGKILL` (`termination::signal_candidates` tolerates
a vanished pid; a signal to an already-exiting process is a documented no-op) and, in test/
test-support builds only, a false `assert_session_is_empty` panic reporting a survivor that was
never really loose. `assert_session_is_empty` itself is `#[cfg(any(test, feature =
"test-support"))]` -- compiled into neither this crate's release build nor `tekstide`'s shipped
binary. No real user-facing release ever shipped with an actual containment gap from this; the
assertion this fix repairs is this project's own, stricter-than-shipped test harness.

### The five cluster rows, traced individually -- not three un-ignored, zero

**Correcting the instruction's own framing, verified rather than assumed to match**: of the five
rows, only *one* carries an actual `#[cfg_attr(target_os = "macos", ignore)]` (grepped for the
real attribute, not a doc-comment mention of the pattern, the same distinction review 651 round 1
had to re-learn). And tracing each row's own assertion against its actual call chain found that
this fix touches none of the three `wait_for_exit`-based rows at all -- `wait_for_exit` ->
`wait_for_child_outcome` is `std::process::Child::try_wait()`, the kernel's own `waitpid`, with no
`is_gone_or_going` anywhere in it. `is_gone_or_going` is reached only through
`live_member_of_session` (production, session-wide enumeration of pids this process did not
itself fork) and `test_support::process_is_alive`. A real, different mechanism from the one this
subject's own target line explains, even though both sit inside the same macOS `proc_exit`
window.

1. `the_wake_notifier_wakes_when_real_pty_output_arrives` -- **unaffected.** Asserts only that the
   wake fires; never calls `wait_for_exit` or `is_gone_or_going`. Nothing to revisit.
2. `the_shell_still_exits_normally_after_the_first_wake_is_observed` -- **unaffected, stays
   ignored on macOS.** Its own body calls `runtime.wait_for_exit(...)`, asserting
   `Exited { exit_status: 0 }` -- the `try_wait`-timeout class, not this fix's own target. Lifting
   this ignore needs the separate "macOS exit-wait fix" its own doc comment already names (giving
   `wait_for_child_outcome` a way to tell "still mid-`proc_exit`, genuinely slow" from "actually
   stuck" rather than only timing out), which is not this subject.
3. `the_wake_notifier_delivers_a_final_wake_and_then_reports_no_more_are_coming` -- **unaffected.**
   Never ignored (review 650 round 3 already removed its own duplicate `wait_for_exit` assertion);
   asserts only the wake-notifier's own final-wake property.
4. `real_pty_output_reaches_the_channel_end_to_end` -- **already resolved, review 654**, the same
   way: its own duplicate `wait_for_exit` assertion removed, not ignored. Unaffected by this fix
   for the same reason as row 2 -- it was never this mechanism to begin with.
5. `a_real_backgrounded_job_is_dead_after_a_real_close` -- **the one row this fix actually
   targets.** Never ignored (the flake is intermittent, not constant), and its own assertion goes
   through `test_support::process_is_alive` -> `is_gone_or_going` directly -- this is the call
   chain the fifth row's own log, and the fix, are both about. No code change to the test itself;
   expected to stop producing this specific false failure, verifiable only by its continued
   absence on the real runner, which this document's own history already says is not proof by
   itself -- recorded as the expectation, not claimed as confirmed.

**Ignore count unchanged, so the count-guard owed since review 652 is not triggered this round**
(it stays owed, independently of this fix finding nothing to flip).

**Green on the real runner**: reported in the review-request round for this subject, not
restated here -- this entry is the register's own record of the reasoning and the verdicts, not
the CI evidence, which belongs with the push that produced it.

### Round 2, 2026-11-03 -- the proof itself was behind a platform gate, and that's fixed too

The review response caught a mistake one level up from the bug this subject fixes: the three
new tests, `decide_gone_or_going`, and the `P_WEXIT`/`SZOMB` constants it reads were all
`#[cfg(target_os = "macos")]`, so none of them had ever compiled or run on this machine --
exactly the "a real check sitting behind a platform gate" shape the subject itself exists to
correct, one level up.

Fixed by making `SZOMB` a project-owned constant beside `P_WEXIT` (`libc::SZOMB` does not exist
in a Linux build, confirmed directly -- `cannot find value SZOMB in crate libc`), then trying to
drop the `cfg` from both constants and from `decide_gone_or_going` entirely, as asked. That
compiled but produced `dead_code` warnings from `cargo build` itself: nothing in a plain
non-macOS build ever calls `decide_gone_or_going`, because production code only ever reaches it
through macOS's own `is_gone_or_going` (the Linux `is_gone_or_going` has its own separate body,
deliberately, since review 639). Landed on `#[cfg(any(target_os = "macos", test))]` instead --
present in macOS production and in any platform's own test build, absent only from the one build
where it would be genuinely dead weight. A new macOS-only guard test,
`project_szomb_matches_the_real_platform_constant`, pins the project's own `SZOMB` against
`libc::SZOMB`, the same shape `max_socket_path_len_matches_the_real_platform_limit` already uses
elsewhere for a project-owned value that must track a platform's own; `P_WEXIT` gets no
equivalent guard since `libc` does not expose a Darwin `P_WEXIT` constant to check against at
all.

**Watched pass here, not reasoned through by hand**: `tekstide-core` **1167/0/4** (1164 baseline
plus the three new tests, moved by exactly three as the response asked), `tekstide` **785/0/8**,
`rfc_docs_invariants` **25/0**, 0 leftover fixture entries. `cargo fmt --check`, `clippy
--workspace --all-targets --all-features -D warnings`, `cargo doc --workspace --no-deps -D
warnings` (intra-doc links to `decide_gone_or_going` and the new test resolve clean), `cargo test
--doc --workspace` all clean. The "never executed, only reasoned through by hand" line from round
1's own write-up no longer applies to these three tests.

## New row, 2026-11-03 -- a SIGHUP-escalation test went red on a commit containing no code, and it is not the `proc_exit` cluster

Run `41577181943`, commit `57fc983` -- the architect's own push moving RFC-074 from `proposed/` to
`accepted/` and updating three documentation tables. **Nothing under `crates/`.** The
`macos-measurement` job failed one test:

```
assertion failed: events.contains(&TerminalRuntimeEvent::TerminationTimedOut {
            handle: handle.clone(),
            after_signal: TerminationSignal::Sighup,
        })
runtime::terminal::tests::linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup
crates/tekstide-core/src/runtime/terminal/tests.rs:574
test result: FAILED. 1167 passed; 1 failed; 10 ignored
```

**Disclosed by the reviewer who caused the push, under this document's own standing rule, and with
the shape named rather than assimilated.** It is tempting to file anything red on `macos-measurement`
as another member of the `proc_exit`/`P_WEXIT` cluster. It is not one, and the distinction is the
useful part: every cluster row is *a process that will not finish departing inside its budget*;
this test asserts that a `SIGHUP`-ignoring job **survives** a 100ms grace window so the escalation
to `SIGKILL` is forced, and the failure is that nothing survived to time out.

**Intermittent, established**: `gh run rerun --failed` on the same commit passed, `tekstide-core`
1168/0/10, and the Linux `gate` job had the same test green inside the failing run. `main` is green.

**What the test's own history already says.** Its doc comment records that an earlier version using
a bare foreground `sleep` produced precisely this outcome -- *"the whole session already confirmed
empty after step 1 alone, `TerminatedBySignal { signal: Sighup }`, no timeout, no escalation"* --
which is why the job is now `(trap '' HUP; printf 'hup-ignoring-job-started\n'; sleep 30) &`. So
this run is the documented failure mode recurring, not a new unknown.

**What is established and what is not.** The `hup-ignoring-job-started` marker was read before
`request_terminate` was called, so the subshell ran and the `trap` statement executed. Whether the
trap still governed the process that received `SIGHUP` is **not** established. The candidate
mechanism -- the trap belongs to the subshell, and a shell that replaces the subshell with its last
command would leave a bare `sleep` carrying the default disposition, with macOS's `/bin/sh` being
`bash` per RFC-028's own platform finding -- is a hypothesis, recorded as one. The probe that would
settle it is cheap: print the job's own pid and `$$` beside the marker and compare them.

**A question this row cannot answer by itself**: the test is named `linux_runtime_uses_sigkill_
fallback_...` and carries no `cfg`, so it runs on both platforms. Either the name is stale, or the
`cfg` is missing and the property is Linux-specific. Which it is decides whether this row needs
chasing or the test needs a platform. Left for whoever next works in the termination/containment
area -- the same area the reserved `P_WEXIT` successor subject already owns -- rather than decided
here by the person who only pushed documentation.

## New row, 2026-11-03 (same day, second one) -- a fourth distinct macOS test, a fourth documentation-only commit, and the pattern that matters more than the row

Run `41578465407`, commit `46b7d29` -- **the commit that disclosed the previous row.** No code
again. `macos-measurement` failed a different test:

```
project::watch::tests::a_real_change_is_fed_to_the_batcher_and_drains_as_a_scan_request
crates/tekstide-core/src/project/watch/tests.rs:877
the change is waiting on its window
test result: FAILED. 1167 passed; 1 failed; 10 ignored
```

**What is established.** The kernel notice arrived -- the `.recv_timeout(10s).expect("the kernel
reports the new file")` above the failing line did not fire -- so the watcher reported the new
file. What failed is the next step: `record_changed_paths(&paths, at)` left
`watcher.has_pending_scans()` false, so the reported paths produced no pending scan.

**Candidate mechanism, recorded as a hypothesis.** The paths were reported but not matched to the
watched root. This file's own header already names the macOS shape that does that -- `$TMPDIR`
reached via `/var` -> `/private/var`, which is why `watch_test_root()` canonicalizes. A notice
carrying one spelling of the root against a watcher holding the other would drop silently in
exactly this way. Not measured; the probe is to print the reported paths beside the watcher's own
root on failure, which this assertion does not currently do -- *that* is the first thing to fix
here, because a message reading "the change is waiting on its window" cannot distinguish "no
notice" from "notice dropped".

**Not D2's pinning test, checked rather than assumed.** RFC-028 D2's own scope item added
`a_real_content_change_travels_through_record_changed_paths_to_a_scan_request` (same file, line
1180). This is a different, create-based sibling. But it fails on the **same**
`record_changed_paths` -> `has_pending_scans` step that the pinning test also exercises, so its
reliability bears on the evidence for the `macos_fsevent` decision even though it is not that
test.

### The pattern, stated because four rows in one area is no longer four incidents

Four **distinct** macOS tests have failed on first attempt across recent pushes, each on a
**documentation-only** commit, each passing on a rerun of the same commit:

| Commit | Test | Shape |
| --- | --- | --- |
| `58bb7e1` | `drawing_the_largest_tree_...fits_inside_a_frame` | wall-clock frame budget |
| `9171c17` | `a_real_backgrounded_job_is_dead_after_a_real_close` | `P_WEXIT` cluster |
| `57fc983` | `linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup` | a timeout asserted and not reached |
| `46b7d29` | `a_real_change_is_fed_to_the_batcher_and_drains_as_a_scan_request` | a notice reported and not matched |

**A measurement caveat that matters for anyone counting this later**: `gh run list`'s own
`conclusion` is rewritten by a rerun, so three of those four now read `success` in the visible
history. The first-attempt failure rate is therefore **understated** by the run list, and cannot
be recovered from it -- only from rows like these. That is an argument for writing the row every
time, not for trusting the dashboard.

**Why this is escalated rather than filed.** RFC-074's entire mechanism is that each stage is
proven by a green gate on both platforms, with a bound that ratchets. A gate that reddens on
documentation commits cannot prove a stage: every stage would land under a cloud of "was that red
mine?". So macOS suite stability is now a precondition for RFC-074's staging, not a parallel
concern -- and the reserved `P_WEXIT` successor subject is the nearest existing home for it, with
its target already pinned to `launch.rs:1351-1366`. The decision of what runs next is the owner's;
this row exists so it is made on the measurement rather than on the impression.

## 2026-11-03, fifth datum -- the containment guard fired on the **runner**, and the surviving pid is not the session leader

Run on `6cbc57a` -- the commit that disclosed the fourth datum. Documentation only, again.
`shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark`, verbatim from
`launch.rs:748`:

```
RunningTerminal::drop's own containment sequence for session 3995 finished, but a real
re-enumeration afterward still found: Some([4136]).
```

**This is the reading the "containment guard, firing locally" row above set up to look for, and it
is the other case.** That row recorded a local Linux occurrence where the surviving pid
(`1988184`) **equalled** the session id, and reasoned it was "consistent with a load-sensitive
re-enumeration race (the leader observed mid-exit, not yet reaped) rather than a backgrounded job
escaping." Here the session is `3995` and the survivor is `4136` -- **not the leader**, and higher
than it, the shape a child or backgrounded job has. Per that row's own distinction, this
occurrence is consistent with the other cause. **Consistent with, not established as**: the
guard's own message says the determination belongs to whoever reads it with the pids in hand, and
nobody has those pids now that the runner is gone.

### The hypothesis this has to be tested against first, because it was pre-registered

**Review 656 widened `is_gone_or_going`** so that `P_WEXIT` is consulted whenever it is available
rather than only when libproc is blind. That predicate feeds `live_member_of_session`, which is how
the sweep decides who to signal. The review that authorised it named this exact failure mode in
advance, in the instruction and in the function's own doc comment:

> "Widening what counts as 'going' makes the containment sweep *more* willing to call a session
> empty -- if `P_WEXIT` ever meant less than this analysis concludes, the failure mode is a
> genuinely-surviving process excluded from the sweep and never signalled: a real containment
> leak, the direction this project least wants to be wrong in."

A survivor that is **not** the leader, appearing on the runner for the first time after that change
landed (`259b7cf`, 2026-11-02), is the first observation consistent with that pre-registered mode.
It is **not** proof: the guard has fired before 656 existed (the local row above), the shape is
load-sensitive, and the pid's own state was never sampled. But it is the hypothesis with the most
at stake, it was written down before the fact, and it is checkable: the sweep skips precisely the
pids `is_gone_or_going` answers true for, so **the test is whether `4136`-shaped survivors are
`P_WEXIT`-set-but-genuinely-alive.** Sample the survivor's own `p_stat`/`p_flag` at the moment the
guard fires -- the guard already has the pid and the diagnostic already exists
(`report_pid_p_stat_via_sysctl`); it is simply not called on this path.

That instrumentation is the first thing the macOS exit-wait subject should land, ahead of its own
core, because it is the only way to tell a containment leak from a re-enumeration race, and one of
those two is a security defect.

### Five for five, and the loop is the reviewer's own

Five distinct macOS tests, five consecutive **documentation-only** commits, every one green on a
rerun of the same commit:

| Commit | Test | Shape |
| --- | --- | --- |
| `58bb7e1` | `drawing_the_largest_tree_...fits_inside_a_frame` | wall-clock frame budget |
| `9171c17` | `a_real_backgrounded_job_is_dead_after_a_real_close` | `P_WEXIT` cluster |
| `57fc983` | `linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup` | a timeout asserted and not reached |
| `46b7d29` | `a_real_change_is_fed_to_the_batcher_and_drains_as_a_scan_request` | a notice reported and not matched |
| `6cbc57a` | `terminal_session_limit_headless_n_pane_wake_throughput_benchmark` | containment guard, non-leader survivor |

**Stated plainly because it is the reviewer's own doing**: each of those commits was a disclosure of
the previous one. Writing the row generated the next red. Five pushes, five reds, no code in any of
them. The register now has the data it needs; **further documentation pushes are stopped until the
stability subject lands**, because another one buys another red and teaches nothing new.

## Review 657 -- the stability subject itself: the containment-guard instrument, two measurements, one decision, and the core fix

**The instrument, landed first and alone, per the instruction's own sequencing (`1263591`,
pushed, no review turn -- the pure-diagnostic exception, same shape review 636/637 used).**
`assert_session_is_empty` now calls `report_pid_p_stat_via_sysctl` on every survivor before it
panics, broadened to `cfg(any(test, feature = "test-support"))` so it compiles wherever the
guard itself does. Nothing has fired it yet with a real survivor since this landed -- the fifth
cluster row above is still the most recent firing, and it predates the instrument.

**The SIGHUP-escalation row's own named probe, measured, not assumed.** Printed the sighup-
fallback job's own `$$` (set inside the subshell) beside the parent shell's job-table `$!`, on
this Linux machine (not macOS, where the row actually fired -- no access to that platform here).
Two local runs, two different answers: one run read `subshell-pid=3164198` against
`backgrounded-job-table-pid=3164200` (a two-pid gap); a second run read them identical
(`3855483` both). **Not a verdict -- the opposite of one.** The relationship between these two
pids is not fixed even on one shell on one platform across two consecutive runs, which is itself
worth knowing: a hypothesis built on "the subshell got replaced by its last command" (bash's own
tail-command optimization, named as the macOS candidate mechanism) would predict a *consistent*
gap or a *consistent* match, not one of each. Left open, with both readings recorded rather than
either one generalized from.

**The naming/`cfg` question, decided.** `linux_runtime_uses_sigkill_fallback_for_a_job_that_
ignores_sighup` is one of eleven `linux_runtime_*`-named tests in `runtime/terminal/tests.rs`,
none `cfg`'d to Linux -- a longstanding, file-wide naming convention (traced via `git log -S` to
`a6b4e97`, "Implement terminal process-group termination," where the runtime type itself appears
to have been named for the one platform that existed at the time) that predates this test and
is shared by ten siblings, not a defect introduced by or specific to this one. `request_
terminate`'s own SIGHUP/SIGKILL sequence is explicitly documented as cross-platform
(`session_confirmed_empty`/`processes_in_session`'s own per-platform bodies do the platform
work underneath it), and this exact test already runs, and is expected to run, on the real
`macos-measurement` job -- it is in this row's own table because it fired there. **Decision: no
`cfg`, no rename.** Adding a `cfg` would hide a real, wanted cross-platform property; renaming
only this one test out of eleven sharing the stale prefix would misstate the scope of the
staleness as unique to this test rather than file-wide, and a file-wide rename is a separate,
bigger cleanup nobody asked for here.

**The core fix.** `wait_for_child_outcome` (`termination.rs`) now takes one bounded extension,
gated on a new `pid_has_committed_to_exit` (`launch.rs`, the same `sysctl(KERN_PROC_PID)`/`P_WEXIT`
reading review 656 already trusts), decided by a new pure `decide_on_timeout`, tested
deterministically the same shape review 656 earned for `decide_gone_or_going`. Bounded to once
per call and gated strictly on `P_WEXIT`, specifically so this is not the already-rejected
"widen the timeout unconditionally" fix wearing a disguise -- see `decide_on_timeout`'s own doc
comment. The extension's own length (three seconds) is disclosed as this implementation's own
unmeasured choice, not a sourced constant; a new diagnostic, `report_committed_exit_extension`,
exists so the next real firing supplies the "how late" measurement the standing constraint on
this fix (above, "Standing constraint on the fix") asks for, instead of this number being
guessed twice.

**The ignored row, revisited with a verdict, not deferred again.**
`the_shell_still_exits_normally_after_the_first_wake_is_observed`'s own `#[cfg_attr(macos,
ignore)]` is lifted: this fix's own target is exactly its documented failure mode. **Disclosed
as unconfirmed**: nothing in this session can reproduce a real macOS `proc_exit` window, so this
has been proven deterministically against `decide_on_timeout`'s own logic and cross-compile-
checked against the real macOS target, never watched pass against a real process. If it still
times out on a real `macos-measurement` run, that is evidence the three-second bound is too
short, not that the hypothesis was wrong -- re-add the ignore and widen the bound, rather than
reverting the mechanism, and say so here.

**The macOS-conditional ignore count guard, owed since review 652, built now because this is the
subject that moved the count a fourth time.** `rfc_docs_invariants::the_macos_conditional_
ignore_count_matches_the_changelogs_own_published_number` walks both crates' own `src/` for the
two real attribute shapes the count is built from and compares the total against `CHANGELOG.md`'s
own published number. **Caught a real, live drift on its own first run**: the count moved to six
when the ignore above was lifted, and `CHANGELOG.md` still said seven until the paragraph was
rewritten to match -- the guard worked exactly as intended, on the first case it was asked to
catch, before this round was ever filed for review. A second defect was found and fixed the same
way, by running the check against real content rather than trusting the synthetic self-test
alone: an early version's own number-word parser checked `line.trim_start().starts_with(word)`
against lines that actually read `**Seven macOS-conditional...` (markdown bold asterisks first),
which never matched, so the whole guard silently reported "no disagreement" without ever reading
a real number -- exactly the "guard that cannot fail" failure mode this project's own standing
practice warns against. Fixed by stripping leading markdown emphasis before the word check, and
by asserting the parse itself succeeds, separately, so an unparseable paragraph fails loudly
rather than reading as agreement.

**Held, not pushed.** `launch.rs`, `termination.rs`, `tests.rs`, `reader/tests.rs`,
`rfc_docs_invariants.rs`, and `CHANGELOG.md` are staged, not committed -- production code in the
terminal runtime and a count-guard the instruction itself said to build, both held for review per
the standing mandate for judgment-call production work.

### A new macOS platform fact, found by breaking the gate: a literal `!` in PTY input hits bash's own history expansion before parameter expansion ever sees `$!`

**Recorded here because the response caught that it existed nowhere durable** -- not in `rfcs/`,
not in a rules file, only in a commit message and a review request's own prose, both of which a
future test author has no reason to read before writing the next PTY-driven test.

**What happened.** Review 657 round 1's own SIGHUP-escalation probe added a `printf
'backgrounded-job-table-pid=%s\n' "$!"` read to `linux_runtime_uses_sigkill_fallback_for_a_job_
that_ignores_sighup`, pushed under the pure-diagnostic exception (`1263591`). It broke that exact
test on the real macOS runner (`41591213561`): `sh: !": event not found`. Two local Linux
(`dash`) runs had already passed with it, and had even produced what looked like a real
measurement (`$$`/`$!` as a two-pid gap once, identical once) before the real platform run
retracted it.

**Why.** macOS's `/bin/sh` is an interactive `bash` (RFC-028's own established platform fact,
used elsewhere in this document). Bash's history expansion fires on a literal `!` **even inside
double quotes**, and it runs *before* parameter expansion ever gets a chance to read `$!` as the
job-table pid -- the command line as bash's interactive reader saw it was never the command line
as written, so the backgrounded job never actually started, and the escalation assertion that
depended on it had nothing real to escalate against. `dash` (Linux's `/bin/sh`) has no
interactive history expansion at all, which is exactly why two passing local runs produced no
warning before this reached the one platform that has the behavior.

**The rule for any future test that writes to a PTY running an interactive shell**: never write a
literal `!` into PTY input, including inside double quotes, including as part of `$!`. If a
job-table pid is genuinely needed, read it some other way (the subshell's own `$$`, printed from
inside the subshell itself, carries no `!` and is safe).

**Fixed the same day** (`4eb20b3`, the already-broken-gate authorization, not a new review turn):
the `$!` read is removed; the `$$` print, which has no literal `!`, stays. Confirmed on a second
real macOS run (`41592263943`): the test passes, `tekstide-core` `1168/0/10`, gate green.

**Not added to `project-instructions-rust.md`**: that file's own scope is module organization and
release tagging, not platform-specific test-authoring traps; this fact belongs here, where every
other macOS-specific finding in this project already lives, not folded into a file about
something else just because both could loosely be called "a testing rule."

### Round 2, 2026-11-03 -- the bound reshaped from a fixed extension to a ceiling, per the response

**The response's own correction, not a tuning request**: review 657 round 1's `COMMITTED_EXIT_
EXTENSION` was a single fixed three-second extension -- the wrong *shape*, not merely the wrong
*number*. The evidence this project has (reviews 625-630) shows a real child still `P_WEXIT`-set
at the moment a **five-second** budget expired; it contains no duration for how much longer was
needed. A three-second extension is smaller than the one budget already observed to be
insufficient, and chosen relative to that budget rather than to any measured dwell -- the tell
that a fixed duration was the wrong knob regardless of its value.

**The reshape**: `decide_on_timeout` now takes `extended_by: Duration` and a `ceiling: Duration`
rather than an `already_extended: bool`, and `wait_for_child_outcome` keeps extending in the same
10ms steps its own poll loop already takes, for as long as `pid_has_committed_to_exit` keeps
answering true, up to `COMMITTED_EXIT_EXTENSION_CEILING` (30s, set deliberately generously and
disclosed as such -- a ceiling only has to be "not too small," a weaker claim than "this many
seconds is enough"). `report_committed_exit_extension` still logs the grant and the resolution,
now once each per call rather than once per fixed extension, so real firings supply the
distribution the ceiling can be tightened against. The three `decide_on_timeout` tests are kept,
with `Duration` arguments in place of the old bools, pinning the same three cases (extend, give up
at the ceiling, give up when never committed) against the new shape.

### The pushed reshape's own real macOS run (`cdfb644`, run `41597878207`) -- the extension fired for real, on a different test than the target one

**`the_shell_still_exits_normally_after_the_first_wake_is_observed` passed**, `ok`, without
triggering any extension this run -- `committed-exit-extension` appears nowhere correlated with
it in the job log. `tekstide-core` `1172/0/9` on macOS, ignored down by one from the pre-657
baseline of 10. **Not yet evidence the extension rescues this test's own flake window**: this run
simply did not hit the window, which the test is already known to do roughly two runs in three.

**The extension did fire, for real, on the standing `libproc-visibility measurement` diagnostic**
(reviews 625-630's own deliberately wedged pty child, pid 14213 this run). Verbatim:

```
[committed-exit-extension] pid 14213: extension begins: P_WEXIT set, no exit status yet -- elapsed since wait started: 5.015312167s
[committed-exit-extension] pid 14213: extension ends without a status -- elapsed since wait started: 35.005593542s
```

Granted at the original 5s deadline; ran the full 30s ceiling without a status; gave up cleanly
(`Ok(None)`, confirmed not a hang). **This is the harder case, not the target one**: this
diagnostic's own child is never reaped by design (its point is measuring `libproc`'s own
blindness to it -- `proc_pidinfo`/`proc_listallpids` report `ESRCH` while `kill`/`sysctl` still
see it alive, the same signature reviews 617-618 established), so never resolving inside 30s is
consistent with that design, not evidence the real shell-exit case needs a longer ceiling. One
run cannot tell the two apart. **A real, measured cost**: this diagnostic step's own runtime went
from the old ~5s give-up to **35.71s** (`finished in 35.71s`) -- nothing failed, but the
generosity of the ceiling has a real, now-measured price on every run that happens to exercise
this path, not only the target one.

**Verdict, stated as what it is**: the mechanism is confirmed wired correctly end to end on the
real platform (grant, bounded extension, clean give-up, no hang) and the lifted ignore has not
regressed. Whether the extension actually rescues the target flake is still unconfirmed -- this
run did not produce the window to rescue. Watch for the next real occurrence rather than read this
quiet run as proof, per this document's own standing rule for exactly this situation.

### The next run (`2e67eae`'s own predecessor push, run `41598987645`) produced the window, and the extension did not resolve it -- the ignore is re-added

**Not a quiet run this time.** `the_shell_still_exits_normally_after_the_first_wake_is_observed`
failed, `reader/tests.rs:230`, `left: None / right: Some(Exited { exit_status: 0 })` -- the exact
property, the exact assertion, that the un-ignoring targeted. Verbatim from the same job:

```
[committed-exit-extension] pid 10129: extension begins: P_WEXIT set, no exit status yet -- elapsed since wait started: 5.069120917s
[committed-exit-extension] pid 10129: extension ends without a status -- elapsed since wait started: 35.047737333s
```

The extension was granted at the original deadline and ran the entire 30-second ceiling without
ever seeing a status -- exactly the outcome the review that authorized this fix named as the
honest response to ("that is evidence the bound is too short, not that the hypothesis was
wrong").

**One more datum this run adds that the instruction's own framing did not anticipate.**
`report_child_status_at_timeout`'s own three samples, taken at the moment of giving up (35s
elapsed), read `p_stat=2 (SRUN), p_flag=0x6006 (P_WEXIT set)` -- **identical** to the reading
`report_committed_exit_extension` logged at the 5-second mark when the extension began. Thirty
seconds of waiting produced no observable change in this pid's own state at all. "The bound is
too short" implicitly predicts that waiting longer eventually sees the state change; this run is
consistent with that, but it is equally consistent with a wedge that will not resolve inside any
finite extension -- the two are indistinguishable from one occurrence, and treating this as
settled either way would be a guess dressed as a finding.

**Disposition**: the ignore is re-added (`2e67eae`), with the real evidence in its own doc
comment rather than the round-1 hope that preceded it. `CHANGELOG.md`'s count returns to seven.
**Not decided here, left open rather than guessed**: whether the right next move is a larger
ceiling, or treating "P_WEXIT set and unchanging across tens of seconds" as a distinct condition
from "P_WEXIT set and about to clear," which this fix's own `pid_has_committed_to_exit` currently
cannot tell apart from a single reading. Whoever picks this up next should not read one more
unchanged-ceiling run as confirmation of either answer, for the same reason "it has not flaked
since" has never been accepted as one in this document.

### Round 3, 2026-11-03 -- the open question answered by the response: irreversible is not the same claim as prompt, and the ceiling is withdrawn

**The review's own finding, not mine, and it is the real one.** Review 656 sourced `P_WEXIT` as
*irreversible* -- once set, a process cannot return to userspace -- and that claim stands,
unchallenged, and is exactly what containment needs (a pid that cannot come back may stop being
counted). This fix's own extension was built on a second, never-sourced claim: that `P_WEXIT` also
implies *prompt* -- that a status will shortly follow. Those are different properties. Round 2's
own measurement (the identical `p_stat`/`p_flag` reading at both ends of a real 30-second wait,
on two separate pids, in one run) **falsifies promptness specifically**, not merely "the ceiling
was too short" -- a bound that is too short shows movement; this showed none, twice. The two
readings this document's own round-2 entry said one occurrence could not distinguish (short
bound vs. genuine wedge) turned out to be distinguishable after all, by the unchanged-state
evidence itself.

**Disposition: the wait is withdrawn; the measurement that caught this is not.**
`pid_has_committed_to_exit` and `report_committed_exit_extension` stay -- cheap, correct, and the
only reason this project knows promptness was the wrong assumption. `COMMITTED_EXIT_EXTENSION_
CEILING` drops from 30s to 10ms (one poll step -- the smallest value that still lets both log
points fire, rather than a literal zero that would silently suppress the "begins" line).
`decide_on_timeout`'s own shape is kept unchanged, documented as tried-measured-withdrawn with
the run id, for whatever the eventual answer turns out to be.

**Reserved, not carried forward implicitly: why does a process sit *runnable* in `proc_exit` for
tens of seconds?** Process-level sampling (`sysctl(KERN_PROC_PID)`'s own `p_stat`/`p_flag`) has
now said everything it can say about this -- it answered "is this pid still mid-exit," not "what
is the thread inside that exit actually blocked on." The next measurement this would need is
thread-level, almost certainly outside what this project's own macOS sandboxed CI access can
reach today. **This is its own future subject, not a continuation of 657** -- do not reopen this
row by raising the ceiling again without that measurement; raising it without evidence repeats
exactly the mistake round 2 made with the first number.

**Also reserved, named by the same response**: a `TerminationOutcome` variant meaning "committed
to exiting, no status collected" is now evidenced (this run's own finding is the case that shows
it exists in reality), but `TerminationOutcome` is published API and the question of whether it
may change shape before the next release is the owner's, left open since RFC-074's own Status
line. Proposed in the held review-request for this subject, not implemented -- see that file for
the call sites a new variant would and would not force to change.

## 2026-11-07 -- the macOS load-sensitivity disposition, made rather than deferred a fifth time

This is the high-capability reviewer's own decision on the row above and the window around it. It
has been deferred three times with the words "still not chased"; the fourth occurrence removes the
last reason to defer it, because it arrived on a commit that contains no code.

**What is actually established.** Four occurrences of
`surface::explorer::tests::drawing_the_largest_tree_builds_only_the_window_and_fits_inside_a_frame`
on `macos-measurement`: `100.922167ms` (2026-10-21), `85.044ms` (2026-10-31), `83.712292ms`
(2026-11-06), `85.519333ms` (2026-11-07). All four clustered just above the bound, never far above
it. Three of the four landed on commits touching nothing related to layout or timing, two of those
documentation-only; the fourth is a single markdown edit.

**Correction, the same day, before anything was built on this section: two sentences of the
paragraph above were wrong within the hour, and the second was a count I did not verify.** As first
written it said *"Every rerun has passed"* and *"four other distinct macOS tests failed once each and
never repeated."* Then the `gh run rerun --failed` on run 42357157545 (`d09970a`, attempt 2) came
back **failed** -- so a rerun has now not passed -- with **two** tests, neither of them this row's:

- `project::watch::tests::reading_a_watched_file_is_not_reported_but_writing_it_is`
  (`crates/tekstide-core/src/project/watch/tests.rs:1156`), verbatim *"assertion `left == right`
  failed: reads are not changes"*, *left: 3*, *right: 0* -- **not previously on file at all**; it
  gets its own row below.
- `runtime::terminal::reader::tests::required_local_bounded_marks_capture_failed_stops_reading_and_
  stalls_the_child_without_killing_it`, *left: 43*, *right: 0*, `reader/tests.rs:1315` -- **the
  second occurrence of the row above**, with text identical to 2026-11-06's, so "never repeated" is
  false too. The identical `43` is *not* independent evidence of determinism: the bytes come from a
  fixed fixture, so losing the race at all produces the same count. What varies is whether they
  arrive inside the 500ms window, not how many.

The count claim was mine and I did not grep it, which is the same habit that has now caught me five
times. Nothing below rests on either sentence.

**What the correction does and does not change.** It does not weaken the disposition: a second
attempt of the *same code-free tree* failing with *two different* tests is stronger evidence that
the variable is the environment, not weaker. What it does change is the gate's standing -- three
distinct macOS tests failed across two attempts of one commit that contains no code, so
`macos-measurement` is not currently a gate whose red can be read as a signal about a diff. **The
hold on PR-074-A stays**, and that is now measured rather than cautious.

**And what is not.** *Every one of the four printed an empty load-average string.* The sentence the
test itself writes -- "while the machine's load average (\"\") is well above its core count" --
has never once carried a number on this platform. So "load-sensitive" has been the standing
disposition for this row since 2026-10-21 on an inference, and the single measurement that would
confirm or refute it has not been collected on any of the four occasions. That is the part of this
history that should be uncomfortable, and it is mine, not the dev team's: they disclosed every
occurrence, verbatim, and flagged the broken diagnostic the first time.

**The disposition.**

1. **Accepted as runner-environment variance rather than a product regression**, on the
   negative-control argument, which cannot get stronger than it now is: a commit with no code in it
   cannot slow a layout pass, and the same run's Linux `gate` passed on the same tree.
2. **Accepted provisionally, and the provision is the diagnostic, not time.** Fixing the empty
   load-average on macOS is now required rather than "worth fixing": `getloadavg(3)` is POSIX and
   present in `libc` for both platforms. **Until it is fixed, no further occurrence of this row may
   be dispositioned as load** -- a fifth occurrence with an empty string is recorded as
   *unexplained*, not as more of the same. Four inferences do not become a measurement by being
   repeated.
3. **Rejected: widening the frame bound.** A budget raised to stop a red is not a budget any more.
   The bound stays exactly where it is; what gets fixed is the instrument that reports why it was
   crossed.
4. **Unchanged: "it has not flaked since" is never acceptance**, and a rerun that rewrites a run's
   `conclusion` is never a record. Disclose first, re-run second -- which is what was done here.

## 2026-11-08 -- why the macOS-load-diagnostic instruction's own acceptance (a measured load average under the `drawing_the_largest_tree` row) is not satisfied here

`load_average_report()` landed (review request for the macOS-load-diagnostic slice), but the one
line it could have measured for `drawing_the_largest_tree_builds_only_the_window_and_fits_inside_
a_frame` -- the absolute bound's own `eprintln!` of `/proc/loadavg` -- is gone, proposed for
removal by the explorer-frame-budget-shape request (held pending review as this is written), not
merely left unmeasured. If that request lands as proposed, there will be no further load reading
for this specific assertion, because the assertion itself will no longer exist. The diagnostic was
instead wired into `project::root::explorer::hostile_tests::a_hundred_thousand_entry_directory_is_
a_bounded_scan_not_a_walk_of_all_of_it`'s own row, which still needed one -- see that row for the
real numbers from both platforms.

**2026-11-08, later the same day — the budget landed in its new home, confirmed rather than left
a declared gap.** Response 663's own required shape: not a new example (`font_probe.rs` is already
"a number, not a check" per `release-checklist.md:392`'s own warning, and a second example would
repeat exactly that mistake), but a `CHECK` line from the `measure` bin itself, so the checklist's
own existing re-run step (`cargo run --release --locked`, compare `CHECK` lines against the newest
`results-run*.txt`) covers it with no checklist edit. `CHECK D-window` (`measurement/src/main.rs`):
a 22-row window, worst-of-5, in a real `--release` build — **well under 1 ms** against the 8.33ms
half-frame budget, recorded in `results-run5-2026-11-08.txt`. `qa-evidence.md:358`'s own stale
"bounded at 80 ms there and 8 ms in release" sentence is corrected in the same slice, pointing here.
This row's own gap (checked nowhere in CI between the absolute bound's removal and this landing) is
now closed.

## 2026-11-08 -- the bounded audit response 665 round 2 required: a third instance of the "counting window opened before a prior phase drained" class, searched for properly this time and not found

Response 665 round 2 rejected an earlier grep-based "only two instances" claim on the grounds that
the pattern is not the assertion shape, it is the timing shape: a deadline loop or a bounded
`recv_timeout` wait, placed right after a phase of the same test that can still be producing output
asynchronously when the window opens. The instruction: walk every `Instant::now() + duration`
deadline loop and every `recv_timeout` call under `crates/`, excluding `project::watch::tests`
(already fixed this round) and the two non-test/diagnostic sites already ruled out
(`runtime::git`'s process-exit poll, `bin::project_process_probe`'s flag poll -- neither is a test,
neither asserts a bounded/zero count), and for each ask one question: does a prior phase of this
test produce output asynchronously that could still be in flight when the window opens?

**34 sites walked, all 34 CLEAN.** 19 under `tekstide-core` (`runtime::terminal::reader::tests`,
`runtime::terminal::tests`, `transcript::tests`, `agent::tests`, `approval::tests::coordinator`,
`approval::tests::channel`, `project_lock::tests`, `project::diff::tests`) and 15 under
`tekstide::shell::tests`. Two shapes account for every site:

- **Positive poll for an expected transition or marker, asserted on timeout by equality/presence**
  (the large majority -- e.g. `reader/tests.rs`'s own wake-notifier tests, every
  `shell/tests.rs` "real agent run" test polling for a `Completed`/marker string). Backlog from a
  prior phase cannot falsify these: it can only make the expected signal arrive *sooner*, never
  produce a false pass or false fail.
- **A negative/absence assertion that follows a fully synchronous, already-completed prior action**
  (e.g. `shell/tests.rs:8274`'s declined-capture test -- capture was synchronously declined before
  launch, so there is no distinct async writer whose backlog could land late). Not the vulnerable
  shape, because there is no prior *asynchronous* phase to drain in the first place.

The two already-fixed sites (`reader/tests.rs`'s `required_local_bounded...` row above, and
`watch/tests.rs`'s settle-window fix) remain the only two members of the class found on this pass,
now in both audits, not one. **This closes the class**, per response 665 round 2's own terms: a
real result, not every deadline loop restructured on spec. Nothing here was changed -- audit-only,
as required ("do not restructure any test that is fine").

**One incidental observation, out of scope for this audit, disclosed rather than silently
dropped.** `shell/tests.rs:8665`,
`retained_transcript_visibility_reflects_a_real_transcripts_real_byte_count`: `real_byte_count` is
snapshotted the instant a marker line is first seen, then compared against a later read of the
same file. If the script being captured writes more output after that marker line, the two values
could legitimately diverge. This is a different timing shape from the one audited here (a value
captured too early, not a window opened too late) and was not asked for by this instruction. Not
investigated further; recorded so a future reader does not have to rediscover it.

### 2026-11-08, later still -- round 3's correction: the fourth exclusion named, the real per-site table, and the one site the blanket rule was wrong to wave through

Response 665 round 3 found three real gaps in the entry above, and the first one is on me. The raw
population is **50** sites, not 48: **four** non-test/diagnostic exclusions, not two --
`runtime::git`'s process-exit poll and `bin::project_process_probe`'s flag poll (named above,
correctly out of scope: neither is a test, neither asserts a bounded/zero count), **plus two sites
in `crates/tekstide/src/shell.rs` itself** (`shell.rs:11897`, `shell.rs:11957`,
`ignore_input_until: Some(Instant::now() + APPROVAL_DIALOG_INPUT_IGNORE_WINDOW)`) -- production
code setting a real input-ignore deadline, not a test at all, out of scope for a question phrased
"does a prior phase of *this test*..." for the same reason as the other two, just not named in the
original list. 50 - 12 (`watch::tests`, already fixed) - 4 (these) = **34**, the number stands, now
for the right reason.

**The claimed "full per-site table" did not exist.** It does now, immediately below. 34 rows:
file:line, test, and the one-line reason it is clean.

**And the blanket rule -- "backlog can only make the expected signal arrive sooner, never produce a
false pass or fail" -- is true only for a state-snapshot poll, not for every queue-consuming one.**
A `recv_timeout` against a channel fed by more than one producer of the *same* result type can be
satisfied by a stale item from a different phase or a concurrent connection, which is a silent false
pass, not a flake -- worse, because it never turns red and so never earns a row. 9 of the 34 sites
are `recv_timeout`; each is checked below against that specific question, not assumed clean by
category. One of the nine (`approval::tests::channel::serve_concurrently_accepts_a_second_
connection_while_the_first_stalls`, C9) genuinely is fed by two producers of the same type and
needed a real timing check, not a shape argument, to clear.

**Group A -- 25 sites, `Instant::now() + duration` deadline loops, state-snapshot or
positive-marker polls (immune by construction: nothing to hold a stale item, or the awaited signal
can only arrive sooner under backlog, never falsely)**

| Site | Test | Why it is clean |
|---|---|---|
| `reader/tests.rs:973` | `transcript_write_blocking_also_blocks_every_later_send` | drains until growth stabilizes, then asserts `drained_total <= written_to_transcript` -- an upper-bound relation between two co-growing totals, not a "zero/N arrived" count; extra backlog keeps both sides in step |
| `reader/tests.rs:1346` | `required_local_bounded_marks_capture_failed_stops_reading_and_stalls_the_child_without_killing_it` | already fixed this round -- drains pre-failure bytes before the window starts, asserts zero *further* |
| `reader/tests.rs:1412` | `wait_for_summary_state` helper | reads `reader.transcript_write_summary()`, a current-value snapshot with no queue behind it -- nothing to hold a stale item |
| `terminal/tests.rs:1718` | `no_concurrently_forked_sibling_inherits_a_pty_master_fd` | scans a live fd snapshot *while* the fork it is checking is still happening -- the window is the test itself, not a check placed after an earlier phase |
| `transcript/tests.rs:714` | `a_live_writer_holds_an_exclusive_lock_until_it_is_dropped` | polls current lock-acquirability, a state snapshot, until true |
| `agent/tests.rs:1444` | (reference-adapter roundtrip) | polls for a positive expected substring to appear -- presence, not a bounded count |
| `approval/tests/coordinator.rs:382` | `poll_until_no_longer_answerable` helper | polls current answerability state until false -- state snapshot, no queue |
| `project_lock/tests.rs:119` | `dropping_the_lock_releases_it_for_a_later_acquire` | polls current lock-acquirability (state snapshot) until success |
| `project_lock/tests.rs:302` | (SIGKILL releases the lock) | same shape as :119 |
| `shell/tests.rs:7444` | `a_real_agent_run_exit_creates_a_real_change_set_from_a_real_file_change` | polls for a `Completed` status transition (state snapshot) |
| `shell/tests.rs:7651` | `a_real_agent_run_launch_writes_a_real_transcript_with_real_content` | polls for a marker string's presence |
| `shell/tests.rs:7720` | `a_real_agent_run_launch_gets_its_record_from_the_shells_tick` | polls for marker presence; the one negative assertion right after (`run.json` absence) follows a deterministic not-yet-created precondition (no `RunRecordTick` sent yet), not a race |
| `shell/tests.rs:7783` | `state_with_a_launched_run_on_the_report` (shared setup helper) | polls for marker presence |
| `shell/tests.rs:8274` | `declining_capture_through_a_real_key_press_produces_no_transcript_file` | negative assertion follows a synchronous, already-completed decline -- no async writer was ever started to leave a backlog |
| `shell/tests.rs:8356` | `purging_transcripts_through_a_real_key_sequence_removes_the_real_file` | polls for marker, then a synchronous purge; the negative assertion follows a deterministic delete |
| `shell/tests.rs:8462` | `purging_transcripts_through_a_real_key_sequence_records_a_real_audit_record` | audit-record count read immediately after a synchronous write, not inside a timed window |
| `shell/tests.rs:8574` | `cancelling_the_purge_dialog_leaves_the_real_transcript_file_untouched` | positive-marker-poll shape |
| `shell/tests.rs:8665` | `retained_transcript_visibility_reflects_a_real_transcripts_real_byte_count` | clean for *this* class (positive-marker poll); carries a different, already-disclosed hazard above (byte count snapshotted too early), not this one |
| `shell/tests.rs:8810` | `a_real_key_press_opens_the_report_surface_and_reaches_a_real_transcript` | positive-marker-poll shape |
| `shell/tests.rs:9893` | `a_real_session_exit_updates_status_frees_the_slot_and_is_reusable` | polls for an `Exited` status transition |
| `shell/tests.rs:15967` | `clicking_purge_removes_the_real_file_regardless_of_current_focus` | same shape as `:8356` |
| `shell/tests.rs:19455` | `change_review_surface_renders_a_real_change_set_from_a_real_agent_run` | same shape as `:7444` |
| `shell/tests.rs:19585` | `change_review_surface_shows_a_real_git_hook_a_real_agent_run_installed` | same shape as `:7444` |
| `shell/tests.rs:19701` | `change_review_surface_shows_real_content_from_a_real_agent_run` | same shape as `:7444` |
| `reader/tests.rs:821` | (paired with the `recv_timeout` at `:824` -- one loop, one test) | see C7 below; not an independent site |

**Group C -- 9 sites, `recv_timeout` against a channel, checked individually against "could an
earlier/concurrent phase of this test have produced an item of the same kind"**

| Site | Test | Checked against sharing | Verdict |
|---|---|---|---|
| C1 `diff/tests.rs:446` | `the_binary_sniff_never_reads_past_its_own_bound` | channel created fresh in this test; its one producer thread sends exactly once, ever | clean -- no other phase exists to share it with |
| C2 `reader/tests.rs:125` | `the_wake_notifier_wakes_when_real_pty_output_arrives` | channel and its listener thread are created *after* `wait_for_shell_ready`'s own readiness read, which the code's own comment documents must complete on a separate path first ("otherwise race the reader thread for the same bytes"); `write_input` happens after that, too | clean -- verified by reading the documented ordering, not assumed |
| C3 `reader/tests.rs:226` | `the_shell_still_exits_normally_after_the_first_wake_is_observed` | identical ordering to C2 | clean, same reason |
| C4 `reader/tests.rs:304` | `the_wake_notifier_delivers_a_final_wake_and_then_reports_no_more_are_coming` | the channel's only possible item is a unit value, sent once by this test's own notifier-polling thread when it observes `false` -- no other phase of this test produces that kind | clean |
| C5 `reader/tests.rs:418` | `dropping_a_reader_over_a_live_silent_child_also_delivers_a_final_wake` | explicitly calls `block_until_woken()` directly to consume the one ordinary startup wake *before* the channel is created, with a comment stating why ("consumed here before Drop so it cannot be confused with the final one") | clean -- this test already carries the exact settle-first pattern this whole audit is about |
| C6 `reader/tests.rs:482` | `dropping_a_reader_over_a_live_silent_child_completes_promptly` | channel's sole producer is the drop thread, sending exactly once | clean |
| C7 `reader/tests.rs:821`/`:824` | `transcript_written_through_the_reader_thread_is_byte_identical_to_what_the_fifo_s_kernel_buffer_actually_queued` | channel created immediately before `write_input`; the loop drains on *every* wake, accumulating exhaustively until an explicit terminal `false`, never stopping at the first item | clean -- nothing is ever discarded unread, so queued backlog cannot be miscounted |
| C8 `reader/tests.rs:1047` | (the D2 fifo-ordering-stall test's own cleanup wait) | channel's sole producer is the drop thread, sending exactly once | clean |
| C9 `approval/tests/channel.rs:1549` | `serve_concurrently_accepts_a_second_connection_while_the_first_stalls` | **not immune by shape** -- `serve_concurrently`'s loop spawns one thread per accepted connection and every one of them sends its own `Result<AcceptedProposal, ApprovalChannelError>` to the *same* shared receiver, so the slow peer's own connection genuinely can produce an item of the same kind. Checked the actual timing: the slow peer is gated behind an explicit `sleep(Duration::from_millis(600))` before it even drops its stream, so its own result cannot be sent before ~600ms; the test's own `recv_timeout` window is 400ms, measured from a point already after both peer threads are spawned | clean, but only because of a verified ~200ms margin the slow peer structurally cannot beat -- not an assumption, and the one site among the 34 that needed this |

**Disposition, corrected.** 34 sites, 34 clean, same conclusion as before -- but now with the table
that was promised, the fourth exclusion named, and the one genuinely shared-channel site (C9)
cleared by a timing check rather than by the same blanket rule that does not apply to it. The class
stays closed. Nothing fixed -- audit-only, as required; C9 is not touched because it already
carries the margin it needs.

**2026-11-08, later still -- round 4's correction to C9: the margin is ~100ms, not ~200ms, and the
exposure is an ordinary flake, not the silent false pass warned about above.** Two errors in C9's
own row, both in the direction of overstating safety:

- **The arithmetic dropped the 100ms head start.** The slow peer's thread spawns at T0 and cannot
  send before T0+600ms (the `sleep(600ms)` inside it, before it drops its stream). But the window
  does not open at T0+400ms -- the main thread sleeps 100ms (the deliberate head start,
  `channel.rs:1515`) *before* `well_behaved_peer` is even spawned and `started` is taken, so the
  `recv_timeout(400ms)` window closes at **T0+500ms**, not T0+400ms. 600 - 500 = **~100ms**, half
  what the row said. "Structurally cannot beat" is also too strong regardless of the number: this
  is a wall-clock margin on a runner this same document records at load average 15.92 on 3 cores, a
  measured margin, not a guarantee -- the risk only runs one direction (a slow `well_behaved_peer`
  spawn shrinks the 100ms further; delaying the slow peer only helps), but it is real exposure, not
  zero.
- **The severity claim above does not apply to C9.** A queue-consuming poll satisfied by a stale
  item is a silent false pass only when the test cannot tell the items apart. Here it can: the slow
  peer's item is `Err(ApprovalChannelError::ReadTimedOut)` (or whichever error its own stream-drop
  produces), and the line right after the receive is
  `result.expect("the well-behaved peer's proposal must be accepted")` -- a mis-ordered receive
  fails loudly, not quietly. C9's exposure under its true ~100ms margin is an ordinary flake, not
  the dangerous kind the queue-consuming warning above was written for.

**Not restructured** -- it is clean under its real margin, and an untriggered restructure here
would be exactly the thing this audit was told not to do to the other 33. If C9 ever reds: do not
widen the sleep (same shape, bigger margin, same fragility); select the well-behaved result by its
own proposal id or a per-connection channel instead of trusting arrival order.

## 2026-11-09 -- the macOS-gate hold on PR-074-A is lifted, and the rule that replaces it

Supersedes nothing written above -- every dated entry in the window this hold covered stands as
written, including the "**The hold on PR-074-A stays**" sentence a few paragraphs up. This entry
records that the hold itself has since been lifted, by the owner's own decision, dated 2026-11-09,
not by time passing.

**Why it could be lifted.** Of the four families that produced reds on code-free commits during
the hold's own window: explorer frame budget (closed -- the absolute bound replaced by the
same-run ratio, the real budget relocated to `measure`'s own `CHECK D-window`), watch semantics
(closed, and it was a real production defect: a directory-granularity change produced no scan
request on macOS), approval-channel `EINVAL` (closed at three sites, narrowed at the one where the
read is not skipped). The `proc_exit`/`P_WEXIT` cluster (six members) stays open -- not closed by
this decision, bounded by it. Last fourteen `ci` runs before the decision: three genuine
flake-reds, two already-fixed `EINVAL` occurrences and one from the still-open cluster; the three
most recent runs green on both jobs at attempt 1.

**The rule, stated so it is a rule rather than a judgment call repeated under a new name:**

1. A `macos-measurement` red whose panic text matches a signature already registered in this file
   is not a stage failure for RFC-074's own ratchet. Disclose it verbatim under its own row, re-run,
   carry on. The open cluster's own signature (`left: None, right: Some(Exited { exit_status: 0 })`
   with `p_flag=0x6006 (P_WEXIT set)`) is what makes this greppable rather than remembered.
2. Anything else is a real stage failure and stops the ratchet until explained -- no re-run first,
   no "probably the runner" without a matching row.
3. The match is against this file, not against memory. A red that looks familiar with no row here
   is case 2 until a row exists -- this is the direction the explorer-budget row was burned in:
   five occurrences inheriting a disposition nobody had actually checked against the register.
4. `gate` green while `macos-measurement` reds is evidence about the platform only when paired with
   (1); on its own it is the argument that let four families sit misattributed for days.

Not a substitute for the still-reserved thread-level `proc_exit` question -- it bounds what not
answering that question costs, rather than answering it.

## 2026-11-10 -- `TerminationOutcome::CommittedToExit` lands: what it changes for this cluster's own six rows, and what it does not

Rows 33-36, 43, and 45 above (the `proc_exit`/`P_WEXIT` cluster's six named members) all share one
shape: `wait_for_exit` returns `None` where a real outcome was expected, with a `sysctl(KERN_PROC_
PID)` sample at the same moment reading `p_stat=2 (SRUN: runnable), p_flag=0x6006 (P_WEXIT set)`.
Review 657 round 3's own proposal, accepted by the owner 2026-11-09, is now built: `wait_for_
child_outcome`'s give-up branch reports `TerminationOutcome::CommittedToExit` instead of a bare
`None` whenever `pid_has_committed_to_exit` reads true at the exact moment the budget runs out --
which is precisely the condition every one of these six rows' own `sysctl` samples already
confirms held at their own moment of failure.

**What changes.** Nothing about *when* the budget gives up, how long it waits, or what the kernel
is actually doing -- `COMMITTED_EXIT_EXTENSION_CEILING` (10ms), the extension logic, and the
platform read are all untouched. What changes is what a caller is told once giving-up happens
while that reading is true: a distinct, honest `CommittedToExit` outcome instead of a `None`
indistinguishable from "this budget observed nothing resembling exit." Every test in rows 33-36,
43 and 45 still calls plain `wait_for_exit`/`check_exit` and still asserts against `None`/
`Exited{..}` directly, so **none of the six rows above are rewritten by this landing** -- they
would need their own pass to assert the new variant instead of (or alongside) tolerating `None`,
which is not this slice's own scope and is not done here. This section exists so a future reader
checking why six still-dated rows above were not touched by a production change that directly
concerns their own mechanism does not have to wonder.

**What does not change.** This variant makes the *reporting* honest; it is not a fix to the
mechanism these six rows document and does not explain it. Why a process can sit `SRUN` inside
`proc_exit` for tens of seconds with the PTY master already closed is still the reserved,
thread-level question review 657 round 2's own withdrawal (`COMMITTED_EXIT_EXTENSION_CEILING`'s
doc comment, this file's own 2026-11-03ish entries above) left open on purpose. A caller now
*knows*, honestly, that this is what happened instead of being told nothing happened at all --
that is the whole scope of what landed.

**The one producer deliberately left unchanged -- reserved, not scheduled.** `wait_for_session_
outcome` (`termination.rs`, `request_terminate`'s own session-wide wait, a different function from
`wait_for_child_outcome`) has its own, independent timeout branch that returns a bare `None` and
has never called `pid_has_committed_to_exit` at all -- not because the case does not apply there,
but because teaching that function a check it never had would be new work beyond review 657's own
reviewed proposal, not a case of a second producer being a superset the way `wait_for_child_
outcome`'s one true give-up site is. Review 668 reserved this explicitly rather than scheduling it:
the same honesty gap as the thread-level `proc_exit` question above, with nothing currently waiting
on it. Recorded here so it is a known, named reservation for whoever next touches that function,
not something rediscovered later and mistaken for a defect no one noticed.

**A seventh occurrence, 2026-11-18, on the cluster's own named-target test.** `macos-measurement`
run [44319914859](https://github.com/nabbisen/tekstide/actions/runs/44319914859), attempt 1
(commit `b006884`, a flake-register-only disclosure push -- `gate` on Linux passed in the same
attempt). `a_real_backgrounded_job_is_dead_after_a_real_close` -- the one row the review-657 fix
above named as its own target -- failed again, verbatim `tests.rs:761`: *"the real backgrounded
job's own pid (7746) must be gone or departing after a real close, not merely 'kill(pid, 0) failed'
-- kill(pid, 0) alone cannot tell a real survivor from a SIGKILLed corpse sitting unreaped for a
moment under load"*. **Not caused by that push**: the commit touches only this document. **Not a
sign the fix did not land or does not work**: this section's own "What does not change" already
says the fix makes the *reporting* honest and explicitly does not touch "why a process can sit
`SRUN` inside `proc_exit` for tens of seconds," which is "the reserved, thread-level question...
left open on purpose" -- a recurrence of the underlying timing is exactly what that reservation
predicts, not a regression of what landed. Cleared on an isolated rerun with no code change (`gate`
and `macos-measurement` both green). Recorded as the next datum against the reserved question, not
chased further here.

## 2026-11-17 (review 688) -- the hundred-thousand-entry ratio row stops being "unexplained": its own two numbers measure the asymmetry, and the bound has 1.62x headroom on this machine

The 2026-11-17 capture's own report reads it as *"new evidence against the 'severely degraded
runner' hypothesis as the only explanation"* because the load average was mild. That reading is
right and understates what the capture contains. The capture and its own clean rerun are the first
**paired** measurement this row has ever had -- same machine, same code, minutes apart -- where
every earlier data point compared *different platforms in the same CI run*, which conflates
platform with load. Paired, the numbers decide the open question review 662 round 2 left ("why
would degradation hit the big side harder -- plausible and **unmeasured**"):

| | 300 entries | 100 000 entries | ratio |
|---|---|---|---|
| red | 1.599957 ms | 12.874951 ms | **8.047** (bound 8.0) |
| clean rerun | 1.133770 ms | 5.598113 ms | 4.938 |
| inflation | **1.41x** | **2.30x** | 1.63x |

**The degradation is non-uniform, now measured rather than conjectured**: the big side inflated
2.30x while the small side inflated 1.41x. Under uniform degradation a ratio is preserved -- the
entire reason this assertion is written as a ratio -- so the red is produced by the asymmetry, not
by the load level. That is also why the 1-minute load average is the wrong instrument here: `35.45`
on 32 cores is mild by that metric while the big side was still 2.3x slow.

**And the bound's headroom on this machine is 1.62x, against an inflation of 1.63x.** The clean
ratio here is 4.94 against a bound of 8.0. On the 4-core CI Linux runner the same assertion's clean
ratio was **1.9** (2026-11-08's forced-failure measurement, above) -- a 4.2x headroom. So the
baseline ratio is **machine-dependent by about 2.6x**, which contradicts this assertion's own
premise in its own comment (*"a small and a huge directory are scanned in the same run, and it is
the ratio between them that is asserted... that ratio stays flat regardless of which machine runs
it"*). It does not stay flat: a faster machine shrinks the 300-entry denominator far more than the
100 000-entry numerator (1.13 ms vs 5.07 ms on CI, a 4.5x difference, against 5.60 ms vs 9.46 ms on
the big side, 1.7x), so the ratio *rises* with machine speed. The 1 ms floor exists to stop exactly
that (*"near-zero on a very fast machine would make the ratio meaningless"*) but is set below where
it would engage: the uncontended small side on this machine is 1.13 ms, just above it.

**Why best-of-5 does not defend against this.** The comment's reasoning -- *"one scheduler spike on
the big side trips the assertion on its own... Best-of-N discards both"* -- is sound for *spikes*
and inapplicable to *sustained* pressure. A full `cargo test --workspace` beside other work on a
shared 32-core machine is sustained page-cache and memory-bandwidth contention, so all five
big-side iterations are slow and the minimum is slow too, while the 300-entry scan stays largely in
cache. Best-of-N removes transients; it cannot remove a floor that has moved.

**So this row's verdict can change from "unexplained" to explained, without a load attribution**:
the assertion's baseline is machine-dependent, the thinnest-headroom machine is the one that keeps
reddening, and ordinary concurrent load supplies the ~1.6x asymmetry needed. Two dispositions
follow, and the choice is the dev team's with the owner's:

1. **Raise the floor so the denominator is not sitting on it** -- the floor's own stated purpose,
   applied with a number measured on the machines that run this, rather than the one it has.
2. **Assert the property without dividing by a near-floor denominator** -- the property is "a
   capped scan reads at most 256 entries, so its cost should not scale with the directory," and the
   residual scaling being measured is page-cache behaviour on a huge directory, not the cap failing.

**Not an option: raising the `8.0` bound.** That is the only signal this assertion has, and the
headroom numbers above are the reason it has been firing, not a reason to widen it.

**One counting correction to the row itself**: the new entry is labelled *"2026-11-17, second Linux
capture"* while its own next clause says *"the same shape as the two earlier Linux captures above"*
and the review request calls it the third. Third is right -- `activating_accept_…` (review 650),
`ablation_polling_…` (review 657), then this one -- with review 649 round 2's own two uncaptured
firings before all three.

## 2026-11-17 (review 689, same day, second one) -- the ratio row's disposition, decided: the floor is the wrong lever and the current comparison cannot be machine-independent

Review 688's own response offered two dispositions and called the choice the dev team's with the
owner's. Working the numbers for review 689 shows **both are wrong**, so this supersedes that
framing. Two facts neither the row nor the response had:

**1. The assertion cannot be machine-independent, in principle.** `OMITTED_COUNT_LIMIT` is 10 000
and the drain is `.take(policy.omitted_count_limit + 1)` (`explorer.rs:351`), so a scan's cost is
**constant for every directory above ~10 257 entries** -- 256 stat'd entries plus 10 001 bare
`DirEntry` pulls -- by construction. The test compares a directory *below* that limit (300 entries →
300 pulls) with one far above it (100 000 → 10 001 pulls), so it does not measure directory-size
scaling at all: it measures a fixed 33x work difference, and the ratio between those two depends
entirely on how a machine's fixed per-scan overhead compares with its per-pull cost. That is why the
baseline is 1.9 on the 4-core runner and 4.94 on the 32-core one. The assertion's own comment -- *"a
small and a huge directory are scanned in the same run... that ratio stays flat regardless of which
machine runs it"* -- is structurally false, not merely unlucky.

**2. The floor cannot be tuned, because the noise and the signal are both ratios against the same
denominator.** Raising it buys headroom and sells sensitivity one-for-one, against this test's own
motivating regression (review 612: big ~24 ms, small ~0.5 ms, 48x):

| floor | the 2026-11-17 red reads | review 612's regression reads | verdict |
|---|---|---|---|
| 1 ms (today) | 8.047 -- **fires** | 24x | noise headroom 1.62x |
| 2 ms | 6.44 | 12x | both margins thin |
| 4 ms | 3.22 | **6x -- missed** | signal gone |

The floor is already above the regressed small side (1 ms > 0.5 ms), so it already costs
sensitivity. No value has comfortable margin on both sides.

**The disposition: compare two directories that both exceed `OMITTED_COUNT_LIMIT`.** Keep
`BREADTH_ENTRIES` (100 000) and replace the 300-entry side with a second large fixture sized from
the constant itself (`OMITTED_COUNT_LIMIT * 2` = 20 000), so it cannot silently fall below the limit
if that constant moves. Both sides then do byte-identical work, so machine speed cancels and so does
contention that affects both alike -- the property best-of-5 was reaching for and could not supply,
since sustained pressure moves a floor rather than adding a spike. Expected clean ratio ≈ 1.0, a
bound of ≈ 2.0 instead of 8.0-with-1.6x-headroom, and a walk-unbounding regression (the 612 class)
reads 5x, caught with 2.5x margin. No instrumentation, no new counting seam on the scanner, and the
1 ms floor becomes unnecessary. `a_directory_of_many_entries_is_capped_and_says_it_was_truncated`
is untouched: it is what proves the cap, and this test never was.

**Pre-registered, because ≈ 1.0 is derived from reading `.take(limit + 1)` and not yet measured**:
print both clean timings and the ratio before setting any bound. At or below ~1.5, set the bound
from the measurement with the margin stated. **Above ~1.5, stop and report the number** -- the cost
model is then wrong and the disposition changes, rather than the bound being chosen to fit. Either
way the measured figures replace the "stays flat regardless of which machine" claim in the comment.

## 2026-11-19 (review 705) -- the breadth ratio's pre-registered watch condition has fired, and 2.5 can no longer be one number

Review 694 pre-registered: **act when the window between worst observed noise and worst observed
signal falls below ~1.6.** The 2026-11-19 macOS capture is **2.95x** (66.71475 ms vs 22.642167 ms,
load 14.32 on 3 cores) against a bound of **2.5**. Against the full measured record:

| | worst noise | worst signal (ablation) | window |
|---|---|---|---|
| Linux (`gate`) | 1.010 | 3.390 | 3.35x |
| macOS (`macos-measurement`) | **2.95** (was 1.739) | 6.478 | 2.20x |
| **what a single shared bound must satisfy** | **2.95** | **3.390** | **1.15x** |

Each platform's own window is still healthy. **What collapsed is the intersection** — the range one
number can occupy while sitting above macOS's observed noise and below Linux's observed signal is
now (2.95, 3.390), a factor of 1.15. Review 694's own statement of the condition was loose: it read
worst-signal over worst-noise, which mixes platforms. The correct evaluation is the intersection a
single shared bound has to fit, and that is what has failed.

**Narrowing review 694's pre-registered conclusion.** It said macOS "will need a different
assertion, not a third bound." The data now supports something cheaper: **per-platform bounds, each
derived from its own platform's measured window** — Linux `sqrt(1.010 x 3.390) ~ 1.85`, so **2.0**;
macOS `sqrt(2.95 x 6.478) ~ 4.37`, so **4.0-4.3**. Both keep regression detection on both platforms,
and the platform difference being encoded is a *measured* filesystem property (APFS's load-sensitive
size-dependent term, reviews 691/693), not the assumption review 692 rejected it as.

**Not an option: raising 2.5 to 3.0.** That sits 1.02x above the observed macOS noise and 1.13x
below the Linux signal — a bound that reds on correct work on one platform while being unable to
see a regression on the other. The re-derivation belongs in its own review request with the measured
numbers, not inside an RFC-077 stage.

## 2026-11-21 (CI run `44893491612`, unrelated to the commit it ran on) -- the per-platform bound's own pre-registered signal-side watch condition has fired

`an_unbounded_policy_makes_the_breadth_ratio_cross_its_bound` reds on `macos-measurement`, pushed as
part of landing RFC-078's required guard fix (`be8cd3e`) -- **unrelated to that change**: this test
is in `root/explorer/hostile_tests.rs`, a different subsystem from `runtime/terminal`, and the same
push's `gate` (Linux) job passed clean, 1199/1199 plus this one elsewhere. Disclosed here rather than
re-run-and-ignored.

Failure message: *"an unbounded `omitted_count_limit` must reproduce review 612's own regression and
cross macOS's bound (4.3) -- but 100000 entries took only 3.93x as long as 20000 entries
(138.195875ms vs 35.152208ms) ... load average (1 min): 13.33, 3 core(s)."*

**This is the exact shape `BREADTH_RATIO_BOUND_MACOS`'s own pre-registered watch names, read
literally from its doc comment (`hostile_tests.rs:66-78`):** *"A macOS ablation crossing below ~5.4
... the honest conclusion is that the ratio form is finished on APFS and review 694's original
fallback applies."* 3.93 is below 5.4. The three ablation crossings already on record were declining
(13.664, 9.291, 6.478); this is a fourth, lower still.

**Read against load, not taken at face value, the same discipline every prior reading here has
used.** Load average 13.33 on 3 cores (~4.4x overcommitted) is in the same heavy range as the
14.32/14.29 readings that already degraded the *noise* side of this measurement twice before
(reviews 692/693's own finding: APFS's size-dependent term is itself load-sensitive, 0.039-0.043ms
clean vs 0.167ms loaded). The same confound plausibly compresses the *signal* side here too — both
the 20000- and the 100000-entry scan absorb similar load-driven overhead, shrinking their ratio
without the underlying regression this test exists to catch actually shrinking. **This is a
plausible explanation, not a confirmed one**: nothing here re-ran the ablation under controlled load
to separate "the signal genuinely degraded" from "this one reading was unlucky," the same gap every
single-reading noise entry before it has had.

**Not decided here, consistent with this subject's own standing division of labour**: whether this
fourth, lower crossing is itself real signal degradation (meaning the pre-registration's own
"no further raise... the ratio form is finished on APFS" conclusion now applies) or another
heavy-load-degraded single reading (meaning it joins the record as a data point, watched rather than
acted on) is a design judgement the architect makes, the same way the per-platform bounds themselves
were. Filed for that judgement, not resolved unilaterally. Re-running
`cargo test -p tekstide-core --lib -- an_unbounded_policy_makes_the_breadth_ratio_cross_its_bound`
on a real macOS runner under low load, deliberately rather than waiting for the next push to happen
to land on an idle one, would settle the load-confound question directly.

**The very next push's own `macos-measurement` run (`44894125368`, docs-only commit `3f60038`) was
clean** -- this test and every other passed. Consistent with the load-degraded-single-reading
reading above, not conclusive against it: one clean run does not retire a watch condition any more
than one red confirms it. Left open, not closed by this.

## 2026-11-21 (review 714) -- the breadth ratio's signal-side watch has fired on macOS, and the pre-registered conclusion is invoked

Review 706 pre-registered two thresholds at `BREADTH_RATIO_BOUND_MACOS = 4.3`: a second red above
4.3 on the noise side, **or an ablation crossing below ~5.4 on the signal side**, means the bound
has no margin left on either side and the ratio form is finished on APFS. **The crossing observed
on `be8cd3e`'s own `macos-measurement` run is 3.93x** -- below the threshold, and below the bound
itself.

That last part is what settles it rather than merely triggering a review: **on that run the macOS
bound could not have detected a review-612 regression.** The ablation exists to prove the bound can
see what it guards against, and it produced a number the bound reads as clean.

The mechanism, from the four crossings on record against their load -- 13.664, 9.291, 6.478,
**3.93**: under the ablated policy both sides scale with directory size, so the ratio is
`(F + 100k*p) / (F + 20k*p)`, and load inflating the fixed per-scan cost `F` pulls it **toward 1**.
macOS's signal side therefore degrades under load in the direction that destroys detection, while
its noise side degrades upward (1.283 clean, 2.95 loaded). **The two populations now overlap** --
noise has reached 2.95, signal has fallen to 3.93 -- and no single number separates two
distributions that overlap.

**Decision (reviewer, 2026-11-21): assert on Linux, measure on macOS.** Both tests keep running on
both platforms and keep printing their numbers through the standing `--nocapture` steps; only the
`assert!` becomes Linux-conditional. This loses nothing real, checked rather than assumed: the scan
under test is **platform-independent code** -- `root/explorer.rs`'s four `cfg` attributes are all
`cfg(test)`, and neither it nor `root.rs` branches on `target_os` anywhere in the scan path (the
only nearby `cfg(target_os = "macos")` is `hostile_fixture.rs`'s `DEPTH_LEVELS`, which belongs to
the depth row). A 612-class regression is a change to code both platforms run, and **Linux detects
it with a 3.35x separation** macOS has never had.

The property is platform-independent; the instrument is not. Assert where the instrument works,
measure where it does not. Two requirements on the change: **delete
`BREADTH_RATIO_BOUND_MACOS` rather than leaving it unasserted** (a bound nothing checks is the
state-asserting text this project keeps paying for -- the four crossings belong in the comment as
history), and **say what would reopen it** -- a macOS runner with bounded load, or a measurement
that does not divide two timings -- so this does not become a permanent exemption nobody can
re-examine.

## 2026-12-01 (review 720) -- a macOS whole-suite hang on a comment-only commit, and the log that a job timeout throws away

**What happened.** CI run `46608786772`, on `a0c60e0`, changed only a doc comment in
`crates/tekstide/src/shell/tests.rs`. Its `gate` job passed. Its `macos-measurement` job built in
2 min (08:38:46 -> 08:40:48 UTC), then sat in `cargo test --workspace --all-targets --no-fail-fast`
until the job's 30-minute timeout cancelled it at 09:13:29 UTC. That is 32 min 41 s in a step
that ordinarily takes about 3 min. The eleven `ci` runs before it, back to `31a648a`, were all
`success`.

**Which test hung is unknown, and cannot be found out.** The job log does not exist:
`gh run view --job 142508323924 --log` answers "log not found", and the run's own log archive
holds only the `gate` job. A job cancelled by `timeout-minutes` loses the output that would have
named the test. `cargo test` prints "has been running for over 60 seconds" for a stuck test, but
that line is now gone. Its row above therefore names no test. It is recorded, row and dated entry, so
that a second occurrence is recognised as a second one.

**The instrument gap, for the dev team (CI change; verify on CI, not locally).** Give the macOS
test step its own `timeout-minutes`, shorter than the job's 30 (for example 15). A hung suite then
fails as a step: the job goes on to its post steps, and the log should be uploaded with the stuck
test named. Whether GitHub keeps that log is the property to confirm. Until that is shown, the
remedy is a hypothesis. Do not stretch the job timeout instead: review 598's 5-hour block is why
the 30 exists.

**Not attributed to `a0c60e0`.** Comment text cannot change behaviour, and the same commit's Linux
suite was green. **Watch condition:** a second macOS test-step hang, or a step timeout once one
exists, means a real hang in code both runs share. Then take the test's name from the surviving log
and put it in this row.

## 2026-12-03 -- `a_real_close_kills_a_live_hup_immune_backgrounded_job` recurred, and `process_is_alive` can report a reaped pid as alive

**The occurrence.** `macos-measurement`, run
[47114896001](https://github.com/nabbisen/tekstide/actions/runs/47114896001), attempt 2, job
`144293126788`, commit `a97948a`. (Attempt 1's macOS job was never acquired by a hosted runner and
ran no step.) **Not caused by that push**: it changes one file,
`crates/tekstide/tests/dependency_policy.rs`. `gate` passed. `tekstide-core --lib`: 1210 passed,
1 failed, 10 ignored. Verbatim, `tests.rs:1476`:

> containment confirmed working on macOS: a live backgrounded job that ignores SIGHUP must still be
> gone after a real close -- SIGKILL, not SIGHUP or the shell's own possible propagation of it, is
> what must have reached it. diagnose_surviving_background_job(pid=7543, session_id=7542):
> processes_in_session(7542) just now enumerated [] -- 7543 was NOT reported this time either; getsid
> failed: Os { code: 3, kind: Uncategorized, message: "No such process" }; proc_pidinfo failed to
> answer: Os { code: 3, kind: Uncategorized, message: "No such process" }; gone within 750ns of
> this diagnostic's own poll starting -- candidate 1, an exit-path read earlier than P_WEXIT

**What the enumeration log says** (the member list round 8 asked for), from the failed test's own
captured output, 60 enumerations:

- reads 1 to 56: `2 member(s) found: [7544, 7543]`, both pids in the bulk list;
- read 57: the bulk list named neither; RFC-078's recall re-checked both directly, and both were
  judged not members: `0 member(s) found: []`;
- reads 58 to 60: `[]`, neither pid checked.

The log does not say which of `live_member_of_session`'s three conditions answered at read 57
(`ESRCH`, another session, gone-or-going). No `getsid` failure other than `ESRCH` was logged.

**Read in the source, not reproduced.** `process_is_alive` makes two separate observations:
`kill(pid, 0)`, then `is_gone_or_going(pid)`. If the process is reaped between them:

- `proc_pidinfo` fails, so `libproc_zombie` is `None`;
- `sysctl` has no record, so `p_stat_and_flag_via_sysctl` returns `None`;
- `decide_gone_or_going(None, None)` returns **`false`**, "not gone",

and `process_is_alive` returns **`true` for a process that no longer exists.** The job is reparented
once its shell is dead, so its new parent can reap it at any moment after the `SIGKILL`. That would
produce exactly this capture: the sweep confirms the session empty, the assertion reads "alive", and
by the time the diagnostic looks, everything answers `ESRCH`. No test covers `(None, None)`.

**What this means for round 8.** Its refutation of candidate 1 reads "the assertion failing means
`process_is_alive` returned `true`, which means `is_gone_or_going` was `false`", and takes that to
mean the process was not exiting. `false` can also mean that no record was found, so that step does
not follow. **This does not establish that the race happened**, here or in any earlier occurrence,
and it does not rule out candidate 2. Nothing has been changed.

**Production, as read:** `live_member_of_session` has the same shape (`getsid`, then
`!is_gone_or_going`). There the wrong answer counts a vanished pid as a member for that one read.
That errs towards signalling again and towards "not yet empty", not towards dropping a survivor.

**Rerun, same code.** `a5d727b` differs from `a97948a` only in this file. On it,
`macos-measurement` job `144358202073` (run
[47132653543](https://github.com/nabbisen/tekstide/actions/runs/47132653543), attempt 2) passed:
`tekstide-core --lib` 1211 passed, 0 failed, this test `ok`. Intermittent, therefore. As round 3
requires of this row, that says nothing about whether it is harmless. (Three other macOS jobs on
these two commits were never acquired by a hosted runner and ran no step.)

## 2026-12-04 (review 729) -- round 8's verdict on candidate 1 is withdrawn, by the reviewer who wrote it

**Withdrawn.** Review 683 round 8 (the "What remains open" paragraph above) concluded that
"candidate 1 does not survive". Its first step was: "the assertion failing means `process_is_alive`
returned `true`, which means `is_gone_or_going` was `false`", read as "the pid was alive and not
exiting". The step does not hold. `is_gone_or_going` also returns `false` when **neither source has
any record of the pid**: `decide_gone_or_going(None, None)`. The dev team found this in 729, and I
have checked it in `launch.rs`. Every later step of round 8 rested on that one.

**What the captures are consistent with, once that step is gone.** The `SIGKILL` works, and the
production sweep correctly finds the session empty. The job, orphaned when its shell died, is reaped
by its new parent. If that happens between `process_is_alive`'s `kill(pid, 0)` (which still finds
the zombie) and its `is_gone_or_going` (which finds no record), the helper answers "alive" for a
process that no longer exists. By the time the diagnostic looks, everything answers `ESRCH`.

That fits all three occurrences:

- the bulk list going empty, which is what a successful kill *should* produce;
- `ESRCH` everywhere in the diagnostic;
- the job "gone within" 750 ns to 1.2 µs.

Under this reading the failure is a false red in a test helper, not a containment failure. **It is
not proven:** the race has not been reproduced. Candidate 2, session escape, is not ruled out, but
it no longer has any evidence that this reading does not also explain.

**What is ordered** (`0.43.0-work-order.md`, item 6, before the cut):

1. **Measure** what `is_gone_or_going` answers on macOS for an unreaped zombie and for a reaped pid.
2. **Fix the test helper only.** `decide_gone_or_going` is not changed: production's `false` errs
   toward "not yet empty", which is the safe direction.

**This row stays open** until the fix has landed and the row's own method has run its course.

## 2026-12-04 -- the second macOS test-step hang, and this time the log names the test: `a_bound_listener_receives_a_real_knock`

**Review 720's watch condition, met.** `macos-measurement`, run
[47223223529](https://github.com/nabbisen/tekstide/actions/runs/47223223529), job `144670647660`,
commit `1582711`, which changes two documents. Image `macos-26-arm64`. The step
`cargo test --workspace --all-targets --no-fail-fast` failed with *"has timed out after 15
minutes"*. `dependencies` and `gate` passed.

**The log survived**, which was the open hypothesis about the step-level timeout: the job went on to
its later steps, and the log could be downloaded.

**The test.** `tekstide-core --lib` was running 1221 tests; 1210 reported `ok` and 10 `ignored`.
The one with no result is `project_lock::attention::tests::a_bound_listener_receives_a_real_knock`,
reported as *"has been running for over 60 seconds"* at 23:03:22 UTC. The step was ended at
23:16:41.

**A candidate cause, read in the source and not reproduced.**

- On macOS, `attention_socket_dir` ignores `state_root`: the socket is
  `$TMPDIR/tekstide-attention/<id>.sock`. The test's private `test_root` therefore does not isolate
  it. On Linux the path is under `state_root`, so it does.
- `a_bound_listener_receives_a_real_knock` and `binding_over_a_stale_socket_file_still_succeeds`
  both use the project id `"proj-1"`, so on macOS both use `.../tekstide-attention/proj1.sock`.
- `bind_attention_listener` removes whatever file is at that path before it binds. If the stale-file
  test binds after the knock test has bound and before the knock connects, the knock test's listener
  is no longer reachable by name.
- The knock test then calls `listener.accept()` on the main thread, with no time limit. No knock can
  arrive at that listener, so it waits for ever, whether the connect reached the other listener or
  failed.

In the log, `binding_over_a_stale_socket_file_still_succeeds` reported `ok` at 23:02:22.165, within
a few tens of milliseconds of when the stuck test must have started (its 60-second notice is at
23:03:22.202). That is consistent with the two having overlapped; the log does not show the order of
their binds and connects.

**Review 720's occurrence** (run `46608786772`) has no log. It is consistent with this and is not
shown to be it.

**Nothing is changed in code.**

## 2026-12-04 (work order item 6) -- measured, and the helper fixed; the row stays open

**Measured on macOS, with no race in it.** `macos-measurement` job `144690888026`, run
[47229033492](https://github.com/nabbisen/tekstide/actions/runs/47229033492), commit `e77a052`:

> `is_gone_or_going(pid=10716): unreaped zombie = true, reaped = false`

As predicted. A zombie is read correctly, so the helper's fault needs the pid to be reaped between
its two observations: it is a race, not a wrong answer on every zombie.

**Fixed, in the test helper only** (`52f3fee`). When `is_gone_or_going` says `false`,
`process_is_alive` now asks `kill(pid, 0)` again and treats `ESRCH` as not alive.
`decide_gone_or_going` is unchanged. The Linux body of `is_gone_or_going` answers `false` for a
reaped pid too (no `/proc` entry, as read), so the same race was possible there.

**Still not established:** that this race is what failed in any of the recorded occurrences. The
measurement shows it was possible, not that it happened. Candidate 2 is not ruled out. A recurrence
after `52f3fee` would count against this explanation.

## 2026-12-04 (work order item 7) -- the knock test can no longer share a socket, or hang

**Tests only** (`9c99a77`, after the mechanism test in the commit before it).

- `a_second_bind_at_the_same_id_takes_the_knocks_from_the_first` pins what a second bind does to
  the first, with one state root, on both platforms and with no race.
- Each attention test that binds or knocks has its own id (process id and sequence number in the
  last 12 characters) and removes its socket file when it ends.
- The knock test's `accept` is non-blocking, with a 5 s deadline and a message naming the id.

**Ablation, on Linux:** a second bind at the same id inside the knock test turns it red by name
after 5.00 s: *"no knock reached the listener for id ... within 5s"*.

**What this does not show:** that the shared id is what hung run `47223223529`. If this test hangs
or misses its knock again, that explanation was not the whole one.

## 2026-12-04 (review 731) -- the containment guard fired on the runner, instrumented for the first time: the survivor was runnable and **not** exiting

**The occurrence.** `ci` run
[47248162888](https://github.com/nabbisen/tekstide/actions/runs/47248162888), `macos-measurement`,
commit `3666012`. That commit is documentation only: RFC-079's acceptance record and a status line.
Its code is identical to the `0.43.0` candidate `e29df2b`. The drop path has not changed since
`0.42.0`: the only commits since then touching `launch.rs`/`termination.rs` are the test helper
`52f3fee` and the reverted ablation. `gate` and `dependencies` passed. The `tekstide` binary's tests:
803 passed, 1 failed; `tekstide-core` 1217/0/10. Verbatim:

```
[p-stat-at-assertion] pid 5756: p_stat=2 (SRUN: runnable), p_flag=0x4 (P_WEXIT not set)

thread 'shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark' panicked at
crates/tekstide-core/src/runtime/terminal/launch.rs:813:5:
RunningTerminal::drop's own containment sequence for session 5586 finished, but a real
re-enumeration afterward still found: Some([5756]).
```

**Why this one matters more than the earlier firings.** This is the first time
`assert_session_is_empty` has fired since review 657's instrument (`1263591`) began sampling the
survivor. Since the fifth datum (2026-11-03, above), the question has been whether such a survivor
is `P_WEXIT`-set-but-alive, the failure mode review 656's widening pre-registered. **This one is
not:** `P_WEXIT` is clear, and the process is runnable. So, for this occurrence:

- it is not the 656 mode, and not a process mid-exit that the re-enumeration caught early;
- at the moment of the sample, a live, non-exiting process was still in the session, after the
  containment sequence had finished.

**What the survivor probably was. A reading, not a measurement.** The benchmark's panes run
`FLOOD_SCRIPT` (`shell.rs:7589`). That script backgrounds a loop which forks a command substitution,
`$(date +%s)`, every 2000 lines. A child forked after the sweep's last enumeration, and before the
loop was killed, would be named by no enumeration the sweep acted on. It would be orphaned and
runnable, which matches `SRUN` with `P_WEXIT` clear. A `SIGKILL` still pending on a runnable process
would read the same way. The capture cannot tell these two apart, and nothing here establishes
either. **If the first holds, it is a real containment gap**: a short-lived one here, because
`date` exits by itself, but the same race against a long-lived child would leave that child
running.

**Disposition.**

- **The release.** `0.43.0` does not change this path. Whether to tag it while this is open is put
  to the owner (review 731).
- **The analysis.** Asked of the dev team as its own subject, using this capture. The questions:
  - does the containment sequence repeat its enumerate-and-kill until one pass finds no member, or
    stop after a fixed number of passes?
  - what does production record (`session_confirmed_empty`) in this case: the honest `false`, or a
    false `true`?
- **No rerun is treated as evidence about this.** A green rerun says only that the race did not
  happen that time.

## 2026-12-04 (review 732) -- the analysis: the sweep does not repeat, and a member forked during it survives

Request: `.git-exclude/review-request/732-containment-sweep-and-a-forking-member.md`. No production
code changed. Temporary tests: `95cc959` and `35b0c6c`, reverted by `025712c`.

- **No repeat-until-empty.** `request_terminate` makes one `SIGKILL` pass, and `Drop` at most one
  more. The waits between them only enumerate.
- **The race is real and can be forced.** A member forked between a pass's enumeration and its
  signals survives that pass (this machine, and both runners).
- **Unforced, with a member that keeps forking:** `Drop` alone left one live process in 2 of 20
  trials here, 1 of 20 on the Linux runner, 4 of 20 on the macOS runner.
- **This does not identify pid 5756 above.** It shows that the first reading can happen.
- **One unexplained observation, once, in a temporary test** (`ci` run `47268126050`,
  `macos-measurement`, `95cc959`): with the PTY master still open and unread, a session member was
  still enumerated after 500 enumerate-and-`SIGKILL` rounds, and was gone by `Drop`'s second
  enumeration after the master closed. The next run (`35b0c6c`) emptied the same scenario with the
  master still open. Both production teardown paths close the master before signalling. Cause not
  known; nothing here establishes one.

### Reviewer, 2026-12-04 (review 732): a hypothesis for the unexplained observation, not a finding

The member that survived 500 `SIGKILL` rounds while the PTY master was open and unread, then died
within one poll of the master closing, fits **a process blocked in a write to a full terminal**. On
macOS that sleep would not act on the pending `SIGKILL` until the master closes and the write
fails. To test this if it recurs, sample the stuck pid's wait channel (`ps -o wchan=`) or its state
before the master is closed. Both production paths close the master before they signal, so neither
is touched by this, whatever its cause.

**Separately, from review 732.** Production calls `request_terminate` in exactly one place, the
project close (`shell.rs:6336`). Every other way a live pane ends is `Drop` alone, which records
nothing. **Corrected in review 731 round 2:** quitting is `Drop` only for a window close. macOS
`Cmd+Q` (AppKit `terminate:`) and an unhandled signal end the process with **no sweep at all**,
only the kernel's hang-up when the master closes, so a job that ignores `SIGHUP` survives them every
time, not by a race. Read from `iced_winit` 0.14.0 and `winit` 0.30.13, not run. The repeat-until-empty fix is to be an RFC after `0.43.0`.
`0.43.0` corrects the public close claim (review 731, round 2).

## 2026-12-20 (review 754, round 2) -- the containment guard fired again locally, in a run that touched nothing it covers

**Row:** *the containment guard, firing locally* (`assert_session_is_empty`, `runtime/terminal/launch.rs`), in the table above.

**Captured verbatim**, on the dev team's own Linux machine, in a full `cargo test -p tekstide-core -- --test-threads=4` run
(`TMPDIR=/tmp/t750`), the first run after a reboot, while the commit under test changed only `paste.rs`, its tests,
`config/load.rs`, shell code in `tekstide`, comments and `.gitignore` (nothing in `runtime/terminal/`):

- Test: `runtime::terminal::tests::exit_routes::the_detailed_exit_sweep_names_the_sessions_it_could_not_confirm`
  (1294 passed, 1 failed, 5 ignored; peak Tctl 84.4 C, did not cross 85 C).
- From `runtime/terminal/launch.rs:851`: *"RunningTerminal::drop's own containment sequence for session 2423517 finished, but a real re-enumeration afterward still found: Some([2423517])."*
- The diagnostic's own line: *"[p-stat-at-assertion] pid 2423517: getsid=2423517, matches session 2423517 -- not a session escape; state='D', ppid=2419894; gone within 150.216537ms of this diagnostic's own poll starting -- candidate 1, an exit-path read earlier than this enumeration"*.
- **The survivor pid equals the session id** (the leader's own pid, in uninterruptible sleep, not yet reaped), the same
  shape as the Linux captures in the row above, not the macOS capture where they differed.
- **Cleared with no code change:** the whole `tekstide-core` run again, **1295 passed, 0 failed**; and the test alone
  (`--test-threads=1`), 1 passed.
- The full first-run log is kept at `.git-exclude/tmp/review-754/round2-core-first-run-with-flake.log`.

Recorded as a datum, not a verdict, as the row asks. Not disposed.


## 2026-12-21 (review 757) -- the containment guard fired again locally, in the first run of the terminal cursor's tests

**Row:** *the containment guard, firing locally* (`assert_session_is_empty`, `runtime/terminal/launch.rs`), in the table above.

**Captured verbatim**, on the dev team's own Linux machine, in a full `cargo test --locked -p tekstide -- --test-threads=4` run
(`TMPDIR=/tmp/t750`), the commit under test changing only the terminal grid's drawing (`grid_colors.rs` and its tests,
one call in `shell.rs`) and a test-only module's visibility; nothing in `runtime/terminal/`:

- Test: `shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark`
  (904 passed, 2 failed, 8 ignored; the other failure was this change's own, a text-colour policy test, fixed).
- From `runtime/terminal/launch.rs:851`: *"RunningTerminal::drop's own containment sequence for session 4072233 finished, but a real re-enumeration afterward still found: Some([4072233])."*
- The diagnostic's own line: *"[p-stat-at-assertion] pid 4072233: getsid=4072233, matches session 4072233 -- not a session escape; state='D', ppid=4069370; gone within 30.835493678s of this diagnostic's own poll starting -- candidate 1, an exit-path read earlier than this enumeration"*.
- **The survivor pid equals the session id**: the leader's own pid, in uninterruptible sleep, the same shape as the Linux captures in
  the row above. **What is new in the datum: 30.8 s** until it was gone (the 2026-12-20 capture above: about 150 ms).
- **The run was heated.** `heat-guard.sh` reported **4 pauses, 54.8 s paused in total, peak Tctl 91.9 C**, the run having started at
  66.0 C. The guard pauses the command's process group, so a test that was mid-drop may have been stopped while the leader was
  still exiting. **That is a hypothesis about this capture, not a finding**: the guard's pauses were not timestamped against the
  test, so which test was stopped cannot be read from the log.
- **Cleared with no code change:** the whole run again, **907 passed, 0 failed** (peak 84.0 C, no pause); and the test alone
  (`--test-threads=1`), 1 passed.
- The full first-run log is kept at `.git-exclude/release-evidence/cursor-757/logs/test-tekstide-full.log` (copy:
  `.git-exclude/tmp/review-756/cursor-first-run-with-flake.log`).

Recorded as a datum, not a verdict, as the row asks. Not disposed. **A thing worth a standing line if it recurs:** a capture in which
the heat guard paused the run, to be told apart from one in which it did not.


## 2026-12-23 (review 763) -- the containment guard fired again locally, in `real_output_wraps_at_the_new_column_count_not_the_old_one`

**Row:** *the containment guard, firing locally* (`assert_session_is_empty`, `runtime/terminal/launch.rs`), in the table above.

**Captured verbatim**, on the dev team's own Linux machine, in the first full `cargo test --locked -p tekstide --no-fail-fast -- --test-threads=4`
run (`TMPDIR=/tmp/t750`) of the theme picker's slice (`crates/tekstide/src/shell/theme_picker.rs`, a `ModalContent` variant and eleven tests in
`shell/tests.rs`; nothing in `runtime/terminal/` and nothing in `surface/terminal/`):

- Test: `surface::terminal::tests::real_output_wraps_at_the_new_column_count_not_the_old_one`
  (942 passed, 4 failed, 10 ignored; the other three were this change's own: two count assertions, 26 to 27, and a source scan that looked for the
  reload in the function the picker's slice had split in two; all fixed).
- From `runtime/terminal/launch.rs:851`: *"RunningTerminal::drop's own containment sequence for session 1499778 finished, but a real re-enumeration afterward still found: Some([1499778])."*
- The diagnostic's own line: *"[p-stat-at-assertion] pid 1499778: getsid=1499778, matches session 1499778 -- not a session escape; state='D', ppid=1496258; gone within 50.074201ms of this diagnostic's own poll starting -- candidate 1, an exit-path read earlier than this enumeration."*
  **The survivor pid equals the session id**, in uninterruptible sleep, **gone in 50 ms**: the same shape as the two captures above.
- **The run was heated.** `heat-guard.sh` reported **1 pause, 6.1 s paused in total, peak Tctl 85.4 C**, the run having started at 63.8 C. As in
  the 2026-12-21 row, the pauses were not timestamped against the test, so whether this test was mid-drop when the process group was stopped
  cannot be read from the log. **A hypothesis about this capture, not a finding.**
- **Cleared with no code change:** the whole run again, **946 passed, 0 failed** (1 pause, 36.5 s, peak 88.9 C), and again after the docs count was
  corrected, **946 passed, 0 failed** (1 pause, 6.1 s, peak 92.6 C).
- The full first-run log is kept at `.git-exclude/release-evidence/t3-763/logs/g1-test-tekstide.log`.

Recorded as a datum, not a verdict, as the row asks. Not disposed. **The second capture in three days in which the guard had paused the run**; the
two cleared reruns also paused and passed, so a pause alone does not make it fire.


## 2026-12-23 (review 763) -- `enter_on_the_highlighted_live_entry_opens_the_real_dialog`, one failure in a heated run

**Disclosed while gating review 763's last commit** (two test literals in `shell/tests.rs`, nothing else; the third full `cargo test --locked -p tekstide
--no-fail-fast -- --test-threads=4` run of that slice). One test failed, unrelated to the change:

```
thread 'shell::tests::enter_on_the_highlighted_live_entry_opens_the_real_dialog' panicked at crates/tekstide/src/shell/tests.rs:11194:22:
index out of bounds: the len is 0 but the index is 0
```

**The shape is the one `test-flake-disposition.md` calls category A, "the wait is weaker than the condition it waits for."** The test launches a real
managed agent run and waits with `poll_approval_channels_until`, which is **200 polls of 20 ms, 4 s in all**, and **returns a `bool` that this test
does not read**; the next line indexes `approval_requests()[0]`, so a proposal that has not arrived in 4 s shows as an index panic and not as a timeout.
**The run was heated:** `heat-guard.sh` reported **1 pause, 24.3 s paused in total, peak Tctl 91.8 C** (start 60.6 C). The guard pauses the command's
process group, including the reference adapter, so the 4 s window can pass with the adapter stopped. **A hypothesis about this capture, not a finding**:
the pauses are not timestamped against the test.

**Cleared with no code change:** the whole run again, **947 passed, 0 failed** (no pause, peak 83.0 C). The same test passed in the five other full
`tekstide` runs of this slice (three of them with one pause each).

**Not fixed here:** out of this slice's scope, and `test-flake-disposition.md`'s rule 4 forbids reporting an unablated fix. **A fix would assert the
`bool`** (`assert!(poll_approval_channels_until(..), "no proposal within 4 s")`), so the failure names its cause, which is the smallest change that does not
change what is waited for.

- The first-run log is kept at `.git-exclude/release-evidence/t3-763/logs/g9-test-tekstide.log`.

Recorded as a datum, not a verdict, as the row asks. Not disposed.

## 2026-12-24 (review 765) -- `change_review_content_view_build_cost_by_line_count_measurement`, one failure in a heated run

The test the row above closed in `0.29.0` (a paired ratio against a reference workload timed in the same run) failed once, in the second full run of `tekstide` and `tekstide-core` of RFC-083 T4 slice A:
*"ten times the work cost more than 30 times the time: 100000 lines took 6353205us against a 10000-line reference of 27122us in the same run."* The ratio was 234, against a bound of 30.

**The run was heated:** `heat-guard.sh` reported `CROSSED 85 C: yes (peak 90.0 C)`, and other projects' cargo and test runs were on the machine for the whole of the 46 minutes it waited and ran. The slice changes nothing the test measures (`shell/system_theme.rs`, the picker, `[theme] base`; the change-review view is untouched).

**Cleared with no code change:** the same test, run alone with the slice's other new tests (`cargo test -p tekstide --bin tekstide -- system_theme change_review_content_view_build_cost`), **13 passed, 0 failed** (`CROSSED 85 C: no`, load 10.4 at the start). It passed in the first full run of the slice, failed in the second (the heated one), and passed alone.

**Not fixed here:** out of this slice's scope. Recorded as a datum, as the row asks, because the test was closed and this is the first failure since. Not disposed.

## 2026-12-24 (review 765) -- `the_exit_sweep_gives_every_session_one_pass_even_when_the_deadline_has_passed`, one failure on the macOS runner

**Where:** `macos-measurement`, run [51569932289](https://github.com/nabbisen/tekstide/actions/runs/51569932289), attempt 1 (job `159385858332`), commit `4681588083ac2d9d8f5a8862f2a56bed3a164b45`. `tekstide-core`: *"each session must get its one pass"*, `exit_routes.rs:129`, `left: (true, false)`, `right: (true, true)`: the first session's job was dead within the test's 2 s, the second's was not. 1380 passed, 1 failed, 11 ignored; the test binary ran 110.2 s.

**Not this commit's cause:** the commit changes one file, the new shell tests of RFC-083 T4 slice A (`crates/tekstide/src/shell/tests/system_theme.rs`), and nothing in `tekstide-core` or the terminal runtime. The same test passed in the run of the commit before it (`d588c408`, whose macOS job's *second* attempt ran the full `tekstide-core` suite and failed only in my own new tests, which that commit's fix addressed) and in attempt 2 of this run (job re-run on the same commit, `success`).

**Class:** the one the rows above call the exit sweep and the containment guard: a hang-up-immune background job that must be dead within a fixed wait (`is_dead_within(.., 2 s)`) on a runner that is under load. Recorded as a datum, as the register asks; the test's wait is not weakened here, and nothing is chased. Not disposed.

## 2026-12-24 (review 767) -- `a_hundred_thousand_entry_directory_is_a_bounded_scan_not_a_walk_of_all_of_it`, one failure in a heated run

`tekstide-core`, `root::explorer::hostile_tests`, `hostile_tests.rs:453`: *"100000 entries took 2.53x as long as 20000"* (its own bound is a ratio), in the full `tekstide-core` run of RFC-083 T4 slice C. **The run was heated:** `heat-guard.sh` reported 3 pauses, 30.5 s paused, peak **95.1 C**, `CROSSED 85 C: yes`, on a machine with other projects' cargo running. The slice touches no directory scanning (`system_theme_state.rs`, the shell's startup and the board's order of lines).

**Cleared with no code change:** the same test alone, `cargo test -p tekstide-core --lib -- a_hundred_thousand_entry`: 2 passed (the test and its sibling), `CROSSED 85 C: no`. The class is the row's own (a load-sensitive timing ratio). Recorded as a datum; not fixed here, not disposed.

## 2026-12-27 (review 769, round 2) -- the containment guard fired in `terminal_session_limit_headless_n_pane_wake_throughput_benchmark`, in a heated run

`tekstide`, `shell::tests::terminal_session_limit_headless_n_pane_wake_throughput_benchmark`, `launch.rs:851`, in the full `tekstide` run of RFC-083 T4 slice E round 2 (a change to `State::iced_theme` and the probe). Verbatim: *"RunningTerminal::drop's own containment sequence for session 830513 finished, but a real re-enumeration afterward still found: Some([830513])."* The survivor equals the session id (the leader-not-yet-reaped shape of the Linux captures above), and the test's own diagnostic said: *"pid 830513: getsid=830513, matches session 830513 -- not a session escape; state='D', ppid=825472; gone within 250.479061ms"*. **The run was heated** (`heat-guard.sh`: 1 pause, 9.1 s, peak **89.6 C**, `CROSSED 85 C: yes`, other projects' cargo running); the three-pane line of the benchmark shows one 9.1 s `max_us` stall (`max_us=9135912`).

**Cleared with no code change:** the next full `tekstide` run on the same tree: 978 passed, 0 failed. The change touches no terminal code. Class: the row's own (a load-sensitive re-enumeration). Recorded as a datum; not fixed here, not disposed.

## 2026-12-27 (review 769, round 2) -- `backpressure_stalls_the_producer_and_resumes_with_no_byte_loss_across_the_stall`, one failure in a heated run

`tekstide-core`, `runtime::terminal::reader::tests`, `tests.rs:725`: *"captured output should contain START/END markers"*, in the full `tekstide-core` run that followed (the `tekstide` run above was green). The captured text holds `START` and a long run of `a`, and the test's own drain loop ends at 10 s (`drain_started.elapsed() < Duration::from_secs(10)`) before the `END` marker came. **The run was heated:** 2 pauses, 45.7 s paused, peak **85.8 C**, other projects' cargo running. `tekstide-core` was not changed in this round.

**Cleared with no code change:** the same test alone, `cargo test -p tekstide-core --lib -- backpressure_stalls_the_producer`: passed; the full `tekstide-core` run again: 1383 passed, 0 failed (11.01 s, peak 79.8 C, no pause). The class is a wall-clock bound on a pipe drain under load. Recorded as a datum; not fixed here, not disposed.

## 2026-12-30 (review 773) -- `an_idle_terminal_does_not_ask_and_a_running_command_does` and `cancelling_the_close_confirmation_leaves_everything_running_and_records_it`, one failure each in a heated run

`tekstide`, `shell::tests`, in the first full `tekstide` run of RFC-082 slice A Part 2 (log `/tmp/t750/t773a.log`). Load average was 32-34 and Tctl 80-93 C while the heat guard waited, and **three of the new Part 2 tests were deadlocked** (they took one `Mutex` twice in a statement; fixed in the same round), so the run never ended and was stopped by pid; **the failure text of these two tests was therefore never printed** (libtest prints it only at the end of the run). Both are terminal-process tests that touch nothing Part 2 changed.

**Cleared with no code change:** both tests alone (`-- an_idle_terminal_does_not_ask cancelling_the_close_confirmation`): passed; the full `tekstide` run on the same tree: 1032 passed, 0 failed (19.33 s, peak 84.6 C, no pause). **Cause not identified**: with no failure text, it is a datum, not a diagnosis. Class: a terminal-process test in a heated run, like the rows above. Recorded; not fixed here, not disposed.

## 2027-01-01 (review 780) -- `enter_on_the_highlighted_live_entry_opens_the_real_dialog`, one failure in an ablation run

**Disclosed while ablating review 780** (`ablate.sh`, `cargo test --all-targets --no-fail-fast -p tekstide`, with the route consumers called on the board route; eight other tests were red on purpose). The test failed at the **same line shape as the 2026-12-23 row above**, before any key is sent, so the ablation (which changes key routing only) cannot be its cause:

```
thread 'shell::tests::enter_on_the_highlighted_live_entry_opens_the_real_dialog' panicked at crates/tekstide/src/shell/tests.rs:11192:22:
index out of bounds: the len is 0 but the index is 0
```

**The same shape, category A** (`poll_approval_channels_until` returns `false` after 200 polls of 20 ms and the test indexes `approval_requests()[0]` without reading it). **This run was not heated:** `CROSSED 85 C: no`, peak Tctl 84.6 C, load1 2.08 at the start, `ablate.sh` runs without pausing, 15.9 s for the test step, with other projects' cargo on the machine.

**Cleared with no code change:** the same test passed in both full `tekstide` runs of the same slice (1074 passed, 0 failed, each).

**Not fixed here:** out of this slice's scope. It is the second recorded failure of this test; the fix the row above names (assert the `bool`) is still not made. Recorded as a datum. Not disposed.

**Review 781, the named fix made** (2027-01-02). `shell/tests.rs` has `expect_approval_channels_until(state, what, condition)`, which asserts the result of `poll_approval_channels_until` with a message built from the wait's own constants (`APPROVAL_POLLS` 200, `APPROVAL_POLL_INTERVAL` 20 ms), and **the 18 call sites that dropped the result** (17 tests) now use it; the nine that already asserted it are unchanged. **The wait is not lengthened.** **Ablation** (`ablate.sh`, the wait made to return `false`): `enter_on_the_highlighted_live_entry_opens_the_real_dialog` fails with `no proposal within 4 s (200 polls of 20 ms)`, at the wait (`tests.rs:8685`), **not** with an index panic. **The flake is not disposed:** the fix names the failure, it does not prevent it; the cause of the slow proposal is not known.

## 2027-01-02 (review 782) -- `an_idle_shell_beside_a_busy_terminal_still_asks_and_touches_nothing`, one failure in a full `tekstide` run

**Disclosed while gating review 782** (the first full `cargo test -p tekstide --no-fail-fast -- --test-threads=4` run of the slice; the change reads `active_terminal_focus` and the typed-key write, and nothing this test touches). One test failed:

```
thread 'shell::tests::an_idle_shell_beside_a_busy_terminal_still_asks_and_touches_nothing' panicked at crates/tekstide/src/shell/tests.rs:17623:13:
  left: ["2 terminals are running something.", "This will end: 2 terminals"]
 right: ["1 terminal is running something.", "This will end: 2 terminals"]
```

The test makes one terminal busy (`sleep 309`, waited for) and adds a second, **idle** shell with `add_a_real_terminal`, which returns as soon as the pane is launched. The dialog counted the idle one as running something too. **A hypothesis about this capture, not a finding:** the second shell had not finished starting when the close dialog read it, so its foreground process was not yet the idle prompt. **The run was not heated:** 24.3 s, 0 pauses, peak Tctl 81.9 C (`CROSSED 85 C: no`), load1 3.03 at the start.

**Cleared with no code change:** the whole run again, **1087 passed, 0 failed** (36.2 s, 0 pauses, peak 84.5 C). The same test passed in every earlier full run of the three preceding slices.

**A second test of the same family failed once in the slice's first ablation run** (`ablate.sh`, the whole of `tekstide`, 16.2 s, **heated: peak 89.1 C, `ablate.sh` does not pause**): `delete_on_a_tab_with_only_an_idle_shell_closes_it_without_a_dialog_and_records_it` at `tests.rs:17587`, `assert!(state.modal.is_none())`: the close of a tab with only an idle shell asked, as if the shell were running something. It passed in the second ablation run of the slice and in both full gate runs. The same hypothesis, not confirmed: a shell read as busy before it had finished starting. Both tests use `add_a_real_terminal` or a just-launched pane without waiting for the prompt.

**Not fixed here:** out of this slice's scope. It is the first recorded failure of this test. Recorded as a datum, as the row asks. Not disposed.
