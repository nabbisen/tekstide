# Work order: three defects before `0.44.0`, and the AUR files

*Ordered 2026-12-20. The owner's decision D10 (`open-items-for-the-owner.md`): the three defects the
documentation audit found (review 753) are fixed before `0.44.0`. **The freeze is lifted for exactly
these changes;** the new frozen commit is the one that lands them. One review request for all four
items is enough. I read each defect in the code first, and the lines are cited.*

## 1. A paste of non-Latin text is blocked

**Now:**
- `classify_paste` (`tekstide-core/src/runtime/terminal/security/paste.rs`) blocks any **byte**
  `0x7F..=0x9F`.
- The shell passes `content.as_bytes()` of a `String` (`shell.rs`, the paste path), always valid
  UTF-8. UTF-8 continuation bytes fall in `0x80..=0x9F`: あ is `E3 81 82`, Д is `D0 94`, Ä is
  `C3 84`.
- So most Japanese, Cyrillic and Greek text is refused as control-containing. This has been so since
  `0.5.1`.

**Required:**
- **When the bytes are valid UTF-8, classify by character.**
  - Control-containing means a C0 control other than tab, line feed and carriage return; DEL
    (U+007F); or **a C1 control, U+0080 to U+009F**.
  - A C1 control encoded in UTF-8 (`C2 9B` for CSI) is still blocked.
- **When the bytes are not valid UTF-8, keep today's byte rule unchanged.** `classify_paste` takes
  `&[u8]` in a published crate, and a caller with raw bytes keeps the conservative answer.
- **Multiline and single-line are unchanged.**

**Tests:**
- Pastes of real text are single-line, or multiline when they span lines: Japanese (`日本語のテキスト`),
  Cyrillic, Greek, accented Latin (`Ä é`), and an emoji.
- `C2 9B`, `C2 80`, `C2 9F` and `7F` are blocked, as are each C0 control except tab, line feed and
  carriage return.
- The invalid-UTF-8 path: a lone `9B` is still blocked.
- **The ablation:** put back the byte rule for valid UTF-8, and the real-text tests go red.

## 2. A run that ends while another project is active

**Now:**
- A terminal's pane outlives a project switch.
- When it exits, `record_terminal_exit` (`shell.rs:3957`) takes the **active** project's id, and
  looks for the owning AI CLI run only there.
- `AppState::mark_terminal_exited` (`app.rs:463`) is scoped to the active project too.
- So a run in a background project is never marked ended, change detection never runs, and the Git
  refresh goes to the active project instead. `handle_terminal_woke`'s `already_exited` check reads
  the active project's sessions only.

**Required:**
- **An exit is handled for the project that owns the terminal,** whichever project is active.
  - Find the owner by the terminal's id, across the open projects.
  - Its run is marked ended, its change detection runs, and the Git refresh is for that project.
- **Go through the whole exit path for the same assumption.** That is everything
  `record_terminal_exit` calls:
  - `apply_agent_terminal_outcome_and_record`;
  - `attempt_generated_change_detection`;
  - `trigger_git_summary_refresh`;
  - the audit records;
  - the status updates in `AppState`.

  **Name each function you changed, and each one you read and found already correct.**
- **First, write a test that shows the defect, and report it red before the fix.** If any part of
  it does not happen as read above, stop and report it. Do not fix what you have not seen.
- **Tests:**
  - a run in project A ends while B is active: A's run is ended, its change set exists, B is
    untouched;
  - the same for a plain terminal of A's;
  - the active-project case is unchanged.

## 3. Deleting `config.toml` and reloading weakens settings without asking

**Now:** `ConfigStore::reload` (`tekstide-core/src/config/load.rs`), on `NotFound`, sets `current`
to the default document directly. It skips `sensitive::security_sensitive_diff`, which every other
reload goes through.

**Required:**
- **A missing file at reload is a reload to the defaults, through the same path as any other
  document.**
  - Safe fields are applied.
  - Security-sensitive weakenings are pending, and the user is asked, as for an edited file.
- **A missing file at startup is unchanged.** There is nothing to weaken from.
- **Tests:**
  - a retention of 7 days, then the file deleted and reloaded: a pending change, with `current`
    still 7;
  - the same reload with only safe settings set: applied, nothing pending.

## 4. Delete `packaging/aur/`

**The owner's decision, 2026-12-20.** AUR support was dropped on 2026-11-22, and nothing was ever
published there.
- Delete the four files with `git rm`.
- **Update the comment at `.github/workflows/release.yml:20`,** which names the AUR `PKGBUILD`.
- **Leave `release-checklist.md`'s withdrawn AUR section as it is.** It is the record of why.
- `git grep -i aur` must find no other live reference. **Report what it finds**, including in the
  docs, which are mine.

## Not in this order

- **All the text from review 753 is mine,** including the pages for items 1 to 3. I write them after
  your request, to match what you built.
- **Nothing else enters `0.44.0`.**

## Checked against the owner's philosophy

- **Safe:**
  - item 1 still blocks every control character, including C1 controls written as UTF-8, and
    keeps the conservative rule where text cannot be decoded;
  - item 3 restores the rule that a weakening asks.
- **Robust:** item 2 handles an exit for the project that owns it, not the one on screen.
- **Not misunderstood:** a user's ordinary text is no longer called *control characters*. The guide
  stops offering an install that was never published.
- **Clean:** each fix applies an existing rule where it was missed, rather than adding a mechanism.

## Round 2, ordered 2026-12-20 (review 754)

**A. Pastes: the twelve direction controls stay refused.**
- **Now:** after item 1, Unicode's `Bidi_Control` characters pass as ordinary text. Through `0.43.0`
  the byte rule refused all of them.
- **Required:** `is_control_character` also returns true for exactly the `Bidi_Control` set:
  U+061C, U+200E, U+200F, U+202A–U+202E, U+2066–U+2069.
  - Write the twelve out, with a comment naming the Unicode property. Add no dependency for it.
  - The doc of `classify_paste` names the set, and says why: through `0.43.0` they were refused,
    and an override can make a pasted command read differently from what the shell receives.
  - **Nothing else changes:** U+200B–U+200D, U+2028 and U+2029 stay allowed.
- **Tests:**
  - each of the twelve is blocked, alone and inside Japanese and Latin text;
  - an emoji sequence with U+200D passes, as do Arabic text with none of the twelve, and
    Persian with U+200C;
  - **the ablation:** the set removed, and the blocking test goes red.

**B. A test for `handle_terminal_woke`'s `already_exited`** that fails when that change alone is
reverted. Report the red under the ablation.

**C. The AUR leftovers. They are yours: reviews 549, 561 and 667 record the `makepkg` runs.**
- Delete the untracked build output under `packaging/aur/`, and the `.gitignore` lines for it,
  together.
- After that, `git status --porcelain --ignored packaging` shows nothing.
- Correct the two stale comments: `crates/tekstide/src/main.rs:108, 111` and
  `crates/tekstide/src/i18n/catalog.rs:6`.

**Nothing else.** The text is mine. One review request for A to C, as round 2 of 754.

**Checked against the owner's philosophy:** A keeps every protection `0.43.0` had against text that
reads differently from what runs (*safe*). It uses a property Unicode defines, rather than a list
of our own (*clean*). Its cost to Arabic and Hebrew text will be stated in the book (*not
misunderstood*).
