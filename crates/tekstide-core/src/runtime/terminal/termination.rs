use std::io;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use super::launch::{
    pid_has_committed_to_exit, processes_in_session, report_child_status_at_timeout,
    report_committed_exit_extension, report_pty_responsiveness_at_timeout, session_id_of,
    session_leader_known_to_still_exist,
};
use super::{
    BoundedRuntimeSummary, TerminalRuntime, TerminalRuntimeError, TerminalRuntimeEvent,
    TerminalRuntimeHandle, TerminationOutcome, TerminationRequest, TerminationSignal,
};

/// RFC-043 security document §1: "bound your iterations." A defensive
/// cap, not a realistic limit -- a terminal's own session realistically
/// holds a handful of processes -- so a pathological session can never
/// turn the enumerate-then-signal step below into an unbounded loop.
const MAX_SESSION_SIGNAL_ITERATIONS: usize = 256;

/// RFC-080 D1: how long the sweep, and `wait_for_session_outcome`, wait
/// between one reading of a session and the next.
const SWEEP_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// RFC-080 D2: the second of the two empty readings starts at least this
/// long after the first one ends.
const CONFIRMATION_GAP: Duration = Duration::from_millis(10);

/// RFC-080 D1: the most signals one sweep sends. After that it only
/// observes until its deadline, so a session that keeps forking ends in
/// "not confirmed", never in an unbounded loop.
const MAX_SWEEP_SIGNALS: usize = 4096;

/// Review 657 round 3: **tried, measured, and withdrawn -- not deleted,
/// because its own history is worth more than a quiet revert.** This used
/// to be a real 30-second ceiling (round 2); run `41598987645` is why it
/// no longer is.
///
/// **What round 2 got wrong, named precisely rather than just "too
/// short."** Review 656 sourced `P_WEXIT` as *irreversible*: once set, a
/// process cannot return to userspace. This extension was built on a
/// second claim this project never sourced -- that `P_WEXIT` also implies
/// *prompt*, i.e. that a status will shortly follow. Those are different
/// properties, and round 2's own fix conflated them. Irreversibility is
/// exactly what review 656's containment use needs (a pid that cannot
/// come back may stop being counted); promptness is what this extension
/// needed, and nothing before run `41598987645` had ever measured it.
///
/// **The measurement that falsifies the second claim.** The 30-second
/// ceiling fired twice in that one run (pids `10129` and `13520`), and
/// [`report_committed_exit_extension`]'s own two log points -- the grant
/// at the original deadline and the give-up thirty seconds later -- read
/// `p_stat=2 (SRUN), p_flag=0x6006` **identically** at both ends. Thirty
/// seconds produced no observable change, twice, in one run. A bound that
/// is merely too short shows movement; this showed none. That is not "the
/// ceiling needs to be bigger" -- it is "the process this was built to
/// catch is stuck, not departing-but-slow," which no ceiling, however
/// large, helps with.
///
/// **So the wait is withdrawn; the measurement that caught this is not.**
/// [`pid_has_committed_to_exit`] and [`report_committed_exit_extension`]
/// stay -- cheap, correct, and the only reason this project knows
/// promptness was the wrong assumption. Only the waiting is removed: this
/// ceiling is now effectively zero (one poll step, `10ms`, the smallest
/// value that still lets both log points fire at all, rather than a
/// literal zero that would silently suppress the "begins" line and make
/// the instrumentation look unused). `decide_on_timeout`'s own shape is
/// kept, unchanged, for whatever the eventual answer turns out to be --
/// review 657's own closing question (why a process sits runnable in
/// `proc_exit` for tens of seconds) is a thread-level question a
/// process-level reading cannot answer, reserved as its own subject, not
/// carried forward here by raising this number again without evidence.
const COMMITTED_EXIT_EXTENSION_CEILING: Duration = Duration::from_millis(10);

/// The choice [`TerminalRuntime::wait_for_exit`]'s own
/// `wait_for_child_outcome` makes once its deadline has elapsed without
/// `try_wait` producing a status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TimeoutDecision {
    /// Report `None` to the caller: an outcome this budget did not
    /// observe, not a claim that one will never arrive.
    GiveUp,
    /// Keep polling -- the condition that justified extending still
    /// holds, and the ceiling has not been reached.
    ExtendAgain,
}

