# RFC-080: A Containment Sweep That Repeats, And Quitting That Runs It

Status: **Implemented and closed 2026-12-21, moved to `done/` as part of the `0.44.0` release,
published 2026-12-21.** Implemented 2026-12-07 (`4b17e8ff`, reviews 733, 734, 736, 737); see
[`release-0.44.0.md`](../handoffs/release-0.44.0.md). Accepted 2026-12-05 by the owner,
with all three acceptance-time decisions as recommended. See *Decided on acceptance* at the end. Proposed the same day by the reviewer after `0.43.0`, as
recorded in the `0.43.0` work order's "Not in this order" list and in review 732. Number taken from
the tree's own maximum plus one, per RFC-058's 2026-10-22 correction. Nothing here was implemented
yet when it was accepted (true then).

## Summary

RFC-043 made closing a terminal end what it started, inside its session. Reviews 731 and 732 found
three gaps in how that is done.

1. **The sweep does not repeat.** A process forked while the single `SIGKILL` pass runs can
   survive it.
2. **One empty reading is enough to report the session confirmed empty.** One enumeration can miss
   a member, so that record can be false.
3. **Quitting the app is uneven.** A window close runs a shorter version of the sweep, through
   `Drop`, and records nothing. macOS `Cmd+Q` and a signal such as `SIGTERM` run **no sweep at
   all**.

`0.43.0` corrected the public text to say what is known. This RFC fixes the behaviour, so the text
can say more. It also has to keep everything [*What containment must not
become*](../handoffs/043-terminal-process-containment/what-containment-must-not-become.md) forbids.
That means the session stays the boundary, every signal is re-verified, and the record claims only
what was observed.

## What is true today, read at `02db2c6a`

`T` is `crates/tekstide-core/src/runtime/terminal/termination.rs`, and `L` is
`crates/tekstide-core/src/runtime/terminal/launch.rs`.

### The explicit close: `request_terminate` (`T:213-312`)

The only production caller is the project close (`shell.rs:6337`, through
`surface/terminal.rs:561`). The steps are:

1. Close the master and `SIGHUP` the leader (`T:220`, `T:227`).
2. Wait up to 2 s (`PROJECT_CLOSE_SIGTERM_TIMEOUT`, `shell.rs:5935`) for an empty reading.
3. **One** `SIGKILL` pass over **one** enumeration's list (`T:252`, `signal_session_survivors`,
   `T:577`).
4. Wait up to 1 s (`shell.rs:5940`) for an empty reading.
5. Take a final reading (`T:291`).

Three limits of that one pass:

- The list it signals is never re-read.
- It signals at most 256 pids (`T:20`, `T:611`).
- **A failed enumeration signals nobody, silently.** `processes_in_session(..)` returns `None`, and
  `.into_iter().flatten()` (`T:584-586`) turns that into an empty list. The pass is not retried.

### When the record says "confirmed empty"

Both early arms (`T:234-245`, `T:264-283`) push `confirmed: true` on the **first** empty reading
inside `wait_for_session_outcome` (`T:452`). One enumeration can miss a live member:

- **On macOS** it takes the bulk pid list first (`L:953` onward), then checks each pid. Suppose a
  member forks a child after the list is taken, then exits before it is checked. The child is in
  no list and the parent is gone, so the reading is empty while the child runs. RFC-078's recall
  cannot help: it recovers pids seen before, and this one never was.
- **On Linux** `/proc` is read with `readdir` (`L:880-892`), which is not atomic. A pid created
  behind the cursor is missed the same way. This needs pid wrap-around, so it is rarer. It has not
  been measured.

The final arm (`T:291`) is an honest reading, but it is still one reading.

### `Drop` (`L:606-752`)

`Drop` runs on every other way a terminal ends, a window close included:

1. `SIGHUP` the leader.
2. Wait 200 ms (`L:523`).
3. **Only if the session is still not empty**, one `SIGKILL` pass (`L:686`).
4. Wait another 200 ms.

It records nothing and tells nobody. The guard `assert_session_is_empty` (`L:750`) exists only in
test builds.

### Quitting

`main.rs:24-37` takes `iced`'s default exit on a window close, so the panes are dropped and each
runs `Drop`. The dev team read the other two routes in review 731 round 2, but did not run them:

