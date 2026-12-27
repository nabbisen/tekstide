# RFC-083: Themes, And A Theme Switcher

Status: **Accepted 2026-12-19 by the owner, with every recommendation** (D1 three themes; D2 (a),
the picker writes the configuration file; D3; D4 decided with the release). Proposed the same day by
the reviewer, after the owner accepted a theme switcher: *"Accepted. Verify each of them matches my
fundamental philosophy."* Checked again on acceptance: see *Verified on acceptance*, whose
corrections are part of what was accepted. Number taken from the tree's own maximum plus one.
Nothing here is implemented; T0's inventory may start.

## Summary

Tekstide ships **three built-in themes**: today's dark, a light, and a high-contrast. The theme is
chosen in the configuration file or in a picker in the window, and can follow the system's light or
dark setting where the system tells it.

**Every theme Tekstide offers can be read.** Before any of that, everything Tekstide draws takes
its colour from the theme. Two things do not today:
- **The scrollbar.** It takes `iced`'s default colours, which the contrast guard cannot see (open
  list, D4).
- **The terminal's text.** This was found while writing this RFC, by reading the code. It has not
  been run.

**Today's default does not change.** A user who chooses nothing sees nothing new.

## What exists, verified 2026-12-19

- **One palette of seven roles** (`tekstide-core/src/config/appearance.rs`, `Palette`):
  `background`, `foreground`, `surface_elevated`, `accent`, `border_default`, `border_focused`,
  `scrim`.
  - `[theme]` in the configuration file overrides any of them, and `Ctrl+Alt+C` applies the change.
  - The overrides are laid over **the one shipped palette** (`Palette::with_overrides` starts from
    `Self::default()`).
- **The contrast guard.**
  - `foreground` must reach 4.5:1 against `background` and against `surface_elevated`.
  - `border_focused` must reach 3:1 against both.
  - A colour that fails is not used, the default stands, and the board names the ratio it measured.
- **The configuration page promises:** *"You cannot configure the window into something you cannot
  read or navigate."*
- **The terminal does not keep that promise.**
  - The grid draws on the window's background and has none of its own. Only the session bar sets
    one (`surface/terminal/session_bar.rs`).
  - Its text colours are fixed, tuned for a dark background (`surface/terminal/grid_colors.rs`,
    `resolve_color`). The default foreground is grey `0.85`, about `#D9D9D9`. Yellow is
    `[0.8, 0.8, 0.0]`, and bright white is white.
  - With a light `[theme]`, as the page invites, ordinary terminal text would be `#D9D9D9` on white:
    **about 1.4:1, against the 4.5:1 the page promises.**
  - **Found by reading, not run.** It is item U8 in `rfcs/handoffs/open-items-for-the-owner.md`.
- **Tekstide never writes its configuration file.** It reads it at start and on `Ctrl+Alt+C`. That
  matters for the picker (T3).

## The parts, each checked against the owner's philosophy

The philosophy: **finally clean, safe and secure, robust and sophisticated; users are not confused
and do not misunderstand.**

### T0: everything drawn takes its colour from the theme (first, and a prerequisite)

- **The terminal gets roles of its own:**
  - `terminal_foreground`;
  - `terminal_background`, which the grid now paints;
  - the sixteen named colours a program can choose.

  Each theme defines them.
- **The scrollbar gets roles:** its track and its handle. The handle is held to 3:1 against the
  track and the surface, as `border_focused` is, because it is the one sign that a dialog has more
  text.
- **An inventory first.** The dev team lists every `iced` widget whose style Tekstide does not set,
  and every place a colour carries meaning. Each gets a role, or a reason in the inventory why it
  needs none.
- **The guard measures the new roles:**
  - the terminal's default foreground at 4.5:1 against its background;
  - each named colour at 4.5:1 too, except the one that is the background's own (black on a dark
    theme, white on a light one), which programs use as a background.

  On a light theme this makes yellow an olive. That is the price of yellow text that can be read.
- **Check.**
  - *Clean:* one palette, one guard, no colour outside it.
  - *Safe:* no theme, built-in or the user's, can make text unreadable.
  - *Not misunderstood:* the page's promise becomes true. **U8 is fixed by this part,** in either
    order of the release.

### T1: three built-in themes

