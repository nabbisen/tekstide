# Work order: RFC-083 T0, everything drawn takes its color from the theme

**Ordered 2026-12-22, by the reviewer.** T0's scope was settled in review 751 and is recorded in
`rfcs/accepted/083-themes-and-a-theme-switcher.md`, *Decided in review 751*, *Decided 2026-12-19:
D8, U9 and the cursor*, and *Decided 2026-12-22: T0's order*. Read those three sections and
`rfcs/handoffs/083-theme-inventory.md` first.

**Two slices, in this order, each its own review request:**
- **758, the terminal;**
- **759, the window around it.**

Slice B starts when 758 is accepted. The book and the changelog are mine, after each slice: give me
the facts, not the text.

## Slice A (758): the terminal

### What it does

1. **A terminal palette in `tekstide-core`,** beside `Palette`. It holds:
   - the terminal's background;
   - its default foreground;
   - the sixteen named colors.

   **Its dark values are T1's dark theme to come:**
   - the background is `Palette`'s default `background`, `[0.08, 0.08, 0.09]`;
   - the default foreground stays `[0.85]`;
   - the named colors are today's table, except Red, Magenta and Bright Black, which become readable
     under D8's rule (below).

   **No configuration key in T0.** A user's `[theme]` colors do not reach the terminal. T1 and T2 bring
   themes that set both together.
2. **The grid paints the terminal's background** over the rows of each pane. Only the grid's rows
   are painted; the session bar and the buttons stay on the window's background.
3. **Each cell's colors resolve through that palette.**

   | The cell's color | Drawn as |
   | --- | --- |
   | named 0–15, or indexed 0–15 | the palette's named color |
   | `Foreground`, `BrightForeground`, `DimForeground`, `Cursor` | the default foreground |
   | `Background` | the terminal's background |
   | a `Dim…` named color | its ordinary color (dim is type, F10, not T0) |
   | indexed 16–231 | xterm's 6×6×6 cube, levels `0, 95, 135, 175, 215, 255` |
   | indexed 232–255 | xterm's gray ramp, `8 + 10 × (n − 232)` |
   | `#RRGGBB` | as asked |

4. **Cell backgrounds are drawn.**
   - A cell whose background resolves to the terminal's background draws none of its own.
   - Any other draws it behind the cell, by the span highlight the cursor already uses.
5. **Reverse video swaps the two resolved colors.** With default colors, that is the background color
   on the default foreground.
6. **Hidden text is not drawn.** Each hidden cell draws a space, and keeps its background.
7. **The cursor takes the terminal's colors.**
   - The block is the default foreground, and the character under it is the terminal's background.
   - The hollow box is one pixel of the default foreground, over the cell's own background.
   - `view` no longer takes the window's background. Its declared exception in the text-color policy
     test goes. Keep the `own` exception only if it is still true, and say which.
8. **Bold, dim and underline stay undrawn** (F10, not T0).

### D8, as a rule the tests hold

- **Every named color is at least 4.5:1 against the terminal's background, and so is the default
  foreground.** Dark's one exemption is Black, which programs use as a background. A test lists the
  exemption by name, as V2 requires.
- **A named color made readable stays at least ΔE 15 (CIE76) from its bright twin:** Red from Bright
  Red, and Magenta from Bright Magenta. Bright Black, which has no darker twin, stays at least ΔE 15
  from White.
- **The values are yours to choose,** and the test holds them. The RFC shows one set that fits: Red
  about `[0.96, 0.15, 0.15]`, Magenta `[0.785, 0.275, 0.785]`, Bright Black `[0.495]`. Report the
  ratio and the ΔE of each.

### Tests, at the cheapest level (unit, on a bare `Term` where a cell is needed)

- every row of the resolution table, including one value from each end of the cube and the ramp
  (16, 21, 231, 232, 255);
- a default background draws no highlight; a named one does;
- reverse video, with default and with named colors;
- hidden text draws spaces and keeps its background, a double-width character included;
- the cursor's colors, filled and hollow, on a cell with a background of its own;
- the D8 rule: the ratios, the exemption list and the ΔE pairs.

**Ablate the D8 test, using `rfcs/handoffs/ablate.sh`.** Put Red back to `[0.80, 0, 0]`: it must go
red on the ratio. Then put a candidate Red close to Bright Red: it must go red on ΔE.

### Performance

More spans are drawn: a background splits a run. Run the terminal's existing throughput benchmarks
before and after, through the guard, and report both.

### One capture

Use a nested niri, a throwaway project and state, and the debug build of the commit. In a terminal,
run:

```sh
printf '\e[30;43m warn \e[0m \e[7m rev \e[0m [\e[8mhidden\e[0m] \e[38;5;208m 208 \e[0m \e[38;5;245m 245 \e[0m\n'; ls --color=always /
```

Capture it twice:
- with no `[theme]`;
- with the light `[theme]` that review 751 used.

The second shows the terminal readable on its own background in a light window. That closes U8 by
sight.

## Slice B (759): the window around it

### What it does

1. **The application sets its own `iced` theme** (`main.rs`, `.theme(`), built from Tekstide's
   palette.
   - No color in the window then depends on the system's light or dark setting, or on `ICED_THEME`.
   - Name, in the request, each field of `iced`'s palette and the role it takes.
2. **One style for every `scrollable`.** There are seven sites today (the inventory, §1.3).
   - **The rail is not drawn.** The handle sits on the surface the list is drawn on.
   - **The handle is a new role, `scrollbar_handle`,** the same color in every state: still,
     hovered and dragged. A hover carries no fact.
   - **The middle-click auto-scroll marker** takes its colors from existing roles. Name which.
   - **A scan test** requires the style at every production `scrollable(`.
3. **`scrollbar_handle` is a role like the other seven:**
   - in `ThemeRole::ALL`;
   - a `[theme]` key;
   - the default `[0.45, 0.45, 0.45]`.

   Computed by me: 3.85:1 on the default `background`, 3.48:1 on the default
   `surface_elevated`, and 4.76:1 on white, so a light `[theme]` that passes today still passes.
   Compute them again and report them.
4. **The guard gets three rules:**
   - `scrollbar_handle` against `background`, at 3:1;
   - `scrollbar_handle` against `surface_elevated`, at 3:1;
   - **`accent` against `background` as the scrim dims it, at 3:1.** That is the dialog's border,
     where it meets the dimmed window. A failing rule takes back its configured members, as the others
     do, and the board names the ratio it measured.
5. **`theme.rs:253`'s count** (*"all 53"*): correct it to the count `grep` gives, and check its claim
   (no call site produces `Status::Disabled`) at each site added since.

### Tests

- each guard rule, with a configuration that fails it and one that passes; and with the board's
  message;
- the scan for the scrollable style;
- the application theme's palette, from Tekstide's roles;
- the docs test already requires the configuration page to name every role. **Add the one example
  line that review 758's response gives, word for word, in your commit.** The page's prose is mine,
  after the slice.

**Ablate each new guard rule** with `ablate.sh`.

### One capture

Use a nested niri, with throwaway state. Capture a dialog long enough to scroll, and the Project
Board with enough projects to scroll. Take each twice:
- once with the system set to light, or `ICED_THEME=Light`, to show it no longer matters;
- once with the light `[theme]`.

## Evidence, for each slice

- the changed files;
- the tests, named;
- `cargo fmt --check`, plus clippy and the tests of `tekstide` and `tekstide-core`, through the heat
  guard, with each run's duration and peak;
- CI at the full sha;
- the capture's path.
