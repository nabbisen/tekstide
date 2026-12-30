# Configuration

Tekstide reads `$XDG_CONFIG_HOME/tekstide/config.toml` (or `~/.config/tekstide/config.toml`) at
startup. **On macOS**, where there is no `XDG_CONFIG_HOME` equivalent, this is instead
`~/Library/Application Support/tekstide/config.toml` — the same directory macOS uses for the
state paths [Local data and privacy](./local-data-and-privacy.md) describes, since macOS draws no
config/state distinction the way XDG does.

**A missing file is normal.** An invalid one still starts the application with built-in defaults
— the Project Board then says the file was ignored and names the key that broke it.
`Ctrl+Alt+C` re-reads the file without restarting. **An invalid file at a re-read is not applied:**
the settings from before stay in force, and the board says that, and names the key.

**Tekstide writes this file in one case only: when you keep a theme in the theme picker.** It then
changes the one line `[theme] base`, and nothing else. See *Choosing a theme in the window*, below.

## The settings that take effect

```toml
[agent]
default_profile = "my-cli"          # which AI CLI the launch button runs
transcript_retention_days = 30      # recorded on each run's policy; see the caveat below

[agent.profile.my-cli]
display_name = "My AI CLI"
command = "/usr/local/bin/my-cli"   # absolute path; a bare name is looked for only in /opt/homebrew/bin, /usr/local/bin, /usr/bin
adapter = false                     # declares command speaks Tekstide's approval protocol; see below

[resources]
agent_run_limit = 3                 # AI CLI runs in progress at once, per project; omit for no limit

[keybindings]
open_help = "Ctrl+Alt+J"            # rebind a shortcut; see below

[theme]
background = "#0B1F2A"              # colors as #RRGGBB; see "Colors and text" below

[font]
family = "DejaVu Serif"             # the name of an installed font family, never a file
body_size = 16                      # pixels, 8 to 32

[terminal]
scrollback_lines = 5000             # lines of history a terminal keeps; at most 12,000

[explorer]
show_ignored = false                # draw the entries Git says are ignored; default false

[recovery]
persist_unsaved_buffers = true      # protect dirty documents from being lost; default true

[mimlys]
command = "/home/you/.local/bin/mimlys"   # absolute path, or a bare name; see "mimlys" below
config = "/home/you/.config/mimlys/config.toml"   # optional, absolute; passed as --config
```

## Keybindings

`[keybindings]` takes one entry per action you want to move: the action's name on the left, the
chord on the right, **spelled `Ctrl`/`Alt`/`Shift`, the same grammar on every platform**. Case
does not matter (`ctrl+alt+j` works) and the chord is read back in that canonical spelling.
`Ctrl+Alt+C` applies a change without a restart.

**On macOS, type `Ctrl` here even though the Help window and `tekstide --help` print ⌘ for the
same binding.** The file's own grammar is one fixed vocabulary on every platform — portable,
so the same `config.toml` works unedited if you ever move it — and only the *running
application's* display of a chord resolves to the key you actually press.

What a chord can be: `Ctrl` and/or `Alt`, optionally `Shift`, then one letter `A`–`Z`, one digit
`0`–`9`, `PageUp` or `PageDown`. **It needs `Ctrl` or `Alt`** — a bare letter would take that key away from typing in the
terminal and the editor — and `Shift` with a digit is refused, because `Shift+1` is a different
character on different keyboard layouts and would never reliably match. `Tab`, arrows, `Enter`,
`Home`, `End` and the function keys are not rebindable.

**A bad entry falls back on its own, and the Project Board says which and why.** The rest of the
file still applies. The default stands whenever an entry is refused:

- the chord is not one Tekstide understands, or the value is not a string;
- the action is **reserved** (`open_command_palette`, held for a command palette that does not
  exist) or **has no key at all** (below);
- the chord is **`Ctrl+Shift+P`**, which is reserved;
- the chord **already reaches another action**. There is no "last one wins": if two entries ask
  for the same chord, **both** are refused, so what happens never depends on the order you wrote
  them in. Swapping two actions' chords is fine.

Nothing about *how* a key is handled changes: a global shortcut still wins over a focused
terminal, and a dialog still swallows every key but its own.

