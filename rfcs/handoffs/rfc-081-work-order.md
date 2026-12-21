---
title: "RFC-081 work order: observe (A), the window close (B), Cmd+Q (C), the text (D), the project close (E)"
status: "**Done: released as `0.44.0` 2026-12-21** (`release-0.44.0.md`). **Issued 2026-12-07 by the reviewer** to the dev team. It orders work that is already authorised: RFC-081 was accepted by the owner on 2026-12-07, with all five acceptance-time decisions as recommended. Slice A may start. Which release ships it is the owner's to scope; this order does not decide that."
target_milestone: "M14"
created: "2026-12-07"
---

# RFC-081 work order

**The specification is the RFC:**
[`rfcs/done/081-asking-before-quitting.md`](../done/081-asking-before-quitting.md),
including *Checked against the owner's philosophy* and *Decided on acceptance*. This order adds
only what the RFC leaves to the implementer.

**Read before starting:**

- [*What closing a project must not lose*](./039-interaction-model-and-visible-affordances/what-closing-a-project-must-not-lose.md),
  all of it. Its §1, §2, §3 and §4a bind the quit as they bind the project close.
- [*What containment must not become*](./043-terminal-process-containment/what-containment-must-not-become.md),
  §1 and §3.
- RFC-066 (`rfcs/done/066-a-refused-close-must-not-have-already-terminated.md`), D1, D4 and D5.

**Five slices, in order: A, B, C, D, E.** D is mine. Each other slice is its own commit, or commits,
and its own review request; the next starts after the previous one is accepted. Local runs go
through `heat-guard.sh`; ablations go through `ablate.sh` in narrow mode; keep every log under
`.git-exclude/tmp/`. CI is the full matrix.

## Slice A: observe before building (review request 738)

**Nothing is built in this slice.** RFC-081's facts about what a quit loses are read in the code,
not seen. RFC-066 D5's rule applies: a defect nobody has seen happen might not be the one we think.

On a real build of `main`, in a nested compositor, with a throwaway project and a throwaway
`XDG_STATE_HOME` (the GUI rules), close the window with each of these present, then start Tekstide
again, reopen the project, and report what came back:

1. **A dirty buffer typed into within the last 2 s,** recovery on. Is the last typing in the
   offered record?
2. **A dirty buffer, recovery off** (`persist_unsaved_buffers = false`). Confirm nothing is offered.
3. **A pending approval.**
4. **A review-ready change.** What is on disk, and what review state is shown after reopening?

For 3 and 4, if one cannot be produced on a real build, say so, and show it through the headless
state with a test instead. Do not guess.

**Also report the idle-shell reading** that D1's predicate will rest on, on Linux: what the session
enumeration returns for a terminal with only its idle shell, a running command (`sleep 300`), a
backgrounded job, and a stopped job (`Ctrl+Z`). **Show whether the leader can be told from the other
members in every case.** If it cannot in one of them, stop and report.

**The request must contain:** for each item, what was done and what came back, with the evidence
(captures or log lines). **If anything differs from the RFC's *What is true today*, it goes first in
the request.**

**After slice A is accepted,** my response gives the dialog's strings (D2 and D5), written against
what you observed. Slice B uses exactly those.

## Before slice B: two subjects found in slice A (added in review 738)

**Each is its own commit and its own review request, in this order, before slice B starts.**

