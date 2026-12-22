# Work order: RFC-083 T1 and T2, three built-in themes, chosen in the configuration file

**Ordered 2026-12-23, by the reviewer.** T0 is complete (reviews 758 and 759). Read these first:
- `rfcs/accepted/083-themes-and-a-theme-switcher.md`:
  - *T1*, *T2* and *Verified on acceptance* (V2);
  - every *Decided* section, and the last one, *Decided 2026-12-23: T1 and T2's order*, which this
    order carries out;
- `rfcs/handoffs/rfc-083-t0-work-order.md`, for what T0 built.

**Two slices, in this order, each its own review request:**
- **760, the three themes, as values with their rules.** Nothing a user sees changes.
- **761, `[theme] base`, which chooses one.**

Slice B starts when 760 is accepted. The book and the changelog are mine, after each slice: give me
the facts, not the text.

**Not in this order:**
- the picker (T3);
- `"system"` (T4);
- theme files (T5);
- U10, the explorer's `>`, which is the owner's open item;
- bold, dim and underline (F10).

**T6 needs nothing here.** Review 751 decided that focus is two cues, the border's color and its
width, and that no trust state, warning or approval is carried by color.

## Slice A (760): the three themes

### What it does

1. **A theme in `tekstide-core`,** beside `Palette`. There are three: dark, light and high contrast.
   Each gives:
   - **its window palette,** the eight roles;
   - **its terminal palette;**
   - **its minimums,** one for each `ContrastFor`;
   - **its name in the configuration file:** `"dark"`, `"light"`, `"high-contrast"`.

   The names of the type and its functions are yours. **Dark is `Palette::default()` and
   `TerminalPalette::default()`, and a test says they are one.**
2. **Nothing reads it yet.** The guard, the window and the terminal still draw dark. Slice B
   connects it.

### The values

**Dark:** today's, with one change. The terminal's **White becomes `[0.82, 0.82, 0.82]`**, where it
was `[0.85]`. That is ΔE 16.1 from Bright White, where it was 13.4 (see *The rules*). It is 12.01:1
on the background. Nothing in the window changes.

**Light, the window:**

| Role | Value | Measured, by me |
| --- | --- | --- |
| `background` | `[0.98, 0.98, 0.98]` | |
| `foreground` | `[0.10, 0.10, 0.10]` | 16.75 on `background`, 14.99 on `surface_elevated` |
| `surface_elevated` | `[0.93, 0.93, 0.94]` | |
| `accent` | `[0.30, 0.60, 1.0]`, dark's | 3.70 on the dimmed window; 3.62 on any |
| `border_default` | `[0.62, 0.62, 0.62]` | not measured |
| `border_focused` | `[0.0, 0.31, 0.69]` | 7.32 and 6.55 |
| `scrim` | `[0, 0, 0, 0.75]`, dark's | |
| `scrollbar_handle` | `[0.45, 0.45, 0.45]`, dark's | 4.56 and 4.08 |

**High contrast, the window:**

| Role | Value | Measured, by me |
| --- | --- | --- |
| `background` | `[0, 0, 0]` | |
| `foreground` | `[1, 1, 1]` | 21.00 and 17.49 |
| `surface_elevated` | `[0.10, 0.10, 0.10]` | |
| `accent` | `[1.0, 0.85, 0.0]` | 15.15 on the dimmed window; 7.51 on any |
| `border_default` | `[0.75, 0.75, 0.75]` | not measured |
| `border_focused` | `[1.0, 0.85, 0.0]` | 15.15 and 12.62 |
| `scrim` | `[0, 0, 0, 0.75]`, dark's | |
| `scrollbar_handle` | `[0.70, 0.70, 0.70]` | 9.96 and 8.30 |

**The terminal palettes.** Each background is its theme's window `background`, so the terminal and
the window are one ground, as in dark.

| | Light | High contrast |
| --- | --- | --- |
| background | `[0.98, 0.98, 0.98]` | `[0, 0, 0]` |
| default foreground | `[0.10, 0.10, 0.10]` | `[1, 1, 1]` |
| Black | `[0, 0, 0]` | `[0, 0, 0]` |
| Red | `[0.60, 0, 0]` | `[1.0, 0.42, 0.42]` |
| Green | `[0, 0.40, 0]` | `[0.25, 0.85, 0.25]` |
| Yellow | `[0.45, 0.35, 0]` | `[0.85, 0.85, 0]` |
| Blue | `[0, 0.20, 0.80]` | `[0.45, 0.60, 1.0]` |
| Magenta | `[0.55, 0, 0.55]` | `[0.95, 0.45, 0.95]` |
| Cyan | `[0, 0.38, 0.42]` | `[0, 0.85, 0.85]` |
| White | `[0.98, 0.98, 0.98]` | `[0.80, 0.80, 0.80]` |
| Bright Black | `[0.40, 0.40, 0.40]` | `[0.60, 0.60, 0.60]` |
| Bright Red | `[0.88, 0.12, 0.12]` | `[1.0, 0.65, 0.65]` |
| Bright Green | `[0, 0.50, 0.25]` | `[0.62, 1.0, 0.62]` |
| Bright Yellow | `[0.62, 0.33, 0]` | `[1.0, 1.0, 0.55]` |
| Bright Blue | `[0.25, 0.38, 1.0]` | `[0.68, 0.80, 1.0]` |
| Bright Magenta | `[0.75, 0.15, 0.75]` | `[1.0, 0.72, 1.0]` |
| Bright Cyan | `[0, 0.45, 0.62]` | `[0.60, 1.0, 1.0]` |
| Bright White | `[1, 1, 1]` | `[1, 1, 1]` |