| Action (the name to use) | Default chord |
| --- | --- |
| `open_project_board` | `Ctrl+Alt+P` |
| `open_project_entry_field` | `Ctrl+Alt+O` |
| `switch_active_project` | `Ctrl+Alt+N` |
| `toggle_project_mode` | `Ctrl+Alt+M` |
| `launch_terminal` | `Ctrl+Alt+T` |
| `paste_into_terminal` | `Ctrl+Shift+V` |
| `save_active_document` | `Ctrl+S` |
| `undo_active_document` | `Ctrl+Z` |
| `redo_active_document` | `Ctrl+Shift+Z` |
| `next_terminal` | `Ctrl+Alt+PageDown` |
| `previous_terminal` | `Ctrl+Alt+PageUp` |
| `launch_agent_run` | `Ctrl+Alt+A` |
| `open_current_agent_run_detail` | `Ctrl+Alt+R` |
| `open_approval_history` | `Ctrl+Alt+H` |
| `open_trust_settings` | `Ctrl+Alt+U` |
| `open_diff_review` | `Ctrl+Alt+D` |
| `open_help` | `Ctrl+Alt+K` |
| `open_folder_browser` | `Ctrl+Alt+B` |
| `reload_configuration` | `Ctrl+Alt+C` |
| `switch_active_document` | `Ctrl+Alt+F` |
| `save_all_documents` | `Ctrl+Shift+S` |
| `open_audit_view` | `Ctrl+Alt+V` |
| `open_theme_picker` | `Ctrl+Alt+E` |
| `open_mimlys` | `Ctrl+Alt+I` |
| `set_interface_scale_to_step_1` | `Ctrl+Alt+1` |
| `set_interface_scale_to_step_2` | `Ctrl+Alt+2` |
| `set_interface_scale_to_step_3` | `Ctrl+Alt+3` |
| `set_interface_scale_to_step_4` | `Ctrl+Alt+4` |
| `set_interface_scale_to_step_5` | `Ctrl+Alt+5` |
| `reset_interface_scale` | `Ctrl+Alt+0` |

**One action has no chord and cannot be rebound**, and it is not an oversight:
`open_safe_close_dialog` (the close-project dialog is reached from a project tab's close button and
from `Delete` on a focused tab; a third route was not built). Naming it in the file is refused.

**A configuration file inside a project is never read.** The file above is the only one, and it is
in *your* configuration directory: a repository cannot rebind a key.

## Colors and text

`[theme]` restyles the window and `[font]` sets the type. `Ctrl+Alt+C` applies both without a
restart, and removing a line and reloading puts the default back.

```toml
[theme]
base             = "dark"      # "dark", "light", "high-contrast" or "system"; the colors below sit over it
background       = "#0B1F2A"   # the window
foreground       = "#F5F0E1"   # text
surface_elevated = "#12303F"   # the bar, dialogs and cards text sits on
accent           = "#FFB000"   # the border of a dialog
border_default   = "#7A8A93"
border_focused   = "#FFB000"
scrollbar_handle = "#7A8A93"   # a scrollbar's handle
scrim            = "#00000099" # the dimming behind a dialog; the only color that can be transparent

[font]
family       = "DejaVu Serif"  # an installed family, by name
body_size    = 16              # ordinary text
heading_size = 20
status_size  = 16              # badges and the status bar
```

**`base` chooses one of three built-in themes:** `"dark"`, the default, `"light"`, or
`"high-contrast"`. The colors you set sit over the theme you choose, so you can start from a theme
and change only what you want. Anything else written in `base` is not used, dark is in force, and
the Project Board says so. The theme also sets the terminal's colors: see *The terminal*, below.

**`base = "system"` follows your system's light or dark setting.** It is not a fourth theme: it
chooses dark or light, and everything on this page then works as if you had written that one.
- **A change while Tekstide runs is followed at once,** on Linux and on macOS, and nothing is
  written to this file.
- **High contrast is never chosen by the system.** Write `"high-contrast"` to have it.
- **When the system has not said,** dark is in force, and the Project Board says: *"theme.base is
  "system", and the system has not said whether it prefers light or dark, so the dark theme is in
  force."* On Linux the setting comes from the desktop portal, so a desktop without one, or one set
  to no preference, has not said.

**On macOS, the title bar follows the system's light or dark setting, whatever the theme.** Tekstide
draws everything inside the window in the theme's colors. The title bar is left to the system so that
Tekstide always hears a change of the setting: a window held to one theme's light or dark stops
hearing it there.

A color is `#` and six hex digits (`#RRGGBB`; eight for the scrim, `#RRGGBBAA`). Nothing else —
no color names, no `rgb()`.

