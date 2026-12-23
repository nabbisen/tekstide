# Work order: RFC-083 T3, the theme picker

**Ordered 2026-12-23, by the reviewer.** T1 and T2 are complete (reviews 760 and 761). Read these
first:
- `rfcs/accepted/083-themes-and-a-theme-switcher.md`:
  - *T3*, and *Verified on acceptance*, V1 and V4;
  - the last section, *Decided 2026-12-23: T3's order*, which this order carries out.
- `crates/tekstide-core/src/config/path.rs`, `validate_existing_config_paths`;
- `crates/tekstide-core/src/config/load.rs`, `ConfigStore`.

The owner chose D2 (a): **the picker writes `base` into the configuration file, and the file stays
the one place where the theme is set.**

**Two slices, in this order, each its own review request:**
- **762, writing `base`.** This is `tekstide-core` only, with no window.
- **763, the picker,** in the window.

Slice B starts when 762 is accepted. The book and the changelog are mine, after each slice: give me
the facts, not the text.

**Not in this order:**
- `"system"` (T4);
- theme files (T5);
- F11, a program's colors under light.

## Slice A (762): writing `base`, in `tekstide-core`

### What it does

1. **`toml_edit` becomes a direct dependency of `tekstide-core`.** It is already in `Cargo.lock` at
   `0.25.13`, pulled in by `proc-macro-crate` at build time. As a direct dependency it ships in the
   binary.
   - Use the version the lock already has, with the features the edit needs and no more.
   - It goes through the licence gate (`deny.toml`) and the advisory check: run `cargo deny check`
     and show its result.
2. **`ConfigStore` keeps what its `current` came from.** That is one of three things:
   - the bytes it read;
   - *no file* (absent at load or at reload);
   - *not from the file*: the file was unreadable or invalid at startup, and the defaults are in
     force.

   It changes only where `current` changes: at load, and at a reload that succeeds. A reload that
   fails leaves it as it was.
3. **One function writes `base`:** given the store and a `BuiltInTheme`, it returns the path it wrote
   or a refusal. **In this order, each step refusing with its own reason:**

   | Step | Refused when | Reason |
   | --- | --- | --- |
   | 1. **Resolve the path** with `ConfigPathResolver`, now, not from memory | it fails: the file is a symbolic link, or not a file, or the directory escapes the configuration root | `path-refused` |
   | 2. **Read the file;** absent is allowed | it cannot be read | `cannot-read` |
   | 3. **Parse it** with `toml_edit` | it is not valid TOML | `does-not-parse` |
   | 4. **Compare it** with what `current` came from | it differs. *Not from the file* never matches | `changed-since-read` |
   | 5. **Edit:** set `[theme] base` | `theme` is something other than a section | `theme-not-a-section` |
   | 6. **Check the edit** (below) | anything but `base` would change | `edit-not-safe` |
   | 7. **Write it,** whole or not at all (below) | any step fails | `cannot-write` |

   The edit itself:
   - **No `theme`:** a `[theme]` section with that one line is added at the end.
   - **`theme` is a section**, written as `[theme]`, as dotted keys or as an inline table:
     - if it has a `base`, only its value changes, and the line's own comment is kept;
     - otherwise `base` is added to the section.
   - **No file:** the new file holds only `[theme]` and that line.
   - **The value written is always one of the three names.** No user text is written.

   **The check, step 6:** parse the new text with `parse_and_validate`. Its document must equal the
   old one's in every field but `[theme] base`, and `base` must be the chosen theme. This is a
   safety net around `toml_edit`: the picker cannot change anything else, whatever the file holds.
   A file absent before compares against the empty document.

   **The write, step 7:**
   - **if the configuration directory is missing,** create it, with mode `0700` on Unix;
   - **write a new file in the same directory** (created exclusively, never over an existing name),
     `sync` it, and give it the old file's permissions if there was one;
   - **rename it over `config.toml`,** then `sync` the directory on Unix;
   - **on any failure, remove the new file.** The old file is then untouched.

   A rename replaces the name and does not follow a link at it. Step 1 has already refused a link,
   so nothing is written through one.
