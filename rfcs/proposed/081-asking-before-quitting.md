# RFC-081: Asking Before Quitting

Status: **Proposed 2026-12-07 by the reviewer**, as RFC-080 *Decided on acceptance* item 3 asked:
written once RFC-080's slices A-C were accepted, against the sweep that actually ships. Number taken
from the tree's own maximum plus one. Four decisions are the owner's, in *Acceptance-time decisions*
at the end. Nothing here is implemented.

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
3. **Up to about 2 s of typing can be lost.** Recovery records are written every 2 s and are not
   written again when the window closes.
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
- **Signals** (`SIGTERM`, `SIGINT`, `SIGHUP`) run the sweep and cannot ask. Logout is a signal.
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

A close request no longer ends the app at once. Tekstide reads `assess_close` for every open
project and **asks only if any of them has**:

- a running terminal or an active agent run (`RunningProcess`);
- a pending approval (`PendingApproval`);
- a review-ready change (`ReviewReadyChange`);
- counts that could not be read (the provider states). The dialog then says that it could not
  check, rather than claiming nothing is there.

**Unsaved files alone do not ask,** because D4 makes them recoverable in full (acceptance-time
decision 1). If the dialog shows for another reason, it names them too, as kept.

With nothing on that list, the window closes at once, after D4.

## D2: what the dialog says

- **Title:** *Quit Tekstide?*
- **What will end, by count, per kind, across all projects,** in the project close's own words:
  *"This will end: 3 running processes, 1 pending approval."*
- **Which projects,** by canonical path, escaped and bounded. At most five are listed, then *"and N
  more"*.
- **When processes will end,** the project close's own detail line: *"Backgrounded jobs end too,
  but not jobs detached with nohup, disown or setsid."*
- **What each other kind means, in one plain line each,** written in slice D against what slice A
  observed:
  - unsaved files: kept, and offered back when the project is reopened;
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

## D4: before the window closes, keep what can be kept, then sweep once

On every window close, asked or not, in this order:

1. **Write every dirty document's recovery record.** This closes the 2 s window. If a write fails,
   that is said in D5's way, by naming the file.
2. **Run RFC-080's exit sweep once,** `sweep_all_live_sessions_for_exit()`, over every live terminal
   at once: one shared 200 ms grace and one shared 1 s deadline. **The quit is then bounded at
   about 1.3 s, however many panes resist,** instead of about 1.2 s per pane. Each `Drop` afterwards
   finds its session empty and takes two readings.
3. **Exit,** with `iced::exit()`.

**The window keeps drawing while this runs.** It shows *"Quitting…"* and accepts no other input.
The sweep runs off the UI thread. This is the owner's 2026-12-05 direction (RFC-080, *Corrected
2026-12-05*): meet the wait with UI, not by giving back the second reading.

## D5: if the cleanup could not be confirmed, the window says so before it closes

If the sweep reports any session unconfirmed, or a recovery record could not be written, **the
window stays open and says so**, then closes when the user presses the one button:

> *Tekstide could not confirm that every terminal's processes ended. Some may still be running.*
> `/path/to/project`
> **Quit**

This closes the gap RFC-080 slice D found. It says only what is known: "could not confirm", never
"a process is still running", the same rule as `status-bar-containment-not-confirmed`. No pids and
no command names, because process-table text is untrusted. The error output keeps its line too
(acceptance-time decision 3).

## D6: the edges

- **A second close request while the dialog is open does nothing.** Nothing quits without the
  answer.
- **Close requests during *Quitting…* do nothing.** The sweep is bounded, and a second request must
  not cut it short.
- **Cancel restores exactly what was there,** including a modal that was open before the close
  request. Nothing ends and nothing is written, apart from D4 step 1's recovery records, which are
  harmless to write early.
- **A signal during the dialog** quits as RFC-080 D6 says, without asking. A signal cannot be asked
  about.

## D7: `Cmd+Q` on macOS asks too (spike-gated)

`Cmd+Q` is the usual way to quit on a Mac, so a question that only the close button asks would
teach a Mac user that Tekstide never asks.

**The proposal:** after launch, retarget the **Quit** item of `winit`'s default menu from
`terminate:` to the key window's close, so `Cmd+Q` becomes a close request and reaches D1. It uses
documented AppKit API only: `NSMenuItem`'s `action` and `target`, and `-[NSWindow performClose:]`,
which Apple describes as simulating a click on the close button. It touches nothing of `winit`'s
delegate. The `objc2` dependency rule of review 735 applies unchanged.