- **Dark** is today's palette, unchanged.
- **Light.**
- **High contrast,** held to **7:1** for text (WCAG AAA) and 4.5:1 for the focus border and the
  scrollbar's handle. *"High contrast"* is a promise, so the name is earned by a number. A test
  checks every pair of every built-in theme against its thresholds.
- **Check.**
  - *Robust:* a test, not a review, keeps each theme readable.
  - *Not misunderstood:* the high-contrast theme's name says what it measures.

### T2: choosing in the configuration file

- `[theme] base = "dark" | "light" | "high-contrast"`, and later `"system"` (T4).
- The seven colour keys still override, **laid over the chosen base,** not over dark. The guard
  measures a colour you did not set at **the chosen base's** value.
- An unknown name is refused: the default stands, and the board names the word and the choices, as
  for any refused key today.
- **Check.**
  - *Clean:* one more key in the section that already holds the colours.
  - *Not misunderstood:* the page says, in one sentence, that your colours sit over the base you
    chose.

### T3: the picker in the window

- **It is a modal,** with the modal keyboard rules.
- **Moving the selection shows that theme at once.** `Esc` returns to the theme in force exactly.
  `Enter` keeps the selection.
- **Where the choice is kept is the owner's decision (D2 below).**
  - **(a)** The picker writes `base` into the configuration file. It changes that one key and
    leaves the rest of the file as it was, comments included. It writes through a symbolic link to
    its target. It refuses, saying why, if the file does not parse or has changed since it was
    read. **The file stays the one place where the theme is set.**
  - **(b)** The choice is kept in Tekstide's own state, and the file holds only the colours. That
    is simpler to make robust. But the theme is then set in two places, and the file alone no
    longer reproduces it on another machine.
- **Check.**
  - *Safe:* `Esc` always returns exactly.
  - *Robust:* (a) is the harder to build, and its refusals are named and tested.
  - *Not misunderstood:* under (a), one source of truth. Under (b), the picker must say that the
    file's colours still apply over its choice.

### T4: following the system's light or dark setting

- `base = "system"`: dark or light, as the system says. **It is never chosen silently.**
- **Where the system does not say,** the board says *"Following the system's setting is not
  available here; Dark is in force."*
- **It needs a spike first.**
  - Does `iced` give the setting: the freedesktop portal's `color-scheme` on Linux, the appearance
    on macOS?
  - If a dependency is needed, it goes through the licence gate and the advisory check like any
    other.
- **A change while Tekstide runs** follows within the same frame budget as `Ctrl+Alt+C`, or the
  spike says it cannot.
- **Check.**
  - *Robust:* a platform that cannot tell is named, not guessed.
  - *Safe:* no new dependency without the gate.

### T5: theme files (the first data extension, RFC-082)

- A theme is a TOML file of role colours, in the user's configuration directory, **never in a
  project's folder.** It is offered in the picker by its name.
- **It passes the same guard as a built-in theme.**
  - A colour that fails is replaced by the base's, and named.
  - A file that cannot be read is listed with the reason, and is not offered as if it worked.
- **Check.**
  - *Safe:* data only, from the user's own directory.
  - *Not misunderstood:* a theme that was partly refused says so, by name.

### T6: meaning is never carried by colour alone

- **No theme can hide a trust state, a warning, or a pending approval.** Each is said in words, and
  colour only repeats it.
- **T0's inventory checks this.** A place where colour alone carries meaning is changed to words
  before T1 ships.
- This keeps Appendix A's rule for themes (§8.5: a theme must not *"hide trust state, warning
  colors, or approval prompts"*) as a property of Tekstide, not a promise of each theme's author.

## Order

1. **T0,** with the inventory. It fixes U8 and D4.
2. **T1 and T2.**
3. **T3,** after D2.
4. **T4,** after its spike.
5. **T5,** with RFC-082's data-extension kind.

## For the owner