/// Review 657: pulled out pure, the same reason review 656 extracted
/// `decide_gone_or_going` (`launch.rs`) -- the real `committed_to_exit`
/// reading behind this choice is a live, load-dependent `sysctl` call
/// that cannot be constructed on demand, so the choice itself has to be
/// exercised against a fixed input instead of waited for. `#[cfg]`-free,
/// unlike `decide_gone_or_going` was before its own round 2: nothing
/// here is platform-specific by the time it reaches this function.
///
/// `extended_by` is how long `wait_for_child_outcome` has already spent
/// past its caller's own `timeout`, re-derived by the caller every poll
/// (`elapsed.saturating_sub(timeout)`) rather than accumulated as a
/// separate counter -- one clock, not two that could disagree.
///
/// **Round 3: the extension this decides was tried, measured, and
/// withdrawn, with the run that withdrew it on record.** Run
/// `41598987645` found `P_WEXIT` holding *irreversibility* (review 656's
/// own sourced claim, unchallenged) but not *promptness* (this
/// extension's own unsourced assumption) -- the same reading, unchanged,
/// at both ends of a real 30-second wait, twice in one run. See
/// [`COMMITTED_EXIT_EXTENSION_CEILING`]'s own doc comment for the full
/// account. This function's own shape is kept exactly as it was proven
/// correct, against the day there is a reason to extend again --
/// `committed_to_exit` alone was never wrong; waiting on it alone was.
pub(super) fn decide_on_timeout(
    committed_to_exit: bool,
    extended_by: Duration,
    ceiling: Duration,
) -> TimeoutDecision {
    if committed_to_exit && extended_by < ceiling {
        TimeoutDecision::ExtendAgain
    } else {
        TimeoutDecision::GiveUp
    }
}

/// Review 657 round 3's acceptance (`TerminationOutcome::CommittedToExit`):
/// what `wait_for_child_outcome` reports once [`decide_on_timeout`] has
/// already said `GiveUp`, pulled out pure for the identical reason that
/// function already is -- the real `committed_to_exit` reading is a live
/// platform call this module cannot construct on demand, so the choice
/// made *from* that reading is what gets tested, against a fixed `bool`,
/// not the reading itself.
///
/// `committed_to_exit == false` is the ordinary give-up: this budget
/// never observed anything resembling a commitment to exit, so `None`
/// stays exactly what it always meant -- an outcome not observed, not a
/// claim that one will never arrive. `committed_to_exit == true` is the
/// case `None` used to fold in by accident: the extension above either
/// ran and then hit its own ceiling, or started and immediately did, and
/// ending the loop does not make that reading stop being true. Reporting
/// `None` there would be exactly the bug this variant exists to fix.
pub(super) fn outcome_for_timeout_giveup(committed_to_exit: bool) -> Option<TerminationOutcome> {
    if committed_to_exit {
        Some(TerminationOutcome::CommittedToExit {
            summary: BoundedRuntimeSummary::new(format!(
                "process has committed to exiting (confirmed via platform process state, not \
                 inferred) but no exit status arrived within the {:?} extension",
                COMMITTED_EXIT_EXTENSION_CEILING
            )),
        })
    } else {
        None
    }
}

impl TerminalRuntime {
    pub fn wait_for_exit(
        &mut self,
        handle: &TerminalRuntimeHandle,
        timeout: Duration,
    ) -> Result<Option<TerminationOutcome>, TerminalRuntimeError> {
        self.wait_for_child_outcome(handle, timeout)
    }

