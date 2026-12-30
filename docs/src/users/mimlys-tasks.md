# mimlys tasks from Tekstide

[mimlys](https://github.com/nabbisen/mimlys) runs an AI agent on a model of your own. It checks each
step against what you granted, runs the agent's code in a sandbox, and changes your files only
when you approve a promotion.

**Tekstide can start a mimlys task in a project, follow it, show what it asks, and answer it:**
approve, reject, or reject and halt, with a note for the model if you want one. A task that waits
for a plan or a question is shown, with the mimlys commands that answer it; Tekstide does not
answer those yet.

This is one of two ways to use mimlys with Tekstide. The other runs mimlys's own prompt in a
Tekstide terminal: see [mimlys in a Tekstide terminal](./mimlys-in-a-terminal.md).

Everything on this page was measured with mimlys 0.16.0 on Linux. CI runs Tekstide's mimlys tests
against the real mimlys 0.16.0 and 0.17.0, on Linux. **On macOS, Tekstide has not been tried with a
real mimlys,** neither by hand nor in CI.

## What Tekstide does, and what it does not

**Tekstide does:**
- start a task in a trusted project, after asking you once per session;
- follow the tasks it started, and count those that wait for you;
- show a request in full: mimlys's own card, every argument, and the model's reason;
- send your answer to that request, in a trusted project, after recording it.

**Tekstide does not:**
- **start mimlys's daemon.** You start it, from a terminal of your own (see below).
- **rate mimlys's actions.** What an action does, and whether it can be undone, are mimlys's words,
  in its card.
- **sandbox mimlys or check its work.** The sandbox, the grants and the promotion are mimlys's own.
- install, download or update mimlys. Install it as
  [mimlys in a Tekstide terminal](./mimlys-in-a-terminal.md#installing-mimlys) says.

**Tekstide works with mimlys from 0.16.0, up to but not including 2.0.0.** It asks `mimlys --version`
the first time in each session, and refuses any other version.

## Setting it up

**1. Name mimlys in Tekstide's configuration:**

```toml
[mimlys]
command = "/home/you/.local/bin/mimlys"            # absolute path, or a bare name
config = "/home/you/.config/mimlys/config.toml"    # optional, absolute; passed as --config
```

See [Configuration](./configuration.md#mimlys) for what each key accepts.

**2. Start mimlys's daemon, from a terminal of your own:**

```sh
mimlys daemon start
```

The daemon holds the tasks, so they go on when Tekstide closes. **It takes the environment of
whatever starts it.** Started from your terminal, it has the secrets your model needs. Tekstide's
environment is small and has none, so Tekstide never starts it: without a daemon, Tekstide says
so and sends nothing.

**With `serve = "on_demand"` in mimlys's configuration,** mimlys itself may start a daemon while
Tekstide is talking to it. Tekstide checks the daemon's process before and after each command
that changes anything. When a new one appeared, it says so: that daemon has Tekstide's environment,
not your terminal's, and you stop it and start it again from your terminal.

## Starting a task

1. **Grant trust** to the project (`Ctrl+Alt+U`). Starting a task needs it.
2. **Press `Ctrl+Alt+I`.** The mimlys surface lists the tasks started here. Trust Settings has a
   *mimlys* button that opens it too. Opening it runs nothing.
3. **Press *Start a task…*.**
   - The first time in each session, Tekstide asks first, naming the program and the
     configuration file that named it. It asks again after `[mimlys]` changes.
   - Then it checks mimlys's version, its tier and its daemon. Any refusal is shown on the surface,
     and nothing further runs.
4. **Type the goal,** from 1 to 32,000 characters. `Enter` starts, `Shift+Enter` adds a line, and
   `Escape` cancels.
   - **When mimlys's tier is not `full`,** the dialog says so. Some of mimlys's tools are then
     unavailable (without its worker: scripts, WebAssembly and host tools), and `mimlys status`
     says why. Its file tools stay confined to the task's private copy either way.
   - mimlys works on a private copy of the project. Your files change only when you promote its
     work, with `mimlys promote`.

**The task is started by the daemon, and it goes on when you close the project or Tekstide.**

## Following a task

**While a task is followed, Tekstide asks mimlys about it every 2 seconds.** It reads the task's
events, and when one is new, the task itself. With nothing followed, nothing runs. Measured: about
0.5 % of one core for one task, mostly mimlys's.

The surface shows each task on three lines: its goal, mimlys's state word, and what it waits for:
an approval, a plan, a question, or nothing. A word this release does not know is shown as written,
followed by *(unknown to this release)*.

**Tekstide stops following a task:**
- when mimlys says it is `completed`, `failed` or `cancelled`;
- when you close the project, or quit Tekstide;
- **when `[mimlys]` changes or is removed.** The row says so, and mimlys's own commands still reach
  the task;
- **when mimlys has recorded the task for another folder** than this project's. The row says so, and
  Tekstide never answers that task.

**Only the tasks started here since the project was opened are listed.** `mimlys task list` lists
them all.

**A task that waits for you is counted:**
- on the Project Board, as *mimlys tasks waiting for you*, and the project's attention reads
  *Approval needed*;
- in the status bar, as *mimlys tasks waiting*.

Nothing about a request opens a dialog by itself. You open it from the surface.

## The card

Press a waiting task's row to open its card. Everything on it is mimlys's text, and Tekstide shows
it without trusting it: each value is one line, and any control or formatting character is shown as
a visible marker, such as `<U+202E>`.

The card shows, in order:
1. **mimlys's own card**, as mimlys wrote it: the tool, its effect, and what it will do;
2. the task id, the approval id, and the goal;
3. **every argument, in full.** mimlys's card cuts a long value; this list does not;
4. **the model's reason,** under its own heading. Neither mimlys nor Tekstide checked it;
5. the line that Tekstide does not rate mimlys's actions;
6. **the commands that answer it in a terminal of your own,** each with a *Copy* button:

   ```sh
   /home/you/.local/bin/mimlys approve <task> --approval <id>
   /home/you/.local/bin/mimlys reject <task> --approval <id>
   ```

   With `config` set, `--config <file>` follows the program. A path with a space or a shell
   character is quoted. **A command that holds a control character has no *Copy* button,** so the
   clipboard never holds two commands.

Below the card, in a trusted project, are the note field and three buttons: **Approve**,
**Reject** and **Reject and halt** (see *Answering*, next).

**When mimlys asks again** (after a grant, for example), the card shows the new request with the
line *mimlys asked again*, and focus goes back to the note field.

A task that waits for **a plan** or **a question** is shown the same way, with the commands that
answer it. It has no buttons: Tekstide does not answer plans or questions yet.

**Keys on the card:** `Tab`/`Shift+Tab` move focus through the *Copy* buttons, the note, the three
answers and *Cancel*; `Enter` activates the focused button; `Escape` always cancels, deciding
nothing; `Page Up`/`Page Down` and `Home`/`End` scroll. In the note, `Enter` decides nothing,
`Shift+Enter` adds a line, and `Ctrl+V` pastes.

## Answering

**Focus starts on the note field, never on an answer,** so a key already on its way cannot decide
for you.

- **The note** is optional, and goes to the model with your answer. It holds at most 500
  characters as mimlys counts them: each code point is one, so a letter with a separate combining
  accent counts as two. A counter shows how many. **Tekstide never shortens a note:** over 500, the
  buttons do nothing, and a line says to shorten it.
- **Approve** lets the action run, on mimlys's private copy. **Reject** refuses it, and the model
  proposes again. **Reject and halt** refuses it and halts the task.

**When you press one, Tekstide:**
1. checks that mimlys's daemon is running. Without one, it sends nothing, records nothing, and says
   so;
2. **records your answer first,** in its audit store. **An approval is never sent unless that
   record is written:** if it cannot be, the card says so and mimlys still waits. A reject is sent
   even then, because refusing an action must never depend on a record;
3. sends your answer **for the request on the card when you pressed.** One answer is sent at a
   time, and while it is, a line says so and the buttons do nothing;
4. says what came of it:
   - *Approved.*, *Rejected.* or *Rejected, and the task halted.*, then *mimlys has your answer*;
   - **answered elsewhere, or asked again:** your answer decided nothing, and the card shows what
     the task waits for now. This happens when someone answered from a terminal first, or a grant
     made mimlys ask again under a new id;
   - **mimlys refused,** in its own words;
   - **mimlys did not answer in time:** Tekstide does not know whether your answer was taken, and
     the card shows what the task shows now. `mimlys task show` tells you more;
5. checks the daemon again, and says so if a new one was started in between.

**In a project that is not trusted, the card has no buttons.** It says why, and shows the commands
to run in a terminal of your own, as above. Following goes on whatever the trust.

**mimlys 0.16.0 does not show a note back,** in a task's events or in `task show`, and 0.17.0's
notes add no field for it. So Tekstide cannot show you a note you sent.

## What Tekstide runs

**The program** is `[mimlys] command`: an absolute path, or a bare name looked for only in
`/opt/homebrew/bin`, `/usr/local/bin` and `/usr/bin`. Never along `PATH`. **The configuration** is
`[mimlys] config`, passed as `--config <file>`.

**The environment** is cleared, then given:
- `PATH=/usr/bin:/bin`, and `LANG` and `LC_ALL` set to `C.UTF-8`;
- from Tekstide's own environment, and only when set: `HOME`, `USER`, `LOGNAME`,
  `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_RUNTIME_DIR`.

These are what mimlys reads to find its configuration, its data and its daemon. `USER` is who mimlys
records as having decided. **No `MIMLYS_` variable is passed,** and nothing else.

**The commands:**

| Command | When |
| --- | --- |
| `mimlys --version` | the first time each session, and after `[mimlys]` changes |
| `mimlys status --json` | before the Start dialog, for the tier |
| `mimlys daemon status --json` | before and after each command that changes anything; it never starts a daemon |
| `mimlys --json run --detach --scope <project> -- <goal>` | *Start* |
| `mimlys events <task> --json --since <position>` | every 2 seconds, per followed task |
| `mimlys task show <task> --json` | when a task has news, and after an answer that decided nothing or whose outcome is not known |
| `mimlys --json approve <task> --approval=<id> [--note=<text>]` | *Approve* |
| `mimlys --json reject <task> --approval=<id> [--note=<text>] [--halt]` | *Reject*, and *Reject and halt* with `--halt` |

- **The goal is one argument after `--`, and a note is one argument, `--note=<text>`,** so
  whatever they say is never read as an option. A note of `--halt` is a note, not a halt.
- `run` runs in the project's folder; the others run in `/`.
- **Each command has a deadline,** 60 seconds for `run` and 10 for the others, and is stopped after
  it. Each answer is capped: 8 MiB for `task show`, 1 MiB for the others.
- **A path that is not valid UTF-8,** the project's folder or the program's, is refused before
  anything runs: mimlys could not be given it exactly.

## Quitting with tasks followed

**A followed task never makes Tekstide ask before quitting.** Nothing is lost: it goes on under the
daemon. When the quit question opens for another reason, it adds a line saying how many mimlys tasks
started from Tekstide go on, and that mimlys's own commands answer them.

## What the audit records

**A start** that reaches mimlys records one row in Tekstide's audit store: the project, the task id
when a task was made, and the outcome: started, refused by mimlys, or not known (the deadline passed,
or the answer could not be read).

**An answer** records a row before it is sent, naming the task, the request and which answer, and
a closing row after: taken, decided elsewhere, refused, or not known. A reject whose first row
could not be written is sent with no row at all.

Nothing is recorded for what was refused before anything was sent. **No goal, no note, no card,
and nothing mimlys printed** is ever recorded, and **no risk level**, because Tekstide did not rate
mimlys's actions. See [Local data and privacy](./local-data-and-privacy.md#the-audit-store).
