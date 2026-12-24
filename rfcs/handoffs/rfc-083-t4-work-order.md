# Work order: RFC-083 T4, following the system's light or dark setting

**Ordered 2026-12-24, by the reviewer.** Read these first:
- `rfcs/handoffs/083-t4-spike.md`, the spike's findings;
- RFC-083's last section, *Decided 2026-12-24: T4's spike accepted*.

**Two slices, each its own review request:**
- **765, `base = "system"`,** on every platform, with macOS saying it cannot follow yet;
- **766, the macOS measurement:** a committed probe and an advisory CI job. It changes no product
  behavior.

They are independent; do 765 first. What macOS then does is ordered from 766's result. The book and
the changelog are mine: give me the facts, not the text.

## Slice A (765): `base = "system"`

### What it does

1. **`"system"` is accepted in `[theme] base`.** It is not a fourth theme. **It chooses dark or
   light from what the system says,** and the theme it resolves to is what everything else uses:
   - the colors your `[theme]` keys sit over;
   - the guard's minimums;
   - the fallback lines, which name `dark` or `light`;
   - the terminal's palette.

   **High contrast is never chosen by the system;** it is chosen by name only.
2. **How it resolves.** Write this as one pure function in `tekstide-core`, with the platform
   passed in as a value, not a `cfg`, so Linux CI tests the macOS branch too:

   | Platform, and what the system said | In force | The board's line |
   | --- | --- | --- |
   | Linux, `Light` | light | none |
   | Linux, `Dark` | dark | none |
   | Linux, `None` (no portal, no namespace, no preference) | dark | *not said* |
   | macOS, anything | dark | *unavailable* |

3. **Startup.**
   - Until the `system::theme()` reply arrives, the window is in dark, with no line.
   - **The reply is the answer.** Ignore `theme_changes()` until it has come: the spike saw a
     transient `None` just before the real mode.
   - Then resolve, and apply.
4. **A change while running** (`theme_changes()`) is resolved and applied the same way, **without
   writing the file:**
   - the settings are computed as `preview_theme` computes them, for the resolved theme;
   - a change to `None` goes to dark, with the *not said* line;
   - the line goes when the system says.
5. **`Ctrl+Alt+C` with `"system"`** resolves with the last mode the system gave.
6. **While the theme picker is open,** a system change is held, and applied when the picker closes.
   Otherwise `Escape` would restore a theme that is no longer in force. `Enter`'s reload uses the
   latest mode anyway.
7. **The picker gets a fourth row, last:** follow the system. Its label says what it resolves to
   now. `Enter` on it writes `base = "system"`, like any other row. On macOS the row is there, and
   says it is not available.

### The strings, word for word, in `en.ftl`

The two board lines:

```
Configuration: theme.base is "system", and the system has not said whether it prefers light or dark, so the dark theme is in force.
Configuration: theme.base is "system", but Tekstide cannot follow the system's setting on macOS yet, so the dark theme is in force.
```

The picker's fourth row:

```
theme-picker-system-row = { $state ->
    [light] Follow the system: light, now
    [dark] Follow the system: dark, now
    [not-said] Follow the system: it has not said, so dark
   *[unavailable] Follow the system: not available on macOS yet, so dark
}
```

**Changed:** the `base` refusal's reason becomes:

```
[theme-base-unknown] It must be "dark", "light", "high-contrast" or "system", in quotes; the default is "dark".
```

The message keys are yours. The two board lines are status, not a refused setting: **they must not
read as a fallback**, and they need no reason selector.

### The docs line

Replace the configuration page's `base` example line, word for word, and extend the docs test so it
requires all four words:

```toml
base             = "dark"      # "dark", "light", "high-contrast" or "system"; the colors below sit over it
```

### Tests

**In `tekstide-core`:**
- `"system"` is parsed. The refusal sentence names all four words.
- **The resolution function,** for every row of the table above, both platforms.
- **High contrast is never a result.**
- Under `"system"` resolved to light, `foreground = "#FFFFFF"` is taken back to light's, and the
  fallback names `light`.

**In `tekstide`:**
- **Startup:**
  - before the reply, dark is in force, with no line;
  - a `theme_changes()` `None` before the reply changes nothing;
  - a reply of `Light` puts light in force: the window, the `iced` theme and the terminal's palette.
- **A change, light to dark,** is applied, and the file's bytes and modification time are
  unchanged.
- **A change to `None`** gives dark and the *not said* line. A later `Light` removes the line.
- **The picker:**
  - its fourth row's label in each of the four states;
  - `Enter` on it writes `"system"`;
  - a change while it is open is held, `Escape` restores the theme in use and then applies the
    held change, and the result is the new mode's theme.
- **`Ctrl+Alt+C` under `"system"`** keeps the last mode.

**Three ablations, with `ablate.sh`.** Each must go red on the test named:
1. `theme_changes()` is not ignored before the reply: the transient-`None` test;
2. a change to `None` keeps the old mode: the `None` test;
3. a change while the picker is open is applied at once: the picker's held-change test.

### Captures and one recording

Use a nested niri and the spike's private bus with the fake portal, as before.
- **Startup with a light portal, recorded.** The question is whether a dark frame is ever on the
  screen before light. Use a screen recorder against the nested output, and state its frame rate and
  how you read the frames.
  - **If a dark frame is presented, say so, with the frame.** That decides whether T4 needs the
    remembered mode (RFC-083, *Decided 2026-12-24*).
- **No portal:** the board with the *not said* line.
- **The picker,** with the fourth row, light now.
- **A change while running,** light to dark, with a terminal open. Two shots: before and after.

## Slice B (766): the macOS measurement

**The spike's proposed job, built.** Read *Question 7* in `rfcs/handoffs/083-t4-spike.md`.

1. **The probe is committed,** as `crates/tekstide/examples/t4_probe.rs`, with
   `T4_PROBE_THEME=some|none`. It is kept as verification scaffolding: its answer depends on
   `iced`'s and `winit`'s releases.
   - Its doc says what it checks, and that it is not part of the product.
2. **An advisory job on `macos-latest`,** like `macos-measurement` was at first. For each of `some`
   and `none`:
   - start light;
   - read the startup mode;
   - switch to dark: `defaults write -g AppleInterfaceStyle Dark` first; if that shows nothing,
     `osascript`'s `set dark mode to true`;
   - wait up to 10 s for a `theme_changes()` line;
   - upload the log;
   - say which method worked.
3. **Report the result** in `rfcs/handoffs/083-t4-spike.md`, under a dated heading.
   - **If `some` shows no change and `none` shows one,** the reading is confirmed.

   Report only. The macOS design is mine.

**No product change in this slice.** The job must not gate anything until I say so.

## Evidence, for each slice

- the changed files;
- the tests, named;
- the ablations, each with its log, read for a compile error before the red is counted;
- `cargo fmt --check`, plus clippy and the tests of `tekstide` and `tekstide-core`, through the heat
  guard, with each run's duration and peak;
- `cargo doc` with CI's flags;
- CI at the full sha, every job run. A job cancelled for lack of a runner is re-run until it runs;
- slice A: the captures, and the recording with its finding;
- slice B: the job's run, its logs, and the dated heading;
- **for the changelog,** each change to `tekstide-core`'s public API.