**739: `nohup` and `disown` do not leave the session.** Slice A's probe found a `nohup sleep 304 &
disown` job still in the terminal's session. The sweep ends every member of the session, so the
close ends it. Since `0.15.0`, the dialog, the page and the `CHANGELOG` have said the opposite.

- **First, the evidence, as a permanent test,** beside
  `a_job_that_leaves_the_session_via_setsid_survives_a_real_close`: a job started with `nohup …
  & disown` in a real terminal, then a real close. It asserts the job **is** a session member
  before the close and **is dead** after it. It runs on Linux and on the macOS runner. If either
  platform shows otherwise, stop and report: the correction below would then be wrong there.
- **Then the dialog line,** `project-close-dialog-running-process-detail`, becomes exactly:

  ```
  project-close-dialog-running-process-detail = Backgrounded jobs end too, including jobs run with nohup or disown.
  ```

  The doc comment in `shell.rs` that quotes it follows.
- **Not yours:** the page, the `CHANGELOG`, RFC-043 and the security document. I correct them
  against your test's result.

**739, round 2 (added in my response to 739):** the three doc comments that still carry the
premise, found by the dev team: `crates/tekstide/src/shell.rs:6282`,
`crates/tekstide-core/src/runtime/terminal/termination.rs:166` and
`crates/tekstide-core/src/audit/integration.rs:241`. Each says that only `setsid` leaves the session,
and that `nohup` and `disown` jobs stay in it and are ended. **Since the owner's decision of
2026-12-07 (RFC-043, *Decided 2026-12-07*), `setsid` is a limit, not the opt-out:** none of the three
may call it "D2's opt-out" any more. The way out is to run the process outside Tekstide's terminals. One commit. Do it in the same turn as
740, and report it under a round-2 heading in 739's request.

**740: trust after a restart, and a run while Restricted.** Investigate and report; **fix nothing.**

- Slice A's project came back Restricted after each restart, although its audit store holds three
  applied `trust_grant` rows. The grant dialog promises *"this session and every session after"*,
  and the page says a restored project with a recorded grant is re-checked against the audit
  store. **Reproduce with a throwaway state, and find where the re-check does not find the grant.**
- In slice A's last session, the configured AI CLI launched while the status bar read Restricted.
  The page says a run needs workspace trust. **Find out which was true at that moment: the trust
  state, or the status bar.** If a run can start in a project that is Restricted, that is a security
  finding: say so first in the request.

## Before slice B, continued: three items ordered in my response to 740

**In this order, each its own commit or commits and its own review request.** 741 is a security
fix and goes first.

**741: every agent run needs a trusted project.** 740 showed that a configuration-defined profile
starts in a Restricted project. `to_ai_cli_profile` gives every configured profile
`NoKnownWorkspaceDiscovery`, with the evidence *"no workspace discovery declared"*. That is the
fail-open default RFC-010's QA evidence warned of ("first real profiles should make this field
explicit or fail-closed"). The built-in profile was made fail-closed; configured profiles never
were. The README, the keyboard reference and *Getting started* all promise that a run needs a grant.

- **The rule, in `AgentRunLaunchValidator::validate`:** a project that is not `Trusted` refuses
  **every** agent run, whatever the profile's source or declarations. The refusal is the one the
  built-in profile gets today: the same message, and a `restricted_mode_blocked` record.
- **The configured profile tells the truth too:** `MayDiscoverWorkspaceFiles`, with evidence that
  says nothing was declared, so it is assumed. The launch summary then stops claiming a
  declaration nobody made.
- **Trace every route that starts an agent run to the validator,** from the call-graph root: the
  configured profile, the built-in one, `Managed` and the adapter path. Show the calls. A route
  that does not pass through it is the finding to report first.
- **Tests:** a configured profile in a Restricted project is refused through the real shell path,
  and writes the record; the same profile in a trusted project launches. **Ablation:** remove the
  trust check, and the refusal test goes red.
- **Existing tests whose expectations change:** name each, with the old expectation, the new one,
  and why the new one is right, verified before you change it.
- **Not yours:** the public text. I correct it against your result.

**741, round 2 (ordered in review 741, 2026-12-08).** Round 1 is accepted, including the
unordered change: a Restricted project no longer asks to confirm a configured profile. Two items
remain. Make them one commit, before or after 742, whichever disturbs your work less. Report it as
a dated round-2 heading in the same review request, `741-…md`.

- **`AiCliProfile::new` fails closed.** Its default becomes `MayDiscoverWorkspaceFiles`, with the
  summary *"profile does not declare what it reads, so it is assumed to read workspace files"*. A
  profile that reads nothing must now say so. This is the fail-open default RFC-010's QA evidence
  warned of; the final gate makes it harmless, and a default that is only harmless because of a later
  check is not clean. Some tests relied on the default to reach a later layer. Give each one an
  explicit declaration, as `past_the_trust_gate` does. **Name every such test**, counted by grep, as
  in round 1. Tell me if any test needs more than that declaration.
- **Prove the shell's handling of `ProjectNotTrusted`.** Round 1 added it to two matches,
  `agent_run_launch_refusal_symbol` and `record_restricted_mode_blocked_if_applicable`. No test
  fails if either is removed: the route test reaches `WorkspaceDiscoveryBlocked` and accepts
  either variant. Add a `ProjectNotTrusted` case to
  `a_restricted_mode_blocked_record_appears_only_for_workspace_discovery_refusals`: a profile that
  declares it reads nothing, in a Restricted project, refused with `ProjectNotTrusted`, the
  `workspace-blocked` symbol, and one record. Rename the test to say it covers trust refusals, not
  discovery refusals only. **Ablation:** remove the new arm from each match, one at a time. Each
  removal must turn the test red.
- **Not ordered:** the `WorkspaceLocal*` refusals still write no `restricted_mode_blocked` record.
  No product route reaches them now. Leave it.

**741: done, 2026-12-08.** Round 2 (`a8e9d998`) is accepted. The default fails closed; three shell
tests now say what their profile reads; and the two `ProjectNotTrusted` arms are each proven by an
ablation. The test's old name stays in the historical handoff documents, which record what was true
when they were written.

**742: trust persists across a restart.** 740 found the cause: the recent-projects cache is written
once, at startup, and a grant or a revoke never writes it. The audit store can only demote on
restore.

- **Save the recent-projects state when trust changes,** on grant and on revoke, through the same
  writer the startup uses.
- **Keep both checks on restore:** the cache says `Trusted`, **and** the audit store's newest
  applied trust row is a grant. Do not add promotion from the audit store alone. Two independent
  records must agree before trust comes back, and either one can withhold it.
- **The startup write:** report whether it can overwrite a newer cache, and fix it if it can.
- **Tests:** grant, then a restart through the real load path, gives `Trusted`; revoke, then a
  restart, gives `Restricted`. **Ablation:** skip the save, and the grant test goes red. Then one
  real run in a nested compositor: grant, close the window, relaunch, and capture `Trusted`.

**742, round 2 (ordered in review 742, 2026-12-08).** Round 1 (`67662711`) is accepted, including
your unordered choice to save one entry, merged into the file as it is now. Two items remain. Make
them one commit, before 743. Report them as a dated round-2 heading in `742-…md`.

- **"Decline Future Capture" persists across a restart.** You found it, and proved it with a test
  that failed: the toggle changes memory only. *Local data and privacy* promises the opposite
  (*"the setting persists across a restart"*), and *Configuration* sends users to it to keep no
  transcripts. **It is a privacy defect, present since `0.12.0`.**
  - The toggle saves the project's entry through the same one-entry save.
  - Rename `persist_recent_project_after_trust_change` to `persist_recent_project_entry`, and make
    its stderr line say *"could not save this project's settings for the next start"*. It is no
    longer only about trust.
  - **Tests:** commit your probe (decline, restart through `restart_through_the_real_load_path`,
    still declined), and add the reverse (allow again, restart, capture on).
  - **Ablation:** the toggle does not save, and the decline test goes red.
- **The user is told when a change was not saved.**
  - The grant dialog promises *"every session after"*, and the stderr line is not where a user
    looks.
  - Whenever the entry is not written, show one line on the Trust Settings surface, for that
    project. Not written means: no store, `Withheld`, or an error.
  - The line belongs to the latest unsaved change, and a later save of that entry clears it.
  - The text, exactly:

  ```
  trust-settings-grant-not-saved = Trust is granted for this session only. It could not be saved, so the next start will open this project Restricted.
  trust-settings-revoke-not-saved = Trust is revoked, but the change could not be saved. If this project shows Trusted after the next start, revoke it again.
  trust-settings-capture-decline-not-saved = Capture is declined for this session only. It could not be saved, so the next start will capture this project's runs again.
  trust-settings-capture-allow-not-saved = Capture is allowed for this session only. It could not be saved, so the next start will decline capture for this project again.
  ```

  - **Why the revoke line is worded as it is.** A revoke updates memory first, and its audit
    record is written on a best-effort basis. If that record and the file save both fail, the
    file still says `Trusted` and the newest applied audit row is the old grant. The next start
    would then restore trust the user took away. That is rare, but it is the one dangerous path,
    and the line is what tells the user.
  - **Tests:** a store whose file is damaged after load (`Withheld`): grant shows the grant line;
    revoke shows the revoke line; a later successful save clears it.
  - **Ablation:** never set the line, and the test goes red.
- **Not ordered; on the owner's list:**
  - a project opened during a session is not added to the file until the next start;
  - the startup write's cross-instance window;
  - a demotion at start is not written back.

  None is made worse by 742.
- **Heat:** run test steps with `-- --test-threads=8`, and report each step's start and peak.
  Three steps that started under 70 °C still peaked at 89.9 to 93.2 °C. If halving the threads
  does not keep a step under 85 °C, say so, and I take it to the owner.

**743: a modal body scrolls by keyboard** (scheduled by the owner, 2026-12-07). The `0.43.0` work
order's open item: at 150% in a 760×560 window, the close dialog's body is cut off, and no key
scrolls it. RFC-081's quit dialog will be the longest modal yet. snora 0.69 confirms the cause: in
the `iced` 0.14 we both pin, nothing scrolls content that the keyboard moves through.

- **`modal_dialog_box`'s body `scrollable` gets an id,** and while a modal is open, `Up`/`Down`,
  `PageUp`/`PageDown` and `Home`/`End` scroll it. Use the board's pattern (`shell.rs:2612`, one
  place no `return` can skip). `Tab`/`Shift+Tab`, `Enter` and `Escape` keep their meanings.
- **First, check every modal for a key from that list that already has a meaning there.** If one
  does, stop and report it before changing anything.
- **Tell the user.** Every modal with a scrollable body shows one more hint line, exactly:

  ```
  modal-hint-scroll = Up/Down and Page Up/Page Down scroll the text.
  ```

- **Tests:** a unit test that each key produces the scroll task; **ablation:** drop the key
  mapping, and it goes red. Then a real capture at 150% in a 760×560 window: the close dialog with
  a long project path, `End` showing its last line, and `Home` its first.

**742, round 3 (ordered in review 742 round 2, 2026-12-12).** Round 2 (`0d279cc7`, `83cc24f4`) is
accepted, including your unordered rule that a change that did not take effect shows no line, and
its fix. Do this round before 743. One commit; report it as a dated round-3 heading in `742-…md`.

- **One line per kind, as you recommend.** Keep one trust line and one capture line per project.
  Each is set by its own kind of change. A successful save clears both, because the entry it writes
  carries both settings. **Test:** an unsaved grant, then an unsaved decline: both lines show.
  **Ablation:** go back to one line, and it goes red.
- **A revoke always takes effect, even when the audit store will not open.** My round-2 order said a
  revoke updates memory first. That was wrong for this path, and you showed it: the handler returns
  before touching the project, so the button does nothing and says nothing. **That is a security
  defect, present since `0.10.0`.** The user believes trust is gone; the session, the file and the
  next start all keep it.
  - Revoking is the safe direction. RFC-047 D4's rule is that a broken audit store makes an action
    unrecorded, not refused. That holds most of all for taking trust away.
  - So, when the store will not open: revoke the project, keep the audit-health failure that the
    open already records, and save the entry. The next start then reads `Revoked` from the file and
    restores no trust, whatever the audit store holds.
  - If the file save fails too, the revoke line already says what to do.
  - How the core is reached is yours: `ProjectSession::revoke_trust` is `pub(crate)`. Say what you
    chose.
  - **Tests:** commit your probe, asserting the fixed behaviour: a grant, then a revoke with the
    audit store unreadable, then a restart with it readable gives a project that is not `Trusted`.
  - **Ablation:** put the early return back, and it goes red.
- **The grant under a broken audit store: investigate, do not change.** RFC-047 D4 decided that a
  grant proceeds unrecorded, and the grant dialog says *"This grant will not be recorded while the
  audit store is degraded."* The handler does something else. When the store will not open, it
  returns. When the store opens, `grant_project_trust`'s `append_required` refuses the grant if the
  write fails. Since 742, a grant without an audit row also cannot survive a restart. **Report, each
  shown by a test:**
  - what the user sees, and what the next start does, when the store will not open;
  - the same, when the store opens but the write fails;
  - the same, when the health is degraded from an earlier failure and the store now works.

  Name every case where the dialog's sentence is false. The decision is mine after your report.

**743, ruled in review 743 (2026-12-12).** Your stop was right: `Up`/`Down` already move focus in
every modal, and the highlight in the folder browser and the recovery offer. **Option A, with one
change for the two list modals.**

- **`Up`/`Down` keep their meaning everywhere.**
- **In the eleven modals without a highlighted list,** `PageUp`/`PageDown` and `Home`/`End` scroll
  the body. The ordered hint line is replaced. Show it in those eleven only, exactly:

  ```
  modal-hint-scroll = Page Up/Page Down and Home/End scroll the text.
  ```

- **In the folder browser and the recovery offer, those four keys stay unmapped, and the view
  follows the highlight.**
  - Scrolling a list away from its highlight would bring back the hazard you found: `Enter`
    acting on a row the user cannot see.
  - So in those two modals, every highlight move scrolls the body so that the highlighted row is
    in view. The arrows then reach every row and every line of the body.
  - The handler does not know the layout. If the rows are of equal height and the scrollable holds
    only the list, `snap_to` with a relative offset of `index / (count - 1)` always shows the
    highlighted row whole. If the body holds more than the list, say what you did and show it.
  - **First,** show the hazard with a test or a capture: a long folder, the highlight moved below
    the visible area. If it cannot happen, say so and skip this part.
- **Tests:** each of the four keys produces the scroll task in a text modal, and none does in a list
  modal. A highlight move produces the follow task. **Ablation:** drop each mapping, and its test
  goes red.
- **Capture at 150% in a 760×560 window:**
  - the close dialog with a long project path, `End` showing the last line and `Home` the first;
  - a folder browser on a long folder, the highlight moved past the first screen and still visible.

**742, round 4 (decided in review 742 round 3, 2026-12-13): a grant that cannot be recorded lasts
for this session only.** Round 3 (`029929f7`) is accepted. You said you saw no version that satisfies
both RFC-047 D4 and the two-records rule. There is one: the grant takes effect, as D4 decided, and
does not outlast the session, as the two-records rule requires. The user is told each part.

- **The grant takes effect whether or not it can be recorded.** That covers your cases A to D,
  which are refused today.
  - The `Authorized` row becomes best-effort, as RFC-046 made it for agent runs.
  - If it is not written, write no `Applied` row either. The trail may be **absent**, never
    **inconsistent**.
  - "Recorded" means the `Applied` grant row was written.
- **An unrecorded grant never writes `Trusted` to the file.** Save the entry with the trust state
  it had before the grant, and the capture choice as it is now.
  - Writing `Trusted` would not stay harmless. Round 3's revoke-without-a-store leaves the file at
    `Revoked`, with an older recorded grant as the newest applied row. An unrecorded grant that
    wrote `Trusted` would then bring trust back at the next start, after the user was told it
    would not.
  - **The rule: the file says `Trusted` only after a recorded grant.**
- **The line, in the trust slot,** for every unrecorded grant: cases A to D, F and G. It replaces
  the not-saved line, which says the same thing for a different reason. Exactly:

  ```
  trust-settings-grant-not-recorded = Trust is granted for this session only. It could not be recorded, so the next start will open this project Restricted.
  ```

- **The dialog's sentence becomes true in every case.** It is false today in B, D and E. Replace
  its text, keeping the key:

  ```
  trust-grant-dialog-degraded-notice = The audit store has not been recording. If this grant cannot be recorded, it lasts for this session only.
  ```

- **Tests: your seven cases, committed**, each asserting the new outcome.
  - A to D, F and G: the session is `Trusted`, the line shows, the file is not `Trusted`, and the
    next start, with the store healthy again, is not `Trusted`.
  - E: `Trusted`, recorded, no line, and `Trusted` after the restart.
  - One more case: a recorded grant, then a revoke without a store, then an unrecorded grant, then
    a restart. The result is not `Trusted`.
- **Ablations:**
  - Refuse the grant when `Authorized` fails: A to D go red.
  - Write `Trusted` for an unrecorded grant: the combined case goes red.
  - Never set the line: its tests go red.
- **Heat:** as before. The owner has the question.

**743, round 2 (ordered in review 743, 2026-12-13).** The implementation (`bfaf6b25`) is accepted.
Two items, one commit, before slice B.

- **The folder browser: keep what `Space` chooses on screen.** Your capture `47` shows the problem.
  The hint says *"Space chooses the folder shown above"*, but the title and the *Current:* line are
  inside the scrollable, so following the highlight scrolls them out of view. `Space` then chooses a
  folder the user cannot see.
  - Move the title and the *Current:* line out of the scrollable, above it, so they never scroll.
  - Then the scrollable holds only the rows, and the follow formula is exact.
  - Check the recovery offer for any text inside its scrollable. If there is some, do the same,
    or say why not.
  - **Capture:** the browser at 150%, the highlight 30 rows down, the *Current:* line visible.
- **Settle the burst.** Ten fast presses moved 30 rows, and ten slow ones moved 10.
  - Send the same burst to a binary built before `bfaf6b25`.
  - If it overshoots there too, it is not 743. Then find whether it is the injector or the app:
    for example, log `KeyPressed` events, with their `repeat` flag if `iced` 0.14 has one.
  - If the app counts one press more than once, that is a defect, and you report it before fixing.

**742: done, 2026-12-13.** Round 4 (`67631f7d`, with `fb212667` for formatting) is accepted. The
grant takes effect in all seven cases; unrecorded grants last for the session and say so; and the
file says `Trusted` only after a recorded grant, enforced in the save itself, so every handler is
held to it.

**743, round 3 (ordered in review 743 round 2, 2026-12-13): the folder browser's errors join the
pinned header.** Round 2 (`2223573d`) is accepted. You asked about `navigate_failed` and
`open_error`: **yes, move them.** Each reports the result of `Enter` or `Space`, so it belongs where
the user is looking. At the bottom of a long list it can be out of sight, and a user who does not see
that the folder failed to open will believe it worked.

- Put them in the pinned header, under the *Current:* line.
- The "empty" and "truncated" notices describe the rows, so they stay with the rows.
- **Capture at 150%:** a failing `Space` with the highlight deep in a long list, and the error
  visible.
- One small commit, before slice B. Report it as a dated round-3 heading in `743-…md`.

**743, round 4 (ordered in review 743 round 3, 2026-12-13): only the latest result shows, and it
names its folder.** Round 3 (`eed0337b`) is accepted. Your capture `84` shows what pinning made
visible. *"Couldn't open that folder."* was left over from the `Enter` on `sub-40`, and it sat
directly under *"Current: /tmp/t743/home/folder-05"*, above the `Space` error. Read top to bottom,
it says the current folder failed to open. It did not: another one did, earlier. The leftover was
there before 743, at the bottom of the list. Pinning it under *Current:* made it misleading.

- **An action clears the other action's notice.** `Enter` clears `open_error`, and `Space` clears
  `navigate_failed`. Each already clears its own. A highlight move clears nothing.
- **The navigate notice names the folder it failed on,** escaped and bounded the way `open_error`'s
  path already is (`untrusted`). Replace the text, keeping the key:

  ```
  browse-navigate-error = Couldn't open { $path }.
  ```

- **Tests,** at the state level, no layout needed:
  - a failed `Enter` then a failed `Space` leaves only `open_error`;
  - the reverse leaves only `navigate_failed`;
  - the navigate text contains the failed folder's path, not the current one.
- **Ablation:** drop each clear, and its test goes red.
- **No capture needed;** the placement is round 3's. One small commit, before slice B.

**743: done, 2026-12-14.** Round 4 (`96f6927c`) is accepted. Only the latest `Enter` or `Space`
result shows, and the navigate notice names its folder, bounded and escaped by the same function as
`open_error`'s path. Next: slice B.

**The burst: left open, as you reported it.** It did not reproduce on either binary, and the event
log showed exactly one event per press, with `repeat` never set. If it is seen again, report it
with the event log. Round 1's captures `41`, `42` and `45` are not to be used to count rows.

## Slice B: the window close

**The code:**

- **The predicate, in `tekstide-core`:** one function, read by the quit now and the project close in
  slice E. It takes `assess_close`'s reasons and the idle-shell reading, and decides whether to ask
  (RFC D1). **Every failure to read a session counts as "running something".** It is pure where it
  can be, so its decision table is a unit test.
- **The intercept:** `exit_on_close_request(false)` and `window::close_requests()`, as RFC *What is
  true today* names, in `iced` 0.14.0 as pinned.
- **The dialog** (D2), with the modal rules of the project close: focus on **Cancel**, `Enter`
  activates the focused button, `Escape` cancels.
- **D4's order,** after **Quit** or when nothing asks: the recovery write, then
  `sweep_all_live_sessions_for_exit()` once, then `iced::exit()`. **The sweep runs off the UI
  thread**, and the window shows *Quitting…* and takes no other input meanwhile.
- **D5's two cases,** with their different controls. **The recovery write stops before any
  terminal ends.**
- **D6's edges.**

**Tests (RFC D8), each with its ablation red and then restored through `ablate.sh`:**

| Test | Ablation that must turn it red |
| --- | --- |
| The predicate's decision table, every reason and provider state | `PendingApproval` or a dirty file does not ask |
| The idle-shell reading, against real sessions | the leader counted as a member |
| A dirty buffer edited after the last tick is in its record after Quit | skip the recovery write |
| A failed recovery write leaves every terminal alive, and Cancel keeps them | sweep before the write |
| Ten panes with `HUP`-ignoring jobs quit in about 1.3 s | exit without the single sweep |
| An unconfirmable session (RFC-080's forced-reading seam) keeps the window open with D5's line | exit regardless |
| A second close request during the dialog, and one during *Quitting…*, change nothing | let the second request exit |

**Plus the headless dialog lines** (the five-path bound, a bidi path, recovery on and off), **and
one real window close on Linux in a nested compositor**, captured.

**The predicate's real-session test runs on the macOS runner too.** The idle-shell reading is new on
macOS, and nothing local can show it.

**Not in slice B:** `Cmd+Q` (C), the project close (E), any page text or CHANGELOG (D).

**Local runs, through the guard:** `fmt`; `clippy -p tekstide-core -p tekstide --all-targets
--all-features`; the new tests; `tekstide`'s `close` tests. Then CI on both platforms.

**Slice B, round 2 (ordered in review 744, 2026-12-14).** The six commits (`a28fbb28` to `f6214e16`)
are accepted, with the `/bin/sh` decision recorded in the RFC (*Decided in review 744*). Three items
remain, in this order. Each is its own commit, reported as a dated round-2 heading in `744-…md`.

1. **Measure the quit's real deadline before anything is said about it.**
   - The production sweep gives every session 200 ms of grace plus a 1 s deadline
     (`EXIT_HANGUP_GRACE` + `EXIT_SWEEP_DEADLINE`, 1.2 s in all).
   - Your own run on the macOS runner confirmed nine of ten `HUP`-ignoring sessions inside that 1.2 s.
     That is the deadline a real quit uses. With it, the user would have been shown D5's *"Some
     processes may still be running"* for a session that was about to end.
   - `f6214e16` was right to keep a wall-clock bound out of the gate. But it moved the test to 8 s,
     so no test looks at the production deadline any more, and the question it raised is open.
   - **Measure, outside the gate:** the real `sweep_all_live_sessions_for_exit_detailed()` over ten
     sessions. Run 100 trials with `HUP`-ignoring jobs, and 100 with idle shells, on Linux and in
     the macOS measurement job.
   - **Report:** in how many trials a session was not confirmed, and the time distribution.
   - **Change no constant.** I decide the deadline from your numbers.
2. **D6: Cancel restores the view, not only the modal.**
   - Your capture `23` shows the Project Board after `Escape`. You believe it came from stray keys
     earlier, but you did not verify it.
   - **Test:** the active surface and the focus zone before the close request equal those after
     Cancel, with and without a modal open.
   - **Then a capture pair:** the view before the close request, and after `Escape`.
   - If the view does change, find out why and report it before fixing.
3. **The keyboard path into the editor, then one real capture with an unsaved file.**
   - You could not get keyboard focus into the editor in your nested compositor. Report how the
     keyboard reaches the editor: which keys, from where.
   - If it cannot, that is a keyboard-reach defect, and it goes to the owner's list. Report it; do
     not fix it here.
   - If it can, capture the quit dialog with an unsaved file, both with recovery on (*"kept"*) and
     with recovery off (*"lost"*). Those lines decide whether a user loses work.

**Slice B, round 3 (ordered in review 744 round 2, 2026-12-14).** Round 2 (`e4a35522`, `0d5cf99a`,
`2defd9b4`) is accepted. The deadline is decided in the RFC (*The exit sweep's deadline becomes
3 s*). Do this before slice C. One commit for the change, and the measurement re-run.

1. **`EXIT_SWEEP_DEADLINE` becomes `Duration::from_secs(3)`.**
   - Its doc comment says *"as `Drop`'s own"*. Replace that with the reason: one sweep ends every
     terminal at once, and the measurement in review 744 round 2 showed a busy Mac needs more than
     1 s for ten.
   - Change nothing else: not the grace, and not `Drop`'s deadline.
2. **Re-run your measurement at the new deadline**, both shapes, 100 trials each, on Linux and in
   the macOS measurement job.
   - **Add one reading, for every session that is not confirmed:** poll its job every 10 ms for up
     to 10 s after the sweep returns, and record when it died, or its `ps` state if it did not.
   - That is what tells a false alarm (the job was ending) from a true one (it was still alive).
   - **Report:**
     - trials with an unconfirmed session;
     - the time distribution;
     - for each unconfirmed session, the time to death, or the state.
   - If an unconfirmed session's job dies soon after the sweep in more than 1 trial in 100, stop
     and report before going on.
3. **Any test or comment that states the bound** (1.2 s, or *"about 1.3 s"*) is corrected to the
   new figure. Grep for them, and name each one.

**Noted, not ordered:**
- **At 150% in a 760×560 window, the editor's last line is cut off.** That is the main window's
  layout, not this slice, and it goes to the owner's list.
- **The dialog's first screen stops at *"In:"*.** It stays as ruled in round 1: the scroll hint says
  there is more, and the default is *Cancel*.

**Slice B: done, 2026-12-15.** Round 3 (`ed2ba845`) is accepted. At 3 s, Linux showed 0 of 1000
unconfirmed sessions and macOS 2 of 1000. Both macOS jobs were still alive 10 s later, in `U<`: true
alarms, which D5 exists to report. The decision in the RFC stands.

**745: `serde_json`'s three advisories and the yanked crates (ordered in review 744 round 3,
2026-12-15). Before slice C.** The scheduled advisories run has failed since 2026-12-07
(`49414006822` and the run before it).
- **The advisories.** `serde_json` 1.0.151 carries RUSTSEC-2026-0649, -0650 and -0659, fixed in
  1.0.157. `owned_ttf_parser`, `serde`, `serde_core` and `serde_derive` are at yanked versions.
- **Why it matters here.** Tekstide parses JSON it did not write:
  - adapter frames on the approval channel, from a process an AI agent runs;
  - and files under the user's state directory: recent projects, recovery records, run records,
    the interface scale, and audit recovery.

  RUSTSEC-2026-0650 is *"Parsing Value from untrusted input can overflow stack"*. A stack overflow
  aborts the process, and an abort skips the exit sweep.

1. **Update:** `cargo update -p serde_json`, plus each yanked crate, by name.
   - Show the `Cargo.lock` diff, and name every package whose version moved.
   - If anything beyond those crates and their own requirements moves, stop and report.
   - No `deny.toml` ignore: a vulnerability is fixed, never carried.
2. **Reachability, for the record and the changelog.** For each advisory, say whether our code
   reaches the affected path, and how. Use the parse sites by `grep serde_json::from_` (seven files
   outside tests), traced to the call-graph root: which input each one reads, and who can write it.
   - Do we use `RawValue`? (My grep finds none.)
   - Do we parse untrusted JSON into `Value` anywhere?
   - Is the adapter frame's size or nesting bounded before parsing?
3. **Gate:**
   - `cargo deny --locked check advisories` clean, locally and in a manual run of `advisories.yml`;
   - the full suites of both crates;
   - CI on both platforms.
4. **From now on, every review request names the latest scheduled `advisories` run and its
   conclusion.** This one went red for a week before anyone saw it. The register's dated note
   (`rfcs/handoffs/dependency-advisories.md`, 2026-12-15) records why.
   - **Withdrawn 2026-12-19, with the weekly timer itself, by the owner's decision.** See
     `rfcs/handoffs/advisory-check-work-order.md`. A review request names an advisories run only
     when its own commits changed the dependency set or the check.

**745, round 2 (ordered in review 745, 2026-12-15). Before slice C.** Round 1 (`3d9004b3`) is
accepted. `serde_json` is at 1.0.157 and `serde` at 1.0.230, and none of the three advisories was
reachable in any shipped build: `raw_value` is off, no `RawValue` is used, and no type has `bool`
map keys. **No patch release is needed for them.** Do these in one commit, reported as a dated
round-2 heading in `745-…md`.

1. **Take your proposal:** `cargo update -p ab_glyph -p owned_ttf_parser`, which moves exactly
   0.2.32 → 0.2.33 and 0.25.1 → 0.25.3.
   - A fix exists, and it is two crates. Carrying a yanked version when a fix exists is the
     register rotting by choice.
   - **Gate:**
     - the full suites of both crates;
     - CI on both platforms;
     - a manual `advisories.yml` run, **green**.
   - `ab_glyph` draws the window title through `sctk-adwaita`, which a compositor without
     server-side decorations uses. If you can show that title in a nested session without such
     decorations, capture it. If not, say so.
2. **Bound the two state files that are read whole** (your sites 4 and 5). Sites 3 and 7 already
   bound their files before parsing, so these two are the exceptions.
   - `recent-projects.json` (and its `.bak`), and `interface-scale.json`, get a size bound checked
     before the read.
   - **Choose each bound from what the file can legitimately hold,** with a wide margin, and state
     the reasoning. A file over its bound is handled exactly as an unreadable one already is:
     - the recent list goes through its existing recovery path (moved aside, then restored from
       the backup);
     - the scale falls back to its defaults, with its diagnostic.
   - **Tests:** an oversized file takes that path, and one just under the bound loads.
   - **Ablation:** remove the bound, and the oversized test goes red.
3. **Bound the reference adapter's frame (site 2)** at the channel's own 8 MiB, before it
   allocates.
   - It is not shipped, but it is the example adapter authors copy. An unbounded allocation from a
     length the peer sends must not be the pattern it teaches.
   - **Test** that an over-length frame is refused, and **ablate** it.
4. **Not ordered:** the channel parses a frame before it checks the run token. The frame is bounded
   at 8 MiB and by the depth limit, and the peer's uid is checked first. Recorded, and left.

**745: done, 2026-12-15.** Round 2 (`0fe236de`) is accepted. The manual `advisories.yml` run
`49432078460` is green.
- **Known limit, recorded, not ordered:** the recent-projects writer has no bound. A list over
  16 MiB, about 30,000 projects, would be saved and then reset at the next start. Nothing realistic
  reaches it.
- **Yours, when convenient, in its own commit:** `launch-scratch-gui.sh` exits silently when `HOME`
  has no `.local/`.

## Slice C: `Cmd+Q` (RFC D7)

**First the spike, as a review request of its own, with nothing built.** It must give:

- **Apple's documentation, quoted from the source and not from a summary,** for every call it
  would use: `NSMenuItem`'s `action` and `target`, and `-[NSWindow performClose:]`. Review 735's
  rule: if a decision rests on a quote, open the source yourself.
- **`winit` 0.30.13's source:** where the default menu is built, that it is built once, and what the
  Quit item's action is.
- **The fallback:** each window state in which the retargeted item cannot reach the question, and
  how `Cmd+Q` then reaches `terminate:` instead. **`Cmd+Q` must never do nothing.**
- **That the Dock's *Quit* and logout still reach RFC-080's observer.**

**Stop and report** if any of these cannot be shown. Then, after my response, build D7 with its CI
test: the Quit item's action produces a close request, and the fallback produces `terminate:`.

**The dependency rule of review 735 applies unchanged:** macOS-only, `objc2`-family versions already
in `Cargo.lock`, no new package in the lockfile. A new feature flag on an existing package is
allowed.

**Slice C, ruled in review 746 (2026-12-15): build T2, beginning with the runner diagnostic.** The
design is decided in the RFC (*Decided in review 746*). This is one request, `747-…md`, with
everything below.

1. **First, the diagnostic on the macOS runner** (your section E). It is `#[ignore]`d and run in its
   own measurement step. It prints, and changes nothing in the product. New AppKit calls are allowed
   in it.
   - **E1.** Build `winit`'s real default menu, then find the `terminate:` item. Print `isEnabled`
     after `menu.update()`, **with `nil` target and with T2's target**, in three states: a key
     window, the window minimised, and no window.
   - **E2.** With T2's target, send the item's action. The quit request arrives, with a window and
     without one. With no receiver, the fallback is taken (through a seam, so the test process is
     not terminated).
   - **E3.** Send the quit Apple event (`osascript … to quit`) to a process with RFC-080's observer
     registered, and print whether the sweep ran.
   - **If E1 shows T2's item disabled in any state, or E2 does not deliver, stop and report.**
     Otherwise go on to item 2.