| | Decision | Recommended |
|---|---|---|
| D1 | Three built-in themes: dark (today's), light, and high-contrast at 7:1; today's default unchanged. | Yes |
| D2 | Where the picker keeps the choice: (a) it writes `base` into the configuration file, preserving everything else, or (b) in Tekstide's own state. | (a), because the file stays the one place the theme is set |
| D3 | The terminal's sixteen named colours are held to 4.5:1, except the background's own. | Yes |
| D4 | U8 (terminal text on a light theme) is fixed by T0. If it should be fixed before the release under preparation, T0's terminal part moves into it. | Decide with the release (open list, D1) |

## Verified on acceptance, 2026-12-19

Each decision was re-read against the code it depends on. **Four corrections, none reversing a
decision.**

**V1. D2 (a), the picker writes the file: the conditions that make it safe and robust.**
- **One key, `base`,** edited with `toml_edit`, which leaves every other line and comment as it was.
  `toml_edit` is already in `Cargo.lock` through `toml`, but a direct dependency still goes through
  the licence gate and the advisory check.
- **No file yet:** the picker creates one holding only that section, and says where.
- **Refused, with the reason and the line to add by hand,** when the file:
  - does not parse;
  - changed since it was read;
  - cannot be written. A dotfile manager can make it a link into a read-only store.

  The theme then returns to the file's. **It is never kept in memory alone**: that would be a
  second, unsaved source of truth, lost at the next start without a word.
- **Written whole or not at all:** written beside its target, and renamed over it with the target's
  permissions. Through a symbolic link, the target is written, not the link replaced.
- **The picker names the file it wrote.**

**V2. D3, the terminal's named colours: which colours are exempt.**
- *Proposed:* "the one that is the background's own".
- *Found:* that is one colour on a dark theme (Black), and two on a light one (White and Bright
  White).
- *Now:* **each theme's exemptions are named, and its test lists them,** never decided by a rule
  that reads differently per theme.

**V3. Cell backgrounds and reverse video are not drawn today.** Found by reading, not run.
- The grid draws each cell's text colour only (`grid_colors.rs`, `styled_rows`). It ignores the
  cell's background and the reverse-video flag.
- So text a program meant to sit on a coloured background sits on the theme's. Black text on a
  yellow highlight, for example, becomes black on dark.
- **T0's inventory covers it,** and decides whether T0 draws backgrounds. It is item F8 in the open
  list.

**V4. The picker's key.** It is a rebindable action. The configuration page lists it with its
default chord; the docs test already requires that of every rebindable action.

**Unchanged on re-reading:**
- D1. Dark stays the default, and the high-contrast theme's name is earned at 7:1.
- T4: never chosen silently.
- T5: data only, from the user's own directory.
- T6: meaning in words.
- D4 waits for the release decision.

## Decided 2026-12-19: D4, option B

**The owner chose B:** the words are corrected in the release under preparation, and the code is
fixed by T0 afterwards. The alternatives were:
- A: nothing until T0;
- C: T0's terminal part before the release, delaying its two security fixes;
- D: a stopgap patch.

**Corrected by the reviewer, the same day:**
- *Configuration* now opens the guard's paragraph with what it covers, the window's own text and the
  focus border. A new paragraph, *What your colors do not reach*, names the terminal's text and the
  scrollbars, and advises a dark `background` for the terminal.
- *What works today* and the README say the same in a clause.
- The `CHANGELOG` has *Corrected — the terminal's text does not follow your theme colors*. The
  promise first shipped in `0.25.0` (`281e8a99`, checked with `git tag --contains`).
- **When T0 ships, those sentences are rewritten to say what T0 does,** in the same change.

**The owner's spelling, 2026-12-19:** "color", not "colour". The book, the README and the roadmap
were converted. The product's own messages are in `rfcs/handoffs/color-spelling-work-order.md`.
This RFC keeps its spelling as the record.

## Decided in review 751 (T0's inventory), 2026-12-19

The inventory is `rfcs/handoffs/083-theme-inventory.md` (`a86c6a28`). The reviewer verified its
heaviest claims:
- the ratios, computed again;
- `iced`'s theme default (`iced_core-0.14.0/src/theme.rs`: `ICED_THEME`, otherwise the system's
  mode, where light and no answer both give `Light`);
- the captures: U8 and F8 seen, and no terminal cursor.

**T0's scope, settled by the reviewer:**
- **T0 draws what a theme cannot make readable without:**
  - cell backgrounds;
  - reverse video;
  - hidden text, drawn hidden;
  - the 256-color indexes. Indexes 16–255 get the standard xterm values, the 6×6×6 cube and the gray
    ramp; today they fall back to the default foreground.
- **What is measured:**
  - the theme's own terminal colors, against the terminal's background: the default foreground and
    the sixteen named colors;
  - not a color a program names exactly (an index above 15, or `#RRGGBB`). That is the program's
    choice, drawn as asked.