    /// RFC-043 D1/D2: signals the **session**, and nothing else. Every
    /// job-control process group inside it (a user's or an agent's own
    /// `&`) is in scope, **including a `nohup` or `disown` job**: neither
    /// leaves the session. Only a process that left it entirely (`setsid`)
    /// is out of scope, because the session is this routine's boundary. That
    /// is a limit of the close, not an opt-out it offers, and not a gap this
    /// routine tries to close (RFC-043, *Decided 2026-12-07*).
    ///
    /// The sequence RFC-043's own "Decided on acceptance" section
    /// requires, in this order, because the order is the fix (a
    /// SIGKILL-first order destroys the one thing -- the shell itself --
    /// that would otherwise hang up its own jobs cooperatively):
    ///
    /// 1. `SIGHUP` the session leader alone (a single pid, never a
    ///    `-group` target) and wait `hangup_timeout`. An interactive
    ///    shell with job control on (every shell this runtime launches
    ///    has it, `spawn_pty_child`'s own `TIOCSCTTY`) hangs up its own
    ///    background jobs when it is itself hung up -- most of the work
    ///    is done here, by the shell that already knows what it started.
    /// 2. Sweep the session (`sweep_session`, RFC-080 D1): enumerate
    ///    whoever is left, `SIGKILL` each survivor, and repeat until the
    ///    session is confirmed empty or `sigkill_timeout` has passed. Each
    ///    signal is preceded by a re-check that the pid is still a member
    ///    of this session (security document §1: a pid can exit and be
    ///    reused by an unrelated process in the gap between enumeration
    ///    and signalling; leaving an orphan is a bug, killing a stranger
    ///    is an incident. If the check fails, the pid is left
    ///    unsignalled). The leader's own exit status is collected in what
    ///    is left of the same budget.
    /// 3. [`TerminalRuntimeEvent::SessionConfirmedEmpty`] reports what was
    ///    observed (D3), and `true` only by `decide_session_confirmed`:
    ///    never inferred from which signal was sent or which
    ///    `TerminationOutcome` the session leader itself produced.
    ///
    /// RFC-043 D1's own disjunction, response 342: closes the PTY master
    /// (`RunningTerminal::close_master`) before the `SIGHUP` below, the
    /// same half of the disjunction `super::launch::RunningTerminal`'s own
    /// `Drop` already applies. Response 341 found this alone would not have
    /// been *effective* here: this function's real caller
    /// (`crates/tekstide/src/shell.rs`'s project-close path,
    /// `TerminalPane::request_terminate`) used to leave `TerminalPane`'s
    /// own `reader` thread running and undrained for the entire span of
    /// this call, keeping that thread's own independent duplicate of
    /// this same master open throughout -- so this crate's own close
    /// would not have been the last reference, and would not have
    /// triggered a real hangup. `TerminalPane::request_terminate` now
    /// shuts its reader down (`TerminalReader::shutdown`) *before*
    /// calling this function, which is what makes the close below the
    /// last reference. This is a deliberate, recorded cost, not a silent
    /// one: any output the shell produces between that reader shutdown
    /// and its own eventual exit -- including a final line of transcript
    /// capture, if configured for this terminal -- is not read. A
    /// requested close accepting a truncated transcript tail is
    /// preferable to the failure mode this fixes: a busy terminal's
    /// `SIGHUP` being a silent no-op and every job in it reaching
    /// `SIGKILL` instead.
    ///
    /// **Closing the master before the wait below is now load-bearing for
    /// a second, independent reason, reviews 625-629: on macOS, a shell
    /// that has begun exiting (`P_WEXIT` set in its own `p_flag`, measured
    /// directly via `sysctl`) can wedge inside `proc_exit` for as long as
    /// its own PTY master end stays open and unread** -- the tty teardown
    /// has nowhere to put the shell's own final output. Closing the
    /// master here turns that into an immediate `EIO` on the shell's own
    /// side instead of a silent, unbounded wait on ours. Do not reorder
    /// this call to after the wait for tidiness; on macOS that reorder
    /// reintroduces the wedge, and only there, and only sometimes.
    pub fn request_terminate(
        &mut self,
        handle: &TerminalRuntimeHandle,
        request: TerminationRequest,
        hangup_timeout: Duration,
        sigkill_timeout: Duration,
    ) -> Result<Vec<TerminalRuntimeEvent>, TerminalRuntimeError> {
        self.session_mut(handle)?.close_master();
        let session_id = self.session(handle)?.process_group_id;
        let mut events = vec![TerminalRuntimeEvent::TerminationRequested {
            handle: handle.clone(),
            request,
        }];

        if self.signal_session_leader(handle, TerminationSignal::Sighup)? {
            events.push(TerminalRuntimeEvent::TerminationSignalSent {
                handle: handle.clone(),
                signal: TerminationSignal::Sighup,
            });
        }

        if let Some(outcome) = self.wait_for_session_outcome(handle, session_id, hangup_timeout)? {
            self.sessions.remove(&handle.terminal_id);
            events.push(TerminalRuntimeEvent::SessionConfirmedEmpty {
                handle: handle.clone(),
                confirmed: true,
            });
            events.push(TerminalRuntimeEvent::Terminated {
                handle: handle.clone(),
                outcome,
            });
            return Ok(events);
        }

        events.push(TerminalRuntimeEvent::TerminationTimedOut {
            handle: handle.clone(),
            after_signal: TerminationSignal::Sighup,
        });

        let deadline = deadline_after(sigkill_timeout);
        let sweep = sweep_session(
            session_id,
            deadline,
            &mut self.session_mut(handle)?.recalled_session_members,
        );
        if sweep.signals_sent > 0 {
            events.push(TerminalRuntimeEvent::TerminationSignalSent {
                handle: handle.clone(),
                signal: TerminationSignal::Sigkill,
            });
        }

        // The sweep answers for the session. The leader's own exit status is
        // still collected where it always was, in what is left of the same
        // budget.
        if sweep.confirmed
            && let Some(outcome) = self.wait_for_session_outcome(
                handle,
                session_id,
                deadline.saturating_duration_since(Instant::now()),
            )?
        {
            let outcome = if sweep.signals_sent > 0 {
                TerminationOutcome::KilledAfterTimeout {
                    initial_signal: TerminationSignal::Sighup,
                    fallback_signal: TerminationSignal::Sigkill,
                }
            } else {
                outcome
            };
            self.sessions.remove(&handle.terminal_id);
            events.push(TerminalRuntimeEvent::SessionConfirmedEmpty {
                handle: handle.clone(),
                confirmed: true,
            });
            events.push(TerminalRuntimeEvent::Terminated {
                handle: handle.clone(),
                outcome,
            });
            return Ok(events);
        }

        // Step 3, named and run again explicitly rather than relied on from
        // the sweep or the wait above: here, `SessionConfirmedEmpty` rests on
        // these two readings. A grace period expiring with survivors still
        // present reports `false` -- not a hopeful `true` inferred from
        // "SIGKILL was sent."
        let confirmed = confirm_session_empty(
            session_id,
            &mut self.session_mut(handle)?.recalled_session_members,
        );
        self.sessions.remove(&handle.terminal_id);
        events.push(TerminalRuntimeEvent::SessionConfirmedEmpty {
            handle: handle.clone(),
            confirmed,
        });
        let outcome = TerminationOutcome::OrphanedUnknown {
            summary: BoundedRuntimeSummary::new(orphaned_unknown_summary(
                confirmed,
                sweep.confirmed,
            )),
        };
        events.push(TerminalRuntimeEvent::Terminated {
            handle: handle.clone(),
            outcome,
        });
        Ok(events)
    }

