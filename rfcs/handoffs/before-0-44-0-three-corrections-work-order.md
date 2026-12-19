# Work order: three corrections before `0.44.0`

*Ordered 2026-12-19, from the owner's decision D1 (`open-items-for-the-owner.md`): what the product
says untruly is corrected before the release; the release follows. One review request for all
three is enough. Each item was read in the code before this order was written; the lines are cited
so you can check the reading first.*

## 1. The blocked close dialog names only what blocks (U3)

**Now:** *"This project can't be closed yet. Blocked by: 1 running process, 1 unsaved file"*, and
the line *"Backgrounded jobs end too, including jobs run with nohup or disown."*

- **A running process never blocks a close.** `close_assessment_blocked_by_more_than_running_processes`
  (`shell.rs:6599`) blocks on every reason except `RunningProcess`. But
  `project_close_dialog_reasons_line` (`shell.rs:17530`) lists all of `modal.reasons` under
  *"Blocked by:"*.
- **The jobs line says what a close ends, and a blocked dialog ends nothing.**
  `project_close_dialog_shows_the_jobs_line` (`shell.rs:17614`) shows it on the blocked dialog
  whenever a running process is among the reasons.

**Required:**
- **Under *"Blocked by:"*, list exactly the reasons the predicate blocks on.** Use the same code
  test as `close_assessment_blocked_by_more_than_running_processes`, not a second copy that can
  drift from it.
- **The blocked dialog never shows the jobs line.**
- A close that can go ahead is unchanged.

**Tests, at the unit level:**
- A blocked modal with a running process and an unsaved file lists only the file.
- A blocked modal never shows the jobs line.
- Every reason the dialog lists is one the predicate blocks on.

## 2. The Project Board says what Restricted refuses, and nothing it does not (U4, U7, and wider)

**Now:** a Restricted project's row says *"9 blocked automations"*. Highlighted, it adds *"blocked:
automatic LSP startup, workspace AI profile loading, …, workspace plugin loading, …"*.

**Read in the code, this is wider than U4 and U7:**
- **None of the nine exists in Tekstide.** `RestrictedModeFeature::ENFORCED`'s own doc
  (`security.rs:52`) admits only *"variants with real production triggers"*. None of the nine has
  one:
  - no variant is named outside `security.rs`;
  - `assess_restricted_mode_feature` has no production caller;
  - `AiCliProfileSource::WorkspaceLocal` is never constructed outside tests.
- **What trust actually changes:** whether an AI CLI run starts (`agent/launch.rs:743`,
  `shell.rs:4813`). Every other production read of trust is the trust UI itself, its saving, or the
  audit.
- **So the row lists nine things Restricted does not refuse,** because Tekstide never does them.
  That suggests Tekstide has language servers, plugins and tasks. The one thing Restricted does
  refuse, the row does not say.
- **The count has been on the board since `0.1.0`, and the names since `0.23.0`.** A released entry
  even says *"nine are actually enforced"*.

**Required:**
- **A Restricted row says, in place of the count and the names:**
  `No AI CLI run starts until you grant trust.` A Trusted row shows nothing in that place, as now.
- **The text summary loses its `blocked automation: N` field** (`tekstide-core/src/shell.rs:440`).
- **Remove what made the claim possible.** That is `RestrictedModeFeature::ENFORCED`,
  `RestrictedModeSummary::blocked_features`, and the board row's `blocked_automation_count` and
  `blocked_automation_labels`. The catalog keys `blocked-automation-count` and
  `project-board-blocked-automation-names` go with them.
- **Keep `RestrictedModeFeature`, its `ALL` and `assess_restricted_mode_feature`** as the policy
  that a future feature is held to.
  - Their doc must say that **no feature in Tekstide uses them yet**.
  - When one does, it is listed to users by its own RFC.
- **This is a public-API change in `tekstide-core`.** Say so in the review request; the changelog
  entry is mine.

**Tests:**
- A Restricted row has the line, and a Trusted row does not.
- No row and no text summary mentions a blocked automation.
- **Whatever keeps the claim from returning:** state in the review request what fails if a
  user-facing list of refusals is ever rebuilt from the reserved vocabulary.

## 3. Change Review's empty sentence becomes true (U2)

**Now:** after reopening a project in which a run produced changes, the empty state says *"No AI
CLI run has produced changes in this project yet."* That is false: change sets live only in the
project's session (`session.rs:99`), which starts empty at every open.

**Required**, `change-review-no-changes-yet` becomes:

```
No AI CLI run has produced changes since this project was opened. This list is not kept when the project closes. Changes you made yourself are shown by the status bar and the file explorer.
```

Update its comment to match, and any test that matches the old sentence.

## Not in this order

- **The book.** I correct *Getting started*, *Security decisions* and *Working with projects* in
  the same turn as this order. The CHANGELOG entries for items 1 to 3 are mine, after your review.
- **U10** (the explorer's `>`) is after the release, with the theme work.
- **U5 and U6** are mine, in the release housekeeping.

## Checked against the owner's philosophy

- **Not misunderstood:**
  - item 1 lists only what blocks;
  - item 2 names the one real refusal, and no feature that does not exist;
  - item 3 says *since* rather than *ever*.
- **Safe:** item 2 removes a security surface's overstatement of its own protection. The policy for
  future features is kept.
- **Clean:** item 2 deletes the parts that let the claim be made, rather than rewording around
  them.
