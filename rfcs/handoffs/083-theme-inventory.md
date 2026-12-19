# RFC-083 T0: the inventory

**Written 2026-12-19, for `rfcs/handoffs/rfc-083-work-order.md`.** Reading and listing only: no product
code was changed for it. Read at commit `b66c86d0`; the tree under `crates/tekstide/src` is
the only place a window is drawn (`tekstide-core` draws nothing and has no `iced` dependency).

**How to read the counts.** Every count below was made by `grep` at the time of writing, over the
production files only (the 28 `.rs` files under `crates/tekstide/src` that are not tests; the list
is `git ls-files crates/tekstide/src` minus `tests.rs` and `tests/`), with comment lines left out.
The commands are quoted so that anyone can repeat them.

## 1. Every color Tekstide draws, and where it comes from

### 1.1 From a theme role

`crate::theme::Theme` has seven color roles: `background`, `foreground`, `accent`, `border_default`,
`border_focused`, `surface_elevated`, `scrim` (`theme.rs:50-56`).

**Container styles: 13** (`grep -n 'container::Style {'`, minus the two signatures that merely
name the type). Each is a `|_base_theme: &iced::Theme|` closure that ignores `iced`'s theme and
draws from Tekstide's.

| Place | What it paints | Roles |
|---|---|---|
| `shell.rs:9454` `modal_scrim_style` | the dimming layer behind every modal | `scrim` |
| `shell.rs:9951` `chrome_style` (callers `9985` top bar, `10513` status bar) | the two bars | fill `surface_elevated`, text `foreground`, border `border_default` |
| `shell.rs:10183` `tab_container_style` | one project tab (and the Projects tab) | fill `surface_elevated` if active, else `background`; text `foreground`; border `border_focused` / `border_default` by focus |
| `shell.rs:11323` | the whole content area | fill `background`, text `foreground` |
| `shell.rs:11358` `zone_style` (callers `11456` the explorer sidebar, `11508` the main area) | a zone | fill `background`, text `foreground`, border `border_focused` / `border_default` by focus |
| `shell.rs:12099` the modal box, built once in `modal_dialog_box*` | every dialog | fill `surface_elevated`, text `foreground`, border `accent` |
| `shell.rs:14731` | one approval-history entry | fill `surface_elevated`, text `foreground`, border `border_default` |
| `shell.rs:15533` | the diff preview box | fill `surface_elevated`, text `foreground`, border `border_default` |
| `surface/board.rs:277` | the board's path field | fill `surface_elevated`, text `foreground`, border `border_focused` |
| `surface/board.rs:495` `badges` | a fact pill | fill `background`, text `foreground`, border `border_focused` (the emphasised last pill) or `border_default` |
| `surface/board.rs:590` | a project card | fill `surface_elevated`, text `foreground`, border `border_focused` if highlighted, else `border_default` |
| `surface/editor.rs:508` `caret_element` | the editor's caret | fill `accent` |
| `surface/terminal/session_bar.rs:86` `entry_style` | one session-bar entry | fill `background`, text `foreground`, border `border_default` |

**Button styles: 2 constructions** (`grep -n 'button::Style {'`), reached by **55 call sites** of
`crate::theme::button(` (`shell.rs` 46, `shell/run_report.rs` 3, `surface/editor.rs` 3,
`surface/board.rs` 2, `surface/explorer.rs` 1).
- `theme.rs:281` `button_style`: fill `surface_elevated`, text `foreground`, border `border_default`,
  or `border_focused` and wider while the pointer is over it or it is pressed.
- `shell.rs:10213` `tab_inner_button_style` (3 call sites inside the tab strip): no fill, text
  `foreground`, border transparent.

