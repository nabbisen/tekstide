# Work order: RFC-083 T4, following the system's light or dark setting

**Ordered 2026-12-24, by the reviewer.** Read these first:
- `rfcs/handoffs/083-t4-spike.md`, the spike's findings;
- RFC-083's last section, *Decided 2026-12-24: T4's spike accepted*.

**Three slices, each its own review request:**
- **765, `base = "system"`,** on every platform, with macOS saying it cannot follow yet;
- **766, the macOS measurement:** a committed probe and an advisory CI job. It changes no product
  behavior;
- **767, the remembered mode,** added after 765 found a dark frame at startup;
- **768, macOS at startup,** added after 766's measurement;
- **769, macOS while running:** Tekstide's own theme type, ordered by the owner after 768, measured
  first.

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

## Slice C (767): the remembered mode, added 2026-12-24 after review 765

**Why:** review 765's trace shows that, with a light system, the first frame Tekstide commits is
dark. Wayland paces a client by frame callbacks, so the light frame cannot be committed before the
compositor has presented the dark one. That is one dark frame at every start, which RFC-083's
decision of 2026-12-24 answers with the remembered mode.

### What it does

1. **A file in the per-user state directory, `system-theme.json`,** beside `interface-scale.json`,
   with the same shape and the same rules:
   - `{ "state_version": 1, "theme": "light" }`, where `theme` is `"dark"` or `"light"`: the theme
     `"system"` resolved to after the system's last answer;
   - read through the same bounded reader, at most 4 KiB;
   - **any problem at all gives dark,** silently: missing, unreadable, too large, not parsed,
     another version, or another word. It is today's behavior, and it costs one frame;
   - written as `interface-scale.json` is, a write then a rename.
2. **Read at startup only when `base` is `"system"`.** Until the reply, the window is in the
   remembered theme, with no line, where today it is dark.
3. **Written only when `base` is `"system"`,** after an answer, and only when the theme it resolves
   to differs from the file's, or there is no file. **Never on an ordinary start that changes
   nothing,** and never under a named theme.
   - On macOS, while `"system"` is *unavailable*, it resolves to dark like everything else.
4. **Two corrections from review 765, in the same commit:**
   - `keyboard-help-open-theme-picker` becomes, word for word:
     `Choose the theme: dark, light, high contrast, or follow the system's setting`;
   - after a system change, the recomputed `theme.*` board lines take the place a fresh load would
     give them, not first.

### Tests

**In `tekstide-core`:**
- **Every way the file gives dark,** as `interface_scale`'s tests do for each problem.
- **A round trip** for both words.

**In `tekstide`:**
- **Startup with a remembered light:** the first view is light, with no line. A reply of `Light`
  then changes nothing, and the file is not written: compare its modification time.
- **A remembered light and a reply of `Dark`:** dark is put in force, and the file says dark.
- **A reply of `None`:** dark, with the *not said* line, and the file says dark.
- **Under a named theme,** the file is neither read nor created.
- **The keyboard reference's line,** and the order of the board lines after a change.

**Two ablations, with `ablate.sh`.** Each must go red on the test named:
1. the remembered theme is not read: the first-view test;
2. the file is written on every answer: the modification-time test.

### The trace again

**Repeat review 765's uncommitted trace patch**, with a light portal and a remembered light. The
first view's background must be `0.98`, and every view before the reply too.

Report it as 765 did, with the log's lines. No recording is needed: the protocol argument stands.

## Slice D (768): macOS reads the system's setting when Tekstide starts, added 2026-12-26 after review 766

**Why:** review 766 measured, and `iced_winit` 0.14.1's source agrees:
- **At startup, the reading is right.** `iced` reads the window's appearance when the window opens,
  before it pins the window to the program's theme. See `lib.rs`, `window.theme()` just before
  `window.raw.set_theme(..)`. It answered `Light` with the program returning `Dark`.
- **After that, no change arrives.** The pinned window stops hearing the system. `system::theme()`
  only returns `iced`'s own cached value; it does not ask the system again.

So macOS can follow the setting at startup, and not while Tekstide runs.

### What it does

1. **The resolution changes on macOS only:**

   | Platform, and what the system said | In force | The board's line |
   | --- | --- | --- |
   | macOS, `Light` | light | *at start* |
   | macOS, `Dark` | dark | *at start* |
   | macOS, `None` | dark | *not said* |

   - Linux is unchanged.
   - **The *unavailable* case goes,** with its board line and its picker-row state.
2. **The same code applies whatever arrives,** on both platforms. If a later `iced` delivers changes
   on macOS, they are followed, and the *at start* line becomes the only thing to remove.
3. **The remembered mode** (slice C) **works on macOS as on Linux.**

### The strings, word for word

The *at start* line:

```
Configuration: theme.base is "system", and on macOS Tekstide reads the system's setting only when it starts, so a change takes effect the next time Tekstide starts.
```

The picker's fourth row, with the *unavailable* state removed:

```
theme-picker-system-row = { $state ->
    [light] Follow the system: light, now
    [dark] Follow the system: dark, now
   *[not-said] Follow the system: it has not said, so dark
}
```

### The probe's job

- **It moves to its own workflow,** run on a push to `main` that changes `Cargo.lock`, the probe or
  the driver, and on `workflow_dispatch`.
  - It is scaffolding for `iced`'s and `winit`'s releases, so a dependency update is what must
    re-run it.
  - It must not take a scarce macOS runner on every push.
- **The driver gains one case:** `some`, started with the live mode **dark**. It must report
  `Dark` at startup. That measures the *at start* claim in the direction 766 did not.