- **macOS `Cmd+Q`:** `winit` 0.30.13's default menu binds `terminate:`, and `iced_winit` 0.14.0
  implements no `exiting`. So no `Drop` runs.
- **A signal** (`SIGTERM`, `SIGINT`, `SIGHUP`): Tekstide installs no handler (`git grep` finds no
  `sigaction`, `signal-hook` or `atexit`). The default action ends the process, and no `Drop` runs.

On those two routes the only thing that reaches what was running is the kernel's hang-up, when the
process exits and the master closes. **A job that ignores `SIGHUP` survives them every time**, not
by a race.

### Measured (review 732)

The setup: a session member that ignores `HUP` forks up to 220 `sleep` children, 10 ms apart, and
is closed as soon as it starts.

| Where | `Drop` alone: a member left | `request_terminate`: `confirmed=false` | a member left after it |
| --- | --- | --- | --- |
| dev machine | 2 / 20 | 5 / 10 | 0 |
| Linux runner | 1 / 20 | 4 / 10 | 0 |
| macOS runner | 4 / 20 | 7 / 10 | 0 |

`request_terminate` followed by `Drop` is in effect two passes. No trial got past both. `Drop`
alone is the path a window close takes, and it left a member running in up to one trial in five.

A deterministic test (review 732) composed the two halves with a fork between them. The child
survived the pass, and the session read not empty.

## Options considered

| Option | Verdict |
| --- | --- |
| **Repeat enumerate-and-kill until a reading finds nobody, within the existing deadline** | **Proposed (D1).** It closes the late fork, the failed enumeration and the 256 bound with one change. The session stays the boundary. |
| Also signal each discovered process group (`kill(-pgid)`) | **Rejected (D3).** It stays inside the session, since a group never spans two. But it adds a group-id reuse window to the pid one, and buys only speed: a child forked into the group is found by the next pass anyway. |
| Stop every member first (`SIGSTOP`), then kill | **Rejected.** A stopped process cannot fork, which helps. But it needs the same repetition to find what was forked before the stop. It also leaves processes stopped if Tekstide dies mid-sweep, which is worse than running. |
| cgroups (Linux), or a subreaper (`PR_SET_CHILD_SUBREAPER`) | **Rejected.** §2 of the security document: either one widens the mechanism and removes the user's opt-out, and neither exists on macOS. §2 says any argument for them reopens RFC-043 D1 and D2, in writing. This RFC does not make that argument. |
| For quitting: intercept the window close and run the explicit close for every project | **Rejected as the mechanism.** It covers neither `Cmd+Q` nor a signal, so a second mechanism would still be needed. It is kept as a separate question: whether quitting should ask first. See *Non-goals*. |
| For quitting: one process-wide registry of live sessions, swept at exit and on a signal | **Proposed (D6).** One mechanism covers all three routes that can run code. |

## D1: the sweep repeats until a reading finds nobody, or the deadline passes (proposed)

`request_terminate`, `Drop` and the exit sweep (D6) share **one sweep function**:

```text
sweep(session, deadline):
  loop:
    reading = enumerate(session)
    if reading is None:                 # enumeration failed
        if past deadline: return NotConfirmed
        sleep 10 ms; continue           # retried, never "signal nobody"
    if reading is empty:
        if confirm_empty(session) (D2): return Confirmed
        continue                        # the second reading found someone: keep sweeping
    signal_candidates(session, reading, SIGKILL)   # per-pid re-verify, unchanged
    if past deadline: return NotConfirmed (by D2's rule: a final reading cannot confirm alone)
    sleep 10 ms
```

- **The `SIGHUP` step stays first, unchanged** (§5: "Do not skip the SIGHUP step"). The sweep
  replaces only the single `SIGKILL` pass and the waits after it.
- **The deadlines stay as they are.** For `request_terminate`, that is the caller's
  `sigkill_timeout`, 1 s for a project close. For `Drop`, the 200 ms `SIGKILL` grace becomes a
  **1 s sweep deadline**; D5 covers why. Most closes end on the first or second reading, so the
  repeat costs nothing there.
- **Bounds (§1, "bound your iterations"):**
  - 256 pids per pass, as now;
  - **at most 4096 signals in one sweep**, after which it only observes until the deadline;
  - the deadline itself.

  A fork bomb therefore ends in an honest `NotConfirmed`, not an unbounded loop.