**It is gated on a spike, which stops and reports if any of these fail:**

- Apple's documentation is cited for each call, as in review 735;
- `winit` 0.30.13 builds the menu once and never rebuilds it (checked in its source);
- with no key window (minimised, or another app's window in front), `Cmd+Q` still reaches the
  question rather than doing nothing;
- `terminate:` from elsewhere, such as the Dock's *Quit* or logout, still runs RFC-080's observer.
  Those routes do not ask, and the page says so.

**If the spike fails, or the owner defers it** (acceptance-time decision 4), `Cmd+Q` stays as
RFC-080 left it: it sweeps and does not ask. The page then says plainly that `Cmd+Q` does not ask.

## D8: tests

The GUI test pyramid applies: each property at the cheapest level that can show it.

- **Unit:** the decision of D1 over every reason code and provider state. Ablation: let a dirty file
  alone ask, or let `PendingApproval` not ask; each is red.
- **Headless:** the dialog's lines for a fixed set of projects, including the five-path bound, a
  path with bidi overrides, and focus starting on Cancel.
- **The order of D4,** through the real update loop: a dirty buffer edited after the last tick is
  in its recovery record after a close request. Ablation: skip step 1, and it is red.
- **D4's single sweep:** ten panes with jobs that ignore `HUP` quit in about 1.3 s, not about 12 s.
  Ablation: exit without step 2, and the time is per pane again.
- **D5:** with RFC-080's forced-reading seam making one session unconfirmable, the window does not
  exit and shows the line. Ablation: exit regardless, and it is red.
- **D6:** a second close request while the dialog is open, and one during *Quitting…*, change
  nothing.
- **D7,** if built: on the macOS runner, sending the Quit item's action produces a close request,
  not `terminate:`. As in RFC-080, no real `Cmd+Q` can be pressed there, and the request says so.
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
- **B: the window close.** D1-D6 and D8's tests.
- **C: `Cmd+Q`,** if decision 4 includes it. The spike first, then D7.
- **D: the text,** by the reviewer.

Each slice is its own commit and its own review request.

## Non-goals

- **Asking on a signal or on logout.** A signal cannot be asked about.
- **"Quit and leave the terminals running."** §4a: nothing would own them.
- **Keeping pending approvals or review state across a quit.** That is persistence, its own RFC if
  wanted. This RFC only makes their loss said before the click.
- **An audit record of a quit.** RFC-080 states that quitting records nothing, and the page says so.
  A record needs the store open at exit and a schema change, for a fact the user has just been
  shown. If it is wanted, it is its own RFC.
- **Asking when only unsaved files are open,** unless the owner decides otherwise (decision 1).

## Risks

- **A quit that hangs.** D4 is bounded at about 1.3 s for the sweep, and the window says what it is
  doing. The recovery write is bounded by the number of dirty documents.
- **Dialog fatigue.** D1 asks only when something would be lost, as the project close does.
- **D7 depends on `winit`'s menu.** A `winit` upgrade can rebuild it or change the item. If D7 is
  built, it gets a Standing Watch in the release checklist, rechecked at every `winit` upgrade.
- **A bug in the intercept could make the window impossible to close.** D8's tests cover each path
  to `iced::exit()`, and a signal or `Cmd+Q` (without D7) still quits.

## Acceptance-time decisions, for the owner

1. **Unsaved files alone: quit at once, or ask?**
   - **Recommended: quit at once.** D4 writes their recovery records first, and reopening the
     project offers them back. Asking every time a file is unsaved is the confirmation that trains
     people to dismiss it.
   - Alternative: ask, as most editors without recovery do.
2. **A quit with pending approvals or review-ready changes: name them and allow it, or refuse as a
   project close does?**
   - **Recommended: name them and allow it** (D3). A refused quit sends the user hunting through
     every project, and the other routes cannot refuse.
   - Alternative: refuse, with the same *Blocked by* list as a project close.
3. **When the cleanup cannot be confirmed: keep the window open and say so, or close and write only
   the error line?**
   - **Recommended: keep it open and say so** (D5). Otherwise the one route that can still say it
     says nothing, which is the gap slice D found.
   - Alternative: the error line only, as `Cmd+Q` and the signals do.
4. **`Cmd+Q`: route it to the question now (D7, spike-gated), or later?**
   - **Recommended: now.** It is how most Mac users quit, and a question that `Cmd+Q` skips teaches
     them that Tekstide never asks.
   - Alternative: defer to its own RFC. The page then says that `Cmd+Q` does not ask.