**Text: always `foreground`.** No `.color(` or `.style(` is set on any text widget (the one
exception is the terminal grid, §1.2). Text takes its color from the nearest container's
`text_color`, and every container above sets it to `foreground`
(`grep -n 'text_color'` finds 13 lines: 11 in container styles, which is all of them but the scrim and the caret, which hold no text, and 2 in button styles; every one is `foreground`).
The window is built as `column![top_bar, content, status_bar]` (`shell.rs:9476`), and each of the
three bands is one of those containers, so no text has an ancestor without one. **Found by reading;
not measured.**

**Text widgets.** Ordinary text is `crate::theme::text(`, which wraps `iced::widget::text(`
(the only call of `widget::text(` in the crate, `theme.rs:231`): it sets the font and no color.

### 1.2 A color fixed in code

| Place | Value | Notes |
|---|---|---|
| `surface/terminal/grid_colors.rs:105-120` `named_fallback` | the 16 named colors: Black `[0,0,0]`, Red `[.80,0,0]`, Green `[0,.75,0]`, Yellow `[.80,.80,0]`, Blue `[.30,.55,1]`, Magenta `[.75,0,.75]`, Cyan `[0,.75,.75]`, White `[.85,.85,.85]`, BrightBlack `[.4,.4,.4]`, BrightRed `[1,.3,.3]`, BrightGreen `[.3,1,.3]`, BrightYellow `[1,1,.3]`, BrightBlue `[.5,.7,1]`, BrightMagenta `[1,.4,1]`, BrightCyan `[.4,1,1]`, BrightWhite `[1,1,1]` | the terminal's text |
| `grid_colors.rs:121,142` and the `_` arms | `DEFAULT_FOREGROUND` `[.85,.85,.85]` (`#D9D9D9`) | default text, and the fallback for any index 16-255 and any other named color |
| `grid_colors.rs:127-131` | the program's own `#RRGGBB` | a truecolor request is drawn as asked |
| `shell.rs:10217` | `Color::TRANSPARENT` | the tab strip's buttons draw no box |

`grep -n 'Color::TRANSPARENT'` finds 2 lines; the second is a comment in `theme.rs:15`.
`grep -n 'from_rgb'` finds 1 production line (`grid_colors.rs:79`), where the grid turns the array
into a span color. The scan test `no_raw_color_construction_anywhere_in_the_crate`
(`shell/tests.rs:1116`) exempts exactly `theme.rs`, `grid_colors.rs` and `enforcement.rs`
(`is_scan_exempt`, `shell/tests.rs:1045`).

### 1.3 `iced`'s default style, because Tekstide sets none

**Widgets Tekstide uses that it does not style: `scrollable`, 7 sites, 0 with a `.style(`**
(`grep` for `scrollable(` in production, excluding the `fn scrollable` in the page-scroll operation
at `shell.rs:11977`):

| Site | What it scrolls |
|---|---|
| `shell.rs:12071` | the body of every modal (`modal_dialog_box_with_header`) |
| `shell.rs:14681` | the approval history |
| `shell.rs:15081` | the change review's file list |
| `shell.rs:15085` | the change review's content |
| `shell.rs:16475` | the run report rows |
| `shell.rs:16872` | the run report's text |
| `surface/board.rs:139` | the Project Board |

What `iced` 0.14's `scrollable::default` draws (`iced_widget-0.14.2/src/scrollable.rs:2345-2440`),
from `iced::Theme`'s extended palette:
- the rail: `background.weak`; the thumb: `background.strongest`, 10 px wide, rounded;
- the thumb while the pointer is on it: `primary.strong`; while dragged: `primary.base`;
- the middle-click auto-scroll marker: `background.base` at 90%, a 1 px ring in `background.base.text`
  at 80%, a black shadow at 70%, an icon in `background.base.text` at 80%.

**Which `iced::Theme` that is.** `main.rs:36-50` builds the application with no `.theme(` and no
`.style(`, so `iced` chooses: the `ICED_THEME` environment variable if set, otherwise the system's
light or dark setting (`iced_core-0.14.0/src/theme.rs:257-281`: *dark* gives `Theme::Dark`; light
and *no answer* give `Theme::Light`). **So the scrollbars' colors depend on the user's system
setting and an environment variable, and on nothing in Tekstide's configuration.** Their contrast
against `surface_elevated` and `background` is unknown (open item D4). I did not measure it.