2. **Build T2.**
   - Found by action; our target kept in a `static`; the request into the shell through a channel
     that is subscribed in every mode, as `close_requests` is.
   - `terminate:` when the shell cannot take it.
   - Retarget after launch, once `winit` has built the menu.
3. **The window comes forward when the question opens,** on every platform:
   - `window::minimize(id, false)` and `window::gain_focus(id)`, then the dialog.
   - Report what each platform does with them, including a compositor refusing focus.
   - **Test** at the level that can show it. **Capture** on Linux in a nested compositor: the window
     minimised, a close request, and the window shown with the question.
4. **The CI guard, on the macOS runner:** the Quit item's action produces a quit request, and the
   fallback produces `terminate:`.
   - **Ablation:** leave the item untouched, and the guard goes red.
   - **Ablation:** drop the fallback, and its test goes red.
5. **Dependencies,** as you resolved them: `objc2` 0.5.2 into `tekstide`'s own macOS dependencies,
   and the `objc2-app-kit` features `NSMenu`, `NSMenuItem` and `NSWindow`. One `Cargo.lock` line, no
   new package. Show the diff.
6. **Every `unsafe` block gets a `SAFETY:` comment** naming the AppKit rule it relies on, and the
   Apple page it is quoted from.

**Slice C, round 2 (ordered in review 747, 2026-12-16).** Round 1 (`c8446c03` … `5c59fd52`) is
accepted. Report the round as a dated heading in `747-…md`.

