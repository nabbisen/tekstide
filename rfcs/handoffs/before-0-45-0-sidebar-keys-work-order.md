# Work order: the sidebar's keys by route, and one flake's named fix, before `0.45.0`

*Ordered 2027-01-01. The owner's decision D22 (`open-items-for-the-owner.md`), from review 780.
**The freeze (`61304ebc`) is lifted for exactly these changes.** The commit that lands them becomes
the frozen commit. Request 781.*

## 1. F32: the sidebar's keys reach an undrawn explorer

**Now** (your report in 780, confirmed by reading):
- `FocusZone::next` goes MainArea → Sidebar → TabStrip on every route (`input.rs:114`).
- `handle_explorer_key` (`shell.rs:5882`) checks only that there is an active project and an explorer
  row.
- The sidebar is drawn only on `ActiveProjectWorkspace`.
- So on the Project Board or the audit view, one `Tab` puts focus on the undrawn sidebar. The arrows
  move a hidden highlight, and `Enter` opens the hidden project's file and switches that project to
  Content mode.

**Required:**
- **The `Sidebar` arm decides by route, in the `MainArea` arm's shape:** an exhaustive match on
  `state.app_shell.route()`, no wildcard. `handle_explorer_key` is called only on
  `ActiveProjectWorkspace`; the other two routes reach nothing.
- **`handle_explorer_key`'s own guard keeps only what is its own.** Say in its doc that the route is
  decided by the arm.
- **Focus is not moved.** A `Tab` on the board still lands on the undrawn sidebar, and the press does
  nothing. That is F33, after `0.45.0`. Don't change the focus cycle.

**Tests,** each through the real `update`, with the active project's explorer having a highlighted
file, and **each with a control in the workspace** (the same key does its work there):
- on the Project Board, focus on the sidebar: `Down` leaves the explorer's highlight, and `Enter`
  opens no file and leaves the project's mode;
- the same on the audit view.

**Ablation** (with `ablate.sh`): call `handle_explorer_key` on the board route again, and the board
test goes red.

## 2. The terminal stream: read it for the same fault

`RoutedInput::Terminal` and `terminal_stream_targets_a_live_terminal` are a path apart from the arms.
**Read, don't change:** can a key reach a terminal that is not drawn? Consider the board, the audit
view, Content mode, and a terminal that is not in the primary slot. Give the path, file and line for
each, and say *by reading*. If one can, **stop and report it.** Don't fix it in this order.

## 3. The approval-history flake: its named fix

`enter_on_the_highlighted_live_entry_opens_the_real_dialog` (`shell/tests.rs` ~11192) has failed
twice. See the rows *2026-12-23 (review 763)* and *2027-01-01 (review 780)* in
`rfcs/handoffs/test-process-leak.md`. It waits with `poll_approval_channels_until`, does not read the
`bool` that wait returns, and then indexes `approval_requests()[0]`. So a proposal that has not arrived
shows as an index panic, not as a timeout.

**Required, as the 763 row names it:**

```
assert!(poll_approval_channels_until(..), "no proposal within 4 s")
```

- **Check every other test that calls `poll_approval_channels_until`** and drops its result. List them.
  The same fix applies to each one.
- **The wait is not lengthened.** This makes a failure name its cause; it does not hide one.
- **Ablation** (the disposition rule, `test-flake-disposition.md` rule 4): make the wait return `false`,
  and the test fails with *"no proposal within 4 s"*, not with an index panic. Quote the message.
- **Add a line under the 780 row:** the fix made, its ablation, and that the flake is **not
  disposed**. The cause of the slow proposal is not known.

## For all of it

- **No string changes.**
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/781-before-0-45-0-sidebar-keys.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
