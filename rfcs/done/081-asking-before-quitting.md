# RFC-081: Asking Before Quitting

Status: **Implemented and closed 2026-12-21, moved to `done/` as part of the `0.44.0` release,
published 2026-12-21.** Implemented 2026-12-19 (slice E, `9f11fdca`, review 748 round 4; every slice
A to E done); see [`release-0.44.0.md`](../handoffs/release-0.44.0.md). Accepted 2026-12-07 by the owner, with all five acceptance-time decisions as recommended. See
*Decided on acceptance* at the end. Proposed the same day by the reviewer, as
RFC-080 *Decided on acceptance* item 3 asked, and revised the same day against the owner's design
philosophy (see *Checked against the owner's philosophy*). Number taken from the tree's own maximum
plus one. Nothing here was implemented yet when it was accepted (true then).

## Summary

Closing a **project** with live work asks first. It names what will end, by count and by the
project's path, and it refuses outright while an unsaved file, a pending approval or a review-ready
change would be lost.

Quitting **Tekstide** closes every project at once, and asks nothing. It loses more than a project
close is allowed to:

1. **Running terminals and agent runs end with no warning.** §3 of *What containment must not
   become* says an irreversible action says so before the click. The project close obeys it; the
   quit does not.
2. **Pending approvals and the review state of changes are dropped.** A project close refuses to
   drop them. The quit drops them silently.
3. **Unsaved edits are lost, partly or wholly, without a word.** Recovery records are written every
   2 s and not again when the window closes, so the last 2 s of typing can be missing. With
   recovery turned off (`persist_unsaved_buffers = false`), every unsaved edit is lost.
4. **A window close that cannot confirm a terminal is empty leaves no trace at all** (found in
   RFC-080 slice D). `Cmd+Q` and the signals leave one line on the error output; the window close
   leaves nothing.

This RFC makes the window close ask when something would be lost, say what, keep what it can, and
say so if the cleanup could not be confirmed. It also proposes routing macOS `Cmd+Q` to the same
question.

## What is true today, read at `947e6687`

- **The window close exits at once.** `main.rs` builds `iced::application` without
  `exit_on_close_request(false)`, and nothing subscribes to `window::close_requests()`. So `iced`'s
  default applies: a close request ends the event loop.
- **The panes are then dropped one by one.** Each `RunningTerminal::drop` runs RFC-080 D5: close the
  master, `SIGHUP`, a 200 ms grace, then the sweep with a 1 s deadline. **Each pane has its own
  bound**, so ten panes whose jobs resist can take about 12 s. **`Drop` writes nothing** when it
  cannot confirm (`launch.rs:624-726`).
- **`Cmd+Q` on macOS** is `-[NSApplication terminate:]`. RFC-080 covers it with an observer of
  `willTerminateNotification`, which runs the sweep but cannot ask: by then the app is terminating.
  Asking needs `applicationShouldTerminate:`, which is on `winit`'s own delegate.
- **Signals** (`SIGTERM`, `SIGINT`, `SIGHUP`) run the sweep and cannot ask. On Linux, logout ends
  the session with a signal. On macOS it does not: see *Decided in review 746*.
- **What a project close refuses over** (`tekstide-core/src/close.rs`, `assess_close`):
  `RunningProcess`, `DirtyFile`, `PendingApproval`, `ReviewReadyChange`, and the provider states
  that mean the counts are not known. RFC-066 D4: any new surface reads this result, never a second
  predicate.
- **Pending approvals and change sets live in memory.** `ProjectSession::new` starts
  `approval_requests` and `change_sets` empty (`project/session.rs:198-200`), and nothing restores
  them. **By reading, a quit discards them.** Slice A confirms this live before anything relies on
  it.
- **Unsaved files are recovered, mostly.** A record of each dirty document is written every 2 s
  (`RECOVERY_PERSIST_INTERVAL`, `shell.rs:543`) and offered back when its project is reopened. Nothing
  writes the records at quit, so the last 2 s of typing can be missing from them.
- **`iced` 0.14.0, as pinned,** has what this needs: `Application::exit_on_close_request(false)`
  (`iced-0.14.0/src/application.rs:269`), `window::close_requests()` (`iced_runtime-0.14.0/src/
  window.rs:260`) and `iced::exit()` (`iced_runtime-0.14.0/src/lib.rs:124`).

## The rules this inherits

From [*What closing a project must not lose*](../handoffs/039-interaction-model-and-visible-affordances/what-closing-a-project-must-not-lose.md):

- **§1: ask only when something would be lost,** and name it by count. A confirmation that appears
  every time trains people to dismiss confirmations unread.
- **§2: name a project by its canonical path,** escaped and bounded, not by its display name alone.
- **§3: closing is not purging.** Transcripts and audit records stay, and the dialog says so
  briefly.
- **§4a: no "leave it running".** Nothing would own those processes.

From [*What containment must not become*](../handoffs/043-terminal-process-containment/what-containment-must-not-become.md)
§3: **say it before the click.**

## D1: the window close asks when something would be lost

A close request no longer ends the app at once. Tekstide asks **only if some open project has**:

- **a terminal running something besides its shell:** a command, or a backgrounded or stopped job.
  A terminal whose session cannot be read counts as running something;
- an active agent run;
- **an unsaved file** (acceptance-time decision 1);
- a pending approval;
- a review-ready change;
- counts that could not be read (the provider states). The dialog then says that it could not
  check, rather than claiming nothing is there.

**A terminal with only its idle shell does not ask** (acceptance-time decision 5). It closes, but
nothing in it is lost: no command is cut off, and the shell keeps its own history. Asking for it
would make the question appear on nearly every quit, and RFC-039 §1 says that teaches people to
dismiss it unread.

**One predicate, in `tekstide-core`, read by both the quit and the project close** (RFC-066 D4: one
source of truth). It is built from `assess_close`'s reasons, plus a reading of each terminal's
session for members other than its leader. The project close adopts it in slice E, so the two
closes never disagree about what is "live".

With nothing on that list, the window closes at once, after D4.

## D2: what the dialog says

- **Title:** *Quit Tekstide?*
- **What is still running or waiting, by count, per kind, across all projects:** for example
  *"Still running: 1 terminal command, 1 agent run. Waiting: 1 pending approval."*
- **"All terminals close."** stated once, so an idle terminal that was not counted is not read as
  one that survives.
- **Which projects,** by canonical path, escaped and bounded. At most five are listed, then *"and N
  more"*.
- **When processes will end,** the project close's own detail line: *"Backgrounded jobs end too,
  but not jobs detached with nohup, disown or setsid."*
- **What each other kind means, in one plain line each,** written in slice D against what slice A
  observed:
  - **unsaved files, recovery on:** *not saved to disk*; their text is kept and offered back when
    the project is reopened. It must not read as "saved";
  - **unsaved files, recovery off** (`persist_unsaved_buffers = false`): *not saved, and their
    changes will be lost*;
  - pending approvals: dropped, and the agent run that asked ends;
  - review-ready changes: the files stay as they are on disk; which ones were reviewed is not kept.
- **Quitting is not purging:** *"Transcripts and audit records are kept."*
- **Controls:** **Quit** and **Cancel**. Focus starts on **Cancel**. `Enter` activates the focused
  button; `Escape` always cancels. The same modal rules as the project close.

## D3: a quit is never refused

A project close refuses while unsaved files, pending approvals or review-ready changes would be
lost. **The quit dialog names them and still offers Quit** (acceptance-time decision 2).

- Quitting is the user's way out. A refusal would leave them to hunt down every reason in every
  project, or to kill the app, which loses more.
- The other routes cannot refuse: a signal never can, and `Cmd+Q` cannot unless D7 is built. A quit
  that is refused on one route and not on another is harder to understand than one that is never
  refused.
- What is lost is said before the click, which is what §3 requires.

## D4: after Quit, keep what can be kept, then sweep once

After **Quit** is pressed, or at once when D1 found nothing to ask about, in this order:

1. **Write every dirty document's recovery record,** if recovery is on. This closes the 2 s window.
   **Nothing has ended yet.** If a write fails, stop here: D5's first case.
2. **Run RFC-080's exit sweep once,** `sweep_all_live_sessions_for_exit()`, over every live terminal
   at once: one shared 200 ms grace and one shared 1 s deadline. **The quit is then bounded at
   about 1.3 s, however many panes resist,** instead of about 1.2 s per pane. Each `Drop` afterwards
   finds its session empty and takes two readings. If a session is not confirmed: D5's second
   case.
3. **Exit,** with `iced::exit()`.

**The window keeps drawing while this runs.** It shows *"Quitting…"* and accepts no other input.
The sweep runs off the UI thread. This is the owner's 2026-12-05 direction (RFC-080, *Corrected
2026-12-05*): meet the wait with UI, not by giving back the second reading.