- **`TerminationOutcome` keeps its meaning.** `KilledAfterTimeout` is reported if any pass
  signalled anyone.

## D2: "confirmed empty" needs two empty readings in a row (proposed)

`confirmed: true` is reported only when **two successful enumerations both find no member**, and:

- the second **starts at least 10 ms after the first ends**;
- **no signal was sent between them.**

This applies to all three arms in `request_terminate`, to the sweep in D1, and to `Drop`. One
function decides it, a pure `decide_session_confirmed(first, second)` over two readings, and every
arm goes through it.

**Why two.** For a second reading to be wrong as well, a process seen by neither reading has to
have forked a new process **and exited** inside each reading's window. A child left from the first
miss exists before the second reading starts, so the second reading finds it.

**What it does not claim.** A process that keeps forking a child and exiting, faster than an
enumeration takes, can still go unseen. That is a process working to leave, like one that detaches,
and §4 applies: the field claims what was observed. Its doc comment must say exactly this, in
words a reader cannot stretch. It must not say "almost certainly empty."

Cost: 10 ms more on a close that empties at once.

## D3: no group-wide signals (proposed)

Every signal stays a single, re-verified pid (`signal_candidates`, `T:605-620`, unchanged).

D1's repetition already finds a child forked into a group. A group-wide signal would find it a
pass sooner, at the price of a second reuse window: a group id that is freed and taken by a group
in another session, between the check and the signal.

§1 decides that trade: "leaving an orphan is a bug, killing a stranger is an incident."

## D4: a failed enumeration is retried, never read as "nobody" (proposed)

`signal_session_survivors`'s `.into_iter().flatten()` is removed. A `None` reading is retried
within the deadline. If every reading up to the deadline fails, the result is `NotConfirmed`.

This closes the last silent path: a pass that signalled nobody because it could not see.

## D5: what `Drop` owes (proposed)

`Drop` runs the same sweep (D1, D2), with:

- a 200 ms `SIGHUP` grace, as now;
- then a 1 s sweep deadline.

The constraint on `Drop` is that it can run during a panic's unwind, so it must stay bounded. It
does, at 1.2 s.

**Quitting with several live panes is serial.** In the worst case, with every session resisting, it
takes 1.2 s per pane. In the normal case each shell exits on `SIGHUP`, and the readings are empty
within milliseconds. Acceptance measures both (see *Evidence*).

**`Drop` still records nothing durable.** It has no access to the audit store, and adding one to a
destructor is out of scope. In a test build the guard stays exactly where §5 requires it, and is
expected to fire less.

## D6: quitting runs the sweep, by every route that can run code (proposed)

**A process-wide registry of live sessions,** in `tekstide-core`:

- `RunningTerminal` registers its session id when it launches, and deregisters at the end of its
  own `Drop`.
- **One function, `sweep_all_live_sessions(deadline)`,** works on all registered sessions together:
  1. `SIGHUP` every leader.
  2. Wait one shared 200 ms grace.
  3. Run D1's sweep over all of them against one shared 1 s deadline.
  4. Write one line to `stderr` for each session not confirmed.

  The process is ending, so there is nowhere else to say it.

It is wired into the routes this way:

| Route | How the sweep runs |
| --- | --- |
| Window close | `Drop`, as now (D5). The registry is empty afterwards, so the exit hook does nothing. |
| `main` returning, `std::process::exit` | An `atexit` hook calls the sweep. |
| macOS `Cmd+Q` (`terminate:`) | The same `atexit` hook, **if** AppKit ends the process with `exit()`. **To be confirmed in the PR with a citation from Apple's documentation, not assumed.** If it does not, the PR must use `applicationWillTerminate:` instead, and say so. |
| `SIGTERM`, `SIGINT`, `SIGHUP` | A handler writes to a pipe. That is the only thing a handler may do safely. A dedicated thread reads the pipe, runs the sweep, then **restores the default action and re-raises the signal**, so Tekstide still ends the way the signal says. A second signal during the sweep ends it at once (`SA_RESETHAND`). |
| `SIGKILL`, `abort`, `_exit`, power loss | **Nothing can run.** Only the kernel's hang-up reaches what was running, and a job that ignores it survives. This is named in the docs, not hidden. |

**The rules this must keep:**

- **Opt-in.** `tekstide-core` is a published library. A library must not install `atexit` hooks or
  signal handlers on its own. The app calls one `install_exit_containment()` at start.