4. **After a write, the caller reloads through the same path as `Ctrl+Alt+C`.** The window is then
   exactly what the file says. That is slice B's to call. Slice A provides the write and its tests.

### Tests, in `tekstide-core`, in a temporary directory

- **The edit:** each case below must come out byte for byte as the old file, except the `base` line
  or the added section:
  - no `[theme]`;
  - `[theme]` without `base`;
  - `[theme]` with `base = "dark"  # mine`, where the comment is kept;
  - an inline `theme = { background = "#000000" }`;
  - dotted `theme.background = "#000000"`;
  - comments and blank lines throughout, and other sections before and after.
- **Every refusal,** each from a real file:
  - `theme = 3` and `[[theme]]` give `theme-not-a-section`;
  - invalid TOML gives `does-not-parse`;
  - a symbolic link at `config.toml` gives `path-refused`;
  - a file edited after the store read it gives `changed-since-read`;
  - startup with an invalid file, then the file fixed, gives `changed-since-read`, until a reload;
  - on Unix, a read-only directory gives `cannot-write`, and leaves no new file behind.
- **`edit-not-safe` can fire:** feed the check a deliberately wrong edit, for example one that also
  changes `[font] body_size`.
- **No file:** the directory and the file are created, and the file holds only the section.
- **Permissions kept:** a `0600` file is still `0600` after the write.
- **The baseline:**
  - a successful reload moves it;
  - a failed reload does not;
  - a missing file at reload makes it *no file*.

**Three ablations, with `rfcs/handoffs/ablate.sh`.** Each must go red on the test named:
1. step 4 removed: the edited-after-read test;
2. step 6 always passes: the `edit-not-safe` test;
3. the write goes straight to `config.toml` instead of through a new file: a test you write that
   makes the write fail partway (a full or read-only target, or a hook), and finds the old file
   intact.

## Slice B (763): the picker

### What it does

1. **A rebindable action, `open_theme_picker`, default `Ctrl+Alt+E`.** Not `L`, which locks the
   screen on common Linux desktops. It is checked against every other rule, as each chord is. It is
   listed in the keyboard reference.
2. **A modal, with the modal keyboard rules.** Three rows, in this order: dark, light, high contrast.
   - **The row shown has `>`.** The row in use says so.
   - **`Up` and `Down` move the selection, and the window shows that theme at once.** That means the
     theme with your `[theme]` colors over it, through the guard, which is exactly what `Enter`
     would give. Fonts and everything else are unchanged.
   - **`Escape` returns to the theme in use, exactly,** and closes. The `Theme` value in force is
     kept and put back, not rebuilt.
   - **`Enter` keeps the one shown:**
     - if the file already says it, or says nothing and it is dark, nothing is written and the
       picker closes;
     - otherwise slice A writes it, and the window reloads through the `Ctrl+Alt+C` path.

     A security-sensitive change already in the file is then asked about again, as `Ctrl+Alt+C`
     would ask.
   - **Mouse:** a row can be clicked to show it, and there are two buttons, `Keep` and `Cancel`.
3. **Before `Enter`, the picker says what `Enter` will do,** naming the file. Under the rows, it
   also names any of your colors that the shown theme's guard would not use.
4. **After `Enter`, the picker stays open and says what happened:**
   - **written:** it names the file. `Enter` or `Escape` then closes the picker, and nothing is
     reverted;
   - **refused:** the theme in use stays, and is shown again. The picker gives the reason and the
     line to add by hand. `Up` and `Down` can choose again.

### The strings, word for word, in `en.ftl`

