# Work order: three fixes before `0.45.0`

*Ordered 2026-12-30. The owner's decision D14 (`open-items-for-the-owner.md`): `main` is released as
`0.45.0`, and these three are fixed first (`release-0.45.0-scoping.md`). **The commit that lands
them becomes the frozen commit.** Request 774, one for all three.*

**Each one is something the product says untruly, or a silence.** The rule for all three is the
owner's: a user must not be able to misunderstand.

## 1. U12: the Start dialog's tier line

**Now:** `mimlys-tier` says *"…not full: some of its sandbox is unavailable."* That is untrue. The
mimlys team's answer (2026-12-30) says a mimlys without its worker has **fewer tools, not less
confinement**: its file tools never run in the worker.

**Required, word for word:**

```
mimlys-tier = mimlys says its tier is { $tier }, not full, so some of its tools are unavailable. mimlys status says why.
```

- Correct any comment or test that quotes the old line, or that says *"sandbox"* for this case.
- The book is already corrected (`8bf6a4db`).

## 2. F15: *"This project isn't trusted yet"* beside *Trusted*

**Now:** in Terminal mode, the pane can show `agent-run-launch-refused`'s `[workspace-blocked]`
line, *"This project isn't trusted yet — grant trust to start an agent run."*, while the status bar
says *Trusted*. Review 772's captures `c01` and `c02` show it, taken after trust was granted. **It is
not traced.** Probably a refusal shown before the grant is never cleared.

**Required:**
1. **Trace it first,** and report the cause with file and line: where the notice is set, and every
   way it is cleared.
2. **A refusal notice says what is true now.** When the condition it names stops holding, the notice
   goes. Granting trust removes a `[workspace-blocked]` notice, in either mode.
3. **Check the same fault in its siblings.** If another refusal notice outlives its condition in the
   same way (the `[limit]` notice after a run ends, for example), say which, with the evidence. Fix
   it in this order only if the cause is the same line of code. Otherwise, report it and leave it.

**Tests:**
- A launch refused in a Restricted project shows the notice. Trust is then granted, and the notice
  is gone, in Terminal mode and in the mode it was refused in.
- The notice still shows while the project stays Restricted.
- **The ablation** (with `rfcs/handoffs/ablate.sh`): undo the clearing, and the first test goes red.

## 3. U11: a command approval that cannot be recorded

**Now** (`decide_approval`, `shell.rs:13471`):
- **Reachable today only through a declared adapter profile** (*What works today*, *Command
  approval*), and released since RFC-022.
- The dialog is taken before `decide_approval` runs, so it closes whatever happens.
- **Approve, and the authorization record cannot be written** (`DecideOutcome::AuditBlocked`): it
  returns without a word. Nothing is sent, and the request stays *Pending*. That much is right:
  an approval is never sent without its record. **Saying nothing is the defect.**
- **No audit store at all** (`open_audit_store_recording_failure` returns `None`): it returns before
  `decide`, **for a reject as well.** So a reject is neither sent nor recorded. `decide` itself writes
  a reject best-effort (`record_command_reject`), and needs no authorization for it.

**Required, the rule mimlys's card already follows in this release (review 773):**
- **Approve with no record:** nothing is sent, as now. **The dialog stays open,** focused as before,
  and shows a line saying why:

  ```
  approval-dialog-not-recorded = Tekstide could not write its record of your approval, so it sent nothing. The request is still waiting: you can reject it, or try again.
  ```

  It covers both cases, `AuditBlocked` and no store.
- **Reject with no store:** **the reject is sent anyway,** without its record. The dialog closes, and
  the request shows *Rejected*, as for any reject. A record that cannot be written must never stop
  someone from refusing.
- **Unchanged:** a reject when the store opens (best-effort record, as now); an approval when the
  record is written.
- **Report, don't change:** what the user sees for `Undeliverable` and `NotFound`, the two other
  silent returns. Say whether the dialog's closing tells the truth in each.

**Tests:**
- An approval whose record cannot be written: nothing reaches the AI CLI's connection, the request
  stays *Pending*, the dialog is still open, and the line shows.
- The same with no audit store.
- A reject with no audit store reaches the connection, and the request is *Rejected*.
- **The ablations,** one at a time with `ablate.sh`: close the dialog again on `AuditBlocked`; return
  before `decide` again for a reject. Each turns its test red.

## For all three

- **New and changed strings go in `en.ftl`** as written above. If a word cannot work in the code,
  stop and say so in the request. Don't reword it yourself.
- **The book is mine.** Name every page line your change makes untrue: *mimlys tasks*'s tier line is
  already right; command approval is on *What works today* and *Local data and privacy*.
- **The gates as usual,** under the local machine's rules, and CI green at the pushed commit,
  including both `mimlys-end-to-end` legs and macOS.
- **The request:** `.git-exclude/review-request/774-before-0-45-0-three-fixes.md`, with the cause
  for F15, the tests by name, each ablation's red, and the CI run.