**By my figures:**
- **light:** the lowest readable color is Bright Red, at 4.58:1. The closest twins are Blue and
  Bright Blue, ΔE 18.0.
- **high contrast:** the lowest is Bright Black, at 7.37:1. The closest twins are White and Bright
  White, ΔE 18.0.

**Compute every figure again;** your test is what holds them. If a value fails, tell me. Do not
adjust it on your own.

### The rules, one function over every theme

**The window.** Every rule in `CONTRAST_RULES`, at that theme's minimum:

| | text | focus border, scrollbar handle, dialog border |
| --- | --- | --- |
| dark, light | 4.5:1 | 3:1 |
| high contrast | **7:1** | **4.5:1** |

**The dialog border's termination property, for each theme.** With that theme's `accent` and
`scrim`, the rule holds at that theme's minimum on every gray background, all 256. Slice B's
take-back loop relies on it.

**The terminal**, at the theme's text minimum:
- the default foreground, against the terminal's background;
- every named color except the theme's exemptions:

  | | Exempt |
  | --- | --- |
  | dark | Black |
  | light | White, Bright White |
  | high contrast | Black |

**D8's twin rule, now on every pair.** Each pair of a color and its bright twin stays at least
**ΔE 15** apart. Which pairs are measured follows from the exemptions:
- if neither color is exempt, the pair is measured;
- if the ordinary color is exempt and its bright twin is not, the twin is measured against White;
  this is dark's Bright Black, as D8 has it;
- if both are exempt, nothing is measured.

So:
- **dark and high contrast:** Red to Cyan with their twins, White with Bright White, and Bright Black
  with White;
- **light:** Black to Cyan with their twins.

**Write each theme's exemptions and pairs out by name in the test,** as V2 requires. Add a test that
each written list is exactly what the rule above derives, so a list cannot quietly lose an entry.

### Tests, in `tekstide-core`

- **Each built-in theme meets its own rules:** the window, the termination property, the terminal,
  and the twins. One test per theme, or one test that names the failing theme. Either way, a failure
  names the theme, the pair and the ratio.
- **Dark is today's:**
  - `Palette::default()` and `TerminalPalette::default()` are dark's;
  - dark's window values are the eight listed in `appearance.rs` today, asserted.
- **The high-contrast theme's minimums are 7 and 4.5.** Its name is earned by these numbers.
- **The three names** are `"dark"`, `"light"` and `"high-contrast"`, and no other.

**Four ablations, with `rfcs/handoffs/ablate.sh`.** Each must go red on the test named. I computed
each failure:
1. dark's White back to `[0.85]`: the twin rule, White to Bright White, ΔE 13.4;
2. light's Bright Red to `[0.92, 0.30, 0.30]`: the terminal rule, about 3.54:1;
3. high contrast's Bright Black to `[0.55]`: the terminal rule at 7:1, about 6.24:1;
4. light's `accent` to `[0.0, 0.31, 0.69]`: the window's dialog border and the termination property,
   about 1.36:1 at white.

No capture: nothing is drawn differently.

## Slice B (761): `[theme] base`

### What it does

1. **A `[theme]` key, `base`:** `"dark"`, `"light"` or `"high-contrast"`. Absent means dark.
   - Anything else is refused, and dark is in force: another word, another case such as `"Light"`,
     `"system"`, or a number.
   - **The configured word is not echoed.** That is the board's rule for every configured string.
     The sentence names the three choices instead.
   - `"system"` is refused like any other word until T4.
2. **The eight color keys are laid over the chosen theme,** not over dark.
   - **A color you did not set is measured at the chosen theme's value.**
   - **A color taken back falls back to the chosen theme's value.**
3. **The guard measures at the chosen theme's minimums.** Under `base = "high-contrast"`, your own
   colors are held to 7:1 for text and 4.5:1 for the rest, or taken back. A theme called high
   contrast is high contrast, whatever you add to it.
   - The take-back order is unchanged, including review 759's dialog-border rule.
   - It terminates for each theme because of slice A's two properties: each theme meets its own
     rules, and each theme's `accent` and `scrim` hold the dialog border on any background.