- **Outside T0:**
  - bold, dim and underline, which are type, not color;
  - the terminal's cursor.

  Both are open-list defects (F9, F10), not theme work.
- **The scrollbars, and `iced`'s base theme.** T0 sets the application's theme, or styles every
  `scrollable`, so that no color in the window depends on the system's setting or on `ICED_THEME`.
  The scrollbar roles are measured as T0 says.
- **`accent` is measured.** The dialog's border is held to 3:1 against the window as the scrim dims
  it, because it is the boundary that marks a dialog. The page's *"`accent` … is decoration"* is
  rewritten in the same change. Today's `accent` passes easily.
- **Focus is two cues, the border's color and its width, so it is not color alone (T6 holds).**
  - The focused border is not held to 3:1 against the unfocused one: today's pair is 1.66:1, and the
    width carries the difference. That is WCAG's AAA level, and it is not adopted here.
  - **The finding behind it is real, and it is a different one:** the explorer's `>` (U10, below).
- **The terminal's default foreground stays `[0.85]` in dark,** so dark's terminal looks as it does
  today. It is measured like any other color.
- **The stale count in `theme.rs:253`** (*"all 53"*, now 55) is corrected in T0's change, with the
  claim it supports (no call site produces `Status::Disabled`) checked again at each new site.

**For the owner (open list D8):**
- Today's dark default draws Red, Magenta and Bright Black under 4.5:1 on its own background (3.11,
  3.47, 3.19). T1 (*dark unchanged*) and D3 (*every named color at 4.5:1*) cannot both hold.
- **Recommended: the three become readable.**
  - Each keeps its hue and becomes slightly lighter. Red, for example, goes from `[0.80, 0, 0]` to
    about `[0.89, 0.27, 0.27]`, at 4.5:1.
  - T1's *unchanged* was written about the seven roles of the chrome, which do not change.
- **The alternative,** to name them as dark's exemptions, keeps compiler error text in red at 3.11:1
  on the default theme.

## Decided 2026-12-19: D8, U9 and the cursor, each verified against the owner's philosophy

The owner accepted the three recommendations of review 751's turn. Each was checked again before it
was written down.

**D8: dark's three dim terminal colors become readable, and each stays distinct from its bright
twin.**
- *Found on checking:* the proposed Red, about `[0.89, 0.27, 0.27]`, reaches 4.5:1 but comes within
  ΔE 9.6 (CIE76) of Bright Red `[1.0, 0.3, 0.3]`. Today they are 23.7 apart. A program uses the two
  as different signals; making one readable must not make the two one color.
- *Now, a rule:* **a named color made readable stays at least ΔE 15 from its bright twin.**
  - Bright Black, which has no darker twin here, stays at least ΔE 15 from White.
  - **The test checks the rule.** The values are T0's to set, and the test holds them.
- *Shown possible:* Red about `[0.96, 0.15, 0.15]` gives 4.52:1, and ΔE 16.0 from an unchanged Bright
  Red. Magenta at `[0.785, 0.275, 0.785]` is 18.9 from its twin, and Bright Black at `[0.495]` is
  33.7 from White.
- *Check:* readable, and the meaning a program gives by its choice of color is kept. Nothing in the
  chrome changes.

**U9: the words now, in the release under preparation.**
- *What works today*, *Terminals*, now lists what the terminal does not draw: no cursor, no
  backgrounds or reverse video, no bold, dim or underline, hidden text shown, and only the first 16
  numbered colors.
- **Each item was read in the code by the reviewer before it was written:**
  - `resolve_color`: `Indexed(_)` above 15 gives `DEFAULT_FOREGROUND`, and `Spec` is drawn as asked;
  - no reading of `cell.flags`, `cell.bg` or the cursor in the terminal's files;
  - the captures of review 751.
- *Check:* nothing published is untrue, and nothing is promised by date. When a fix ships, its item
  is rewritten in the same change.