    fn wait_for_child_outcome(
        &mut self,
        handle: &TerminalRuntimeHandle,
        timeout: Duration,
    ) -> Result<Option<TerminationOutcome>, TerminalRuntimeError> {
        let started = Instant::now();
        // Captured once, before the loop: review 616's own correction --
        // a diagnostic must not be able to change the result it is
        // diagnosing. `session(handle)?` inside the timeout branch below
        // would add a second, fallible call to a path that is otherwise
        // infallible on every platform except a `#[cfg(test)]` macOS
        // build; reading the pid once here, while the same `?` the
        // `try_wait` call below already needs is the only fallible call
        // left, keeps the production path byte-for-byte what it was.
        let child_pid = self.session_mut(handle)?.child.id();
        // Review 657 round 2: `extending` only gates the two log lines
        // (so the start and the resolution are each logged once, not
        // every 10ms); the bound itself is `decide_on_timeout`'s own
        // `extended_by < ceiling` check, re-derived every iteration from
        // `started`/`timeout` rather than accumulated separately -- one
        // clock, not two that could disagree. See `decide_on_timeout`'s
        // own doc comment for why this is bounded, not a disguised
        // version of the already-rejected unconditional widening.
        let mut extending = false;

        loop {
            if let Some(status) = self
                .session_mut(handle)?
                .child
                .try_wait()
                .map_err(|error| TerminalRuntimeError::Io {
                    summary: BoundedRuntimeSummary::new(format!(
                        "failed to inspect terminal process: {error}"
                    )),
                })?
            {
                self.sessions.remove(&handle.terminal_id);
                if extending {
                    report_committed_exit_extension(
                        child_pid,
                        "resolved during the extension",
                        started.elapsed(),
                    );
                }
                return Ok(Some(outcome_from_exit_status(status)));
            }

            let elapsed = started.elapsed();
            if elapsed > timeout {
                let extended_by = elapsed.saturating_sub(timeout);
                // Read once per iteration, reused below: the owner's own
                // acceptance of the `CommittedToExit` proposal (review 657
                // round 3) requires knowing, at the exact moment this loop
                // gives up, whether that give-up is "never saw a reason to
                // extend" (an ordinary `None`) or "extended on this
                // reading, then the ceiling ran out anyway" (a real,
                // irreversible commitment this budget simply could not
                // wait out). Reading it twice -- once for `decide_on_
                // timeout` below, once more inside `GiveUp` -- would reopen
                // exactly the "one clock, not two that could disagree"
                // problem `extending`'s own comment already states for
                // `extended_by`, against a live `sysctl` call rather than
                // a timer.
                let committed_to_exit = pid_has_committed_to_exit(child_pid);
                match decide_on_timeout(
                    committed_to_exit,
                    extended_by,
                    COMMITTED_EXIT_EXTENSION_CEILING,
                ) {
                    TimeoutDecision::ExtendAgain => {
                        if !extending {
                            extending = true;
                            report_committed_exit_extension(
                                child_pid,
                                "extension begins: P_WEXIT set, no exit status yet",
                                elapsed,
                            );
                        }
                        // Falls through to the ordinary poll sleep below --
                        // the next iteration's own `try_wait`/`elapsed`
                        // check is the next "short step."
                    }
                    TimeoutDecision::GiveUp => {
                        if extending {
                            report_committed_exit_extension(
                                child_pid,
                                "extension ends without a status",
                                elapsed,
                            );
                        }
                        // Review 608/615: a no-op everywhere except a
                        // `#[cfg(test)]` macOS build (see its own doc
                        // comment) -- the last item in 596's triage,
                        // probing whether the child this call is giving
                        // up on is genuinely slow or stopped (`SSTOP`),
                        // right at the moment that distinction would
                        // otherwise be lost.
                        report_child_status_at_timeout(child_pid);
                        // Review 625: a second, independent diagnostic at
                        // the same moment -- re-sending the readiness
                        // probe, not re-deriving the session or touching
                        // the child's own process state, so it carries
                        // none of 618's own hazard. See
                        // `report_pty_responsiveness_at_timeout`'s own
                        // doc comment for why this is safe here.
                        report_pty_responsiveness_at_timeout(self, handle);
                        return Ok(outcome_for_timeout_giveup(committed_to_exit));
                    }
                }
            }

            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The session-scoped replacement for the old `-process_group_id`
    /// polling: returns `Some(outcome)` only once the *session* is
    /// confirmed empty ([`confirm_session_empty`], two readings in a
    /// row), not merely the session leader's own process group -- a backgrounded job in a sibling
    /// group inside the same session is exactly what the old check could
    /// not see. Still collects the leader's own real exit status
    /// opportunistically (`try_child_outcome`), the same as before, so a
    /// clean `Exited`/`TerminatedBySignal` outcome is reported when one
    /// is available rather than always falling back to `OrphanedUnknown`.
    fn wait_for_session_outcome(
        &mut self,
        handle: &TerminalRuntimeHandle,
        session_id: libc::pid_t,
        timeout: Duration,
    ) -> Result<Option<TerminationOutcome>, TerminalRuntimeError> {
        let started = Instant::now();
        let mut child_outcome = None;

        loop {
            if child_outcome.is_none() {
                child_outcome = self.try_child_outcome(handle)?;
            }

            let confirmed = confirm_session_empty(
                session_id,
                &mut self.session_mut(handle)?.recalled_session_members,
            );
            if confirmed {
                // response 340's own zombie fix means this can be
                // reached with `child_outcome` still `None` even though
                // the leader is, in fact, gone: `is_live_member_of_session`
                // excludes a zombie from the enumeration, so the session
                // can read "empty" a few microseconds before this same
                // loop's own `try_child_outcome` call above happens to
                // observe and reap it.
                //
                // **Review 598: this used to fall back to a *blocking*
                // `wait()` here**, reasoning that the only way to reach
                // this point unreaped was exactly that zombie, so the
                // block "returns essentially instantly." That reasoning
                // was correct about the zombie case and wrong about what
                // happens when the "session is empty" reading itself is
                // wrong -- a bug in RFC-028 D5's macOS enumeration port
                // (`getsid` failing was silently read as "not a member"
                // instead of "could not confirm") turned this into an
                // unbounded wait on a live, running shell, and the CI
                // runner it happened on sat blocked for five hours. **A
                // derived boolean must never be trusted into an
                // unbounded block.** One more, non-blocking
                // `try_child_outcome` call instead: a real zombie is
                // caught by it immediately (reaping an already-dead
                // process needs no actual OS-level wait), and a
                // wrongly-"empty" session falls through to the honest
                // `OrphanedUnknown` below instead of hanging.
                if child_outcome.is_none() {
                    child_outcome = self.try_child_outcome(handle)?;
                }
                if let Some(outcome) = child_outcome {
                    return Ok(Some(outcome));
                }
                // Review 632: the session reading "empty" no longer
                // means the leader is gone -- `processes_in_session`'s
                // own `P_WEXIT` exclusion (review 632) can now read
                // "empty" *because* the leader is demonstrably still
                // mid-`proc_exit`, which is correct for the survivor
                // question but means `child_outcome` being `None` here
                // no longer implies the leader's real status will never
                // arrive. Ask the leader's own existence directly,
                // bypassing the survivor question this predicate no
                // longer answers for this purpose: if the kernel still
                // has it, keep polling for the real status rather than
                // reporting a guess; only report `OrphanedUnknown` once
                // the leader is confirmed actually gone.
                if !session_leader_known_to_still_exist(session_id) {
                    return Ok(Some(TerminationOutcome::OrphanedUnknown {
                        summary: BoundedRuntimeSummary::new(
                            "session became empty before the leader's own exit status was \
                             collected",
                        ),
                    }));
                }
            }

            if started.elapsed() > timeout {
                return Ok(None);
            }

            std::thread::sleep(SWEEP_POLL_INTERVAL);
        }
    }

    fn try_child_outcome(
        &mut self,
        handle: &TerminalRuntimeHandle,
    ) -> Result<Option<TerminationOutcome>, TerminalRuntimeError> {
        self.session_mut(handle)?
            .child
            .try_wait()
            .map(|status| status.map(outcome_from_exit_status))
            .map_err(|error| TerminalRuntimeError::Io {
                summary: BoundedRuntimeSummary::new(format!(
                    "failed to inspect terminal process: {error}"
                )),
            })
    }

    /// Signals the session **leader alone** -- a single, positive pid,
    /// never a `-group`/`-session` target. `self.process_group_id` is
    /// also the session id (`spawn_pty_child`'s `pre_exec` calls
    /// `setsid()` before `exec`, making the freshly forked shell both),
    /// so this is the same value under a different name depending on
    /// which fact about it a caller cares about.
    fn signal_session_leader(
        &self,
        handle: &TerminalRuntimeHandle,
        signal: TerminationSignal,
    ) -> Result<bool, TerminalRuntimeError> {
        let session_id = self.session(handle)?.process_group_id;
        if !session_id_may_be_signalled(session_id) {
            return Err(TerminalRuntimeError::Io {
                summary: BoundedRuntimeSummary::new(format!(
                    "refusing to signal unsafe session id: {session_id}"
                )),
            });
        }

        let result = unsafe { libc::kill(session_id, signal_number(signal)) };
        if result == 0 {
            return Ok(true);
        }

        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(libc::ESRCH) {
            Ok(false)
        } else {
            Err(TerminalRuntimeError::Io {
                summary: BoundedRuntimeSummary::new(format!(
                    "failed to signal terminal session leader: {error}"
                )),
            })
        }
    }
}

/// What `request_terminate`'s final arm says. It is reached when the sweep did
/// not confirm before its deadline, and also when it did but the wait for the
/// leader's exit status then ran out. Those are two different events, so a
/// session found empty at the end is described by which one happened.
pub(super) fn orphaned_unknown_summary(
    session_confirmed: bool,
    sweep_confirmed: bool,
) -> &'static str {
    match (session_confirmed, sweep_confirmed) {
        (false, _) => "session still has live process(es) after SIGKILL and the grace period",
        (true, false) => "session confirmed empty only after the grace period had already expired",
        (true, true) => {
            "the sweep confirmed the session empty, but the wait for the leader's exit status \
             then ran out"
        }
    }
}

/// Whether `session_id` may be the target of a sweep or of a signal to a session's leader.
///
/// Not 0, which `kill` reads as the caller's own process group, and not 1, which is `init`'s
/// session on a real machine. A sweep of session 1 would `SIGKILL` every process in it that
/// [`signal_candidates`]' re-check confirms is in session 1, which are exactly the processes this
/// code was never responsible for (`what-containment-must-not-become.md` §1). No terminal has such
/// an id; this is for the day a caller computes one wrongly.
pub(super) fn session_id_may_be_signalled(session_id: libc::pid_t) -> bool {
    session_id > 1
}

/// RFC-080 D2: whether two readings of a session may be reported as
/// "confirmed empty". A reading is `None` when the enumeration failed.
/// Every `confirmed: true` is decided here.
///
/// `confirmed: true` is reported only when two successful enumerations both
/// find no member, the second starts at least 10 ms after the first ends,
/// and no signal was sent between them.
///
/// **What it does not claim.** A process that keeps forking a child and
/// exiting, faster than an enumeration takes, can still go unseen. That is a
/// process working to leave, like one that detaches, and the field claims
/// what was observed.
pub(super) fn decide_session_confirmed(
    first: Option<&[libc::pid_t]>,
    second: Option<&[libc::pid_t]>,
    signal_sent_between: bool,
) -> bool {
    matches!((first, second), (Some([]), Some([]))) && !signal_sent_between
}

/// The one reading the sweep and the confirmation take. `None` is a reading
/// that failed, and it stays `None`: it is never turned into an empty list
/// (RFC-080 D4).
fn read_session(
    session_id: libc::pid_t,
    recalled: &mut Vec<libc::pid_t>,
) -> Option<Vec<libc::pid_t>> {
    processes_in_session(session_id, recalled)
}

/// Takes the second of D2's two readings, [`CONFIRMATION_GAP`] after a first
/// one that has just ended. Nothing is signalled in between.
fn second_reading_confirms(
    session_id: libc::pid_t,
    first: Option<&[libc::pid_t]>,
    recalled: &mut Vec<libc::pid_t>,
) -> bool {
    std::thread::sleep(CONFIRMATION_GAP);
    let second = read_session(session_id, recalled);
    decide_session_confirmed(first, second.as_deref(), false)
}

/// Two readings of the session, and D2's answer about them. A first reading
/// that failed or found a member answers `false` without a second one.
///
/// `false` is also the answer for a reading that failed: a `/proc` read that
/// could not run is not a session with nobody in it
/// (`what-containment-must-not-become.md` §4). An earlier version of this
/// predicate let a failed read fall through to an empty list.
pub(super) fn confirm_session_empty(
    session_id: libc::pid_t,
    recalled: &mut Vec<libc::pid_t>,
) -> bool {
    match read_session(session_id, recalled).as_deref() {
        first @ Some([]) => second_reading_confirms(session_id, first, recalled),
        _ => false,
    }
}

/// What one [`sweep_session`] did.
#[derive(Debug)]
pub(super) struct SweepReport {
    /// D2's rule was met before the deadline.
    pub(super) confirmed: bool,
    /// Signals delivered, counted per `kill`: a pid signalled in two passes
    /// counts twice.
    pub(super) signals_sent: usize,
    /// Passes that signalled: one reading that found members, then the
    /// signals to them.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read by tests; production has no use for it yet")
    )]
    pub(super) passes: usize,
}