- **An inherited `SIG_IGN` stays ignored.** `nohup tekstide` must keep ignoring `SIGHUP`. The
  install checks each signal's current disposition first.
- **The exit hook never blocks without bound.** If it cannot take the registry lock within 100 ms,
  it gives up and writes that to `stderr`.
- **The masters are still open** in the `atexit` and signal routes, because the panes were never
  dropped. Without the master closing first, the leader gets an explicit `SIGHUP` but not the
  terminal's hang-up, and a shell's own jobs may not hear it. The sweep's `SIGKILL` passes do not
  depend on the master, so the result still holds.

  This is why the window close remains the best route. It is accepted, not fixed: closing a master
  from outside its owner would mean shared ownership of the fd, which no one asked for.
- **No new dependency is needed;** `libc` already has everything. If the PR proposes one, it goes
  through the licence gate like any other.

## D7: tests that can fail (proposed)

1. **A test-only hook inside the sweep**, compiled under `cfg(any(test, feature = "test-support"))`,
   called between enumeration and signalling in each pass. A test uses it to make a member fork a
   child after the first enumeration, deterministically.
   - Expected: the child is dead after `request_terminate`, `confirmed` is true, and more than one
     pass ran.
   - **Ablation:** cap the sweep at one pass, and the test goes red.
   - This replaces review 732's composition test, which a fix leaves green and so cannot gate one.
2. **`decide_session_confirmed`** with every pair of readings: empty/empty,
   empty/non-empty, a failure on either side, and a signal between. These are pure unit tests.
   - **Ablation:** accept one empty reading, and the empty/non-empty case goes red.
3. **A failed enumeration is retried.** This uses Linux's existing `test_proc_root` override, which
   forces `None` for the first reading and a real one after.
   - **Ablation:** restore `.flatten()`, and the survivor test goes red.
4. **Exit routes, in a subprocess.** The test binary re-runs itself with an environment flag. The
   child installs exit containment, launches a session with a job that ignores `HUP`, and prints
   the job's pid. Then:
   - (a) it calls `std::process::exit(0)`;
   - (b) the parent sends `SIGTERM`;
   - (c) the child is started with `SIGHUP` ignored, and the parent checks that it stays ignored.

   In (a) and (b) the job must be dead within the deadline. These run on Linux and on the macOS
   runner.
   - **Ablation:** skip `install_exit_containment()`, and (a) and (b) go red.
5. **The 732 rate test stays a measurement, not a gate.** At acceptance it is run 100 times on each
   platform, through `Drop` and through `request_terminate`. The result is reported as a rate.

## D8: what the product says afterwards (proposed; wording is the reviewer's, at acceptance)

The public text changes **only after the implementation is accepted, and only to what its evidence
shows.** It is to be checked against the measured result, not written ahead of it:

- **The close dialog:** *"Backgrounded jobs end too, but not jobs detached with nohup, disown or
  setsid."* The race clause goes only if D7 item 5 shows no survivor in 100 trials per path and per
  platform. Otherwise it stays.
- ***Working with projects*:** a paragraph saying, in plain words:
  - closing repeats its sweep until two readings in a row find nothing, or a deadline passes;
  - if it cannot confirm that, it says so;
  - a process that keeps forking and exiting can still escape, as a detached one does.
- **A new sentence on quitting**, which no page has today:
  - closing the window, `Cmd+Q`, and `SIGTERM`, `SIGINT` or `SIGHUP` run the same sweep;
  - quitting records nothing and shows nothing;
  - a forced kill (`SIGKILL`), an abort or a power loss runs no sweep, and a job that ignores
    the hang-up survives.
- **The CHANGELOG** says what changed, and that the `0.43.0` correction is superseded.

## Scope and slices

Each slice is its own commit and its own review request, in this order:

| Slice | What |
| --- | --- |
| A | The sweep function and D2's decision function, used by `request_terminate`, with D7 items 1-3. |
| B | `Drop` on the same sweep (D5). The 732 rate test, re-run and reported. |
| C | The registry and `install_exit_containment()`, with the `atexit` route and the signal route (D6), and D7 item 4. |
| D | The public text (D8), the reviewer's wording, after A-C are accepted. |

Local runs go through `heat-guard.sh`. CI is the full matrix.

## Non-goals