4. **The terminal follows the chosen theme,** and only that.
   - The `[theme]` color keys never reach it. With `base = "dark"` and a white `background`, the
     terminal stays dark, as it does today.
   - On `Ctrl+Alt+C`, a changed `base` redraws every open terminal in the new palette, scrollback
     included.
5. **The window's `iced` theme follows,** since it is built from the roles.

### The board's sentences, word for word

**A theme color that falls back names the theme whose color stands.** For the eight color keys only,
the head becomes:

```
Configuration: { $setting } was not used, so the { $theme } theme's color stands.
```

`$theme` is `dark`, `light` or `high-contrast`. The reason sentence after it is the same as today.
Every other setting keeps *"so its default stands"*.
- **Do not copy the reason selector** to build this. One selector, two heads.
- The mechanism is yours.

**`base` refused:** the existing head, with a new reason:

```
[theme-base-unknown] It must be "dark", "light" or "high-contrast", in quotes; the default is "dark".
```

So the board says: *"Configuration: theme.base was not used, so its default stands. It must be
"dark", "light" or "high-contrast", in quotes; the default is "dark"."*

**Under high contrast, four new reasons.** The ratio is formatted as today:

```
[low-contrast-high-contrast] Its contrast with { $other } is …:1, below the 7:1 the high-contrast theme holds text to.
[low-contrast-focus-high-contrast] Its contrast with { $other } is …:1, below the 4.5:1 the high-contrast theme holds the focus border to.
[low-contrast-scrollbar-high-contrast] Its contrast with { $other } is …:1, below the 4.5:1 the high-contrast theme holds a scrollbar's handle to.
[low-contrast-dialog-border-high-contrast] The dialog's border (theme.accent) against the window as the scrim dims it (theme.background with theme.scrim over it) is …:1, below the 4.5:1 the high-contrast theme holds the dialog's edge to.
```

Dark and light keep today's four sentences.

### The docs line

If the docs test requires the configuration page to name `base`, add this line to the page's
`[theme]` example, **first in the section,** word for word:

```toml
base             = "dark"      # "dark", "light" or "high-contrast"; the colors below sit over it
```

The page's prose is mine, after the slice.

### Tests

**In `tekstide-core`:**
- the three names are parsed. Absent gives dark. Each of these is refused with the reason above and
  leaves dark in force: `"Light"`, `"system"`, `"solarized"` and `3`;
- **colors sit over the chosen theme:** under `base = "light"`, `foreground = "#FFFFFF"` is taken
  back to **light's** foreground, not dark's. The board names `light`;
- **a color you did not set is measured at the chosen theme's value:** under `base = "light"`,
  `surface_elevated = "#1A1A1A"` fails against light's foreground, which was not set;
- **the high-contrast minimums reach your colors:**
  - under `base = "high-contrast"`, `foreground = "#8A8A8A"` is taken back, with the high-contrast
    sentence. It measures about 6.08:1 on black;
  - under `base = "dark"` with `background = "#000000"`, the same `foreground` is kept;
- **the property test,** whatever comes out meets every rule, runs for each of the three themes at
  its own minimums.

**In `tekstide`:**
- the terminal draws in the chosen theme's palette, for each of the three;
- on `Ctrl+Alt+C`, changing `base` changes the palette open terminals draw with;
- the `iced` theme is built from the chosen theme's roles;
- the fallback head names the theme, and every other setting keeps *"its default stands"*;
- the five new sentences, each with its measured ratio, in
  `every_way_an_appearance_setting_falls_back_has_its_own_sentence`.

**Three ablations, with `ablate.sh`:**
1. the guard uses dark's minimums under high contrast: the `#8A8A8A` test goes red;
2. a color taken back falls back to dark's value whatever the base: the light `#FFFFFF` test goes
   red;
3. the terminal ignores the base: the terminal-palette test goes red.

### Captures

Use a nested niri, with a throwaway project, configuration and state, as before. For each of the
three themes, with nothing else set:
- the Project Board;
- the keyboard reference;
- a terminal running a script that prints:
  - a line of default text;
  - each of the sixteen named colors, as its own name;
  - a few colors on backgrounds.

And one more: `base = "high-contrast"` with `foreground = "#8A8A8A"`, the board, showing the one line.

## Evidence, for each slice

- the changed files;
- the tests, named;
- the ablations, each with its log, read for a compile error before the red is counted;
- `cargo fmt --check`, plus clippy and the tests of `tekstide` and `tekstide-core`, through the heat
  guard, with each run's duration and peak;
- CI at the full sha, every job run. A job cancelled for lack of a runner is re-run until it runs;
- slice B: the captures' paths;
- **for the changelog,** each change to `tekstide-core`'s public API.