**The colors you set cannot make the window's own text unreadable, or anything that marks where you
are invisible.** Nothing in the window depends on your system's light or dark setting. Four things
are measured:

- **Text** has to be readable on the two surfaces it sits on: `foreground` against `background`,
  and against `surface_elevated`, each at **4.5:1** (WCAG AA).
- **The focus border**, which shows which part of the window has the keyboard: `border_focused`
  against both surfaces, held to **3:1** (WCAG's minimum for interface components).
- **A scrollbar's handle:** `scrollbar_handle` against both surfaces, at **3:1**. A scrollbar draws
  no rail, so the handle sits on the surface it is measured against, and it is the one sign that a
  dialog or a list has more.
- **A dialog's border:** `accent` against the window as the scrim dims it, at **3:1**, so a dialog's
  edge stays visible.

**Under `base = "high-contrast"`, the minimums are higher:** **7:1** for text (WCAG AAA) and
**4.5:1** for the other three. They hold your own colors too, so the theme stays high contrast
whatever you add to it.

**A color that would fail is not used,** and the chosen theme's color stands. The Project Board
says which, and **the ratio it measured**: *"…so the dark theme's color stands. Its contrast with
theme.foreground is 1.25:1, below the 4.5:1 that keeps text readable."*
- **A color you did not set is measured at the chosen theme's value.** So under the dark theme,
  changing only `background` to white is measured against dark's light `foreground`, and fails.
- **If taking one color back makes another fail,** that one is taken back as well, each named.
- **When a dialog's border fails, only `accent` is taken back,** and then `scrim` if the border still
  fails with the theme's `accent`. `background` is never taken back for it.

**For a light window, set `base = "light"`.** If you build light colors over the dark theme instead,
set `background` and `foreground`, and **set `surface_elevated` and `border_focused` too**, or dark's
surface and focus border will fail against your light colors. **Leave `accent` alone, or keep it
light enough:** under the scrim, every window is dimmed dark behind a dialog, and a dark `accent`
disappears on it and is taken back.

**What is not measured, and why.** `border_default` is decoration: whatever it is, the words are
still there and the focus border is measured, so you may choose it freely. **The scrim is capped in
opacity:** it is the dimming layer behind a dialog, and a fully opaque one would look like a window
this application did not draw. So anything above 90 % opaque is reduced to 90 %, and the board says
so. (The number is a judgement: the reason for it is that a dialog's backdrop must let the window
behind it show through faintly, or the dialog stops being distinguishable from a screen this
application did not draw.) Buttons are drawn from these same colors (`surface_elevated`,
`foreground`, the borders), so they follow your theme.

**The terminal follows `base`, and nothing else.** The colors you set do not reach it. So under the
dark theme with a white `background`, the terminal stays dark and readable.
- **Dark and high contrast** draw it on a dark background. **Light** draws it on light's own
  background.
- **Its default text and its sixteen named colors are measured** against that background: at
  4.5:1, and at 7:1 under high contrast.
- **Each theme exempts the colors programs use as backgrounds.** Black under dark and high
  contrast. **White and Bright White under light:** text a program prints in them is drawn in the
  background's own color, and cannot be seen.
- **What a program pairs, a named color on a named background, is not measured.** Programs are
  mostly written for dark terminals, so under light some of their pairs are hard to read, such as
  bright yellow on red. **If a program's colors are hard to read, use the dark or the high-contrast
  theme.**

**A size outside 8–32 pixels is not used.** The three sizes fall back independently.

**A font is a name, not a file.** `family` is compared with the family names of the fonts installed
on this machine — the same list the window is drawn from — and nothing you write is ever opened as
a font file. A path (`/usr/share/fonts/…`, anything with a slash) is refused as "not a name"; a name
no installed font has is refused as "not installed"; either way the default face stands and the
board says so. Case does not matter (`dejavu serif` finds `DejaVu Serif`). The family applies to
the interface's own text, including the editor's, if you set one; **the terminal and the file tree
keep a fixed-width face regardless**, because a column of code has to line up whatever you read
prose in.

**The editor's default is fixed-width, unlike the rest of the interface's.** With no `family` set,
the editor uses the same fixed-width face as the terminal and the file tree. A `family` you set
applies to the editor too.

**The editor's own horizontal scrolling assumes a roughly even character width, which the shipped
default now genuinely has.** When a long line scrolls sideways to keep your cursor on screen, the
width of the window it scrolls within is an approximation, not the family's real, measured metrics
— but for a fixed-width face every character shares one real advance width, so the approximation
cannot single out one character the way it could a proportional face. **Measured with the shipped
face, the approximation is exact, with no overflow** (at 14 pixels, the size the test uses, one
character is 8.4 pixels wide). **If you configure a proportional family, the approximation can
miss:** checked against `Font::DEFAULT`, a line of narrow characters never loses the
cursor, but a line of wide characters (a capital `W`, repeated) can leave the cursor **over 50
columns outside the window that is actually drawn** — effectively off screen, while the status line
still reports a real column number. This is a known limitation of a proportional editor family
specifically, not yet fixed; if your cursor seems to vanish while typing with a configured
proportional family, this is why.

Every one of these falls back **on its own**: one bad color does not cost you the rest of the
file.

**`[ui]`, from an older draft of this schema, is not read.** Its settings are `[theme]` and
`[font]`. A `[ui]` section with anything in it refuses the whole file, with a message saying so. An
empty `[ui]` header is passed over.

### Choosing a theme in the window

**`Ctrl+Alt+E` opens the theme picker.**
- **`Up` and `Down` show each theme in the window at once,** with your colors over it, exactly as
  keeping it would. The fourth row follows the system, and says what that gives now.
- **`Escape` puts back the theme you had,** exactly.
- **`Enter` keeps the one shown.** Before you press it, the picker says which file it will write.
  Afterwards it says what it wrote.

The picker also names any of your colors that the theme shown would not use. The Project Board says
why, once you keep it.

**It writes only `base`.** The rest of the file stays as you wrote it, comments included. If there
is no file, it creates one holding only that line.
- **The new file replaces the old one whole,** or not at all.
- **It checks the edit before writing:** the file read back must differ in that one line and nothing
  else.
- **It keeps the theme in use, and writes nothing, when:**
  - the file changed since Tekstide read it. Press `Ctrl+Alt+C` first, so it never writes over an
    edit the window has not seen;
  - the file is not valid TOML, or cannot be read or written;
  - `theme` in it is not a section;
  - the file is a symbolic link, which Tekstide does not read either.

  **Each refusal says why, and gives the line to add by hand.**

**Two windows of Tekstide do not share a lock.** Once one has written, the other's picker says the
file changed. That window keeps its theme until `Ctrl+Alt+C`.

## Interface scale

Six chords, each a fixed, absolute size rather than a step up or down from wherever the scale
happens to be: `Ctrl+Alt+1` through `Ctrl+Alt+5` set the whole interface — not only text, but
buttons, focus rings and spacing with it — to exactly one of five sizes: 90%, 100%, 115%, 130% and
150%.
`Ctrl+Alt+0` resets to exactly 100%, independent of which of the five you last pressed. Rebindable
like every other action above, under the same names (`set_interface_scale_to_step_1` through
`set_interface_scale_to_step_5`, `reset_interface_scale`).

**Not a setting in this file.** The scale you choose lives in your per-user state, the same place
the recent-projects list does — never in `config.toml` — so pressing a scale chord never rewrites
a file you hand-edited. [Local data and privacy](./local-data-and-privacy.md) names the exact path. A
`body_size`/`heading_size`/`status_size` you set above is still what the scale multiplies from —
this is a second control on top of those, not a replacement for them.

**The window itself never resizes.** A scale change alters how much fits inside the window you
already have, not the window's own size.

**A top-bar control reaches the same scale with no chord at all.** "Text size" steps up through
the five sizes one press at a time, stopping at the largest rather than wrapping back to the
smallest — the one button that exists to make text larger never makes it smaller instead. "Reset"
beside it returns to 100% in one press regardless of which step it is on. Both are mouse-clickable
and labelled in words, for the one population here most likely not to know the chords exist or to
be unable to read the help that lists them. The six chords above are unaffected — they stay the
faster, expert path to the same setting.

## Terminal scrollback

`[terminal] scrollback_lines` is how many lines of history each terminal keeps above what is on
screen. The default is 2,000 lines. `Ctrl+Alt+C` applies a change to terminals that are already
open — history above the new number is dropped from the oldest end — as well as to ones opened
later.

The most it can be is **12,000 lines**, and a bigger number is reduced to that with a note on the
Project Board. The reason is memory: a terminal keeps its scrollback in memory, a terminal in
another project keeps filling while you are not looking at it, and one terminal should not be able
to take more than **64 MiB**. The cap was measured rather than chosen:

| A terminal this wide | holds this much at 12,000 lines |
| --- | --- |
| 80 columns | 22.6 MiB |
| 200 columns | 55.7 MiB |
| 400 columns | 110.8 MiB — so it keeps fewer, about 5,000 lines |

Memory is per column, so a **wider terminal keeps fewer lines** whenever the number you asked for
would pass 64 MiB at that width — and it gets them back when you narrow it. At 200 columns (a
full-width terminal on an ordinary display) the full 12,000 fit. These figures are for ordinary
output. **A 12,000-line terminal at 200 columns can reach roughly 200 MB if every cell carries a
combining mark**, and the 64 MiB is not a promise about that.

A value that is not a whole number of lines (`-1`, `2000.5`, `"lots"`) is not used, and the
default stands.

## The file explorer

`[explorer] show_ignored` is `false` by default. Inside a Git repository the explorer asks Git which entries are
ignored and, with this off, **does not draw ignored files and says how many it left out** (*2 ignored files hidden*).
**An ignored folder keeps its row** — collapsed, marked `[ignored]`, and still openable — because hiding a place would
take away the way in. `true` draws the ignored files as well, each with an `[ignored]` word. It governs **ignored
entries only** — `.env`, `.gitignore` and every other dotfile are ordinary rows whichever way it is set. A value that
is not `true` or `false` is not used, the default stands, and the Project Board says so. `Ctrl+Alt+C` applies a
change to projects that are already open.

**What "ignored" means here is Git's answer**, not Tekstide's reading of a `.gitignore`: it is asked about the
entries of each folder as it is read, so the marks are exactly as old as that read. Git is run **without your
personal Git configuration** — the same restriction that keeps a repository from making Tekstide run a program — so
a global ignore file named by `core.excludesFile` is not applied. A repository whose own configuration names
something Tekstide does not vouch for (a hook-like setting such as `core.fsmonitor`) is not asked at all, and the
built-in list decides; so does a repository rooted at your home directory or above it, because a dotfiles
repository that ignores everything would otherwise hide every project under it.

## Crash recovery

`[recovery] persist_unsaved_buffers` is `true` by default. `false` stops Tekstide from writing new
recovery records for dirty documents; it does not delete records that already exist, the same
forward-only shape `transcript_capture_declined` already has for transcripts. See [Local data and
privacy](./local-data-and-privacy.md#unsaved-buffer-recovery-data) for what gets written, where,
and how it is bounded and purged. A value that is not `true` or `false` is not used, and the
default stands. `Ctrl+Alt+C` applies a change without a restart.

## Why the file is this narrow

**A key the file accepts and the product ignores is a lie you read.** So a setting that was
designed but has no code that reads it yet is refused, and returns to the file in the same change
as the feature that honours it.

**What refuses the whole file,** so that it is reported as ignored (at a re-read: not reloaded),
with the key that broke it:
- **a withdrawn key:** `agent.max_concurrent_global`, `agent.max_concurrent_per_project`,
  `agent.default_environment_policy`, `agent.capture_changed_files`,
  `resources.max_terminal_output_mb_per_session`, `resources.max_agent_transcript_mb_per_run`,
  `resources.max_file_watch_events_per_batch`, and a profile's `args` or `environment_policy`;
- **anything in `[core]`, `[ui]`, `[projects]` or `[security]`,** and any key in `[terminal]` other
  than `scrollback_lines`;
- **a value out of range:** `agent_run_limit` must be 1 or more, and `transcript_retention_days`
  must not be `0`;
- **a profile that cannot be used:** one with no `command`, or with an id that is not 1 to 128
  characters of `A`–`Z`, `a`–`z`, `0`–`9` and `-_.:`;
- **a `default_profile` that names a profile the file does not define;**
- any of the three things below that configuration can never do.

**What only warns,** named on the board while the rest of the file loads: a section Tekstide has
never heard of, and an unknown key in `[agent]`, a profile, `[resources]`, `[keybindings]`,
`[theme]`, `[font]`, `[explorer]` or `[recovery]`. A typo there, or a key from a newer version,
leaves nothing wrong with the file itself.

## Nothing a configuration file defines runs without a deliberate act

The first launch of a configuration-defined AI CLI asks first, and the confirmation names the
**executable path it resolved to** and the file that defined it — not the `display_name`, which
is text the file itself supplies. Once per session, not once per launch.

**In a project that is not trusted, it does not ask.** No AI CLI run starts there, whatever defined
it, so `Ctrl+Alt+A` says the project isn't trusted instead of asking you to approve a run that
would then be refused.

**mimlys asks the same way,** the first time you press *Start a task…* in a session: the
confirmation names the program and the file that named it. Nothing of mimlys runs before that.

A reload that **weakens** a security-relevant setting asks the same way. One that **tightens**
applies immediately. **Deleting the file counts:** a reload with no file is a reload to the
defaults, and asks the same way for anything that weakens.

## Declaring an adapter

`adapter = true` on a profile declares that `command` speaks Tekstide's own command-approval
protocol — it is the one key that makes that profile `Managed` rather than `Supervised`, and the
only key that does: there is nowhere else in the file to ask for `Managed`, and no way to get the
approval machinery (a real socket, a real dialog) without this exact declaration. Omit it, or write
`adapter = false` (the default either way), and the profile behaves exactly as it always has. See
[Local data and privacy](./local-data-and-privacy.md#the-approval-socket) for that socket's path
and the length constraint it inherits from the OS — an unusually long `XDG_STATE_HOME` can stop a
`Managed` launch from starting on Linux. **On macOS the socket lives in the per-user temporary
directory instead**, not under the durable configuration/state path — moved there specifically
because the durable path is too long for this limit. The same ~100-byte limit still applies to
that shorter path. If it is still too long, the launch refuses and says to start Tekstide with
`TMPDIR` set to a shorter path. Worth knowing before turning this on, not after.

**This is a claim the file makes, not a fact Tekstide checks.** Nothing verifies that the program
named in `command` actually speaks the protocol — the model is cooperative, so a program that
never asks is indistinguishable from one that has nothing to ask about. Declaring `adapter = true`
on an ordinary AI CLI does not make Tekstide supervise it, sandbox it, or intercept anything it
runs; it only makes Tekstide wait for a proposal that will never arrive. See
[What works today](./what-works-today.md) for which programs actually speak this protocol today —
as of this writing, none that ship with any AI CLI do.

**Approval is cooperative, not enforced, for an adapter-declared profile exactly as it is for every
other one.** A rejected proposal is not prevented from running; Tekstide has no execution path of
its own to withhold. See [Local data and privacy](./local-data-and-privacy.md) for what an approval
decision does and does not record.

## mimlys

`[mimlys]` names the [mimlys](./mimlys-tasks.md) program Tekstide runs to start, follow, show and
answer mimlys tasks. **Without the section, nothing of mimlys runs,** and the mimlys surface
(`Ctrl+Alt+I`) says it is not set up.

- **`command`** is required. An absolute path, or a bare name looked for only in
  `/opt/homebrew/bin`, `/usr/local/bin` and `/usr/bin`, as for an AI CLI profile. Never along
  `PATH`. **A relative path with a `/` is refused:** mimlys's `run` starts in the project's folder,
  so `./mimlys` would be a program the project supplied.
- **`config`** is optional: an absolute path, passed to every mimlys command as
  `--config <file>`. Without it, mimlys looks under `XDG_CONFIG_HOME`, or your home folder. **A
  `MIMLYS_CONFIG` of yours is not passed,** so name that file here.
- **Any other key in the section refuses the whole file,** as every other bad value does.

**The section is security-relevant.** Adding it, or changing `command` or `config`, weakens: a
reload asks first, and the next *Start a task…* asks again. Removing it tightens and applies at
once: Tekstide stops following every task, which goes on under mimlys's daemon.

## Three things configuration can never do

The file is refused if it asks for any of them:

- grant workspace trust — that is a per-project act, `Ctrl+Alt+U`;
- disable multiline-paste confirmation;
- disable destructive-command approval.

## Caveat on `transcript_retention_days`

The value is the age at which a transcript is deleted, measured from its last write. Removal
happens when you open the project or launch an AI CLI run in it, and at no other time — there is no
timer. **The first run after upgrading deletes every transcript already older than this value**,
which for a default 30-day setting can be every transcript from more than a month ago.

**`0` is refused.** It is not a retention period: it would have meant *keep nothing*, and the
product would have enforced the opposite — no age limit at all. To keep no transcripts for a
project, decline transcript capture for it in Trust Settings. A file containing `0` starts
Tekstide with built-in defaults and a diagnostic naming the key, like any other invalid value.

The only purge you start yourself is the per-project one on the Trust Settings surface — see
[Local data and privacy](./local-data-and-privacy.md).