1. **The question asks for attention, and withdraws it** (RFC-081, *Decided in review 747*).
   - `bring_window_forward` adds `request_user_attention(id, Some(Informational))`.
   - When the quit question closes, its request is withdrawn with `request_user_attention(id,
     None)`. That covers **Cancel**, `Escape`, and the steps of quitting.
   - **Tests:** the opening task has three units. Closing the question by Cancel produces the
     withdrawal. Without a window id, neither does anything.
   - **Ablation:** drop the withdrawal, and its test goes red.
   - **Capture** in your nested `niri`, unfocused, as before. Report what `niri msg --json windows`
     says about the window, including any urgency field, before the request, while the question is
     open, and after Cancel. If `niri` shows nothing, say so; do not claim more.
2. **The CI comment overclaims.** `ci.yml` says that seeing `TEKSTIDE_QUIT_MENU_RETARGETED` is
   *"the end-to-end proof that `Cmd+Q` asks in the shipped binary"*. It shows that the shipped
   binary retargets the item. Say that.
3. **E3's wording.** Your request calls `NSRunningApplication.terminate()` *"the documented quit
   Apple event's path"*. Either quote Apple's page saying so, in the round, or drop the phrase. The
   RFC claims no more than *"a normal quit requested by another process runs the sweep"*.