## D5: if something could not be kept or confirmed, the window says so before it closes

The two cases differ in one way that decides the controls: **whether anything has ended yet.**

**First case: a recovery record could not be written** (D4 step 1). Nothing has ended, so the user
can still go back and save:

> *The text of these files could not be kept: `/path/to/file`. Nothing has been closed yet.*
> **Cancel** (focused) · **Quit anyway**

**Second case: a terminal session could not be confirmed empty** (D4 step 2). The sweep has done
all it can, and there is nothing left to choose, so there is one button:

> *Tekstide could not confirm that every terminal's processes ended. Some may still be running.*
> `/path/to/project`
> **Quit**

This closes the gap RFC-080 slice D found (acceptance-time decision 3). It says only what is known:
"could not confirm", never "a process is still running", the same rule as
`status-bar-containment-not-confirmed`. No pids and no command names, because process-table text is
untrusted. The error output keeps its line too.

## D6: the edges

- **A second close request while the dialog is open does nothing.** Nothing quits without the
  answer.
- **Close requests during *Quitting…* do nothing.** The sweep is bounded, and a second request must
  not cut it short.
- **Cancel restores exactly what was there,** including a modal that was open before the close
  request. Nothing ends and nothing is written: D4 runs only after **Quit**.
- **A signal during the dialog** quits as RFC-080 D6 says, without asking. A signal cannot be asked
  about.

