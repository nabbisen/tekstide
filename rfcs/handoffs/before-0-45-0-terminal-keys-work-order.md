# Work order: a terminal has the keyboard only while it is drawn, before `0.45.0`

*Ordered 2027-01-02. The owner's decision D23 (`open-items-for-the-owner.md`), from review 781,
section 2. **The freeze (`1715c75b`) is lifted for exactly this change.** The commit that lands it
becomes the frozen commit. Request 782.*

## F34: keys typed on the Project Board go into a hidden terminal's shell

**Now** (your section 2 in 781, confirmed by reading):
- `active_terminal_focus` (`shell.rs:10324`) answers the primary terminal when focus is on the main
  area and the active project is in Terminal mode. **It never asks the route.**
- `route_non_modal_input` (`input.rs:269`) sends every key that is not a global chord or `Tab` to that
  terminal, before the surface.
- `terminal_stream_targets_a_live_terminal` (`shell.rs:9926`) and `write_terminal_input`
  (`shell.rs:8048`) ask nothing of the route either.
- **So on the Project Board or the audit view,** with the active project left in Terminal mode, what
  the user types goes into that project's hidden shell, and `Enter` runs it. The board's path field
  gets nothing. `Ctrl+Shift+V` pastes into the same hidden shell.

**Required:**
- **`active_terminal_focus` asks the route as well:** a terminal has the keyboard only on
  `ActiveProjectWorkspace`, with the project in Terminal mode, in the primary slot. Ask it by an
  exhaustive match on the route, no wildcard, as the arms do. Its doc says the route is part of
  *drawn*.
- **Every caller then follows from it. Read each one and list it, with what it now does on the board
  and the audit view:**
  - the subscription (`shell.rs:10090`): keys go to the surface, so the board's path field gets them;
  - the paste (`attempt_paste_into_terminal`, `shell.rs:8075`);
  - the paste's policy check (`shell.rs:3436`);
  - the cursor (`terminal_with_the_keyboard`, `shell.rs:10354`): no filled block on a terminal that is
    not drawn.
- **`update` checks the same thing at the point of writing.** A `RoutedInput::Terminal` is written only
  if its target is the terminal that `active_terminal_focus` answers now.
  - **Why:** the subscription decides with the state it was built from. A key routed just before a
    route change can arrive just after it.
  - **The same function answers both** (routing and writing), so the two cannot disagree. Say which
    arm, and where.
- **A paste confirmation dialog that is already open** when the route could change: read whether it
  can be. If a confirmed paste can be written to a terminal that is no longer drawn, **stop and report
  it.** Don't fix it in this order.

**Tests,** each through the real `update` and the real routing, with the active project in Terminal
mode and a live terminal in the primary slot, and **each with a control in the workspace** (the same
input reaches the terminal there):
- **Typing and `Enter`, on the Project Board:** no bytes are written to the terminal, and the board's
  path field reads what was typed. See what the terminal was sent, at the pane or the runtime, not
  only the routing.
- **The same on the audit view:** no bytes are written.
- **`Ctrl+Shift+V` on the board:** nothing is pasted into the terminal, and no terminal paste
  confirmation opens.
- **A `RoutedInput::Terminal` message sent straight to `update` on the board** (the late key): nothing
  is written.
- **The cursor:** on the board, no terminal is *the terminal with the keyboard*.
- **Returning to the workspace,** the same terminal takes keys again, with no other step.

**Ablations** (with `ablate.sh`):
- remove the route from `active_terminal_focus`, and the typing test goes red;
- remove the check in `update`, and the late-key test goes red.

## For all of it

- **No string changes.**
- **Report, don't change:** anything else your reading finds that reaches a terminal which is not
  drawn.
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/782-before-0-45-0-terminal-keys.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
