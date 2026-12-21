---
title: "RFC-080 work order: the repeating sweep (A), Drop (B), the exit routes (C), then the text (D)"
status: "**Done: released as `0.44.0` 2026-12-21** (`release-0.44.0.md`). **Issued 2026-12-05 by the reviewer** to the dev team. It orders work that is already authorised: RFC-080 was accepted by the owner on 2026-12-05, with all three acceptance-time decisions as recommended. Slice A may start. Which release ships it is the owner's to scope; this order does not decide that."
target_milestone: "M14"
created: "2026-12-05"
---

# RFC-080 work order

**The specification is the RFC:**
[`rfcs/done/080-a-containment-sweep-that-repeats-and-quitting-that-runs-it.md`](../done/080-a-containment-sweep-that-repeats-and-quitting-that-runs-it.md).
This order adds only what the RFC leaves to the implementer, plus what I checked in the code while
writing it.

**Read before starting:**

- [*What containment must not become*](./043-terminal-process-containment/what-containment-must-not-become.md),
  all six sections. Every rule in it still holds.
- `test-process-leak.md`, the sections dated 2026-12-04 for reviews 731 and 732.

**Four slices, in order: A, B, C, D.** Each is its own commit and its own review request. The next
slice starts after the previous one is accepted. Local runs go through `heat-guard.sh`; ablations go
through `ablate.sh` in narrow mode. CI is the full matrix.

## Slice A: the sweep and the two-readings rule, in `request_terminate`

**The code (RFC D1, D2, D4):**

- **One sweep function,** used by `request_terminate` now and by `Drop` and the exit sweep later. It
  takes the session id, a deadline and the recall list. It returns at least three things:
  - whether the session was confirmed empty;
  - how many pids were signalled;
  - how many passes ran.

  Put it where `Drop` (`launch.rs`) can call it without a new dependency between the modules, which
  is the reason `signal_candidates` is `pub(super)` today.
- **`decide_session_confirmed`:** a pure function over two readings, and whether a signal was sent
  between them. Every place that today turns one empty reading into `confirmed: true` goes through
  it:
  - both early arms of `request_terminate` (`termination.rs:234-245`, `:264-283`);
  - the empty branch of `wait_for_session_outcome` (`:452-510`);
  - the final arm (`:291`).

  **Keep `wait_for_session_outcome`'s leader bookkeeping as it is**: the opportunistic
  `try_child_outcome`, and the `session_leader_known_to_still_exist` check. Only "one empty reading
  means confirmed" changes. If those two interact in a way the RFC did not foresee, stop and report
  it; do not resolve it on your own.
- **Constants,** named and documented:
  - the poll interval, 10 ms;
  - the minimum gap between the two readings, 10 ms after the first ends;
  - the signal cap for one sweep, 4096.

  `MAX_SESSION_SIGNAL_ITERATIONS` (256 per pass) stays.
- **D4.** Remove `.into_iter().flatten()` from `signal_session_survivors` (`termination.rs:584-586`).
  A `None` reading is retried inside the deadline. **`Drop`'s own `.flatten()`
  (`launch.rs:688-690`) is slice B's change, not this one;** leave it.
- **The doc comment on the confirmation** says what D2 claims and what it does not claim, in the
  RFC's words. It must not say "almost certainly".

**The test hook (RFC D7 item 1):**

- A hook called **after each pass's enumeration and before its signals**, with the pass number and
  the list. It is compiled only under `cfg(any(test, feature = "test-support"))`, so a release build
  has no trace of it.
- A thread-local is enough: `request_terminate` runs on the caller's thread. Follow the pattern of
  `TEST_PROC_ROOT` (`launch.rs:2856-2859`), including its guard that refuses to be set twice.

**Extend the `/proc` override for D7 item 3.** Today `test_proc_root` (`launch.rs:2885`) fails
every enumeration for as long as its guard is held. That is right for the existing "a failed read
reports false" test, and that test must keep passing.

D7 item 3 needs the first enumeration to fail and the next one to be real. Add a "fail the next N
enumerations" form beside it. Do not change the existing one.

**Tests (D7 items 1-3), each with its ablation red and then restored through `ablate.sh`:**

| Test | Ablation that must turn it red |
| --- | --- |
| The hook makes a member fork a child after pass 1's enumeration. Afterwards the child is dead, `confirmed` is `true`, and `passes >= 2`. | Cap the sweep at one pass. |
| `decide_session_confirmed`: every pair of readings, plus a signal between them. | Accept a single empty reading. |
| The first enumeration fails and the next is real. The survivor is dead, and the result is not a silent "signalled nobody". | Restore `.flatten()`. |

**Existing tests whose expectations change.** For each one, give the name, the old expectation, the
new one, and why the new one is right, **verified before you change it** (the swap-ablation rule).
I expect `OrphanedUnknown`'s *"confirmed empty only after the grace period had already expired"*
arm to change meaning, since a final reading alone can no longer confirm. Check it; do not take my
word for it.

**Not in slice A:**

- `Drop` (B);
- the registry, `atexit` and signals (C);
- any public text: the page, the dialog or the CHANGELOG (D).

**Local runs, through the guard:**

- `fmt`;
- `clippy -p tekstide-core`;
- `tekstide-core`'s tests;
- the `tekstide` tests that close a project with a live terminal (filter on `close`).

**The review request must contain:**

- the ablation reds, quoted from their logs;
- the changed-expectations list;
- CI on Linux and macOS;
- one per-pass trace, from the hook test's log on the macOS runner: the passes, the lists and the
  result.

## Slice B: `Drop` on the same sweep (RFC D5)