## D7: `Cmd+Q` on macOS asks too (spike-gated)

`Cmd+Q` is the usual way to quit on a Mac, so a question that only the close button asks would
teach a Mac user that Tekstide asks when it does not.

**The proposal:** after launch, retarget the **Quit** item of `winit`'s default menu so that
`Cmd+Q` becomes a close request of Tekstide's own window and reaches D1. It uses documented AppKit
API only: `NSMenuItem`'s `action` and `target`, and `-[NSWindow performClose:]`, which Apple
describes as simulating a click on the close button. It touches nothing of `winit`'s delegate. The
`objc2` dependency rule of review 735 applies unchanged.

**Three rules make it robust:**

- **The item is found by its action, `terminate:`,** never by its position or title.
- **`Cmd+Q` must never do nothing.** In any state where the retargeted item cannot reach the
  question (for example, no window to close), it falls back to `terminate:`: RFC-080's sweep, with
  no question. A key that silently does nothing is worse than one that does not ask.
- **The guard is a CI test, not a reminder.** On the macOS runner, the Quit item's action must
  produce a close request. A `winit` upgrade that rebuilds the menu or changes the item turns CI
  red, rather than waiting for someone to remember a checklist line.

**The spike stops and reports if any of these fail:**

- Apple's documentation is cited for each call, as in review 735;
- `winit` 0.30.13 builds the menu once and never rebuilds it (checked in its source);
- the fallback above works in every window state the spike can produce;
- `terminate:` from elsewhere, such as the Dock's *Quit* or logout, still runs RFC-080's observer.

**What stays uncovered, stated plainly:** the Dock's *Quit* and logout still do not ask. Asking on
every macOS route needs `applicationShouldTerminate:`, which is on `winit`'s own delegate. That is
the finally clean end state, and it is recorded as future work to revisit at each `winit` upgrade,
not built around `winit` now.

