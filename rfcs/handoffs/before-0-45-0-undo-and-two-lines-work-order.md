# Work order: undo where it is seen, and two lines, before `0.45.0`

*Ordered 2027-01-01. The owner's decision D19 (`open-items-for-the-owner.md`), from review 777. **The
freeze (`336e061d`) is lifted for exactly these changes.** The commit that lands them becomes the
frozen commit. Request 778, one for all three.*

## 1. F27: undo and redo act only on a document that is shown

**Now:**
- `UndoActiveDocument` (`Ctrl+Z`) and `RedoActiveDocument` (`Ctrl+Shift+Z`) are global policy chords.
  `route_non_modal_input` matches them before a focused terminal (`input.rs:243–253`).
- `attempt_undo_active_document` (`shell.rs:7911`) and its redo mirror check only that the active
  project has an active document.
- So in Terminal mode, or on another surface, or on the Project Board, `Ctrl+Z` changes the text of a
  document the user cannot see, without a word. A later `Ctrl+S` writes it.

**Required:**
- **Undo and redo change a document only while that document is shown:**
  - the route is the active project's workspace;
  - the project is in Content mode;
  - its open surface is the editor (`ProjectOpenSurface::TextEditor`).

  **One predicate, named for what it answers** (the editor is shown). If the view already decides
  the same thing for drawing the editor, use that one; don't write a second.
- **Anywhere else, the chord does nothing,** and nothing is drawn. The keystroke still does not reach a
  terminal; whether it should is F29, a later design. Don't change the routing.
- **Unchanged:** `Ctrl+S` and `Ctrl+Shift+S`. They write what the user typed, and are not part of this
  order.
- **Report, don't change:** any other global chord that changes a hidden document's text (a paste into
  the editor, for example). Give the chord, the path and the file and line.

**Tests:**
- In Terminal mode, with an edited document open, `Ctrl+Z` leaves the document's text and its undo
  stack unchanged. The same for `Ctrl+Shift+Z`.
- The same on the Project Board, and on another Content-mode surface (the AgentRun report, for
  example).
- In the editor, `Ctrl+Z` undoes as before.
- **Ablation** (with `ablate.sh`): remove the predicate from undo, and the Terminal-mode test goes red.

## 2. Two lines this release made untrue or incomplete, word for word

```
    [chord-key-not-rebindable] Only a letter A-Z, a digit 0-9, PageUp or PageDown can be the key.
```

The rule allows `PageUp` and `PageDown` (`navigation/chord.rs:106`), which came with this release's
`NextTerminal` and `PreviousTerminal`.

```
project-board-restricted-refusal = No AI CLI run or mimlys task starts until you grant trust.
```

A mimlys task does not start in a Restricted project either (`shell/mimlys.rs:620`). **Correct its
`en.ftl` comment too:** it says Restricted Mode refuses *"the one thing"*. Name the two refusals and
where each is made.

- **Check by reading, and say in the request:** that `PageUp` and `PageDown` are written exactly so in a
  chord (`Ctrl+Alt+PageDown`, `navigation.rs:515`), and that nothing else in Restricted Mode refuses
  a start that the line should name.
- **Tests:** each line rendered, word for word.

## For all of it

- **No other string.** If a word cannot work, stop and say so in the request.
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/778-before-0-45-0-undo-and-two-lines.md`, with the
  real `git rev-parse HEAD origin/main` and `git status --porcelain`.