- **Widening past the session** (§2): no cgroups, no process-tree walk, no subreaper.
- **An audit record for quitting.** Quitting writes nothing durable today. It would need the audit
  store at exit, which is a different design. The docs will say so (D8).
- **A confirmation before quitting.** Closing a project names what it will end before the click,
  as §3 requires. **Quitting ends the same processes without asking.** That is a real gap against
  §3, and it predates this RFC. Only the window close could ask, because `Cmd+Q` and signals cannot
  wait for a click. So whether to ask on a window close is its own decision. **It is put to the
  owner below** and not designed here.
- **The unexplained 732 observation** (500 `SIGKILL`s with the master open). Both production routes
  that close the master do so first. If it recurs, it is its own subject.

## Risks

- **Killing a stranger** (§1). There are more passes, so more signals, but each one is re-verified
  exactly as today, and the total is bounded at 4096. The risk per signal is unchanged.
- **A slower quit.** In the worst case it takes 1.2 s per resisting pane on a window close, and
  1.2 s in total on the other routes. It is measured and reported at acceptance.
- **`atexit` running while other threads still run** (`Cmd+Q`). The hook takes the registry lock
  with a bounded wait and touches nothing else.
- **Fewer firings of the leak guard could hide a regression.** D7's ablations are what show the
  tests can still fail. A firing after this RFC ships is a finding, not noise.

## Acceptance-time decisions, for the owner

1. **The quit time.** Is up to about 1.2 s per resisting pane on a window close acceptable?
   *Recommended: yes.* The normal case is unchanged, and a quit that leaves processes running is
   worse than a slower one.
2. **The race clause in the dialog.** Should it be removed only on D7 item 5's evidence, as D8
   says? *Recommended: yes.*
3. **A confirmation before quitting with live work.** Should it be scoped as its own RFC after this
   one? *Recommended: yes, scoped now and designed later.* It is the §3 rule, applied to the one
   route that can still ask.

## Evidence required at acceptance of the implementation

- **Every D7 ablation red, then restored.** Each is restored through `ablate.sh`, with the tree
  byte-identical afterwards.
- **D7 item 4 green on the macOS runner**, not only on Linux.
- **The 100-trial rates** for both paths on both platforms.
- **The quit time** with 10 live panes, in the normal case and with every session resisting.
- **For `Cmd+Q`:** the Apple documentation citation that settles which hook runs. This project has
  no Apple hardware. That `Cmd+Q` was not pressed by a person is disclosed, as for every macOS
  release (RFC-028 *Acceptance* option (2)).

## Decided on acceptance (2026-12-05, by the owner)

The owner accepted this RFC and every recommendation in *Acceptance-time decisions*, in these
words: "All the recommendations of yours are accepted." So:

1. **The quit time is accepted.** A window close may take up to about 1.2 s per pane whose session
   resists. The normal case is unchanged. The measurement at acceptance of the implementation still
   has to show both cases, as *Evidence* requires.
2. **The race clause in the close dialog goes only on the evidence.** It is removed only if D7 item
   5 shows no survivor in 100 trials, for each path and each platform. Otherwise it stays, and D8's
   wording is adjusted to the measured result.
3. **A confirmation before quitting with live work is scoped as its own RFC, after this one.** It
   applies §3 of the security document ("say it before the click") to the window close, the one
   quit route that can still ask. It is not designed here. The reviewer writes it once this RFC's
   slices A-C are accepted, so that it is written against the sweep that actually ships.

D1-D8 stand as written. The slices go in the order A, B, C, D. Each slice is its own commit and its
own review request.

## Corrected 2026-12-05 (review 734): the normal quit is not unchanged

Decision 1 above rested on my statement that "the normal case is unchanged". **Slice B measured it,
and it is not.**

Ten idle live panes, dropped as a window close drops them (median of ten rounds):

| Machine | Before (`b3fd9dc8`) | After (`b75034ff`) |
| --- | --- | --- |
| dev machine | 43 ms | 161 ms |
| Linux runner | 84 ms | 231 ms |
| macOS runner | 268 ms | 460 ms |

That is about 12-19 ms more per pane. The cause is D2's second reading, now also taken in `Drop`,
10 ms after the first. D2's own "Cost: 10 ms more" was the right figure; D5's "unchanged" was not.

**It buys this:** a member that keeps forking, cleaned up through `Drop`, was left running in 25 to
40 of 100 trials before, and in 0 of 100 after, on all three machines.