**If the spike fails, or the owner defers it** (acceptance-time decision 4), `Cmd+Q` stays as
RFC-080 left it: it sweeps and does not ask. The page then says plainly that `Cmd+Q` does not ask.

## D8: tests

The GUI test pyramid applies: each property at the cheapest level that can show it.

- **Unit:** the decision of D1 over every reason code and provider state. Ablation: let
  `PendingApproval` or a dirty file not ask; each is red.
- **The idle-shell predicate,** against real sessions: an idle shell is idle; a running command, a
  backgrounded job and a stopped job are not; an unreadable session is not. Ablation: count the
  leader as a member, and the idle case is red.
- **Headless:** the dialog's lines for a fixed set of projects, including the five-path bound, a
  path with bidi overrides, focus starting on Cancel, and both unsaved-file lines (recovery on and
  off).
- **The order of D4,** through the real update loop: a dirty buffer edited after the last tick is
  in its recovery record after a close request. Ablation: skip step 1, and it is red.
- **D4's single sweep:** ten panes with jobs that ignore `HUP` quit in about 1.3 s, not about 12 s.
  Ablation: exit without step 2, and the time is per pane again.
- **D5, both cases:** a recovery write forced to fail stops before any terminal ends, and Cancel
  leaves every terminal alive. With RFC-080's forced-reading seam making one session unconfirmable,
  the window does not exit and shows the line. Ablation: sweep before the recovery write, or exit
  regardless; each is red.
- **D6:** a second close request while the dialog is open, and one during *Quitting…*, change
  nothing.
- **D7,** if built: on the macOS runner, sending the Quit item's action produces a close request,
  not `terminate:`, and the fallback produces `terminate:`. As in RFC-080, no real `Cmd+Q` can be
  pressed there, and the request says so.
- **A real run of the window close,** once, on Linux, in a nested compositor, as the GUI rules
  require.

## D9: what the product says afterwards

Written by the reviewer in slice D, against what slices A-C observed:

- the dialog's lines (D2, D5);
- *Working with projects*, *Quitting Tekstide*: which routes ask, which do not, and why;
- the `CHANGELOG`.

## Scope and slices