### Tests

**In `tekstide-core`:**
- **The resolution, for every row:** the table above, and Linux's.
- **No *unavailable* state remains.** No `SystemNote` variant has that meaning.

**In `tekstide`:**
- **macOS, a reply of `Light`:** light, with the *at start* line.
- **macOS, a reply of `None`:** dark, with the *not said* line.
- **macOS, a change after the reply:** applied, as on Linux.
- **The picker's row** in its three states.
- **The remembered mode on macOS,** for both words.

**One ablation, with `ablate.sh`:** macOS still resolves to *unavailable*. It must go red on the
macOS `Light` test.

## Slice E (769): macOS follows a change while running, ordered 2026-12-26 by the owner

**Why:** `iced` pins a window to the program's theme mode, and `iced::Theme` always has one, Light
or Dark: a custom palette's mode comes from its `is_dark`. A program theme whose
`theme::Base::mode()` returns `Mode::None` leaves the window unpinned. That is `iced_winit`
0.14.1's `window/state.rs`, from line 218, and `conversion::window_theme`. An unpinned window hears
the system: 766's `none` variant did.

### Step 1: measure first

- **The probe gains a third variant, `own`:** its own theme type, implementing `theme::Base` with
  `mode()` returning `Mode::None`, and the `Catalog` traits for the widgets it draws.
- **The macOS job runs it as it runs `none`.**
- **Report it under a dated heading** in `rfcs/handoffs/083-t4-spike.md`.

**If `own` shows no change after `osascript`, stop and report.** The refactor below is then not
done.

### Step 2: Tekstide's own theme type

1. **A type in `crates/tekstide/src/theme.rs` is the program's theme,** in place of `iced::Theme`.
   - It carries Tekstide's roles. Every style function takes it.
   - **It implements `Catalog` for each `iced` widget Tekstide uses:** `text`, `button`, `container`,
     `scrollable` and `text_input`, plus whatever the build names. The default style of each is
     drawn from the roles.
   - **So no `iced` default palette is left anywhere:** T0's principle, now by type, not by
     convention.
2. **Its `mode()`:**
   - under a theme by name, `Light` or `Dark` from the theme in force, so the window is pinned as
     today;
   - under `base = "system"`, `Mode::None`, so the window is not.
3. **`Base::default(mode)`** gives Tekstide's dark or light theme. `palette()` gives the roles, as
   `iced_theme` does today, so `iced`'s debug overlay keeps working.
4. **When the probe's `own` and the macOS run confirm it:**
   - the *at start* line of slice D goes;
   - macOS resolves as Linux does.

   Name that change in the request.

### Tests

- **Every widget's default style comes from the roles.** No `iced` palette color is reachable:
  scan for `iced::Theme` outside the theme module, and require none.
- **`mode()`:** under each theme by name, and under `"system"`.
- **Every existing test passes, unchanged in what it asserts.** This step changes no color.
  - **Name any test you had to change, and why.**

**One ablation, with `ablate.sh`:** `mode()` returns the resolved mode under `"system"`. It must go
red on the `mode()` test. The macOS probe's `own` variant shows the effect on a real window.

### Evidence, besides the usual

- **The probe's `own` run on macOS,** with its log lines.
- **The headless screenshots, before and after, compared pixel for pixel** for the three themes:
  the window, one dialog, and the terminal. No pixel may change.

## Slice E, round 2 (769): a stale answer after unpinning on macOS, added 2026-12-27

**Why, by reading.** `winit` 0.30.13, `platform_impl/macos/window_delegate.rs`, from line 446:
- the `effectiveAppearance` observer returns early while the window's appearance is set, which is
  what pinning means;
- after an unpin, it sends `ThemeChanged` only if the old appearance and the new one differ.

`iced`'s cached `system_theme` is changed only by that event.

**The case this predicts:**
1. Tekstide runs under `"dark"`, so it is pinned dark, and the system is light. The cache says
   light.
2. The system goes dark while pinned. No event arrives, so the cache still says light.
3. **The picker's fourth row says "light, now", which is false.**
4. Choosing it unpins the window: dark, then the system's dark. They are equal, so no event comes.
   **Tekstide shows light while the system is dark, with no line,** until the next change or start.

### Step 1: measure

The probe's `own` variant gains a mode that can change while it runs: `T4_PROBE_THEME=own-pinned`.
1. Start pinned **dark**, with the system light.
2. Switch the system to dark with `osascript`.
3. After 3 s, switch the program's mode to `None`.
4. Log every `theme_changes()` line for 10 s, then ask `system::theme()`.

**The reading predicts no line, and `Light` from `system::theme()`.** Report it under a dated
heading.

### Step 2, only if step 1 confirms it: never pin on macOS

- **On macOS, `AppTheme`'s `mode()` is `Mode::None` under every theme.** The window is never
  pinned there, so `iced` always hears the system. The fourth row and a later choice of `"system"`
  are then always current.
- **Linux is unchanged.** `mundy` reports every change whatever the window's mode.
- **The cost:** under a theme chosen by name, on macOS, the window's title bar follows the system,
  not the theme. That carries no fact a user needs. A false "now" does, so the cost is taken.

**Tests:**
- `mode()` on macOS is `None` under each of the four choices. Linux is as today.
- Run the probe again: a variant `own-pinned` that never pins (`None` throughout) shows the change.

**Ablation:** macOS pins under a theme by name again. It must go red on the macOS `mode()` test.

**The book, for me:** the title bar's behavior on macOS. Give me the facts.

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
