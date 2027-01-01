# Work order: the editor takes keys only where it is drawn, before `0.45.0`

*Ordered 2027-01-01. The owner's decision D20 (`open-items-for-the-owner.md`), from review 778. **The
freeze (`4d11b7d0`) is lifted for exactly this change.** The commit that lands it becomes the frozen
commit. Request 779.*

## F30: typed keys reach a hidden document on Trust Settings

**Now** (your report in 778, confirmed by reading):
- The `MainArea` arm calls `handle_editor_key` and then `handle_trust_settings_key` (`shell.rs:3353`,
  `:3359`).
- `handle_editor_key` returns only if `!surface_renders_editor(open_surface)`, and that says `true` for
  `TrustSettings` (`shell.rs:12205`).
- So with a document open, `Enter` on Trust Settings grants or revokes trust **and** adds a newline to
  the hidden document. `Space`, `Delete` and any letter change it too. A later save writes it.

**Required:**
- **`handle_editor_key` asks `surface_draws_editor`,** the predicate review 778 made for the view and
  for undo and redo.
- **`surface_renders_editor` is removed,** with its comment. One predicate then decides:
  - where the editor is drawn;
  - where undo and redo act;
  - where a typed key reaches a document.
- **Every other caller of `surface_renders_editor`:** list each in the request, with what it decides.
  Move it to `surface_draws_editor` if it asks the same question. If one asks a different question,
  **stop and say so** rather than change its meaning.
- **Trust Settings' own keys are unchanged:** `Enter`, `Space` and `Delete` do what they did.

**Tests:**
- With an edited document open and Trust Settings shown, with the main area focused:
  - `Enter`, `Space`, `Delete` and a letter each leave the document's text and its undo stack unchanged;
  - `Enter` still opens the grant dialog, or revokes, as before;
  - `Space` still toggles capture.
- In the editor, typing still edits, as before.
- **Ablation** (with `ablate.sh`): `handle_editor_key` asks a predicate that says `true` for
  `TrustSettings` again, and the first test goes red.

**Report, don't change:** any other surface where two `MainArea` consumers both take the same key. Go
through each consumer's guard in the arm at `shell.rs:3353` on.

## For all of it

- **No string changes.**
- **The book and the changelog are mine.**
- **The gates as usual,** under the local machine's rules. CI green at the pushed commit, both
  `mimlys-end-to-end` legs included; macOS if a runner takes it.
- **The request:** `.git-exclude/review-request/779-before-0-45-0-editor-keys.md`, with the real
  `git rev-parse HEAD origin/main` and `git status --porcelain`.