/// RFC-080 D1: reads the session, `SIGKILL`s whoever it finds, and repeats
/// until two readings in a row find nobody or `deadline` passes. A process
/// forked while a pass runs is found by a later one.
///
/// It stays inside the session: every signal goes to one pid that
/// [`signal_candidates`] has just re-verified. It is bounded three ways: 256
/// pids per pass, [`MAX_SWEEP_SIGNALS`] signals in all, and the deadline. A
/// reading that fails is retried; if none succeeds, the answer is "not
/// confirmed".
///
/// The `SIGHUP` step is the caller's, and comes first.
pub(super) fn sweep_session(
    session_id: libc::pid_t,
    deadline: Instant,
    recalled: &mut Vec<libc::pid_t>,
) -> SweepReport {
    sweep_session_capped(session_id, deadline, recalled, MAX_SWEEP_SIGNALS)
}

/// [`sweep_session`] with its signal cap as an argument, so that a test can
/// show the cap binds without 4096 processes. Private: the product has one cap.
fn sweep_session_capped(
    session_id: libc::pid_t,
    deadline: Instant,
    recalled: &mut Vec<libc::pid_t>,
    max_signals: usize,
) -> SweepReport {
    // Every caller gets this refusal, whatever it computed the id from. A sweep that sent
    // nothing confirmed nothing.
    if !session_id_may_be_signalled(session_id) {
        return SweepReport {
            confirmed: false,
            signals_sent: 0,
            passes: 0,
        };
    }
    let mut signals_sent = 0;
    let mut passes = 0;
    let confirmed = loop {
        match read_session(session_id, recalled) {
            None => {}
            Some(members) if members.is_empty() => {
                if second_reading_confirms(session_id, Some(&members), recalled) {
                    break true;
                }
            }
            Some(members) => {
                let allowance = max_signals - signals_sent;
                if allowance > 0 {
                    passes += 1;
                    #[cfg(any(test, feature = "test-support"))]
                    run_sweep_test_hook(passes, &members);
                    signals_sent += signal_candidates(
                        session_id,
                        members
                            .into_iter()
                            .take(allowance.saturating_sub(allowance)),
                        libc::SIGKILL,
                    );
                }
            }
        }
        if Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(SWEEP_POLL_INTERVAL);
    };
    SweepReport {
        confirmed,
        signals_sent,
        passes,
    }
}