- **First, the final close arm's test** (added in review 733 round 2, the dev team's ablation 8).
  The arm after an unconfirmed sweep (`request_terminate`'s last `confirm_session_empty` call) can
  be cut to one reading and no test fails. Close it with the test the dev team described:
  - in the pass-1 hook, a member forks a child;
  - the hook sleeps past the deadline, so the sweep ends unconfirmed;
  - then one forced empty reading, so the final arm meets it first with the child alive.

  Correct code reports `confirmed: false`. **Ablation:** that arm takes one reading, and the test
  goes red. This arm is also where the summary split below happens, so the test comes first.

- `Drop` keeps its 200 ms `SIGHUP` grace, then runs the sweep with a **1 s deadline**.
  `DROP_SIGKILL_GRACE` becomes that deadline, under a name that says so.
- Remove `Drop`'s `.flatten()`.
- `assert_session_is_empty` stays exactly where it is (§5). It keeps one reading: one reading that
  finds someone is already a failure.
- **Re-run review 732's rate test, not as a gate:** 100 trials through `Drop` and 100 through
  `request_terminate`, on Linux locally and on both runners through a temporary commit and its
  revert, as in 732. Report it as a table, with the 732 table beside it.
- **The rate test also reports the outcome of each close** (added in review 733), as counts of
  `KilledAfterTimeout`, `OrphanedUnknown` and the rest, beside the same counts at `b3fd9dc8`. Slice A
  made the sweep and the leader's status wait share one budget. A shift towards `OrphanedUnknown`
  would be the cost of that, and has to be seen, not assumed absent.
- **Correct `OrphanedUnknown`'s *"session confirmed empty only after the grace period had already
  expired"*** (added in review 733). Since slice A it is also reached when the sweep confirmed in
  time and only the leader's exit status did not arrive, and there "only after" says something
  untrue. Split the two cases, each with a summary that says what happened. Name every place the
  summary reaches (the audit record, the audit view) in the review request.
- **Measure the quit time:** 10 live panes, dropped as the app drops them. Measure the normal case
  (each shell exits on `SIGHUP`), and the case where every session holds a job that ignores `HUP`.
  Report both.

## Slice C: the exit routes (RFC D6)

- **The registry and `install_exit_containment()`,** in `tekstide-core`, opt-in. The app calls it
  first thing in `main`, after `measurement::mark_process_start()`, whose doc requires it to stay
  first.
- **The `atexit` route and the signal route,** as D6 specifies:
  - a pipe, a thread, the sweep, then the default action restored and the signal re-raised;
  - `SA_RESETHAND`;
  - an inherited `SIG_IGN` left alone;
  - a 100 ms bound on the registry lock.
- **`Cmd+Q`, decided in review 735:** observe `NSApplication.willTerminateNotification`. Do not
  rely on `atexit` for it. See RFC-080, *Decided in review 735*, for the documentation, the
  conditions, and the dependency rule: macOS-only, `objc2`-family versions already in `Cargo.lock`,
  and no new package in the lockfile. The item below is kept as the record of why.
- **`Cmd+Q`: cite Apple's documentation** for what `-[NSApplication terminate:]` does to end the
  process, before relying on `atexit` for it. If it does not end with `exit()`, stop and report;
  the RFC's fallback (`applicationWillTerminate:`) touches `winit`, and is mine and the owner's to
  decide.
- **D7 item 4:** the subprocess test, routes (a) to (c), on Linux and on the macOS runner, each
  with its ablation (skip `install_exit_containment()`).
- **No new dependency.** If you find one is needed, stop and report before adding it.

## Slice D: the public text (RFC D8)

- **Also `crates/tekstide-core/README.md:16`** (found in review 734). Since slice B it says the
  `SIGKILL` pass *"is not repeated until the session is empty"*, which is now false. It is packaged
  with the next release, so slice D corrects it before any release.

Mine to write, after A-C are accepted, against the measured results. Do not draft it. The
dialog's race clause goes only if slice B's rate test shows no survivor in 100 trials, for each
path on each platform.

**Written 2026-12-06, after review 736 accepted slice C.** The condition is met: slice B's rate
test (review 734 §7) found no survivor and no unconfirmed close in 100 trials, for each path, on
this machine and on both runners. Committed by me:

- *Working with projects*: the close paragraph, and a new section, *Quitting Tekstide*;
- the `CHANGELOG.md` section *Unreleased*, three entries;
- `crates/tekstide-core/README.md:16`.

**For the dev team, one commit, then review request 737.** These two are product files, so they
are yours:

1. `crates/tekstide/locales/en.ftl`, `project-close-dialog-running-process-detail`, becomes exactly:

   ```
   project-close-dialog-running-process-detail = Backgrounded jobs end too, but not jobs detached with nohup, disown or setsid.
   ```

2. `crates/tekstide/src/shell.rs:1286-1290`, the doc comment that quotes that line, quotes the new
   one.

**Then, as the release checklist requires,** grep `en.ftl` and the `tekstide` sources for `rarely`
and `started as you close`, and say in the request what each hit is. **Gates:** `fmt`, then the
`tekstide` tests that read the catalog, through the guard; then CI. Nothing else in slice D is
yours.

## After this order

- **The confirmation before quitting** is its own RFC, which I write after A-C are accepted (RFC-080,
  *Decided on acceptance*, item 3).
- **The modal-body clipping and the keyboard-reach audit** stay in the `0.43.0` work order's "Not in
  this order" list, for the owner to schedule.

## Done, 2026-12-07

**All four slices are accepted:** A (review 733), B (734), C (736) and D (737, with my text in
`9a33edbc` and `bb9716e6`). RFC-080 is implemented on `main` at `4b17e8ff`, and listed under
*Unreleased* in `CHANGELOG.md`. Which release ships it is the owner's to scope. At that release the
RFC moves to `done/`, as the release checklist requires.