4. **Not ordered:**
   - **`windows=2`.** T2's item is enabled because its target is set and implements the action.
     That does not depend on how many windows exist.
   - **The `osascript` form.**

**The owner's rules for Rust work were updated (2026-12-16):**
`.git-exclude/rules/project-instructions-rust.md`, *Local Machine Resource Rules*. Read them before
the next round. They apply to every order in this file, and **where an order and the rules differ,
the rules win.** Checked against what is open:
- **Locally, run only what the change touches:**
  - `cargo fmt --check`;
  - `clippy` on the changed crates;
  - the tests of the changed crates.

  CI is the full matrix. Slice C round 2 touches `tekstide` only, so that is the local scope.
- **Ablations:** the guard script and `ablate.sh` already keep the rules. `ablate.sh` refuses the
  whole workspace, and builds with pausing on.
- **Every heavy pass reports its duration and its peak temperature.** 747 gave peaks without
  durations. From the next round, give both, for each step.
- **Stop what stalls:** a run at 0% CPU, or at three times its expected time, is stopped and its
  cause found.
- **Nothing is left behind after a task:**
  - nothing running in the background;
  - no extra worktree;
  - no comparison `target/` directory.

  Checked today: none is left.

**Slice C: done, 2026-12-16.** Round 2 (`479c1964`) is accepted.
- CI `49674334141` is green.
- `niri`'s `is_urgent` is set while the question is open and the window unfocused.
- The withdrawal is carried by its unit test and ablation. The capture could not separate it from
  focus, as the request says.