/// [`sweep_session_capped`], for the test of the cap.
#[cfg(test)]
pub(super) fn sweep_session_with_signal_cap(
    session_id: libc::pid_t,
    deadline: Instant,
    recalled: &mut Vec<libc::pid_t>,
    max_signals: usize,
) -> SweepReport {
    sweep_session_capped(session_id, deadline, recalled, max_signals)
}

/// `now + budget`, without the panic `Instant`'s own `+` has for a budget
/// too large to represent.
fn deadline_after(budget: Duration) -> Instant {
    let now = Instant::now();
    now.checked_add(budget)
        .unwrap_or_else(|| now + Duration::from_secs(60 * 60 * 24 * 365))
}

#[cfg(any(test, feature = "test-support"))]
type SweepTestHook = Box<dyn FnMut(usize, &[libc::pid_t])>;

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    /// RFC-080 D7: called by [`sweep_session`] after a pass's enumeration and
    /// before its signals. Thread-local: a sweep runs on its caller's thread.
    static TEST_SWEEP_HOOK: std::cell::RefCell<Option<SweepTestHook>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(any(test, feature = "test-support"))]
fn run_sweep_test_hook(pass: usize, members: &[libc::pid_t]) {
    TEST_SWEEP_HOOK.with(|cell| {
        if let Some(hook) = cell.borrow_mut().as_mut() {
            hook(pass, members);
        }
    });
}

