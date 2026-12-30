# Work order: F18's Group A and F20, before `0.45.0`'s freeze

*Ordered 2026-12-31. The owner's decision D16 (`open-items-for-the-owner.md`): F18's Group A and F20
are fixed before the freeze. Group B comes first after `0.45.0`. **The commit that lands this is the
frozen commit.** Request 776.*

**The purpose:** `0.45.0` introduces nothing untrue, claims no fix it has not fully made, and writes
nothing to the wrong place. Your inventory (review 775) is the map; its row numbers are used here.

## 1. The rule

1. **A notice carries what it is about:** a project, or a project's terminal session. **It is drawn
   only while that is what is shown.**
2. **A notice that names a condition is removed when the condition stops holding.**
   - **One function decides it,** and **one place in `update` applies it, after every message,** to
     every notice in this order.
   - **It removes the notice; it does not hide it.** A refusal is about an attempt. Once its condition
     has ended, that attempt's refusal is over. **If the condition comes back** (trust revoked, the
     limit reached again), **the old line must not come back with it:** a new attempt makes a new one.
   - The view only filters by what is shown. It does not re-decide the condition.
3. **A notice that reports an event** belongs to what it reports on. It stays until the next attempt
   of its kind, as now, or until what it is about is gone (the project closed, the terminal ended),
   whichever is first.
4. **The check reads only Tekstide's own state in memory.** No I/O, no process run. A condition outside
   Tekstide (an AI CLI not found, mimlys's daemon) is an event of the attempt.
5. **One definition of each condition, the one the refusal itself used:**
   - *not trusted:* the same test the launch refused on;
   - *the terminal limit:* the count `project/session.rs:721` refuses on
     (`terminal_sessions.len()`);
   - *the run limit:* `active_agent_run_count()`, which `:841` refuses on (by
     `agent_run_status_is_active`, as the quit question and D11 use).

   **Not a second definition.** If core does not expose the count, add an accessor (additive) and say
   so in the request.

**Where it lives:** a module of its own, as you proposed (`shell/notices.rs`, or a name you prefer).

**Per project, not one slot.** The three fields become maps keyed by project, the shape mimlys's
`ProjectTasks` already has. A refusal in A stays A's while it holds, even after B refuses something
too.

## 2. Group A: the notices

| Row | Notice | Kind | About | Removed when |
|---|---|---|---|---|
| 1 | `terminal_launch_notice`, `limit` | condition | the project | the project's terminal count is under its limit |
| 1 | `terminal_launch_notice`, `error` | event | the project | the next terminal launch in that project; the project closes |
| 2 | `agent_run_launch_notice`, `limit` | condition | the project | the project's active runs are under its limit |
| 2 | `agent_run_launch_notice`, `workspace-blocked` | condition | the project | **that project** is trusted |
| 2 | `agent_run_launch_notice`, the rest | event | the project | the next run launch in that project; the project closes |
| 3 | `terminal_paste_notice` | event | **the terminal session it was refused in** | the next paste; that session ends. **Drawn only while that session is the one shown.** |
| 11 | mimlys `Notice::Untrusted` | condition | the project (already) | that project is trusted |

- **774's clearing in `apply_workspace_trust_grant` (`shell.rs:13914–13922`) is removed.** The rule
  covers it, for the right project only. 774's F15 tests must still pass unchanged. Add the
  cross-project one.
- **The fields' own doc (`shell.rs:1180–1199`)** says a notice *"never outlives the situation that
  produced it"*. Make it describe the rule as built.
- **mimlys's other conditions** (`DaemonNotRunning`, `DaemonBusy`) are outside Tekstide: rule 4.
  Unchanged.
- **Not in this order:** rows 4, 5, 7, 8 and 9's tag (Group B, after `0.45.0`). Don't touch them,
  even where the module would make it easy.

## 3. F20: a report field belongs to its run

- **`RunReportField` records its run,** `(ProjectId, AgentRunId)`, when it opens.
- **Save writes to the field's own run,** never to the run displayed at the time. If the two differ,
  nothing is written.
- **Drawn, and given keys, only while its own run's report is shown.** Switching to another project and
  back keeps it, with its text. **A glance elsewhere must not lose what the user typed.**
- **Discarded only when its run's report can no longer be shown:** its project closes, or a newer run
  takes the report's place (`latest_agent_run_for_display`).
- **Report, don't change:** whether a newer run can start while the field is open and has the keyboard,
  and by which key or button. If it can, say what the user sees.
- **The export field:** `export_contents` is already measured when the field opens. It stays with its
  run, so what it describes is what is written.

## 4. Tests

**Group A, at least those your inventory named:**
- `a_terminal_limit_refusal_is_not_drawn_in_another_project`;
- `a_terminal_limit_refusal_goes_when_a_session_is_closed`;
- `an_agent_run_refusal_is_not_drawn_in_another_project`;
- `a_not_trusted_refusal_in_one_project_is_not_cleared_by_trust_granted_to_another`;
- `an_agent_run_limit_refusal_goes_when_the_run_ends`;
- `a_paste_refusal_is_not_drawn_in_another_project`, and one for another terminal of the same project;
- `the_mimlys_not_trusted_line_goes_when_trust_is_granted`.

**Plus:**
- **No return:** trust granted, then revoked. The old *"isn't trusted"* line does not come back
  without a new attempt.
- **A refusal kept per project:** A refuses, then B refuses. Back in A, A's line is there while it
  holds.

**F20:**
- a note typed on A's report, then a switch to B and Save: nothing written to B's run;
- back on A, the text is still there, and Save writes to A's run;
- a newer run in A discards the field, and nothing is written to either run.

**Ablations,** each with `ablate.sh`:
- skip the removal in `update`: the limit and trust tests go red;
- draw without the project filter: the cross-project tests go red;
- Save to the displayed run again: F20's first test goes red.

## 5. For all of it

- **No new user-facing string is expected.** If one seems needed, stop and say so in the request.
- **The book and the changelog are mine.** Name every page line the change makes untrue, or true
  where it was not.
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/776-notices-and-report-field.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
