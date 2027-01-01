# Work order: a key reaches a surface only while it is drawn, before `0.45.0`

*Ordered 2027-01-01. The owner's decision D21 (`open-items-for-the-owner.md`), from review 779's
sweep. **The freeze (`ec182f3d`) is lifted for exactly this change.** The commit that lands it
becomes the frozen commit. Request 780.*

## F31: keys reach a surface that is not drawn

**Now** (your table in 779, confirmed by reading):
- The `MainArea` arm (`shell.rs:3352`) checks focus only.
- The two board consumers check `route == ProjectBoard`.
- The five content-surface consumers check mode and open surface, **not the route:**
  - Approval History;
  - Trust Settings;
  - mimlys;
  - Change Review;
  - the AgentRun report.
- So with the Project Board drawn and the active project left on one of those, a key reaches both.
  `Enter` to reopen a recent project can revoke that project's trust. A typed path with `a` or `r`
  records a review decision. `1` to `6` or `c` classifies a run.

**Required:**
- **Decided once, in the arm, by route.** The content-surface consumers, the editor included, are
  called only while the route is the active project's workspace. The board's consumers are called
  only while it is the board.
- **Then each consumer's own guard keeps only what is its own:** its surface, and its mode. The route
  is not checked twice. `editor_is_shown` (review 779) keeps its route, because undo and redo are
  reached from outside the arm. Say in the request where it now stands.
- **A route with no consumer of its own** (if there is one) gets no main-area keys. List every route
  and which consumers it now reaches.
- **The structure makes the next surface right by default.** A consumer added later under the
  workspace branch cannot see a key meant for the board. Say in the arm's comment that this is why.

**Tests,** each with the Project Board drawn, the main area focused, and the active project left on the
surface:
- **Trust Settings:** `Enter` leaves trust unchanged, and opens no grant dialog.
- **Change Review:** `a` and `r`, typed into the board's path field, record no decision.
- **The AgentRun report:** `1` and `c` neither classify nor open a field.
- **Approval History and mimlys:** `Enter` opens nothing, and `Up`/`Down` leave their highlight.
- **The board itself still works:** `Enter` on a recent row reopens it, and the arrows move the board's
  highlight.
- **In the workspace, each surface's keys still work,** as the existing tests show.
- **Ablation** (with `ablate.sh`): call the content consumers on every route again, and the Trust
  Settings test goes red.

## For all of it

- **No string changes.**
- **Report, don't change:** anything else your reading finds that acts on what is not drawn.
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/780-before-0-45-0-keys-by-route.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
