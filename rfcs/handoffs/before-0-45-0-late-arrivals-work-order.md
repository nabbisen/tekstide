# Work order: a late paste or chord acts only on what still has the keyboard, before `0.45.0`

*Ordered 2027-01-02. The owner's decision D24 (`open-items-for-the-owner.md`), from review 782,
section 4. **The freeze (`d07884b2`) is lifted for exactly these changes.** The commit that lands them
becomes the frozen commit. Request 783.*

The rule is the one 782 set: **check again at the point of writing,** with the function that routed
the input.

## 1. F35: the terminal paste policy fails closed

**Now:**
- `TerminalInputPolicy::evaluate` (`tekstide-core`, `runtime/terminal/security/paste.rs:79`) compares
  the target with the active terminal only `if let Some(active_terminal)`. With `None`, it allows.
- The comment at `shell.rs:3508` says so: *"the paste is not refused at all"*.
- So a paste asked for in the workspace, and resolved after a chord to the board (or after focus left
  the main area), is written to the terminal that is no longer drawn, or opens its confirmation.

**Required:**
- **With no active terminal, `evaluate` blocks,** with the existing `WrongTerminal` reason. *"Paste
  blocked: the target terminal changed."* is true of it. **No string changes.**
  - Say in `evaluate`'s doc that *none* refuses: *"a policy at a security boundary fails closed"*.
  - Keep the `Option` parameter. Don't add a reason.
- **The comment at `shell.rs:3508` is corrected.** The `unwrap_or_else(|| target.clone())` default is
  now reachable: with no terminal shown, the refusal belongs to the terminal the paste was addressed
  to.
  - Say where the user then sees it: on that terminal, when they return to it. Say how long it
    stays, by `notices`' own rule.
  - The audit record of the blocked paste (`record_paste_blocked`) is written as for any block. Say so.
- **`tekstide-core`'s tests that pass `None` and expect a decision other than `Block`:** list each one,
  with what it asserted and what it asserts now. **If one of them pins `None` as a deliberate allow,**
  with a reason written in its comment or an RFC, **stop and report it.**

**Tests:**
- **Core:** `None` blocks with `WrongTerminal`, for a single-line paste and for a multi-line one.
  Control: the same bytes with the matching active terminal are allowed (single) or need confirmation
  (multi).
- **The shell:** a `Message::TerminalPasteResolved` arriving on the board for the workspace's terminal
  writes nothing, opens no dialog, and sets the refusal on the addressed terminal. The same with focus
  moved to the tab strip in the workspace. Control: in the workspace, with focus on the main area, it
  is written.

## 2. F36: a late chord does nothing behind an open dialog

**Now:**
- `update`'s `Message::Input(RoutedInput::Shell(..))` branch (`shell.rs:3143`) has no dialog check.
  Clicks have one (`shell.rs:3136`).
- So a chord routed just before a dialog opened can arrive after it. It then changes the route or mode,
  or launches a terminal or an AI CLI run, behind the dialog.

**Required:**
- **First, read** which `RoutedInput::Shell` actions the dialog's own subscription
  (`SubscriptionMode::for_modal`, and whatever it routes) can produce while a dialog is open. **List
  them.** Those are the dialog's own keys, and they must still pass.
- **Then the branch refuses every other shell action while a dialog is open,** in the clicks' shape,
  and the comment says why (a late chord).
  - If the list is empty, the branch refuses all of them.
  - If one on the list changes the route, the mode or the active project, **stop and report it.**

**Tests:** with a dialog open (a paste confirmation, and an approval dialog), a late
`RoutedInput::Shell` for `OpenProjectBoard`, `ToggleProjectMode`, `LaunchTerminal` and
`LaunchAgentRun` changes nothing: not the route, the mode, the terminals, the runs, or the dialog.
Control: the same messages with no dialog open do their work.

## 3. F36: a confirmed paste is written only to a terminal that still has the keyboard

**Now:** `activate_current_modal` (`shell.rs:2889`) writes a confirmed paste to `modal.target` with no
check.

**Required:**
- **It is written only if `active_terminal_focus(state)` still names `modal.target`.** The function
  ignores the dialog by design (see `terminal_with_the_keyboard`'s doc), so it answers the question
  here.
- **Otherwise nothing is written, and the same refusal as section 1 is set** (`WrongTerminal`, on the
  addressed terminal), with its audit record. Use one path shared with section 1, not a copy. Say
  which.

**Tests:** a paste confirmation open, and the route changed under it (set directly, as the late chord
would): `Accept` writes nothing, and the refusal is set. Control: with the route unchanged, `Accept`
writes.

## Ablations (with `ablate.sh`)

- the `None` allow restored in `evaluate`: the core test and the shell's board test go red;
- the dialog check removed from the chord branch: the late-chord tests go red;
- the check removed from `activate_current_modal`: the `Accept` test goes red.

## For all of it

- **No string changes.**
- **Report, don't change:** any other place your reading finds that writes to a terminal, or changes
  the route, from a message that can arrive late.
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/783-before-0-45-0-late-arrivals.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
