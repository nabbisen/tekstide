# Working with projects

## Choosing a folder

**The folder browser** opens with the **Browse...** button or `Ctrl+Alt+B`, over your home
directory by default. Arrow keys move the highlight; `Enter` navigates into the highlighted
folder, updating the **Current:** line at the top; `Space` — or the **Open this folder** button —
chooses whatever **Current:** now shows. `Escape` cancels without opening anything.

`Ctrl+Alt+O` opens a field to type or paste a path instead.

## Switching between open projects

The tab strip under the title is always there: a **Projects** tab that returns to the board, then
one tab per open project, with a filled dot on the active one. Click a tab to switch, or press
`Ctrl+Alt+N` to cycle to the next with wraparound.

A project you closed earlier is remembered on the board, with its own **Open** button — no
retyping its path.

## Closing a project

`×` on its tab, or `Delete` with the tab highlighted.

**It asks only when closing would lose something,** by the same rule as
[quitting](#quitting-tekstide).
- **A project with no terminal closes at once.** So does one whose terminals are all sitting at
  their shell's prompt. Nothing in an idle shell is lost: no command is cut off, and the shell keeps
  its own history.
- **If a terminal is running something, or an agent run is in progress, a confirmation opens.** It
  says why it asks, and what will end. For example: *"1 terminal is running something."*, then
  *"This will end: 2 terminals"*. It also shows the project's **canonical** path, so you know
  exactly what you are closing.
- **A terminal whose session cannot be read counts as running something,** so a failed reading
  can only add a question, never skip one.

Focus defaults to **Cancel**; `Enter` activates whichever button is focused, and `Escape` always
cancels. **A close that would end something running is never one accidental keystroke away.**

**Either way, a close that ends a terminal is recorded in the audit history.** See *Safe-close
decisions* in [Local data and privacy](./local-data-and-privacy.md).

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
is nothing to confirm here: a terminal alone does not block a close, idle or running something
(closing is what ends it), but anything else does, and this dialog never offers a button that would do nothing when
pressed. Nothing live is touched, and nothing closes, until every one of those reasons is gone.

## Quitting Tekstide

**Tekstide asks before it quits, but only when quitting would lose something.** Closing the window,
or `Cmd+Q` on macOS, opens the question *"Quit Tekstide?"* if any open project has the following.
(On macOS, `Cmd+Q` is tested through the real menu on CI's macOS runner; a real key press on a Mac
has not been tested.)

- a terminal running something besides its shell: a command, or a backgrounded or stopped job;
- an AI agent run in progress;
- a file with unsaved changes;
- an approval waiting for your answer;
- a change waiting for review.

If a project could not be checked, the question opens too, and says that it could not check rather
than that nothing is there.

**A terminal sitting at its shell's prompt does not ask.** Nothing in it is lost: no command is cut
off, and the shell keeps its own history.
- A terminal whose shell was replaced by another program, such as `exec ssh host`, is running
  something, and asks.
- A shell running a loop of its own built-in commands starts no other program, so it looks the same
  as one sitting at its prompt.

### What the question says

It counts what is running or waiting, and says what quitting does to each:

- **every terminal closes,** and the jobs in it end, including backgrounded ones. A process that
  left its terminal's session, as `setsid` does, is beyond reach, the same as for
  [a close](#closing-a-project);
- **unsaved changes are not saved to disk.**
  - With recovery on (the default), Tekstide keeps them and offers them back when you reopen the
    project.
  - With recovery off (`persist_unsaved_buffers = false`), they are lost.
- **an approval waiting for your answer is dropped,** and the agent run that asked ends;
- **a change waiting for review stays on disk,** but Tekstide no longer lists it for review.

It names the projects, at most five and then *"and N more"*, and says that transcripts and audit
records are kept.

**Quitting is never refused.** Closing a project refuses while an unsaved file, an approval or a
review is waiting. The quit question names them, and still offers **Quit**. To save your changes as
files first, choose **Cancel**, save, then quit.

**Focus starts on Cancel,** so a stray `Enter` cannot quit.
- `Tab`/`Shift+Tab` move between the buttons, `Enter` activates the focused one, and `Escape`
  always cancels.
- **Cancel** puts back exactly what was there, including a dialog that was open before.

**When the question opens, Tekstide restores its window and asks to be brought forward.** Some
desktops, such as those running on Wayland, do not let a program bring itself forward. There the
window is flagged as needing your attention instead, and may stay behind other windows until you
switch to it. The flag is taken back when the question closes.

### After Quit

In this order:

1. **The text of every unsaved file is kept for recovery,** if recovery is on, including what you
   typed a moment ago. Nothing has ended yet. If it cannot be kept, the window says *"Unsaved
   changes could not be kept"*, with **Cancel** focused and **Quit anyway**.
2. **Every terminal is ended at once,** by the same sweep a project close runs. The window says
   *Quitting…* and takes no other input.
   - This usually takes a moment.
   - If a job refuses to end, Tekstide stops trying after about 3 seconds, however many terminals
     there are.
3. **If a terminal could not be confirmed empty,** the window says *"Some processes may still be
   running"*, names the project, and offers **Quit**. Tekstide's error output gets one line for each
   terminal not confirmed.

Then Tekstide closes.

### What does not ask

These run the same sweep **without the question**:

- **the signals** `SIGTERM`, `SIGINT` (`Ctrl+C` in the terminal that started Tekstide) and `SIGHUP`.
  A signal cannot be asked about. Each terminal that could not be confirmed empty leaves one line
  on the error output. **A signal Tekstide was started ignoring stays ignored,** and does not run
  the sweep: under `nohup tekstide`, `SIGHUP` ends nothing.
- **On macOS, the Dock's *Quit*.** Tekstide's tests check that a quit requested by another program
  runs the sweep. The Dock itself has not been tested.
- **On macOS, `Cmd+Q` before Tekstide's window has opened.** A key that did nothing would be worse
  than one that does not ask.

**Logging out does not ask either,** on any platform, and Tekstide has not been tested on that
route.

**Quitting records nothing in the audit history.**

A forced kill (`kill -9`), a crash or a power loss can end Tekstide without the sweep. The terminals
then get only the hang-up, and a job that ignores it keeps running.

## Reviewing what an AI agent changed

`Ctrl+Alt+D`, or the **Change Review** button on Trust Settings.

After a run exits, this surface lists the files it touched, a count, a detection-status line, and
a review state. **It lists only the runs since you opened the project.** The list is not kept when
the project or Tekstide closes; the files stay as they are on disk. Click a file, or highlight it and press `Enter`, to preview its content.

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
