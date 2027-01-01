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
- **Focus moves only through zones that are drawn (F33, amended in; see the amendment at the end).**

**Tests,** each through the real `update`, with the active project's explorer having a highlighted
file, and **each with a control in the workspace** (the same key does its work there):
- on the Project Board, focus on the sidebar: `Down` leaves the explorer's highlight, and `Enter`
  opens no file and leaves the project's mode. **Set the focus directly** (`state.focus`): with the
  amendment's focus rule, `Tab` no longer reaches the sidebar there. The test holds the key rule on
  its own, so each rule is proved without the other;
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

- **Check every other test that calls `poll_approval_channels_until`** and drops its result. List them,
  and for each, what the test then requires:
  - **a test that needs a proposal** asserts the `bool` is `true`;
  - **a test that expects none** asserts it is `false`, with its own message;
  - **each message states that test's own wait** (its polls and interval), not always *"4 s"*.

  If a test's intent is unclear, **stop and say so.** Don't guess.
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

## Amended 2027-01-01, before the work is reviewed: focus rests only on what is drawn (F33)

**Why:**
- The order left focus alone. So a `Tab` on the Project Board or the audit view would still land on the
  undrawn sidebar, where a key now does nothing. **That is safe, but a user cannot tell where focus
  went.** The owner's rule is that a user must not be confused.
- The rule needed is small and exact. Only `ActiveProjectWorkspace` draws the sidebar; the tab strip is
  drawn on every route. So it comes in with F32: **nothing acts on what is not drawn, and focus does
  not rest there either.**

**Required:**
- **The focus cycle moves only through the zones the current route draws:**
  - `ActiveProjectWorkspace`: MainArea, Sidebar, TabStrip, as now;
  - `ProjectBoard` and `AuditView`: MainArea and TabStrip.

  **Decide the set once,** by an exhaustive match on the route, beside the arms' matches. `Tab` and
  `Shift+Tab` both go through it.
- **When the route changes and the focused zone is not drawn on the new one,** focus goes to the
  MainArea. Decide it in one place that every route change passes through. If there is no such place,
  **stop and say so** rather than add it to each route change.
- **The sidebar's key arm keeps its route match** (section 1). The focus rule says where focus may
  rest; the key rule says what a key reaches. They are two questions, and each stays where it is
  asked.
- **Check by reading, and list:** which zones each route draws, with the view function that draws
  each. The set above is what I read; correct it if the code says otherwise.

**Tests:**
- On the Project Board, `Tab` from the MainArea goes to the TabStrip, and `Shift+Tab` back. The same on
  the audit view.
- In the workspace, the cycle is the three zones, as now.
- With focus on the sidebar in the workspace, opening the Project Board puts focus on the MainArea.
- Each test has a control: in the workspace, `Tab` from the MainArea goes to the Sidebar.

**Ablation:** the board's cycle includes the Sidebar again, and the board test goes red.

**F33 on the open list is then fixed by this order, not after `0.45.0`.**
