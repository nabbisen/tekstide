# mimlys tasks from Tekstide

[mimlys](https://github.com/nabbisen/mimlys) runs an AI agent on a model of your own. It checks each
step against what you granted, runs the agent's code in a sandbox, and changes your files only
when you approve a promotion.

**Tekstide can start a mimlys task in a project, follow it, and show what it asks.** In this
release it does not answer: each card shows the mimlys commands that answer it, with a *Copy*
button, for you to run in a terminal of your own. Approving and rejecting from Tekstide is planned
(RFC-082), and not built.

This is one of two ways to use mimlys with Tekstide. The other runs mimlys's own prompt in a
Tekstide terminal: see [mimlys in a Tekstide terminal](./mimlys-in-a-terminal.md).

Everything on this page was measured with mimlys 0.16.0 on Linux. **On macOS it is not tested,**
neither by hand nor in CI.

## What Tekstide does, and what it does not

**Tekstide does:**
- start a task in a trusted project, after asking you once per session;
- follow the tasks it started, and count those that wait for you;
- show a request in full: mimlys's own card, every argument, and the model's reason.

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
   - **When mimlys's tier is not `full`,** the dialog says so. Some of mimlys's sandbox is then
     unavailable, and `mimlys status` says why.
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
6. **the commands that answer it,** each with a *Copy* button:

   ```sh
   /home/you/.local/bin/mimlys approve <task> --approval <id>
   /home/you/.local/bin/mimlys reject <task> --approval <id>
   ```

   With `config` set, `--config <file>` follows the program. A path with a space or a shell
   character is quoted. **A command that holds a control character has no *Copy* button,** so the
   clipboard never holds two commands.

**When mimlys asks again** (after a grant, for example), the card shows the new request with the
line *mimlys asked again*, and focus goes back to its first control.

A task that waits for **a plan** or **a question** is shown the same way, with the commands that
answer it. Tekstide does not answer plans or questions yet.

**Keys on the card:** `Tab`/`Shift+Tab` move focus, `Enter` activates, `Escape` closes, and
`Page Up`/`Page Down` and `Home`/`End` scroll.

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
| `mimlys task show <task> --json` | when a task has news |

- **The goal is one argument after `--`,** so whatever it says is never read as an option.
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

Each start that reaches mimlys records one row in Tekstide's audit store: the project, the task id
when a task was made, and the outcome: started, refused by mimlys, or not known (the deadline passed,
or the answer could not be read). A start refused before anything was sent records nothing. It records **no goal, no card, and nothing mimlys printed,** and **no risk level**,
because Tekstide did not rate the task. See
[Local data and privacy](./local-data-and-privacy.md#the-audit-store).