**The application's own base style** (the window's background and default text color, from the same
`iced::Theme`) is also `iced`'s. It is behind everything. By reading, the three bands cover the whole
window with no spacing between them, so it is not seen after the first frame. **Not run.**

**`iced` widgets Tekstide does not use at all** (`grep` over production, 0 hits each): `text_input`,
`text_editor`, `pick_list`, `combo_box`, `tooltip`, `checkbox`, `toggler`, `radio`, `slider`,
`progress_bar`, `rule`, `canvas`, `markdown`, `mouse_area`, `svg`, `image`, `responsive`, `shader`,
`Space` apart from the caret's. Nothing there draws a default. **Relevant to RFC-083:** the picker
(T3) and the guard must not introduce one without a role, and `checkbox`, `toggler`, `radio`,
`pick_list`, `combo_box` and `slider` also register no keyboard focus
(`rfcs/handoffs/derived-contrast-pairs.md`).

**Counts of 1.1 to 1.3, for T0's roles.** Container styles 13, button styles 2 (55 call sites),
fixed-in-code color tables 1 (the terminal's, 17 values) plus 1 transparent, `iced`-default widgets
1 kind (7 sites) plus the base application style.

### 1.4 Colors that are not a style at all

- **The caret** is a 2 px container filled with `accent` (§1.1), not a character.
- **The path field's cursor** is the character `█` appended to the text
  (`surface/board.rs:343`, `path_field_display_text`): it is `foreground` like the rest.
- **The terminal's cursor is not drawn.** `grid_colors.rs` reads each cell's character and
  foreground only. Nothing in `surface/terminal.rs` or `terminal/*.rs` draws a cursor
  (`grep -n -i cursor` in those files finds only the escape-sequence filter's names).
  **Found by reading; the capture below shows whether it is so.**

## 2. The terminal

### 2.1 Confirmed or corrected from the code

| Claim | Result | Where |
|---|---|---|
| **The grid has no background of its own.** | **Confirmed.** `grid_colors.rs::view` builds a `column` of `rich_text` rows; no container, no fill. The grid sits on the main area's `zone_style` fill, `background` (`shell.rs:11358`). | `grid_colors.rs:70-92` |
| **Its text colors are `resolve_color`'s fixed values.** | **Confirmed, with three details.** (1) A named color is looked up in the terminal's own table first, but `set_color` / `reset_color` are blocked by the filter (`terminal/filter.rs:343`, "blocked by omission"), so a program cannot change the table and the lookup always falls back to the fixed values. (2) A truecolor request is drawn as asked. (3) **Index 16-255 and every other named color draw as the default `#D9D9D9`**: `CellColor::Indexed(_) => DEFAULT_FOREGROUND` (`grid_colors.rs:142`), and `named_fallback`'s `_` arm. The comment on `resolve_color` records it as a known limit. | `grid_colors.rs:100-143` |
| **Cell backgrounds are not drawn.** | **Confirmed.** `styled_rows` reads `indexed.cell.c` and `indexed.cell.fg` and nothing else (`grid_colors.rs:32-60`). `cell.bg` is never read. | F8 |
| **The reverse-video flag is not drawn.** | **Confirmed.** `cell.flags` is never read: not `INVERSE`, and also not `BOLD`, `DIM`, `HIDDEN` or `UNDERLINE`. **So text a program hides (`HIDDEN`) is drawn, and bold and dim look like plain text.** | F8 |
| **SGR attributes reach the grid.** | **Confirmed.** `terminal_attribute` is accepted by the filter (`filter.rs:178`), so the cell holds the program's colors and flags; they are simply not drawn. | |
| **The terminal's cursor.** | **Not drawn**, by reading (§1.4) **and in all three captures below**: no cursor mark after the prompt. | |

### 2.2 The run

**One run**, as ordered: a throwaway debug build (`target/debug/tekstide` at `b66c86d0`, built through the
heat guard: 2.3 s link, peak 65.1 °C), in **a nested niri session** (pid and socket named in
`.git-exclude/tmp/rfc083-t0/capture.txt`), **a throwaway project** (`/tmp/t751/p`: a directory, a
symlink, an executable, an archive, a text file), **a throwaway configuration and state directory**
(`/tmp/t751/s/config`, `/tmp/t751/s/state`; the real ones were not read), and the throwaway `HOME`
`/tmp/t751/home`. The script is `.git-exclude/tmp/rfc083-t0/capture.sh`.

The configuration was the page's own advice for a light theme:
```toml
[theme]
background       = "#FFFFFF"
foreground       = "#1A1A1A"
surface_elevated = "#F0F0F0"
border_default   = "#767676"
border_focused   = "#0050B0"
accent           = "#0050B0"
```
The guard accepted all six (the window came up light and no fallback was named). Torn down after: the
nested niri, the extra client and the app are gone (`left: niri=gone alacritty=gone tekstide=0`).

**Captures** (`.git-exclude/tmp/rfc083-t0/shots/`):

- **`t0-light-board.png`:** the Project Board, light. Readable throughout: the chrome, the card, the
  pills. (This is the chrome keeping its promise.)
- **`t0-light-prompt.png`: a shell prompt.** The prompt `tekstide$` is drawn in `#D9D9D9` on white.
  **It is barely visible.** The window's own text beside it is not.
- **`t0-light-ls.png`: `ls --color=always -la`.** The directory entries are blue and legible; the
  symlink cyan, readable but faint; the executable green, readable. **Everything else, which is most
  of the listing (permissions, owner, size, date, the plain files), is `#D9D9D9` on white and hard to
  read.**
- **`t0-light-sgr.png`: sixteen-color text, black on yellow, reverse video.** `red`, `green`, `blue`
  readable; **`yellow` faint; `white` and `bright-white` nearly or fully invisible; `bright-black`
  grey and readable.** `black-on-yellow` is drawn as plain black text **with no yellow behind it**
  (F8, seen). The text typed to be `reversed` is drawn as ordinary pale text, **not reversed**
  (F8, seen): a program that shows its selected item or cursor by reverse video would show nothing.

**U8 is now seen, not read.** A light `[theme]`, as the configuration page invites, gives
terminal text on white, and most of the default text is about 1.4:1. **F8 is seen.**

### 2.3 What each of the sixteen would measure, computed (not seen)

By WCAG relative luminance, the formula the guard uses (`config/appearance.rs`, `relative_luminance`),
on **the white of this run** and on **today's default `background`** (`#141417`):

| Color | on `#FFFFFF` | on default `background` |
|---|---|---|
| Black | 21.00 | **1.15** |
| Red | 5.89 | **3.11** |
| Green | **2.48** | 7.40 |
| Yellow | **1.72** | 10.65 |
| Blue | **3.22** | 5.69 |
| Magenta | 5.28 | **3.47** |
| Cyan | **2.28** | 8.05 |
| White | **1.41** | 12.95 |
| BrightBlack | 5.74 | **3.19** |
| BrightRed | **3.28** | 5.59 |
| BrightGreen | **1.34** | 13.72 |
| BrightYellow | **1.07** | 17.16 |
| BrightBlue | **2.15** | 8.52 |
| BrightMagenta | **2.44** | 7.50 |
| BrightCyan | **1.21** | 15.11 |
| BrightWhite | **1.00** | 18.33 |
| default foreground `#D9D9D9` | **1.41** | 12.95 |

(Bold marks a value under 4.5.) **12 of the 16 are under 4.5:1 on white; 4 of the 16 are under 4.5:1
on today's own default.** The second count is new and is the first item of §4. I computed these with a
short script over the table in `grid_colors.rs`; they are not a capture.


## 3. Where color carries meaning (T6)

**The finding first.** In everything Tekstide styles itself, **there is no color that means
anything by itself**: every `text_color` is `foreground` (13 of 13, §1.1), and the only colors that
differ from one another are border and fill roles, which mark *where you are* (focus, active, hover),
never *what is true* (trust, warning, error, approval, refusal). Those are said in words, because
there is no second hue to say them in. So **no trust state, warning, pending approval, error or
refusal is carried by color anywhere in the chrome.** That is by construction, not by a guard: a
future change that added a second text color would break it, and nothing would say so. (T6 asks that
this be a property of Tekstide; a test for it would be "every `text_color` in production is
`foreground`", which today is a `grep`.)

**Places where color varies with state: 5 style functions** (`grep -n -E 'if (focused|active|heavy|highlighted|raised)'`
over the styles: `shell.rs:10184,10191` and `11362`, `surface/board.rs:499` and `573`, `theme.rs:285`).

| # | Place | What color does | What else says it | Words say it? |
|---|---|---|---|---|
| 1 | `tab_container_style`, `shell.rs:10182` | focused: border `border_focused` and 2 px; active: fill `surface_elevated` | `> ` when focused, `●` / `○` when active (`tab_marker`, `shell.rs:10236`); the Projects tab is `[Projects]` when active (`home_tab_label`, `10297`) | **Yes** |
| 2 | `zone_style` on the main area, `shell.rs:11358` and `11508` | focused: border `border_focused` and 2 px | `> ` before the area's label (`main_area_label`, `shell.rs:11397`), **but that label is drawn only when the area is a placeholder or has no terminal yet** (`shell.rs:11487`, `11662`, `11738`). **With a terminal pane showing, the main area has no label and no `> `: seen in `t0-light-prompt.png`, where the area has the 2 px blue border and no word says so.** I did not check the Content-mode editor | **Yes when empty; No when a terminal pane is showing** |
| 3 | **`zone_style` on the explorer sidebar, `shell.rs:11456`** | focused: border `border_focused` and 2 px | **border width only.** The sidebar has no label of its own and no `> `. The tree's `> ` (`explorer.rs:370`) marks the highlighted row **whether or not the sidebar has the keyboard** (`ExplorerCursor` carries no focus flag) | **No.** Color and width, two non-text channels. NFR-UX-002 is met (a second channel exists); T6's "said in words" is not |
| 4 | `badges`, `surface/board.rs:495` | the last pill, when the project needs a look: border `border_focused` and 2 px | the pill's own text names the state | **Yes** (the doc says so: "the board stays readable with no colour at all") |
| 5 | project card, `surface/board.rs:590` | highlighted: border `border_focused` and 2 px | `> ` on the name (`board.rs:528`, `687`) | **Yes** |
| 6 | `button_style`, `theme.rs:281` | pointer over or pressed: border `border_focused` and 2 px | none, and none needed: it is pointer feedback; the label is the meaning | n/a, no fact is carried |

**Places where a fixed color marks a thing: 4.**

| # | Place | What color does | What else says it | Words say it? |
|---|---|---|---|---|
| 7 | the modal box, `shell.rs:12099`, and the scrim, `9454` | `accent` border and the dimmed window mark a dialog as Tekstide's own (RFC-018: a dialog a terminal program cannot draw) | each dialog's own words; **nothing says in words that the box is trusted UI.** The signal is color *and* geometry (a full-window layer a pane cannot reach) | **No, by design.** Worth stating to the owner: `accent` is not held to any ratio at run time (`derived_contrast_pairs` measures it at 3:1 on the *default* theme only), so a configured `accent` equal to `surface_elevated` loses the border; the scrim and the box's fill remain |
| 8 | the caret, `surface/editor.rs:508` | `accent` fill, 2 px | the cursor's position in words: *"Ln, Col"* (`cursor_line`, `editor.rs:170`) | **Yes**, for the position; the caret itself is a mark |
| 9 | the path field, `surface/board.rs:277` | `border_focused`, 1 px, always | the text, and the `█` appended to it (`board.rs:343`) | **Yes** (a glyph, not color) |
| 10 | scrollbars, 7 sites (§1.3) | `iced`'s: rail, thumb, thumb while hovered or dragged | nothing in Tekstide: **no words, no marker** that a dialog or list has more | **No.** `iced` draws it; T0 already names this one |

**And the terminal: color carries meaning there by the program's choice, not Tekstide's** (a red
error, a green pass, a diff). Tekstide adds nothing and takes nothing, except that it **does not
draw the cell's background or reverse video** (§2), which is how many programs show *the selected
item* and *the cursor*. See §2 for what the capture showed.

**Counts, by `grep` at the time of writing:** style functions that vary color by state, **5**;
fixed-color marks, **4**; ten rows in all. Words say it: **5** (rows 1, 4, 5, 8, 9); no fact is
carried: **1** (row 6); **words do not say it: 4** (rows 2 while a terminal is showing, 3, 7, 10).
**Finding for T6: rows 2 and 3 (the focused zone) and 10 (the scrollbar) are places where color and
a geometric mark alone carry a fact; row 7 is by design.**


## 4. What does not fit T0 as written

- **A stale count in a comment.** `theme.rs:253` says *"all 53 of them"* about `crate::theme::button`
  call sites; `grep -n 'theme::button('` finds **55** today (`shell.rs` 46, `shell/run_report.rs` 3,
  `surface/editor.rs` 3, `surface/board.rs` 2, `surface/explorer.rs` 1). The comment's claim is that
  none can produce `Status::Disabled`. That needs a look at the two new sites; I did not re-derive it.
- **`iced`'s base theme follows the system.** T0 as written says the scrollbar takes `iced`'s default
  colors. The inventory adds that *which* defaults depends on the system's light or dark setting and
  on `ICED_THEME` (§1.3), so the same build can draw a light rail on a dark window. T0's
  scrollbar roles remove this; until then it is unmeasured.
- **The accent border is unguarded at run time** (row 7). T0's guard list does not name it.
- **The focused zone has no words** (rows 2 and 3: the sidebar always, the main area while a terminal pane shows). T6 says no theme may hide a state; here the
  state is carried by the border's color and width alone, so a theme that makes
  `border_focused` equal `border_default` leaves only the 2 px / 1 px difference.
  `border_focused` is held to 3:1 against the surfaces, **not against `border_default`**, so that
  theme is allowed.
- **The default's `foreground` `[0.90]` and the terminal's default `[0.85]` differ** (`appearance.rs:249`
  and `grid_colors.rs`): the same program's text looks one step dimmer in the grid than in the
  chrome. Not a defect of T0, but T0's `terminal_foreground` role starts from `[0.85]`, not from
  `foreground`.
- **D3 and T1 disagree about today's default.** T1 says *Dark is today's palette, unchanged*; D3 holds
  the terminal's named colors to 4.5:1 against the terminal's background, except the background's
  own. On today's default background, **Red (3.11), Magenta (3.47) and BrightBlack (3.19) are under
  4.5:1** (§2.3, computed), as well as Black (1.15), which is the background's own and exempt. So
  either the dark theme's three colors change, which is not "unchanged", or D3's rule is waived for them,
  by name, in dark's exemption list (V2). **This is the owner's to decide**, because "a user who chooses
  nothing sees nothing new" and "no theme can make text unreadable" cannot both hold for these three.
- **Bold, dim, hidden and underline are also not drawn** (§2.1). T0 says "cell backgrounds and reverse
  video"; it should say the flags. A program's *hidden* text (a password prompt that sets it)
  is drawn in full.
- **Index 16-255 draws as the default foreground** (§2.1): a 256-color program's colors are lost, not
  only mis-contrasted. Not a T0 theme-role question, but a user on a light theme sees it as the same
  problem.
