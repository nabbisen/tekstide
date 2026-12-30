# Work order: the notice inventory, before `0.45.0`'s freeze

*Ordered 2026-12-31. The owner's decision D15 (`open-items-for-the-owner.md`): **read first, then
decide.** This pass changes no code. With its result, the owner decides whether F18's fix enters
before the freeze or comes first after `0.45.0`. Request 775.*

## Why

**The rule at stake:** a line on screen says what is true now, about the project it is drawn in.
Review 774 found it broken in two ways (F18):
- **Wrong project.** A refusal is held for the whole window and drawn in whichever project is shown.
  `terminal_launch_notice_rows` (`shell.rs:12256`) reads three `State` fields with no project check.
  Both limits are per project (`project/session.rs:724`, `:843`).
- **Wrong time.** A refusal is cleared only by the next attempt, so a limit notice outlives the run
  or terminal that filled the limit. The fields' own doc (`shell.rs:1180`) says the opposite.

**What is not known is how far it reaches.** `State` holds nine `*_notice` fields (`shell.rs:1187`
to `1571`), and some other fields play the same part. Any of them may have the same fault.

## The pass: a review request with nothing changed

**Code:** `7b4ef697`. **No builds,** and no tests run. Reading only.

**1. Every notice.** Every field in `State`, and in any surface's own state, that holds a line shown
to the user after an action or event. **Not only fields named `*_notice`:** include any
"most recent result" field, such as a refusal, outcome, error or warning. Say how you found them
(the grep), so the list can be checked for completeness.

**2. For each one, a row:**

| Column | What it holds |
|---|---|
| **Field** | name, file and line |
| **Says** | the `en.ftl` keys, and one example line |
| **About** | the whole app, one project, one document, one terminal, one run |
| **Set** | every place, file and line |
| **Cleared** | every place, file and line, **and every condition it names that ends without clearing it** |
| **Drawn** | every view that reads it, and whether that view checks it belongs to what is shown |
| **Can it be untrue?** | **wrong project:** yes or no, and how; **wrong time:** yes or no, and how |
| **Kind** | a **condition** (true while something holds: not trusted, at the limit) or an **event** (true as a report of something that happened: a paste was blocked, files were saved) |

**3. Each "untrue" claim needs evidence:** the path through the code, file and line. A test you
would write, named, not run. **Say *by reading*** where it is by reading, as you did in 774.

**4. Check, specifically:**
- **`save_all_notice`:** the comment at `shell.rs:6888` says it is drawn only in the editor's route,
  *"a route that disappears along with the project that raised it"*. With two projects open, does
  project B's editor show A's save-all result?
- **`project_open_blocked_notice`, `run_report_notice`, `transcript_cleanup_notice`,
  `path_field_notice`:** what each is about, and whether switching project or run leaves it standing.
- **`containment_notice`:** it is app-wide by design (its doc says why). Say whether its text says
  so, so that it reads as true in any project.
- **mimlys's own notices** (`mimlys::Shell`): the same columns. Review 772 and 773 built them per
  project; confirm or correct that.

**5. Your view, separate from the table:**
- **The rule you would write,** in a few lines. For example, a condition notice is re-checked when
  it is drawn, and an event notice belongs to what it reports on. Say where it would live.
- **Its size:** the files and roughly the lines, and the tests it needs.
- **What it would change on screen,** for each notice, in words a user would see.

## Not in this order

- **No fix,** not even one you are sure of. The owner decides with the table in front of them.
- **The book is mine.** Name any page line the table shows to be untrue.

## The request

`.git-exclude/review-request/775-notice-inventory.md`. State the real `git rev-parse HEAD origin/main`
and `git status --porcelain` at the time of filing.
