# Working with projects

## Choosing a folder

**The folder browser** opens with the **Browse...** button or `Ctrl+Alt+B`, over your home
directory by default. Arrow keys move the highlight; `Enter` navigates into the highlighted
folder, updating the **Current:** line at the top; `Space` — or the **Open this folder** button —
chooses whatever **Current:** now shows. `Escape` cancels without opening anything.

`Ctrl+Alt+O` opens a field to type or paste a path instead.

## Switching between open projects

Opening more than one project shows a tab strip: one tab per project, a filled dot on the active
one, plus a permanent **Projects** tab that returns to the board. Click a tab to switch, or press
`Ctrl+Alt+N` to cycle to the next with wraparound.

A project you closed earlier is remembered on the board, with its own **Open** button — no
retyping its path.

## Closing a project

`×` on its tab, or `Delete` with the tab highlighted.

If nothing is live in it — no terminal, no agent run — it closes immediately, with no dialog. If
something is, a confirmation names exactly what will end (for example, *"This will end: 1 running
process"*) and shows the project's **canonical** path, so you know precisely what you are about to
close. Focus defaults to **Cancel**; `Enter` activates whichever button is focused, `Escape`
always cancels. Closing is never one accidental keystroke away.

**Closing ends everything those terminals started**, including a job you backgrounded with `&` and
a job run with `nohup` or `disown` — the dialog says so before you click. Unlike in an ordinary
terminal app, `nohup` and `disown` do not keep a job running here.

**To keep something running after you close the project, run it outside Tekstide's terminals:** in
your own terminal app, or as a service. This is the same on Linux and macOS.

One limit, stated so that it is not taken for a guarantee: a process that leaves its terminal's
session, as `setsid` does, is beyond the close's reach. That includes a process an AI agent starts
that way. Closing does not claim to end it.

Closing repeats its sweep until two readings of the terminal's session, taken a moment apart, both
find nothing, or until a time limit passes. If it cannot confirm that the session is empty, the
status bar says so. One kind of process can still go unseen: one that keeps starting a new process
and exiting, faster than Tekstide can list the session. Like a detached process, it is leaving on
purpose, and the close does not claim to have caught it.

**An unsaved file, a pending approval or a review-ready change refuses the close outright — and
says so, with no confirm button to press.** The dialog reads *"This project can't be closed yet,"*
names what is blocking it (*"Blocked by: 1 unsaved file"*), and offers a single **Dismiss**. There
is nothing to confirm here: a running terminal alone does not block a close (closing is what ends
it), but anything else does, and this dialog never offers a button that would do nothing when
pressed. Nothing live is touched, and nothing closes, until every one of those reasons is gone.

## Quitting Tekstide

**Quitting ends every project's terminals the way closing a project does.** Closing the window,
`Cmd+Q` on macOS, and the signals `SIGTERM`, `SIGINT` (`Ctrl+C` in the terminal that started
Tekstide) and `SIGHUP` all run the same sweep over every terminal. Each open terminal adds a little
to the time quitting takes, and one whose job refuses to end can add about a second.

Quitting does not ask first, and records nothing in the audit history. If a terminal's session
cannot be confirmed empty, `Cmd+Q` and the signals leave one line on Tekstide's error output; closing
the window leaves no trace at all.

A forced kill (`kill -9`), a crash or a power loss can end Tekstide without the sweep. The terminals
then get only the hang-up, and a job that ignores it keeps running.

## Reviewing what an AI agent changed

`Ctrl+Alt+D`, or the **Change Review** button on Trust Settings.

After a run exits, this surface lists the files it touched, a count, a detection-status line, and
a review state. Click a file, or highlight it and press `Enter`, to preview its content.

**Read its limits as closely as its existence.** What it shows, what it cannot show, and what
detection excludes are set out in
[What works today](./what-works-today.md#what-a-run-changed) — the short version is that there is
no before/after diff, and changes inside `target/`, `node_modules/` and most of `.git/` are never
reported.

### Recording a decision

**Mark accepted** or **Mark rejected** is offered until you decide. **Read what that is as
closely as what it is not:** it changes no file, it cannot be taken back once recorded, and it
does not survive closing Tekstide — no audit record, no persistence, nothing left when you reopen
the project. It is a note to yourself for the session, not a review workflow.

If the files on disk have moved since the change set was detected, the surface says so and still
lets you decide. A decision is about what was detected, which a later, unrelated change does not
undo.

A preview that went stale — the file changed again after you opened it — refuses and says so,
rather than silently showing newer content as though it still matched what you selected.

## Trust and transcript controls

`Ctrl+Alt+U` opens Trust Settings for the active project. Alongside granting and revoking trust,
it carries the two transcript privacy controls: declining capture for future runs, and purging
what is already retained, both per project.

What each does, and what neither does, is in
[Local data and privacy](./local-data-and-privacy.md).

## Surface-local keys

Every surface-local key is listed in the Help modal (`Ctrl+Alt+K`, or the `?` button) and in
`tekstide --help`, grouped by the surface it belongs to. The complete table is in
[Keyboard reference](./keyboard-reference.md).