**F9: the cursor, right after the release, before the rest of T0.**
- *Found on checking:* the output filter (RFC-009's conservative subset) blocks `set_mode` and
  `set_cursor_style` (`filter.rs`). No program can hide the cursor or change its shape here, so the
  first cursor is a block, always shown, and the book says so.
- **Its color does not wait for T0's roles:**
  - it is the color the terminal's text is drawn in today;
  - the character under it is drawn in the window's background;
  - so the cursor is never less readable than the text beside it.

  T0 then moves both to roles. No configuration key is added ahead of T0, so no key exists only to
  be replaced.
- **No blinking.** A blink is motion that cannot be turned off, and it says nothing a steady block
  does not.
- **Which pane has the keyboard:** the cursor is a filled block only in the terminal that has the
  keyboard, and a hollow box in one that does not. It is a second cue for focus, beside the border
  (U10).
- The order is `rfcs/handoffs/terminal-cursor-work-order.md`. It starts when the release is cut.

## Decided 2026-12-22: T0's order

The reviewer's work order is `rfcs/handoffs/rfc-083-t0-work-order.md`. It has two slices: the
terminal (review 758), then the window around it (759). Four choices in it refine this RFC, and
each is checked against the owner's philosophy.

- **The terminal's colors have no configuration key in T0.**
  - The terminal paints its own background, in the dark theme's colors, whatever the window's
    `background` is. So a light `[theme]` leaves the terminal readable: **U8 is fixed without a
    key,** and themes (T1, T2) set the two together later.
  - *Safe:* no setting can make terminal text unreadable.
  - *Not misunderstood:* the page says the terminal keeps its own colors.
- **The scrollbar gets one role, not two.** `scrollbar_handle` is a `[theme]` key, measured at 3:1
  against `background` and `surface_elevated`. The rail is not drawn, so the handle sits on the
  surface it is measured against.
  - A track role would be a second color that a light window could show as a dark band, with nothing
    measured.
  - *Clean:* one role and two rules.
  - The default, `[0.45]` grey, passes on today's dark surfaces and on white, so a light `[theme]`
    that passes today still passes.
- **The handle is one color in every state.** A hover carries no fact.
- **Bold, dim and underline stay outside T0, and dim colors draw as their ordinary colors.** Dim is
  type (F10). Until it is drawn, a dim color drawn darker would be a second, unmeasured color.

## Decided 2026-12-22: what the dialog-border rule takes back (review 759)

**`accent` first. Then `scrim`, only if the rule still fails with the default `accent`. Never
`background`.**
- *Found:* taking back every member of the rule, `background` included, turned one dark `accent`
  into a lost light theme, with five fallback lines.
- *Terminates:* with `accent` and `scrim` both at their defaults, the rule holds on any
  `background`; the worst case is white, at 3.62:1. A test measures all 256 grays.
- *Judged last:* while any other rule fails, this one waits. Taking back a `background` for a text
  rule can fix it by itself.
- *Check:*
  - *not misunderstood:* the board names the one setting at fault;
  - *safe:* a dialog's edge is always visible.

## Decided 2026-12-23: T1 and T2's order

The reviewer's work order is `rfcs/handoffs/rfc-083-t1-t2-work-order.md`. It has two slices: the
three themes as values (review 760), then `[theme] base` (761). **Seven choices in it refine this
RFC,** each checked against the owner's philosophy.

- **The light and high-contrast values are given, and each was measured before it was ordered.**
  - Light's lowest terminal color is 4.58:1.
  - High contrast's lowest is 7.37:1.
  - No twin pair is closer than ΔE 18.0 in either.
- **D8's twin rule applies to every pair in every theme,** not only to the colors made readable.
  - Dark's White becomes `[0.82]`, where it was `[0.85]`: ΔE 16.1 from Bright White, where it was
    13.4. That is the one change to dark, and it cannot be seen.
  - *Clean:* one rule, no exception.
- **Every theme keeps the dialog border's termination property.** So every theme's `scrim` is
  today's, and its `accent` is light enough to show on any dimmed window. Light keeps dark's
  `accent`. A light theme with a lighter scrim would need an `accent` that fails on a dark
  `background`. With nothing left to take back, the guard could not end on a palette that meets
  its rules.
- **Under `base = "high-contrast"`, the guard holds your own colors to 7:1 and 4.5:1.** The name
  means what it measures, whatever you add to it.
- **The terminal follows `base`, and only `base`.** The color keys never reach it.
  - So `base = "dark"` with a white `background` keeps today's dark terminal.
- **A refused `base` is not echoed.** This corrects T2's *"names the word"*: the board never echoes
  a configured string. It names the three choices instead. `"system"` is refused until T4.
- **A theme color that falls back names the theme whose color stands:** *"…so the light theme's
  color stands."* *"Its default"* would read as dark's under another base.
  - *Not misunderstood.*

## Decided 2026-12-23: T1 and T2 accepted (reviews 760 and 761)

**`[theme] base` ships the three themes.** Next in this RFC's order is T3, the picker. D2 decides it,
and the owner chose (a): the picker writes the file.

**Found in the captures, and stated in the book:** under light, White and Bright White text cannot
be seen, and pairs a program makes for dark terminals can be dark on dark.
- Both follow from V2's exemptions, and from T0's rule that a program's own choices are not measured.
- The book points to the dark and high-contrast themes.
- A draw-time minimum contrast is a possible remedy, and is not decided. It is F11 on the open list.

## Decided 2026-12-23: T3's order

The reviewer's work order is `rfcs/handoffs/rfc-083-t3-work-order.md`. It has two slices: writing
`base`, in `tekstide-core` (review 762), then the picker (763). **Six choices in it refine V1,**
each checked against the owner's philosophy.

- **V1's "through a symbolic link, the target is written" is moot.**
  - *Found:* Tekstide refuses to read a `config.toml` that is a symbolic link at all
    (`validate_existing_config_paths`), so such a file was never the source of truth.
  - *Now:* the picker refuses with the same rule and the line to add by hand. It never writes
    through a link.
  - *Safe:* the writer and the reader accept exactly the same file.
- **Every write is checked before it is made.** The edited text is parsed again, and must differ
  from the old in `[theme] base` alone.
  - *Robust:* the picker cannot change anything else, whatever `toml_edit` does with an unusual
    file.
- **"Changed since it was read" means:** the file differs from the bytes the settings in force came
  from.
  - A file that was invalid at startup never matches, so the picker sends the user to
    `Ctrl+Alt+C` first.
  - *Not misunderstood:* the picker never writes over an edit the window has not seen.
- **`Enter` writes, then reloads through the `Ctrl+Alt+C` path.**
  - *Clean:* one path from the file to the window. What is shown is what the file says.
- **The picker says what `Enter` will do, and names the file, before and after.** It names any of
  your colors that the shown theme would not use.
- **The chord is `Ctrl+Alt+E`.** `L` locks the screen on common Linux desktops.

**Known, and accepted:** there is no lock between two Tekstide processes. A second process's picker
refuses with `changed-since-read` once the first has written. Its window keeps its theme until
`Ctrl+Alt+C`.

## Decided 2026-12-23: the picker does not ask again (review 763)

**After the picker writes, security-sensitive changes already waiting in the file stay as they
were: held back, and not asked about.** This corrects T3's order, which said they are asked about
again, as on `Ctrl+Alt+C`.
- *Found:* the dialog says *"Your configuration file changed 1 security-relevant setting…"*. Right
  after the picker changed that file, a user reads it as the theme weakening a security setting.
- *Why it is safe:* the picker writes only over the bytes the settings in force came from, and
  changes only `base`. So any held-back change was held back by the reload those bytes came from,
  and was already answered there. Nothing is weakened. `Ctrl+Alt+C` still asks.
- *Not misunderstood:* the picker never raises a question about something it did not do.

## Decided 2026-12-24: T4's spike

The reviewer's order is `rfcs/handoffs/rfc-083-t4-spike-work-order.md` (review 764). **Read before
ordering it:**
- **T4 needs no new dependency.** `iced` 0.14's `system::theme()` and `system::theme_changes()` are
  fed by a default feature that is already in the build: `mundy` reads the desktop portal on Linux,
  and `winit` reports the appearance on macOS.
- RFC-083's *"if a dependency is needed, it goes through the licence gate"* does not arise.

**What the spike measures:**
- what each portal state gives;
- how long startup waits;
- whether a slow portal makes the window start in one theme and switch a moment later;
- how fast a change while running arrives.

**It does so on a private session bus with a fake portal.** The owner's desktop is read, never
changed.

## Decided 2026-12-24: T4's spike accepted (review 764)

The findings are in `rfcs/handoffs/083-t4-spike.md`. **Three decisions on them,** each checked
against the owner's philosophy.

- **The sentence for a system that has not said** replaces T4's *"not available here"*, which is
  untrue for a portal that has not answered yet or answers *"no preference"*: *"theme.base is
  "system", and the system has not said whether it prefers light or dark, so the dark theme is in
  force."*
  - *Not misunderstood:* true in all four cases `iced` cannot tell apart.
- **Startup is in the fallback until the system answers,** about 55 ms after the first view, then
  switches once.
  - A neutral first frame was declined: it still has a color, so it changes the flash and does not
    remove it.
  - T4 records the frames actually presented. If a dark frame is seen, the remedy is to remember
    the last mode the system gave.
- **macOS says it cannot follow the system's setting until a job has measured it.**
  - By reading, `iced` forces the window's appearance from the program's theme, and `winit` then
    ignores the system's change.
  - The probe and its advisory job are kept as scaffolding, because a release of `iced` or `winit`
    can change the answer.

## Decided 2026-12-24: T4's order

The reviewer's work order is `rfcs/handoffs/rfc-083-t4-work-order.md`. It has two slices:
`base = "system"` (review 765), and the macOS measurement (766). **Four choices in it refine T4,**
each checked against the owner's philosophy.

- **`"system"` is not a fourth theme. It resolves to dark or light,** and that theme is what your
  colors sit over, what the guard measures at, and what the fallback lines name.
  - High contrast is chosen by name only.
  - *Not misunderstood:* every line names a theme that exists.
- **A system change while the picker is open is held until it closes.** Otherwise `Escape` would
  restore a theme no longer in force.
  - *Safe:* `Escape` still returns exactly.
- **The picker gets a fourth row,** which says what the system resolves to now.
- **The two board lines for `"system"` are status, not a refused setting.**

## Decided 2026-12-24: the remembered mode (review 765)

**Review 765's trace found the dark frame.** With a light system, the first frame committed is
dark, and Wayland paces the light one behind that commit's frame callback. So a light-system user
sees one dark frame at every start.

**The remedy decided on 2026-12-24 is ordered as T4's slice C (767).**
- A `system-theme.json` beside `interface-scale.json`, with its rules: bounded, versioned, and dark
  on any problem, silently.
- Read and written only under `base = "system"`, and written only when the resolved theme changes.
- *Clean:* one word of state, by the same rules as the one file of its kind.
- *Not misunderstood:* the first frame is the theme the window will show.

## Decided 2026-12-26: macOS, after the measurement (review 766)

**Measured on `macos-latest`, and confirmed by `iced_winit` 0.14.1's source:**
- At startup, the system's setting is read correctly, before `iced` pins the window to the
  program's theme mode.
- After that, no change arrives while the window is pinned. `iced::Theme` always has a mode, so it
  is always pinned.

**Two slices, in the T4 order:**
- **768: macOS follows the setting at startup.** A status line says a change takes effect at the
  next start. The *unavailable* state goes.
  - *Not misunderstood:* the line says exactly what happens.
- **769: macOS follows a change while running,** ordered by the owner on 2026-12-26.
  - **Tekstide's own theme type,** whose mode is `None` under `"system"`, so the window is not
    pinned.
  - **Measured first by the probe;** no refactor if it fails.
  - *Clean:* it also makes T0's principle (no `iced` default color reachable) hold by type.
- **The probe's job runs when a dependency changes,** not on every push. It is scaffolding for
  `iced`'s and `winit`'s releases.

## Decided 2026-12-27: T4 complete (reviews 765 to 769)

**`base = "system"` follows the system's light or dark setting on Linux and macOS,** at once while
Tekstide runs, without writing the file.
- The first frame is the remembered theme.
- *Not said* is dark, with a line.
- High contrast is chosen by name only.

**Tekstide's own theme type** (`AppTheme`) replaced `iced::Theme`, so no `iced` default color is
reachable, by type.

**On macOS the window is never pinned to a theme's mode.** Measured in review 769, round 2:
- a pinned window ignores a system change to its own mode;
- after the unpin, no event corrects `iced`'s cache.

So the title bar follows the system on macOS, whatever the theme. It carries no fact; a false *now*
in the picker would.

**Verification scaffolding kept:** the probe (`examples/t4_probe.rs`) and its workflow. It runs
again when `Cargo.lock` changes, because the result belongs to `iced`'s and `winit`'s releases.
