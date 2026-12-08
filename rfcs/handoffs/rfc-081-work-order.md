---
title: "RFC-081 work order: observe (A), the window close (B), Cmd+Q (C), the text (D), the project close (E)"
status: "**Issued 2026-12-07 by the reviewer** to the dev team. It orders work that is already authorised: RFC-081 was accepted by the owner on 2026-12-07, with all five acceptance-time decisions as recommended. Slice A may start. Which release ships it is the owner's to scope; this order does not decide that."
target_milestone: "M14"
created: "2026-12-07"
---

# RFC-081 work order

**The specification is the RFC:**
[`rfcs/accepted/081-asking-before-quitting.md`](../accepted/081-asking-before-quitting.md),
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

## Slice D: the text

Mine, after B and C are accepted: the page (*Working with projects*, *Quitting Tekstide*), which
routes ask and which do not, and the `CHANGELOG`. The dialog strings are given earlier, in my
response to slice A.

## Slice E: the project close adopts the predicate

The project close then asks for an idle shell no more than the quit does. **Before changing
anything, report what the audit records today for a project close with only idle terminals,** and
what it would record once that close no longer asks. The terminals still have to end, through
`request_terminate`, and RFC-039 §4 and RFC-079 govern the record. **Do not decide the record
alone;** propose, and I rule.

## After this order

- **`applicationShouldTerminate:`,** the finally clean end state for every macOS route, is future
  work, rechecked at each `winit` upgrade (RFC D7).
- **The modal-body clipping** is item 743 above, scheduled by the owner on 2026-12-07. **The
  keyboard-reach audit of every button** stays with the owner to schedule. The quit dialog is a new
  modal, so slice B still checks it at 150% interface scale and reports what it sees.