/// RAII guard for [`set_sweep_test_hook`] -- removes the hook on drop.
#[cfg(test)]
pub(super) struct SweepTestHookGuard {
    _private: (),
}

#[cfg(test)]
impl Drop for SweepTestHookGuard {
    fn drop(&mut self) {
        TEST_SWEEP_HOOK.with(|cell| *cell.borrow_mut() = None);
    }
}

/// Installs `hook` for sweeps on this thread, for the returned guard's
/// lifetime. It gets the pass number, from 1, and the list that pass is about
/// to signal.
#[cfg(test)]
pub(super) fn set_sweep_test_hook(
    hook: impl FnMut(usize, &[libc::pid_t]) + 'static,
) -> SweepTestHookGuard {
    TEST_SWEEP_HOOK.with(|cell| {
        let mut cell = cell.borrow_mut();
        assert!(
            cell.is_none(),
            "set_sweep_test_hook called twice on the same thread without dropping the first guard"
        );
        *cell = Some(Box::new(hook));
    });
    SweepTestHookGuard { _private: () }
}

/// The re-verifying signal loop itself, separated from
/// [`sweep_session`]'s own enumeration so a test can hand it
/// a *controlled* candidate list -- including a pid deliberately not a
/// member of `session_id` -- without needing to win a real, inherently
/// racy PID-reuse timing window to prove the check matters.
///
/// Re-verifies, immediately before each individual `kill`, that the pid
/// is still a member of `session_id` (security document §1: the pid
/// could have exited and been reused by an unrelated process in the gap
/// between an earlier enumeration and this signal; if it is no longer a
/// member, it is left unsignalled rather than risking a stranger --
/// leaving an orphan is a bug, killing a stranger is an incident).
/// Bounded by [`MAX_SESSION_SIGNAL_ITERATIONS`], per the same security
/// document's "bound your iterations."
pub(super) fn signal_candidates(
    session_id: libc::pid_t,
    candidates: impl IntoIterator<Item = libc::pid_t>,
    signal: libc::c_int,
) -> usize {
    let mut signalled = 0;
    for pid in candidates.into_iter().take(MAX_SESSION_SIGNAL_ITERATIONS) {
        if session_id_of(pid) != Some(session_id) {
            continue;
        }
        if unsafe { libc::kill(pid, signal) } == 0 {
            signalled += 1;
        }
    }
    signalled
}

fn signal_number(signal: TerminationSignal) -> libc::c_int {
    match signal {
        TerminationSignal::Sighup => libc::SIGHUP,
        TerminationSignal::Sigterm => libc::SIGTERM,
        TerminationSignal::Sigkill => libc::SIGKILL,
    }
}

fn outcome_from_exit_status(status: ExitStatus) -> TerminationOutcome {
    if let Some(exit_status) = status.code() {
        return TerminationOutcome::Exited { exit_status };
    }

    match status.signal() {
        Some(libc::SIGHUP) => TerminationOutcome::TerminatedBySignal {
            signal: TerminationSignal::Sighup,
        },
        Some(libc::SIGTERM) => TerminationOutcome::TerminatedBySignal {
            signal: TerminationSignal::Sigterm,
        },
        Some(libc::SIGKILL) => TerminationOutcome::TerminatedBySignal {
            signal: TerminationSignal::Sigkill,
        },
        Some(signal) => TerminationOutcome::Failed {
            summary: BoundedRuntimeSummary::new(format!(
                "terminal process exited from unsupported signal: {signal}"
            )),
        },
        None => TerminationOutcome::Failed {
            summary: BoundedRuntimeSummary::new(
                "terminal process exited without exit code or signal",
            ),
        },
    }
}