```
theme-picker-title = Theme
theme-picker-row = { $theme ->
    [dark] Dark, the default
    [light] Light
   *[high-contrast] High contrast: text at 7:1
}
theme-picker-in-use = (in use)
theme-picker-hint = Up and Down show each theme. Enter keeps the one shown. Escape returns to the theme in use.
theme-picker-will-write = { $exists ->
    [yes] Enter writes base = "{ $name }" into { $path }.
   *[no] Enter creates { $path }, holding only base = "{ $name }".
}
theme-picker-will-not-write = This is the theme in use. Enter closes this.
theme-picker-falls-back = { $count ->
    [one] Under this theme, one of your colors is not used: { $settings }. The Project Board says why once you keep it.
   *[other] Under this theme, { $count } of your colors are not used: { $settings }. The Project Board says why once you keep it.
}
theme-picker-written = Written: base = "{ $name }" in { $path }.
theme-picker-done-hint = Enter or Escape closes this.
theme-picker-refused = Not written, and the theme in use stays. { $reason ->
    [path-refused] Tekstide does not read a configuration file at { $path }, because it is a symbolic link or not a file, so it does not write one there.
    [cannot-read] { $path } could not be read.
    [does-not-parse] { $path } is not valid TOML, so Tekstide does not edit it.
    [changed-since-read] { $path } changed after Tekstide read it. Press { $reload_chord } to read it again, then choose again.
    [theme-not-a-section] In { $path }, theme is not a section, so Tekstide does not edit it.
    [edit-not-safe] Tekstide could not change only that line in { $path }, so it changed nothing.
   *[cannot-write] { $path } could not be written.
}
theme-picker-by-hand = To keep it, add this under [theme] yourself: base = "{ $name }"
```

- `$settings` is the settings' names, such as `theme.foreground, theme.accent`. Never a value.
- `$reload_chord` is `reload_configuration`'s chord as bound, in the platform's spelling.
- `$path` is the configuration file's full path.

### The docs line

The docs test requires every rebindable action in the configuration page's table. Add this row,
word for word, after `open_audit_view`:

```
| `open_theme_picker` | `Ctrl+Alt+E` |
```

The page's prose is mine, after the slice.

### Tests, in `tekstide`

- **Moving the selection** changes the window's `Theme`, the `iced` theme and the terminal's palette,
  for each of the three.
- **`Escape` gives back the very `Theme` in force,** compared whole: with your colors over it, and
  with fallbacks.
- **`Enter`:**
  - on a temporary configuration, writes, reloads, and shows the written line with the path;
  - on the theme in use, writes nothing. The file's bytes and modification time are unchanged.
- **Each refusal shows its sentence and the line by hand,** and the theme in use is back in force.
- **The fallback line** names the settings. Under high contrast, `foreground = "#8A8A8A"` gives one.
- **The chord collides with nothing.** The keyboard reference lists it.
- **A key the picker does not use is swallowed** while it is open, like any modal.

**Two ablations, with `ablate.sh`:**
1. `Escape` rebuilds the theme instead of restoring it: the `Escape` test, with a fallback in force;
2. `Enter` skips the reload: the test that the window is what the file says.

### Captures

Use a nested niri, with a throwaway configuration and state, as before:
- the picker open on dark, with light shown;
- high contrast shown, with `foreground = "#8A8A8A"` in the file: the fallback line;
- after `Enter`: the written line, with the throwaway path;
- a refusal: the file edited after start, giving `changed-since-read`.

## Evidence, for each slice

- the changed files;
- the tests, named;
- the ablations, each with its log, read for a compile error before the red is counted;
- `cargo fmt --check`, plus clippy and the tests of `tekstide` and `tekstide-core`, through the heat
  guard, with each run's duration and peak;
- slice A: `cargo deny check`'s result;
- CI at the full sha, every job run. A job cancelled for lack of a runner is re-run until it runs;
- slice B: the captures' paths;
- **for the changelog,** each change to `tekstide-core`'s public API.