- **A: observe before building** (RFC-066 D5's rule). On a real build, quit with a pending approval,
  a review-ready change, and a dirty buffer typed into within the last 2 s. Then reopen, and report
  what came back. Nothing is built until this is reported.
- **B: the window close.** The predicate, D1-D6, and D8's tests.
- **C: `Cmd+Q`,** if decision 4 includes it. The spike first, then D7.
- **D: the text,** by the reviewer.
- **E: the project close adopts the predicate,** so an idle shell no longer asks there either.

Each slice is its own commit and its own review request.

## Non-goals

- **Asking on a signal or on logout.** A signal cannot be asked about.
- **"Quit and leave the terminals running."** §4a: nothing would own them.
- **Keeping pending approvals or review state across a quit.** That is persistence, its own RFC if
  wanted. This RFC only makes their loss said before the click.
- **An audit record of a quit.** RFC-080 states that quitting records nothing, and the page says so.
  A record needs the store open at exit and a schema change, for a fact the user has just been
  shown. If it is wanted, it is its own RFC.
- **A *Save all and quit* button.** A save can fail for one file and not another, and a quit button
  that then does not quit is the button RFC-066 forbids. **Cancel**, then *Save All*, then quit is
  available today. If a combined button is wanted, it is its own RFC with its own failure path.

## Risks

- **A quit that hangs.** D4 is bounded at about 1.3 s for the sweep, and the window says what it is
  doing. The recovery write is bounded by the number of dirty documents.
- **Dialog fatigue.** D1 asks only when something would be lost, as the project close does.
- **D7 depends on `winit`'s menu.** A `winit` upgrade can rebuild it or change the item. D7's CI
  test turns that into a red run, and the fallback keeps `Cmd+Q` from ever doing nothing.
- **The idle-shell reading is a session enumeration,** with RFC-043's limits. Every failure reads
  as "running something", so a failure can only add a question, never remove one.
- **A bug in the intercept could make the window impossible to close.** D8's tests cover each path
  to `iced::exit()`, and a signal or `Cmd+Q` (without D7) still quits.

## Checked against the owner's philosophy (2026-12-07)

The owner asked that each decision be checked against the owner's two principles: **"finally
clean, safe and secure, and robust and sophisticated design"**, and **UI that users cannot
misunderstand**, which ranks above being powerful or complete. The first draft failed that check in
four places, now corrected:

1. **Unsaved files alone did not ask.** That relied on recovery, but recovery can be turned off
   (`persist_unsaved_buffers = false`), and then the edits were lost without a word: **not safe**.
   With recovery on, "kept for recovery" is not "saved": the file on disk is unchanged, and a user
   who never reopens the project in Tekstide never sees the text again. **A user could misread a
   silent quit as a saved one.** Now they ask, and the dialog says *not saved to disk*.
2. **A failed recovery write was handled after the terminals were swept,** with only a **Quit**
   button. That offered no way back at the one moment a way back still existed: **not safe**. Now
   the write comes first and stops before anything ends, with **Cancel** focused.
3. **An idle shell counted as live,** so the question would have appeared on nearly every quit.
   **A question that is always there is a question nobody reads**, which is a misunderstanding by
   habit. Now only a terminal running something asks, through one predicate shared with the
   project close: **one rule, written once**.
4. **`Cmd+Q` could have done nothing** in a state with no window to close, and its guard was a
   checklist line. Now it falls back to RFC-080's sweep, and its guard is a CI test: **robust**.
   The routes it still does not cover are named, with the finally clean end state recorded.

**Decision 2 (a quit is never refused) holds under the check.** A refusal that logout, a signal or
the Dock's *Quit* bypasses would promise a protection that does not exist. Naming the loss before
the click is the version a user cannot misread.

## Acceptance-time decisions, for the owner

1. **Unsaved files alone: ask, or quit at once?**
   - **Recommended: ask** (revised; see the check above). The dialog says *not saved to disk*, and
     whether their text is kept for recovery or lost.
   - Alternative: quit at once and rely on recovery. Rejected in the check: unsafe when recovery is
     off, and misreadable as a save when it is on.
2. **A quit with pending approvals or review-ready changes: name them and allow it, or refuse as a
   project close does?**
   - **Recommended: name them and allow it** (D3). A refused quit sends the user hunting through
     every project, and a refusal that other routes bypass promises a protection that does not
     exist.
   - Alternative: refuse, with the same *Blocked by* list as a project close.
3. **When the cleanup cannot be kept or confirmed: say so in the window before it closes, or write
   only the error line?**
   - **Recommended: say so in the window** (D5), with **Cancel** while nothing has ended, and one
     **Quit** once the sweep has run.
   - Alternative: the error line only, as `Cmd+Q` and the signals do.
4. **`Cmd+Q`: route it to the question now (D7, spike-gated), or later?**
   - **Recommended: now,** with the fallback and the CI guard. It is how most Mac users quit, and a
     question that `Cmd+Q` skips teaches them that Tekstide asks when it does not.
   - Alternative: defer to its own RFC. The page then says that `Cmd+Q` does not ask.
5. **A terminal with only its idle shell: ask, or not?** (new in the revision)
   - **Recommended: do not ask,** for the quit and, in slice E, for the project close, through one
     shared predicate. Nothing in an idle shell is lost, and a question on every quit is one nobody
     reads.
   - Alternative: ask whenever a terminal is open, as the project close does today.

## Decided on acceptance (2026-12-07, by the owner)

The owner asked that every decision be checked against the owner's design philosophy, then
accepted the revised RFC: "Accepted." So all five decisions are as recommended:

1. **Unsaved files alone ask.** The dialog says *not saved to disk*, and whether their text is kept
   for recovery or lost.
2. **A quit is never refused.** Pending approvals and review-ready changes are named, and **Quit**
   is still offered.
3. **What could not be kept or confirmed is said in the window before it closes:** with **Cancel**
   while nothing has ended, and one **Quit** once the sweep has run.
4. **`Cmd+Q` asks now,** through D7, gated on its spike, with the fallback to `terminate:` and the
   CI guard.
5. **A terminal with only its idle shell does not ask,** for the quit and, in slice E, for the
   project close, through one shared predicate.

D1-D9 stand as written. The slices go in the order A, B, C, D, E; D (the text) is the reviewer's.
Each slice is its own commit and its own review request.

## Decided in review 738 (2026-12-07, by the reviewer)

Slice A observed every loss this RFC names, on a real build: the last typing missing from the
recovery record, nothing kept with recovery off, a pending approval gone after reopening, and a
review-ready change's file kept while its review state was not. **What is true today stands.**

**D1's predicate: a terminal whose shell was replaced by `exec` is running something.** With `exec
sleep 303`, the session has one member, the leader, and it is the command. "Members other than the
leader" reads that as idle. So the predicate also asks:

- **is the leader still the program the terminal launched?** It compares the leader's executable
  (`/proc/<pid>/exe` on Linux, `proc_pidpath` on macOS) with the launched shell's, resolved when
  the terminal started. It never compares `comm`, a name a process sets for itself.
- **If it cannot read or resolve either one, the terminal is running something.** As with every
  other reading, a failure can only add a question.

`exec ssh host` and `exec vim file` are ordinary, and quitting over them without asking is the loss
this RFC exists to name. Treating `exec` as an opt-out, the way `setsid` is, was rejected: `exec`
does not leave the session, and nobody uses it to mean "outlive this window".

**D2's detail line is corrected before it is reused.** Slice A's probe also showed that `nohup …
& disown` leaves the job **in** the session, so the sweep ends it. The line *"…but not jobs detached
with nohup, disown or setsid"* is therefore false for `nohup` and `disown`. It is corrected as its
own subject (review 739) before the quit dialog repeats it. The quit dialog says what ends, and
does not name an opt-out.

## Decided in review 744 (2026-12-14, by the reviewer)

**On macOS, a terminal launched as `/bin/sh` and now running the shell macOS selects for `sh` is
the same shell.**
- **Why it is needed.** macOS's `/bin/sh` is a stub. Under the same pid it replaces itself with the
  selected shell (`/bin/bash` by default), so the rule as written read every idle terminal as
  running something, and every quit on a Mac would ask.
- **The exception is narrow.** Only `/bin/sh` launched gets it, and only for the listed shells.
  `exec sleep` still reads as running.
- **What it widens, and why that is acceptable.** On a Mac, `exec zsh` typed into a terminal now
  reads as idle. That case is no different in kind from an idle shell: a shell with no other
  process in its session, replaced by another such shell. Neither has anything running that the
  quit would end without asking.
- **The other limit was already there.** A shell running a loop of builtins starts no process, so it
  reads as idle on both platforms. This decision does not create that limit and does not widen it.
- **The rejected alternative.** A settle delay at launch would make the reading depend on timing.
- **The platforms differ in one case,** and in the safe direction: on Linux, `exec bash` from `sh`
  asks.

**The exit sweep's deadline becomes 3 s (decided 2026-12-14, review 744 round 2).** D4 step 2 says
*"one shared 1 s deadline … bounded at about 1.3 s"*. The measurement disproved that bound for the
case it was written for.
- **The measurement.** The real exit sweep, over ten terminals whose jobs ignore `HUP`, on the macOS
  runner, 100 trials per run.
  - In 37 and 39 of 100 trials, a session was not confirmed.
  - The sweep's median time was 1.21 s: the deadline, not the jobs, ended it.
  - 999 of each 1000 jobs were dead within 3 s of the sweep returning.
- **What the 1 s deadline would cost.** On a busy Mac, D5's *"Some processes may still be running"*
  would appear for sessions that were about to end. The message would be true when shown, and it
  would teach users to ignore it.
- **Unaffected:** Linux (0 of 100, at most 0.48 s), and idle shells on both platforms (0 of 200, at
  most 0.78 s).
- **Decided:** `EXIT_SWEEP_DEADLINE` becomes 3 s, with the 200 ms grace unchanged, so a quit is
  bounded at about 3.2 s.
  - The bound is reached only when something refuses to end. *Quitting…* is on screen meanwhile.
  - It is one constant for every exit route, as before: the window close, `Cmd+Q` and the signals.
  - The per-pane `Drop` deadline is unchanged.
- **Kept only if the re-measurement at 3 s shows that an unconfirmed session is one still alive
  afterwards,** not one that was ending.

## Decided in review 746 (2026-12-15, by the reviewer): how D7 is built

The spike (review 746) read Apple's pages and `winit` 0.30.13's source. It found two defects in
D7's literal design, and both decide how it is built.

**1. `performClose:` would sound the alert on every `Cmd+Q`.** Apple's page for
`-[NSWindow performClose:]` says: *"If the window doesn't have a close button or can't close (for
example, if the delegate replies [false] to a [windowShouldClose:] message), the system emits the
alert sound."* `winit`'s delegate always replies `false`, and queues a close request instead. So the
question would open together with the system's error sound, every time. A sound that means *"that
failed"* on an action that worked is something a user can misread. That rules out every
`performClose:` design.

**2. A menu item with no target is disabled when nothing in the responder chain answers it, and a
disabled item's key does nothing.** Apple: *"its keyboard equivalent is also disabled."* So with
D7's literal `nil` target, `Cmd+Q` could do nothing at all, for example with the window minimised.
That breaks D7's own rule that `Cmd+Q` must never do nothing. **A fallback cannot be a property of
the item,** because a disabled item never runs. It must be chosen when the key is pressed, by code
that always runs.

**Decided: the spike's option T2.**
- The Quit item, found by its action `terminate:`, gets **Tekstide's own target object**. It has one
  action, and the object is kept alive in a `static`, because `target` is weak.
- When the key is pressed, the action hands the shell a quit request directly, through a channel
  into `iced`'s runtime. That is the same request the close button makes. **If the shell cannot take
  it, the action calls `terminate:`,** which is RFC-080's sweep with no question.
- An item whose set target implements the action is enabled, so `Cmd+Q` always runs our code. No
  alert sounds, and nothing of `winit`'s delegate is touched.

**Added, for every platform: when the question opens, the window is restored and brought forward.**
`Cmd+Q` with the window minimised, or a taskbar's *Close* on a minimised window on Linux, would
otherwise open the question where nobody can see it. That is a quit that seems to do nothing.
`iced` 0.14 has `window::minimize(id, false)` and `window::gain_focus(id)`. A compositor may refuse
focus, and the build reports what each platform does.

**The Dock's *Quit* and logout.**
- D7 does not touch either. It changes one item's target, so neither route is any worse than
  before.
- **The Dock's *Quit*** sends the quit Apple event. The build sends that same event to a real
  process on the macOS runner, and shows whether RFC-080's observer runs.
- **Logout cannot be shown on a runner.** On macOS, logout asks each application to quit with the
  same kind of Apple event; it is not a signal. Line 46 is corrected to say so.
- **What is claimed: "unchanged by D7; the Dock's route shown on the runner; logout not shown".**
  The page says no more than that.

**Spike condition 3 is met in substance.** No macOS was available, so the window states could not
be produced. That is why the build begins with a diagnostic on the runner, which settles them before
anything is relied on.

## Decided in review 747 (2026-12-16, by the reviewer): what the build showed

**Measured on the macOS runner** (CI run `49530233545`):
- **The literal design's defect was real.** With `performClose:` and no target, the Quit item is
  disabled when the window is minimised and when there is no key window.
- **T2's item is enabled in all three states.** In each of them the quit request arrives, both from
  the item's action and from a synthesised `Cmd+Q` handed to the main menu. With nobody listening,
  the fallback `terminate:` runs, and RFC-080's observer fires.

**The guard is two checks, and neither covers the other.**
- The runner test retargets the menu itself, so it cannot see a product that never does.
- The real-app launch step requires the app's own `TEKSTIDE_QUIT_MENU_RETARGETED` line.
- Each was shown red by its own ablation on the runner.

**The Dock's *Quit*.** A child process with RFC-080's observer was asked to quit by
`NSRunningApplication.terminate()`. The sweep ran. `osascript … to quit` did not reach the child on
the runner, and nothing is claimed from it. **What is claimed is no more than that:** a normal
quit requested by another process runs the sweep. That the Dock sends the same request is claimed
only if Apple's page is quoted.

**The window when the question opens, on Wayland.** `gain_focus` does nothing there, so the question
can open in a window that is not focused. Seen in a nested `niri`. A question nobody notices is a
quit that seems to do nothing. So:
- **Decided:** the question also asks for the user's attention, as RFC-058 D9 already does
  (`request_user_attention`, `Informational`). On Wayland that is the call that works.
- **When the question closes,** by **Cancel** or by quitting, the request is withdrawn
  (`request_user_attention(id, None)`). A flag must not outlive the question it was raised for.

**Accepted dependency edge:** `winit` 0.30.13 as a macOS **dev**-dependency of `tekstide`.
- It is already in the lockfile, and no package is added.
- The guard must build `winit`'s real menu. A copy of `winit`'s menu code would test the copy.

## Decided in review 748 (2026-12-16, by the reviewer): the record of a close that does not ask

Slice E stops the project close from asking when the project's terminals are all idle shells
(acceptance-time decision 5). Review 748 measured what the audit holds today, against the real store:
- **a confirmed close of an idle-shell project:** `Authorized`, one `Terminated` per terminal, then
  `Applied`;
- **a cancelled one:** `Cancelled`;
- **a close with no terminal:** nothing.

**Decided: the record follows what the close does to processes, not whether it asked** (the
review's option O1).
- **A project close that ends at least one terminal is recorded,** asked or not:
  - `Authorized`;
  - one `Terminated` per terminal;
  - then `Applied`, `Failed` or `NothingToConfirm`, by RFC-079's mapping.
- **A close that ends nothing records nothing,** as today.
- **`Authorized` records that the user took the close action in trusted UI.** When the close asked,
  the action is the answer. When nothing needed asking, it is the press of `×` or `Delete`. **It does
  not record whether a question was shown,** and no text may say that it does. The audit view's
  label is *Authorized*, which is true in both cases. No label says *confirmed*.
- **`Cancelled` is written only for a question that was asked and declined** (RFC-066 D10). A close
  that did not ask cannot produce it.

**Why not the other two options.**
- **Recording nothing (O2)** would lose the one durable trace of a terminal whose session could not
  be confirmed empty: RFC-079's `Failed`. The store refuses a `Failed` without its `Authorized`.
  Writing both after the fact would describe an authorisation that came after the act.
- **A new outcome or reason (O3)** costs a schema migration, and a rule for what older builds do with
  a record they do not know. Its only gain is saying whether a question was shown, and that is not a
  fact the audit needs.

**RFC-039 §4 is read by this rule.** It asks for the decision to be recorded *"for a project that
had live work"*, written when every terminal counted as live work. Since this RFC, an idle shell
is not live work, but ending it is still something Tekstide did to a process, so it is recorded.
RFC-039 is done and is not edited. This section is where the reading is recorded.

**Round 2 (2026-12-16): the close dialog uses the quit question's words.** Slice E's build showed
that a project with one busy terminal and one idle shell asks *"This will end: 2 running
processes"*.
- **That line counted terminals, and agent runs with no terminal, and called them processes.** It
  gives no reason for the question: the idle shell is counted like the busy one.
- **Decided:** a close that can go ahead says why it asks, with the quit question's own lines from
  the same predicate. For example: *"1 terminal is running something."* It then says what ends, by
  what it is: *"This will end: 2 terminals"*.
- **One predicate, one vocabulary.** The two dialogs now say the same thing about the same
  terminal.
- **The blocked dialog is left for now.** Its *"Blocked by: 1 running process, 1 unsaved file"*
  lists a reason that does not block. That is RFC-066's dialog, and it is on the owner's list.