## Slice D: the text

**Done, 2026-12-16 (with review 747 round 2).** Written:
- *Working with projects*, *Quitting Tekstide*;
- the quit question in the keyboard reference;
- the recovery write on a quit, in *Local data and privacy*;
- the `CHANGELOG`: the RFC-081 entry, the RFC-080 entries' quit lines corrected (the 1.2 s line
  included), and a `tekstide-core` entry.

**Heat, from review 747 round 2:** the test step reached 93.2 °C, under 2 °C from this CPU's
95 °C maximum. From now on, `cargo test -p tekstide` runs at `--test-threads=4`, and its duration
and peak are reported.

I ran `rfc_docs_invariants` alone, through the guard: 28 passed. Build 3.0 s, peak 59.5 °C; test
0.5 s, peak 57.2 °C. If a later check rejects a line of mine, tell me; do not edit it.

Mine, after B and C are accepted: the page (*Working with projects*, *Quitting Tekstide*), which
routes ask and which do not, and the `CHANGELOG`. The dialog strings are given earlier, in my
response to slice A.

## Slice E: the project close adopts the predicate

The project close then asks for an idle shell no more than the quit does. **Before changing
anything, report what the audit records today for a project close with only idle terminals,** and
what it would record once that close no longer asks. The terminals still have to end, through
`request_terminate`, and RFC-039 §4 and RFC-079 govern the record. **Do not decide the record
alone;** propose, and I rule.

