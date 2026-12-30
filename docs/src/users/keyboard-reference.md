# Keyboard reference

The shell is keyboard-navigable by design. This table is the same set the application itself
lists in the Help modal (`Ctrl+Alt+K`) and in `tekstide --help`. **These are the chords Tekstide
ships with**: any of them except `Ctrl+Shift+P` can be moved in your configuration file — see
[Configuration](./configuration.md#keybindings). The Help modal shows the chords in force;
`--help` runs before the file is read, so it shows the defaults.

**On macOS, press ⌘ wherever this page says `Ctrl`.** `Alt` and `Shift` are the same physical
keys (Option and Shift). The running application and `tekstide --help` already print the chord
this way on that platform — this table, the one in [Getting Started](./getting-started.md) and
the one in the main [README](https://github.com/nabbisen/tekstide#readme) spell every chord with
`Ctrl` because that is this book's own convention, not because the keys differ; your
`config.toml` keeps spelling rebinds `Ctrl` too, on every platform, since the file's own grammar
is one fixed vocabulary, never translated.

| Binding | Action |
| --- | --- |
| `Ctrl+Alt+P` | Open the Project Board |
| `Ctrl+Alt+N` | Switch to the next open project, cycling with wraparound |
| `Ctrl+Alt+F` | Switch to the next open document, cycling with wraparound |
| `Ctrl+Alt+O` | Open a field to type or paste a project path |
| `Ctrl+Alt+B` | Open a folder browser to choose a project without typing a path |
| `Ctrl+Alt+M` | Toggle Content / Terminal mode for the active project |
| `Ctrl+Alt+T` | Launch a real terminal in the active project (switches to Terminal mode) |
| `Ctrl+Alt+PageDown` | Show the next terminal of this project |
| `Ctrl+Alt+PageUp` | Show the previous terminal of this project |
| `Ctrl+Shift+V` | Paste into the focused terminal |
| `Ctrl+S` | Save the active document |
| `Ctrl+Shift+S` | Save every open document, reporting which succeeded and which failed |
| `Ctrl+Z` | Undo the last edit to the active document, up to 500 deep |
| `Ctrl+Shift+Z` | Redo an edit undone by `Ctrl+Z` |
| `Ctrl+Alt+A` | Launch an AI CLI run in the active project — refused unless the project is trusted |
| `Ctrl+Alt+U` | Open the Workspace Trust surface for the active project (grant or revoke) |
| `Ctrl+Alt+H` | Open the Approval History surface for the active project |
| `Ctrl+Alt+R` | Open the AgentRun Report for the most recently launched run |
| `Ctrl+Alt+D` | Open the Change Review surface for the active project's most recent change set |
| `Ctrl+Alt+K` | Open the keyboard reference, from anywhere |
| `Ctrl+Alt+C` | Re-read the configuration file |
| `Ctrl+Alt+V` | Open the Audit View: every recorded event, filterable and paged |
| `Ctrl+Alt+E` | Open the theme picker: dark, light or high contrast. `Enter` writes the one you keep into the configuration file |
| `Ctrl+Alt+I` | Open the mimlys surface: the tasks started here, and *Start a task…* |
| `Ctrl+Alt+1` – `Ctrl+Alt+5` | Set the interface scale to 90%, 100%, 115%, 130% or 150% |
| `Ctrl+Alt+0` | Reset the interface scale to 100% |
| `Tab` / `Shift+Tab` | Cycle keyboard focus between shell zones |

`Ctrl+Shift+P` is reserved for a command palette that does not exist yet — it is bound in the
keybinding policy and currently does nothing. That is why `tekstide --help` prints thirty chords
while the policy holds thirty-one.

**These chords work when no dialog is open.** While a dialog is open, its own keys are the only
ones that act (see [Modals](#modals) below).

## Within a surface

With `Tab` focused on the tab strip, `Left`/`Right` move the highlight between **Projects** and the
project tabs, `Enter` switches to the highlighted one, and `Delete` closes the highlighted project
(the same as its `×`).

With `Tab` focused on the sidebar — in either mode, the file tree is there in both now —
`Up`/`Down` move the explorer highlight and `Enter` opens the highlighted file, or opens or closes
the highlighted folder in place. Opening a file while in Terminal mode switches to Content mode and
shows it; nothing you asked for a file to do moves you anywhere by itself. The line under the tree
always shows the highlighted row in full, because a narrow sidebar clips a long one.

On the AgentRun Report (`Ctrl+Alt+R`), with focus on the main area, `1`–`6` classify the run (coding,
review, documentation, testing, refactoring, release), `c` types a label of your own, `x` clears the
classification, `n` edits your notes and `e` opens a field for the path of a new file to save the
report to. Each has a button that does the same.
In a text field `Enter` saves, `Shift+Enter` starts a new line in the notes, `Escape` cancels and `Ctrl+V`
pastes; while a field is open the number and letter keys are text, not shortcuts.

On the mimlys surface (`Ctrl+Alt+I`), `Tab` reaches every button, `Up`/`Down` move between the
tasks, `Enter` opens the highlighted one, and `Escape` leaves the surface. In its *Start a task…*
dialog, `Enter` starts, `Shift+Enter` adds a line to the goal, `Ctrl+V` pastes, `Tab`/`Shift+Tab`
move focus, and `Escape` always cancels. On a task's card, `Tab`/`Shift+Tab` move through the
*Copy* buttons, the note, **Approve**, **Reject**, **Reject and halt** and *Cancel*; focus starts on
the note, where `Enter` decides nothing and `Shift+Enter` adds a line; `Escape` always cancels. See
[mimlys tasks from Tekstide](./mimlys-tasks.md).

With focus on the main area, typing edits the active document at the real cursor position;
`Up`/`Down`/`Left`/`Right` move the cursor without editing; `Enter` inserts a newline; and
`Backspace` deletes the character before the cursor. `Ctrl+Z` undoes and `Ctrl+Shift+Z` redoes, up
to 500 edits deep; past that the oldest edit can no longer be undone, and the editor says so.
Reloading a file that changed on disk — from the save dialog, or directly from the **Reload**
button beside Save — discards the undo history along with the content it replaces.

## Modals

`Esc` dismisses and `Enter` activates the focused choice on every modal. Each choice also has a
real clickable button, routed through the same code the keyboard handling uses rather than a
second parallel path.

`Tab`/`Shift+Tab` move focus between the choices, and `Up`/`Down` do the same. In the folder
browser and the recovery offer, `Up`/`Down` move the highlight instead, and the list scrolls to
keep it in view.

**A dialog whose text is longer than the window scrolls by keyboard:** `Page Up`/`Page Down` move
by a page, and `Home`/`End` go to the start and the end. The dialog's last line says so. The folder
browser and the recovery offer are the exceptions: those keys do nothing there, so the list cannot
scroll away from the highlighted row that `Enter` acts on.

**The quit question starts with focus on Cancel,** so a stray `Enter` cannot quit. It appears when
you close the window, or press `Cmd+Q` on macOS (tested through the menu on CI's macOS runner, not
by a real key press), while quitting would lose something. See
[Quitting Tekstide](./working-with-projects.md#quitting-tekstide). In *"Some processes may still be
running"*, the last step of a quit, `Enter` and `Escape` both close Tekstide.

**This table is maintained by hand.** The application generates its own list from the keybinding
policy, so `tekstide --help` and the Help modal are the authority if this page ever disagrees with
them.