**The owner was asked again, with these figures, and accepted the cost (2026-12-05).** The owner
added that if the time ever becomes a serious issue for users, it can be met with UI/UX that eases
the wait, not by giving the second reading back. **Recorded as the direction for that day, not as
work now.**

## Decided in review 735 (2026-12-05, by the reviewer): `Cmd+Q` is covered by Apple's notification, not by `atexit`

D6 relied on `atexit` for `Cmd+Q` **if** AppKit ends the process with `exit()`, and required a
citation. **There is none.** Apple's page for `terminate(_:)` does not say how the process ends.
Asked to stop there, the dev team stopped.

**What Apple does document,** read by the reviewer from Apple's own documentation data on
2026-12-05:

- **`NSApplication.terminate(_:)`:** if `applicationShouldTerminate(_:)` returns `terminateNow`,
  *"this method posts a willTerminateNotification notification to the default notification
  center."* It also says *"Don't bother to put final cleanup code in your app's main() function—it
  will never be executed."*
- **`NSApplication.willTerminateNotification`:** *"The system posts this notification on the main
  actor in response to the terminate(_:) method"*. It is posted only if
  `applicationShouldTerminate(_:)` allows it, and *"This notification isn't sent during sudden
  termination of an app."*

**The conditions hold for Tekstide, checked in the pinned sources:**

- `winit` 0.30.13's delegate implements no `applicationShouldTerminate:`, so the default,
  `terminateNow`, applies.
- Sudden termination is something an app opts into. Neither Tekstide, `winit` 0.30.13 nor
  `iced_winit` 0.14.0 calls `enableSuddenTermination` or sets `NSSupportsSuddenTermination`, and
  Tekstide ships as a bare executable with no `Info.plist`.

**Decided:**

- **On macOS the app registers an observer** for `NSApplication.willTerminateNotification` on the
  default notification center, and it runs the exit sweep.
- **It is registered from the `tekstide` crate, not `tekstide-core`.** Only the app has an
  `NSApplication`; the core library stays free of AppKit.
- **It does not touch `winit`'s delegate.** That is why this is the reviewer's decision within D6,
  not the owner's: D6 asked for a documented hook, and the work order reserved only a change to
  `winit` for the owner.
- **`atexit` stays,** for `main` returning and `std::process::exit`. It is **not** relied on for
  `Cmd+Q`.

**The dependency.** Calling AppKit needs Objective-C bindings. A **macOS-only** direct dependency of
`tekstide` on the `objc2` family is allowed, **at versions already in `Cargo.lock`**. Both
`objc2-foundation` 0.3.2 and 0.2.2 are already in the macOS graph, through `iced`. So it must add
**no new package to the lockfile**, and `cargo deny` must stay green. That is the RFC's own clause,
"it goes through the licence gate like any other", met by adding nothing to the graph.

**What the public text may then say (slice D):** `Cmd+Q` runs the sweep, because Apple documents
that `Cmd+Q`'s `terminate:` posts the notification, and Tekstide's test shows the observer sweeps on
it. If a later macOS or `winit` changes either condition, the claim has to be rechecked.

## Corrected 2026-12-06 (review 736): on macOS, a killed member can stay listed until its master closes

D6 says of the open masters: *"The sweep's `SIGKILL` passes do not depend on the master, so the
result still holds."* That is true of the kill. Slice C found, on the macOS runner, a precision it
needs:

- **With the master still open, a member that was `SIGKILL`ed can stay in the process table in the
  exiting state** (`P_WEXIT`, `ps` state `E`) until the master closes. It cannot run again.
- **The sweep counts that state as gone,** by the project's existing definition
  (`is_gone_or_going`, reviews 625-629). So "confirmed empty" still holds, as the RFC means it: no
  member can run.
- **Every exit route ends the process straight after the sweep,** which closes the masters. Slice
  D's user-facing claim therefore needs no qualification: the job is killed either way, and nothing
  of it is left once Tekstide has ended.
- **A caller of the public sweep-all function that keeps running** may still see such a member in
  `ps` until the pane's master closes. The function's doc says so (required in review 736).

Evidence: `ci` `47570023487` shows the job as `?<E` right after the sweep, which reported it
confirmed. `ci` `47570969197`, with the observer not registered, shows the same job as `S<`, still
running.