**Slice E, ruled in review 748 (2026-12-16): build O1.** Report it as a dated round-2 heading in
`748-…md`. The rule is in RFC-081, *Decided in review 748*.

1. **The close reads the shared predicate.** Use the same terminal reading the quit uses, never a
   second one (RFC-066 D4).
   - When every terminal is an idle shell, and nothing else would ask or block, the close goes ahead
     **without the dialog**.
   - It runs the same sequence a confirmed close runs, including its records, triggered by the
     press of `×` or `Delete` itself.
   - A terminal that cannot be read is running something, so the close asks.
   - A busy terminal, an agent run, and every *Blocked by* reason are unchanged.
2. **The doc comment on `record_safe_close_authorized`.** Replace its paragraph beginning *"Phase
   one of two, for the confirmed-and-closing path only"* up to the end of that sentence with this,
   exactly:

   > Phase one of two, for every close that goes ahead and has a terminal to end: after the user
   > answered the dialog, or, when nothing in the project needed asking about (RFC-081 review 748:
   > only idle shells), after the close action itself. `Authorized` records that the user took the
   > close action in trusted UI. **It does not record whether a question was shown.** `Cancelled`,
   > a close that was offered and declined, skips this call entirely and goes straight to
   > [`Self::record_safe_close_decision`].

   If another doc comment or string says or implies that `Authorized` means a dialog was confirmed,
   list it in the round, with the exact line. Do not reword it; I give the text.
