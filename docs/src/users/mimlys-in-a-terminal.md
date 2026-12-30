# mimlys in a Tekstide terminal

[mimlys](https://github.com/nabbisen/mimlys) runs an AI agent on a model of your own.
- It checks each step against what you granted.
- It runs the agent's code in a sandbox.
- It changes your files only when you approve a promotion.

**This page runs mimlys as an AI CLI,** in a terminal of the project, and Tekstide does nothing
more with it. **Tekstide can also start, follow and show mimlys tasks itself,** through mimlys's
daemon: see [mimlys tasks from Tekstide](./mimlys-tasks.md).

Everything on this page was measured with mimlys 0.16.0 on Linux.

## What Tekstide does, and what it does not

**Tekstide does:**
- start mimlys in a terminal of a trusted project, after asking you once per session;
- show that terminal and give it the keyboard, so you answer mimlys there;
- record what the terminal prints as the run's transcript, as for any AI CLI (see
  [Local data and privacy](./local-data-and-privacy.md#transcripts));
- count the run in the quit question.

**Tekstide does not:**
- **see or approve mimlys's actions.** mimlys asks in its own prompt, and you answer by typing
  there. Tekstide's approval dialog is not involved.
- **sandbox mimlys, or check its work.** The sandbox, the grants and the promotion are mimlys's
  own, and mimlys's book says what they hold.
- install, download or update mimlys.

## Installing mimlys

Install it as mimlys's own book says: from its release archive, checked against its checksums and
its attestation.

**Keep `mimlys-worker` beside `mimlys`,** as they come in the archive.
- A symbolic link to `mimlys` is fine: mimlys finds its worker from the real path.
- **A copy of `mimlys` on its own still runs tasks, with fewer tools.** mimlys runs scripts,
  WebAssembly and host tools in its worker, so without it host tools are not offered, and a script
  or a WebAssembly run ends as unavailable. **Its file tools are confined to the task's private copy
  as always:** they never run in the worker. mimlys's status says `"tier": "core"`.

After installing, check that `mimlys --json status` says `"tier": "full"`.

## The script Tekstide runs

Tekstide starts an AI CLI in the project's folder, with **no arguments** and a small environment
of its own:
- `PATH=/usr/bin:/bin`;
- `LANG` and `LC_ALL` set to `C.UTF-8`;
- `TERM=xterm-256color`.

**It passes no `HOME`, and no `XDG_` variable.** Run like that, mimlys only prints its usage, and
it could not find its configuration or its tasks anyway. So the profile's `command` is a short
script of yours, which gives mimlys its home and asks you for the goal:

```sh
#!/bin/sh
export HOME=/home/you
printf 'Goal for mimlys: '
IFS= read -r goal || exit 0
exec /home/you/.local/bin/mimlys run "$goal" --scope "$PWD"
```

- **Put it outside every project,** for example at `/home/you/.local/bin/tekstide-mimlys`, and
  make it yours alone: `chmod 700`.
- Give the absolute path of `mimlys`. Tekstide never looks along `PATH`, and neither does this
  script.
- **A secret your mimlys configuration names as `env:NAME`** must be exported in the script too.
  Tekstide passes no variable of yours. A `file:PATH` secret needs nothing.

Then name the script in Tekstide's configuration:

```toml
[agent]
default_profile = "mimlys"

[agent.profile.mimlys]
display_name = "mimlys"
command = "/home/you/.local/bin/tekstide-mimlys"
```

## Running it

1. **Grant trust** to the project (`Ctrl+Alt+U`). In a project that is not trusted, `Ctrl+Alt+A`
   starts nothing and says so.
2. **Press `Ctrl+Alt+A`.** The first time in each session, Tekstide asks first, naming the script
   and the configuration file that defines it.
3. **The run's terminal is shown.** Type the goal, then `Enter`.
4. mimlys works on a private copy of the project. **When it wants to act, it prints its card and
   asks.**

**mimlys's prompt reads a line: type the letter, then `Enter`.**

| You type | mimlys |
| --- | --- |
| `a` | approves. The action runs on mimlys's private copy, not on your files. |
| `r` | asks for a note to the model (`Enter` alone for none), then rejects. The model proposes again. |
| `h` | asks for a note, then rejects and halts the task. |
| `g` | asks for a grant: `tool NAME`, `host_tool NAME` or `network DOMAIN[:PORT]`. After a grant it asks the same card again, under a new id. |
| `v` | shows every argument in full. |
| `Ctrl+D` | ends the prompt. The task keeps waiting for your answer. |

The card is plain lines. At 80 columns, a long line wraps.

**Your files change only when you promote mimlys's work,** with `mimlys promote`. It shows the
change and asks first.

## Quitting with mimlys running

The quit question counts the run as an agent run in progress, and says that the jobs in terminals
end. **For mimlys, that is true of its process, and not always of its task:**

- **Without mimlys's daemon,** the mimlys process ends.
  - A task waiting for your answer stays waiting. Answer it later in any terminal, with
    `mimlys approve` or `mimlys reject`.
  - A task in the middle of a step is left for mimlys to recover. The next mimlys command that
    writes halts it, as `recovered`.
- **With mimlys's daemon,** the task belongs to the daemon and goes on. Only the prompt ends, and
  `mimlys task show` and `mimlys approve` reach the task from any terminal.
  - For the script to reach the daemon, it must also export `XDG_RUNTIME_DIR`, as your desktop
    session sets it: for example `/run/user/1000`.
  - With `serve = "on_demand"` in mimlys's configuration, a daemon the script starts takes the
    script's environment, so a secret it needs must be exported there.

**The quit question's "approval waiting for your answer" counts Tekstide's own approvals,** never
mimlys's.