3. **Tests against the real store, one per row of your section C table.**
   - The idle-only row asserts the three records, and that no modal opened.
   - **Ablations:** put the question back, and the idle-only test goes red. Drop the `Authorized`,
     and it goes red.
4. **Report, do not change: the dialog's count.** For a project with one busy and one idle
   terminal, the dialog asks. Paste what *"This will end: …"* says. Both terminals end, and I decide
   whether that line needs new text.
5. **Capture** in your nested `niri`:
   - an idle-shell project closes at once, with no dialog;
   - a project with `sleep 300` asks;
   - the audit view shows the idle close's rows.
6. **Scope and cost, by the rules:**
   - locally, `tekstide-core` and `tekstide` only if both change;
   - `cargo test -p tekstide` at `--test-threads=4`;
   - each step's duration and peak.
7. **The page and the changelog are mine,** after this round. That covers *Working with projects*,
   *Closing a project*, and *Local data and privacy*'s *Safe-close decisions* bullet, which says
   today that a close records *"whether the user chose to terminate it or leave it running"*. Do not
   edit them.

**Slice E, round 3 (ordered in review 748, 2026-12-16).** Round 2 (`fa7330dd`) is accepted. Report
this round as a dated heading in `748-…md`.

1. **The close dialog speaks the quit question's language** (RFC-081, *Decided in review 748, round
   2*). For a close that can go ahead (`can_close`), the dialog reads:

   > Close this project?
   > `/the/canonical/path`
   > 1 terminal is running something.
   > This will end: 2 terminals
   > Backgrounded jobs end too, including jobs run with nohup or disown.

   - **The state lines come from the shared question,** `assess_quit` over the one project, which
     the close already computes.
     - Busy terminals use the existing message `quit-dialog-busy-terminals`.
     - Agent runs use `quit-dialog-agent-runs`.
     - Show each only when its count is non-zero. Same predicate, same words.
   - **`This will end:` lists what the close ends,** counted as `running_processes` counts today:
     every active terminal, and agent runs with no terminal of their own. Two new messages, exactly:

     ```
     project-close-dialog-ends-terminals = { $count ->
         [one] 1 terminal
        *[other] { $count } terminals
     }
     project-close-dialog-ends-agent-runs = { $count ->
         [one] 1 agent run
        *[other] { $count } agent runs
     }
     ```

     Joined with `, `, after the existing `project-close-dialog-live-work-prefix`.
   - **The detail line** (`project-close-dialog-running-process-detail`) shows when at least one
     terminal ends, as today.
   - **The blocked dialog (`Blocked by:`) is not changed in this round.**
2. **The doc comment at `audit/integration.rs:1483-1486`.** Replace the sentence from *"-- this
   producer is only ever called"* to *"something to terminate."* with this, exactly:

   > -- this producer is called only for a close that ends something: after the user answered the
   > dialog, or, when nothing in the project needed asking about (RFC-081 review 748: only idle
   > shells), after the close action itself. `SafeCloseTerminate` names exactly that: a close that
   > had something to terminate.

   The rest of the comment is unchanged. Your other listed lines are right as they stand.
3. **Tests at the cheapest level,** the dialog's lines headless. Four cases:
   - one busy terminal and one idle shell;
   - one busy terminal alone;
   - an agent run with no terminal (this also covers your disclosed agent-run row, through the
     shell);
   - two busy terminals (the plurals).

   **Ablation:** put back the old `N running processes` text, and the mixed case goes red.
   **The counts-unknown row needs no new test:** its arm is untouched.
4. **Capture:** the mixed project's dialog in your nested `niri`, as `2-busy-dialog.png` was.
5. **In the same commit:** the E3 comment in `ci.yml` (review 747 round 2): *"a quit requested, by
   another process, of a process with RFC-080's observer registered"*.
6. **Scope and cost** as in round 2.

**Slice E, round 4 (ordered in review 748, 2026-12-19): one condition.** Round 3 (`eed1195f`) is
accepted.

1. **The detail line shows only when at least one terminal ends:** the `This will end:` terminal
   count is above 0. A terminal-less agent run must not say *"Backgrounded jobs end too, including
   jobs run with nohup or disown."*: it has no jobs of that kind. The order's words, *"shows when at
   least one terminal ends"*, were the rule. *"As today"* was my mistake, because today's condition
   is not that.
   - **Test:** the terminal-less agent-run case has no detail line, and the busy case keeps it.
   - **Ablation:** the old condition makes the agent-run case red.
2. **Your disclosure 3's defensive branch stays.** No close can reach it, and a test pins it.
3. **Scope:** `tekstide` only, at four test threads. Report duration and peak, as in round 3.

**The page, the privacy bullet and the changelog for slice E are written** (review 748 round 3).
After round 4, RFC-081 is complete, and it moves to `done/` with the release that ships it.

**Slice E: done, 2026-12-19.** Round 4 (`9f11fdca`) is accepted. CI `50410526545` and `50410526594`
are green.

**RFC-081: every slice is done** (A to E). Its text is written. It moves to `done/` with the
release that ships it, by the release checklist.

## After this order

- **`applicationShouldTerminate:`,** the finally clean end state for every macOS route, is future
  work, rechecked at each `winit` upgrade (RFC D7).
- **The modal-body clipping** is item 743 above, scheduled by the owner on 2026-12-07. **The
  keyboard-reach audit of every button** stays with the owner to schedule. The quit dialog is a new
  modal, so slice B still checks it at 150% interface scale and reports what it sees.
