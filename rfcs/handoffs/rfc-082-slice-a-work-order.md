# Work order: RFC-082 slice A, mimlys's questions in Tekstide

**Ordered 2026-12-29, by the reviewer.** Read first:
- `rfcs/accepted/082-extensions-and-mimlys-the-first.md`: its last two sections are the design as
  decided. *Decided 2026-12-29* there adds what this order settles.
- Your own review 770, `.git-exclude/review-request/770-rfc082-slice0-facts-and-slice-a-spike.md`.
  Every fact below comes from it, and each is named by its question (Q1–Q12).
- mimlys's `docs/src/reference/cli.md` at tag `0.16.0`, in `.git-exclude/projects/mimlys`.

**Two parts, two review requests, in this order.**
- **Part 1, review 772: see.** Tekstide starts a mimlys task, follows it, and shows its card. The
  card says which commands answer it.
- **Part 2, review 773: answer.** The card's own buttons answer it, and Tekstide records the
  decision.

Part 1 is whole without Part 2: it decides nothing for the user. Part 2 starts after 772 is
accepted.

## Settled before you start

1. **Served only** (Q1, Q2, Q10). Tekstide starts a task with `run --detach`, so the task belongs
   to mimlys's daemon. It outlives Tekstide, and stays answerable by mimlys's own commands.
2. **Tekstide never starts mimlys's daemon.**
   - A daemon started on demand takes the environment of the command that started it, secrets
     included (mimlys's `running-as-a-daemon.md`). Tekstide's environment is not the user's shell,
     so a daemon it started would lack the model's secrets.
   - **Before every writing command, Tekstide reads `daemon status --json`.** That command only
     reads, and never starts one. Unless it says `running: true`, without `answers: false`, Tekstide
     sends nothing and says so.
   - **After every writing command, it reads `daemon status` again.** A different `pid` means mimlys
     started a daemon in between, under `serve = "on_demand"`. Tekstide then says so, with the
     string below.
3. **One way to run mimlys, for every command.**
   - **The program:** `[mimlys] command`, resolved by the rule an AI CLI profile's `command` has: an
     absolute path, or a bare name looked for only in `/opt/homebrew/bin`, `/usr/local/bin` and
     `/usr/bin`. Never along `PATH`.
   - **The configuration:** `[mimlys] config`, optional, an absolute path, passed as
     `--config <file>`. **Tekstide forwards no `MIMLYS_*` variable.**
   - **The environment:**
     - cleared first;
     - then `PATH=/usr/bin:/bin`, and `LANG` and `LC_ALL` set to `C.UTF-8`;
     - then, from Tekstide's own environment and only when set: `HOME`, `USER`, `LOGNAME`,
       `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_RUNTIME_DIR`.

     Why: these are the variables mimlys reads to find its configuration, its data and its daemon's
     socket. `USER` is what mimlys records as the person who decided (its `decided_by`). Nothing else
     is passed.
   - **Every command is bounded and off the interface's thread:**
     - standard input is null;
     - descriptors are closed on exec;
     - there is a deadline, after which the process is killed: 60 s for `run`, 10 s for every other
       command;
     - output is capped: 8 MiB for `task show`, 1 MiB for every other command.
   - **Share the runner with Git's.** `runtime/git.rs` has a bounded runner with the close-on-exec
     loop (`spawn_git_command`, `run_bounded_with_input`). Move what both need into one module that
     both call. Git's behavior does not change, and its tests pass unchanged.
   - **The forwarded environment is a parameter,** as Git's `*_with_environment` functions take
     one. Tests never set the process's own environment.
4. **The arguments Tekstide passes are never read as options:**
   - **the goal** comes after `--`;
   - **a note** is one argument, `--note=<text>`;
   - **an id** is used only once it has the shape of mimlys's ids: 36 characters, lowercase hex, in
     the 8-4-4-4-12 form. Anything else is refused, and Tekstide answers nothing with it.
5. **The supported versions are from 0.16.0, up to but not including 2.0.0.**
   - The version is read from `mimlys --version`, which answers even with a broken configuration
     (Q11). The output must be exactly `mimlys X.Y.Z` plus a line break, or it is refused as
     unreadable.
   - **Why the upper bound:** mimlys's contract is frozen from 0.16 and unchanged through 1.x. A 2.0
     may change it, and Tekstide reads it before trusting it.
   - Read once per session, and again after a reload that changes `[mimlys]`.
6. **mimlys's answers are untrusted input.**
   - JSON is parsed from the capped bytes. A field Tekstide does not read is ignored.
   - **A missing field, or one of the wrong type,** means "Tekstide could not read this", and the
     task is then shown with `mimlys task show <task>` to run in a terminal.
   - **A word Tekstide does not know** (a state, a wait kind) is shown as written, followed by
     *"(unknown to this release)"*, as mimlys does for its own readers.
7. **Tekstide never trusts mimlys's sanitizer** (Q7).
   - Card fields (`rendered`'s labels and values, argument names, values and resolved paths, the
     goal, the ids) are each one line. Every control or format character in them is a visible
     marker.
   - **`model_reason` and a question's text** follow the AgentRun report's rule since review 771: LF
     and CR LF are line breaks, and every other control, including a lone CR and TAB, is a marker.
8. **No screen takeover** (V3). A card waits where a Low or Medium command proposal waits: it is
   counted, and opened by the user. Nothing about a mimlys request opens a dialog by itself.
9. **The trust rule.**
   - Starting a task needs a trusted project.
   - So does answering one, in Part 2. In a Restricted project the card shows the commands only.
   - Following a task only reads, and goes on whatever the trust.
10. **What Tekstide follows is in memory only.**
    - These are the tasks started from Tekstide, per open project, since that project was opened.
    - **Closing the project or quitting Tekstide stops following them.** The tasks go on under
      mimlys's daemon.
    - **A reload that changes or removes `[mimlys]` stops following every task.** Tekstide never
      runs a program the configuration has moved away from.
    - Slice B's board finds every task of a project by its scope. That replaces any list Tekstide
      would keep.
11. **Plans and questions are not answered in slice A** (Q9). Tekstide never passes `--plan-first`.
    A task that waits for a plan or a question is shown as waiting, with the command that answers
    it. It is never shown as having nothing to answer.

## Part 1 (review 772): start, follow, show

### 1. Configuration

```toml
[mimlys]
command = "/home/you/.local/bin/mimlys"            # absolute path, or a bare name looked for only in /opt/homebrew/bin, /usr/local/bin, /usr/bin
config = "/home/you/.config/mimlys/config.toml"    # optional, absolute; passed as --config
```

- **Without the section, nothing of mimlys runs,** and the surface says that mimlys is not set
  up.
- **A relative `config`, or an unknown key in the section,** is refused when the file is loaded, as
  the file refuses other bad values today.
- **`[mimlys]` is security-sensitive.** Add `SecuritySensitiveField::Mimlys` beside
  `AgentProfiles` (`config/sensitive.rs`):
  - adding the section, or changing `command` or `config`, weakens: it asks first and is audited
    `config_policy_increase`;
  - removing the section tightens: it applies at once.
  - Either way it re-arms the first-use confirmation.

### 2. The first time each session

- **Nothing runs until the user presses *Start a task…*.**
- Then, in this order:
  1. **The first-use confirmation,** once per session, as an AI CLI profile has it. It names the
     resolved program, or the bare name with *looked for in*, and the file that defined it.
  2. **The version** (*Settled* 5).
  3. **`status --json`'s `tier`.** When it is not `"full"`, the Start dialog shows a line saying so.
     Review 770 found that a `mimlys` without its worker runs with every clause unavailable, and
     says so only there.
  4. **The daemon** (*Settled* 2).
- Any refusal on the way is shown in the surface, in its own words below, and nothing further runs.

### 3. The mimlys surface: `Ctrl+Alt+I`

- **A new action, rebindable:** `open_mimlys`, `Ctrl+Alt+I`. It needs an open project.
- **It lists the tasks Tekstide started in this project,** newest first. Each row shows:
  - the goal, on one line, cut with *…*;
  - mimlys's state word;
  - what the task waits for: an approval, a plan, a question, or nothing.
- **A row is a button.** A task that waits for something opens what it waits for: the card, or the
  plan's or the question's command.
- **Under the list:**
  - the *Start a task…* button;
  - the line that the tasks go on under mimlys's daemon;
  - the line that only tasks started here since the project was opened are listed.
- **Keyboard:** `Tab` reaches every button, `Up`/`Down` move between rows, `Enter` opens one, and
  `Escape` leaves the surface.

### 4. Starting a task

- **The Start dialog has one field, the goal.**
  - `Enter` starts, `Shift+Enter` adds a line, and `Escape` always cancels.
  - From 1 to 32 000 characters, mimlys's highest goal limit. mimlys refuses a goal over the limit
    in its own configuration, and that refusal is shown.
  - A NUL character is refused.
- **The command:** `<program> [--config F] --json run --detach --scope <project's canonical root> -- <goal>`,
  with the working directory set to that root.
- **Then:**
  1. Read `task.task_id` from the answer, and check its shape.
  2. Run `task show <task> --json`, and compare `task.scope.root` with the project's
     `canonical_root_path()` (Q12).
     - **If they differ,** stop following the task, and show the mismatch string. Tekstide never
       answers a task whose folder is not this project's.
  3. Start the cursor: run `events <task> --json`, and take the highest `position`.
- **A refusal from mimlys** shows its `error.message`, escaped, and nothing is followed.
- **Audit:** one row, `mimlys_task_start`. Its outcomes are in *The audit* below.

### 5. Following

- **Every 2 s while this project follows at least one task,** for each followed task, run
  `events <task> --json --since <cursor>`.
  - An empty array means nothing changed.
  - Otherwise advance the cursor to the highest `position`, and run `task show <task> --json`
    (Q3: events lag the store, so the card is always read from `task show`).
- **One command at a time,** never two for the same task. **No process exists while nothing is
  followed.**
- **A task stops being followed** when mimlys says `completed`, `failed` or `cancelled`. It also
  stops on any event in *Settled* 10. A `halted` or `paused` task is still followed, because
  mimlys's own commands can set it running again.
- **Measure and report** the CPU and wall time of one poll, and of a minute with 1 and with 3
  followed tasks.

### 6. The card (read-only in Part 1)

- **Its only source is `task show --json`'s `pending_approval`,** when its `status` is `pending`.
- **What it shows, in this order:**
  1. the title, and the frame line: the card is mimlys's;
  2. **`rendered.lines`**: each `label` and `value`, escaped (*Settled* 7);
  3. the task id and the full approval id, and the goal;
  4. **every argument in full:** `name`, `value`, and `resolved` when present, in a scrollable
     area. `rendered` is cut at about 3 700 characters (Q7), so this is where the whole argument is
     seen. **Test it with an argument of 100 000 characters.**
  5. **the model's reason,** apart, under its own heading, escaped by the report's rule. When it is
     empty, the line saying the model gave none;
  6. **the line that Tekstide does not rate mimlys's actions;**
  7. **Part 1 only:** the commands that answer it, each with a *Copy* button that puts the command
     on the clipboard:
     - `<program> [--config F] approve <task> --approval <id>`;
     - `<program> [--config F] reject <task> --approval <id>`.

     `<program>` is the resolved absolute path. A path with a space or a shell character is
     single-quoted.
- **When the request changes while the card is open** (a new `approval_id`), the card shows the new
  request with the *asked again* line. **Focus goes back to the first control,** so a key already on
  its way can never land on a decision for a card the user did not read.
- **A `task show` over the cap** shows the too-large line and the `task show` command.
- **A plan:** the plan-waits line, the plan's steps escaped, and
  `<program> [--config F] approve <task> --plan <version>` with its reject twin.
- **A question:** `pending_question.text` under the question heading, escaped by the report's rule,
  then `<program> [--config F] answer <task> '<your answer>'`.

### 7. Where a waiting task is counted

- **The Project Board:** a new count line when `[mimlys]` is set, of the followed tasks that wait for
  anything. The project's attention is *Approval needed* while one waits.
- **Everywhere else** a waiting Low or Medium command proposal is counted today: list those places
  in the request, and count mimlys's there too, or say why not.

### 8. The quit question

- **A task followed by Tekstide never opens the quit question by itself.** Nothing is lost: it goes
  on under the daemon.
- **When the question opens for another reason,** it adds the line `quit-dialog-mimlys-tasks`.
- **A mimlys task is not counted as an agent run.** The line *"the jobs in them end"* would be
  false of it. This changes RFC-082's earlier sentence; the RFC records it.

### 9. The audit, schema 5

Tekstide's audit records what the user did in Tekstide. mimlys keeps its own record of the task.
- **A new family, `mimlys`,** in a new schema version, 5, with a `4 -> 5` migration step that
  rebuilds the table as the `3 -> 4` step does.
  - **Downgrade:** an older Tekstide refuses a version 5 store whole, as it refused version 4. This
    is the same rule as RFC-079 D3, and the CHANGELOG says it.
- **Every row of the family:**
  - `project_id` is set;
  - `terminal_id`, `agent_run_id`, `approval_id` and `adapter_profile_ref` are null. `approval_id`
    is Tekstide's own ids only;
  - **`risk_level` is null: Tekstide did not rate it.** The table's `CHECK` makes that true by
    construction;
  - `actor_kind = 'user'`, and `action_source = 'trusted_ui'`.
- **Action kinds:**

  | action kind | written in | operation | subject |
  | --- | --- | --- | --- |
  | `mimlys_task_start` | Part 1 | none | `mimlys_task`, the task id; null when no task was made |
  | `mimlys_approve`, `mimlys_reject`, `mimlys_reject_and_halt` | Part 2 | `operation_id` set: an `authorized` row before the command, and one closing row after it | `mimlys_request`, `<task id>:<approval id>` |

- **Outcomes:**
  - `mimlys_task_start` has one row:
    - `applied`, with the task id as its subject;
    - `failed` with `runtime_failure`: mimlys refused, and no task was made;
    - `failed` with a new reason, `outcome_unknown`: the deadline passed, so a task may or may not
      exist.
  - **A decision's closing row:**
    - `applied`: mimlys took it;
    - `blocked` with a new reason, `decided_elsewhere`: mimlys answered `state`, and nothing was
      decided;
    - `failed` with `runtime_failure`: any other refusal, and nothing was decided;
    - `failed` with `outcome_unknown`: the deadline passed, the output could not be read, or the
      process could not be waited on.
- **Define all four action kinds, both subject kinds and both reasons in Part 1,** so the schema
  changes once. Test every row shape against the `CHECK` by writing it and reading it back. Part 2
  only writes the decision rows.
- **Every reader of the store handles the new values.**
  - List each reader, by grep of the decoder and of every `match` on the family, the action kind,
    the subject kind and the reason, with its call site.
  - **The decoder is a reader nobody lists:** test that a version 5 row of each new value decodes.
  - The Audit View gets explicit arms for `mimlys` in both of its family selectors. Today their
    default arm is `audit_store_recovery`, so a missing arm would label mimlys rows wrongly.

### 10. A small one, while you are there

`tekstide --help` prints `Ctrl+Alt+PageDown Show the next terminal…` with one space, because the
chord is wider than the column. **Widen the column to the longest chord.**

### Strings for Part 1, word for word

```
keyboard-help-open-mimlys = mimlys tasks of this project (needs an open project)
mimlys-heading = mimlys
mimlys-not-set-up = mimlys is not set up. Name its program in the [mimlys] section of your configuration file.
mimlys-confirm-title = Run mimlys?
mimlys-confirm-body = Your configuration file names { $executable } as mimlys. It was defined in { $path }. Nothing from that file has run yet this session.
mimlys-confirm-run = Run it
mimlys-confirm-cancel = Cancel
mimlys-not-found-in-directories = Tekstide looked for { $command } in { $searched } and found none it could run.
mimlys-not-found-at-path = Couldn't run mimlys at { $command }: it is missing or is not an executable file.
mimlys-version-refused = Tekstide works with mimlys from 0.16.0, up to but not including 2.0.0. { $command } says it is { $found }.
mimlys-version-unreadable = { $command } did not say its version in a form Tekstide reads: { $output }
mimlys-tier = mimlys says its tier is { $tier }, not full: some of its sandbox is unavailable. mimlys status says why.
mimlys-daemon-not-running = mimlys's daemon is not running. Start it in a terminal of your own, with mimlys daemon start. Tekstide does not start it: a daemon takes the environment of whatever starts it, and the secrets your model needs are in yours.
mimlys-daemon-busy = mimlys's daemon is starting or ending. Try again in a moment.
mimlys-daemon-replaced = mimlys started a new daemon (process { $pid }) while Tekstide was talking to it. That daemon has Tekstide's small environment, not your terminal's. If your model needs a secret from your terminal, stop that daemon and start it again from there.
mimlys-untrusted = This project isn't trusted yet — grant trust to start a mimlys task.
mimlys-unreadable = Tekstide could not read mimlys's answer about this task. In a terminal of your own: { $command }
mimlys-refused = mimlys refused: { $message }
mimlys-timed-out = mimlys did not answer within { $seconds } seconds.
mimlys-start-button = Start a task…
mimlys-empty = No mimlys task has been started here yet.
mimlys-tasks-go-on = These tasks run under mimlys's daemon. Closing this project, or Tekstide, does not stop them.
mimlys-tasks-listed = Only the tasks started here since this project was opened are listed. mimlys task list lists them all.
mimlys-task-state = { $known ->
    [yes] { $state }
   *[no] { $state } (unknown to this release)
}
mimlys-task-waits = { $waits ->
    [approval] waits for your approval
    [plan] waits for its plan to be approved
    [question] waits for your answer
    [unknown] waits for { $word } (unknown to this release)
   *[nothing] waits for nothing
}
mimlys-task-unfollowed-config = Tekstide stopped following this task when the configuration changed. mimlys's own commands still reach it.
mimlys-scope-mismatch = mimlys recorded this task for { $recorded }, not for this project ({ $project }). Tekstide stopped following it, and does not answer it.
mimlys-start-title = Start a mimlys task
mimlys-start-body = mimlys works on a private copy of { $project }. Your files change only when you promote its work, with mimlys promote.
mimlys-start-goal-label = Goal
mimlys-start-goal-too-long = The goal is longer than mimlys takes: at most 32,000 characters.
mimlys-start-start = Start
mimlys-start-cancel = Cancel
mimlys-start-hint = Enter starts; Shift+Enter adds a line; Tab/Shift+Tab moves focus; Escape always cancels.
mimlys-card-title = mimlys asks for your approval
mimlys-card-frame = This is mimlys's card, as mimlys wrote it.
mimlys-card-ids = Task { $task } · approval { $approval }
mimlys-card-goal = Goal: { $goal }
mimlys-card-arguments-heading = Every argument, in full, as mimlys gave it
mimlys-card-argument = { $name } = { $value }
mimlys-card-argument-resolved = { $name } = { $value } (resolved: { $resolved })
mimlys-card-reason-heading = The model's reason. Neither mimlys nor Tekstide checked it.
mimlys-card-no-reason = The model gave no reason.
mimlys-card-not-rated = Tekstide does not rate mimlys's actions. What the action does, and whether it can be undone, are mimlys's words, in its card above.
mimlys-card-asked-again = mimlys asked again: this card replaces the one you saw.
mimlys-card-answer-in-terminal = To answer, run one of these in a terminal of your own:
mimlys-card-copy = Copy
mimlys-card-too-large = This card is larger than Tekstide reads. In a terminal of your own: { $command }
mimlys-card-close = Close
mimlys-card-hint-read-only = Tab/Shift+Tab moves focus; Enter activates; Escape always closes.
mimlys-plan-title = mimlys waits for its plan to be approved
mimlys-plan-waits = Tekstide does not answer plans yet. To answer, run one of these in a terminal of your own:
mimlys-question-title = The model asks you a question
mimlys-question-heading = The model's question. Neither mimlys nor Tekstide checked it.
mimlys-question-waits = Tekstide does not answer questions yet. To answer, run this in a terminal of your own:
project-board-mimlys-count = { $count ->
    [one] 1 mimlys task waiting for you
   *[other] { $count } mimlys tasks waiting for you
}
quit-dialog-mimlys-tasks = { $count ->
    [one] 1 mimlys task started from Tekstide goes on under mimlys's daemon. Answer what it asks with mimlys's own commands.
   *[other] { $count } mimlys tasks started from Tekstide go on under mimlys's daemon. Answer what they ask with mimlys's own commands.
}
```

- **Every substituted value is untrusted** and goes through `text_safety::quote_untrusted`, except
  counts, `$seconds` and `$known`: goals, paths, ids, words, mimlys's messages, `$output`, and
  `$pid` as mimlys printed it.
- **The Audit View's two family selectors** each get `[mimlys] mimlys`.

### Tests for Part 1

**Unit:**
- the version parser: `0.16.0` and `1.9.3` are accepted; `0.15.0`, `2.0.0`, `mimlys 0.16`, extra
  text, and no line break are refused;
- the id-shape check;
- the forwarded environment: exactly the named variables, and only the ones that are set;
- the argv, against hostile values:
  - a goal of `--grant=tool:write_file`, of `--scope /`, and one beginning with `-`, each comes after
    `--`;
- the parse of each answer from Q1, Q3, Q4, Q9 and Q11's logs, kept as fixtures;
- a missing field, a wrong type, an unknown state word and an unknown wait kind;
- the escaping of each card field, and of `model_reason` with LF, CR LF, a lone CR, TAB, ESC residue
  and U+202E;
- the shell quoting of a path in the shown commands;
- the cap: a `task show` over 8 MiB is refused, not truncated and parsed.

**Audit:**
- every row shape of the family written and read back through the store;
- `risk_level` not null is refused by the `CHECK`;
- the `4 -> 5` migration of a version 4 fixture, with its rows intact;
- a version 5 store refused whole by the version 4 reader, by its existing gate.

**Shell:**
- `Ctrl+Alt+I` opens the surface;
- nothing runs before *Start a task…*;
- the confirmation comes first, then the version, the tier and the daemon, each refusal shown;
- in a Restricted project, starting is refused;
- the card opens only from the surface;
- the asked-again path moves focus to the first control;
- a reload that changes `[mimlys]` stops following, and says so on each row;
- closing the project stops following;
- the quit question adds its line, and is not opened by a followed task alone.

**End to end, against the real mimlys** (`#[ignore]`, run by the CI job below):
- the test starts a daemon itself, in a throwaway `HOME`, data directory and runtime directory,
  with the fake backend;
- Tekstide's runner starts a task whose goal is `--grant=tool:write_file`. `task show` gives that
  literal goal, no extra grant, and `scope.root` equal to the project's canonical path;
- following sees `approval.requested`, and the card read from `task show` has the full id, every
  argument in full, and the reason;
- with no daemon, Tekstide sends nothing and says so;
- **under `serve = "on_demand"`, with the daemon stopped between the check and the command,**
  Tekstide says that mimlys started a new daemon. If you cannot make that race happen reliably,
  test the pid comparison on its own, and say so;
- **the test fails, not skips, when `TEKSTIDE_MIMLYS_BIN` is unset.**

**Ablations, with `ablate.sh`, each red on its own test:**
1. the goal placed before `--`;
2. `risk_level` allowed to be not null for the family;
3. the asked-again path keeping focus where it was;
4. `HOME` dropped from the forwarded environment (the end-to-end test).

### The CI job

A new job in `ci.yml`, Linux only, which holds no secret:
1. **download** `mimlys-0.16.0-x86_64-unknown-linux-gnu.tar.gz` from the `0.16.0` release;
2. **check its SHA-256** against the value pinned in the workflow,
   `413cedd1ef896f309416e5ca97e269ee8681ee919064a57e28c6bb3f92528e25` (review 770's attestation
   subject and `SHA256SUMS` line). Fail on any other value;
3. **check its attestation:** `gh attestation verify <archive> --repo nabbisen/mimlys`, with the
   job's own `GITHUB_TOKEN`. Fail if it fails;
4. **only then unpack it,** into a directory of its own, and run the ignored end-to-end tests with
   `TEKSTIDE_MIMLYS_BIN` set.

**The job runs on every push, like the gate.** mimlys is not a Cargo dependency, so the licence
gate and the advisory check do not see it. Tekstide distributes nothing of it (RFC-082, V2).

## Part 2 (review 773): answer

### 1. The card's controls

- **Three buttons,** in this order: **Approve**, **Reject**, **Reject and halt**.
- **A note field,** optional, at most 500 code points as mimlys counts (Q8).
  - A counter shows the count.
  - **Over 500, all three buttons are off,** and the too-long line shows. Tekstide never cuts a
    note.
- **Focus starts on the note field,** never on a decision. `Escape` always cancels, deciding
  nothing.
- **In a Restricted project,** the buttons are not there. The untrusted line and the commands show
  instead, as in Part 1.
- **Part 1's commands and *Copy* buttons stay under a heading** in a trusted project, for those
  who prefer the terminal.

### 2. Sending a decision

1. **Check the daemon** (*Settled* 2). If it is not running, send nothing, record nothing, and show
   the daemon line.
2. **Write the `authorized` row** (*The audit*, Part 1).
   - If it cannot be written, do what command approval does when its own `authorized` record cannot
     be written. Say which that is, and where.
3. **Run the decision,** with the full `approval_id` of the card on screen when the button was
   pressed:
   - `approve <task> --approval=<id> [--note=<text>]`;
   - `reject <task> --approval=<id> [--note=<text>]`;
   - `reject <task> --approval=<id> [--note=<text>] --halt`.

   **Only one decision is in flight at a time.** The buttons are off while one is sent, and the
   sending line shows.
4. **Read the answer:**
   - **exit 0:** close with `applied`, and show the done line;
   - **error kind `state`, either form** (Q4 with a new id, Q5 without): close with `blocked`,
     `decided_elsewhere`. Show the elsewhere line, then read `task show` again, and show what the
     task waits for now;
   - **any other error:** close with `failed`, `runtime_failure`. Show mimlys's message, escaped;
   - **the deadline, unreadable output, or a wait that failed:** close with `failed`,
     `outcome_unknown`. Show the unknown line, and read `task show` again.
5. **Check the daemon's pid again** (*Settled* 2).

### Strings for Part 2, word for word

```
mimlys-card-approve = Approve
mimlys-card-reject = Reject
mimlys-card-reject-halt = Reject and halt
mimlys-card-note-label = Note for the model (optional)
mimlys-card-note-count = { $count } of 500 characters
mimlys-card-note-too-long = The note is longer than mimlys takes. Shorten it to 500 characters.
mimlys-card-cancel = Cancel
mimlys-card-hint = Tab/Shift+Tab moves focus; Enter activates; Escape always cancels.
mimlys-card-terminal-heading = Or answer in a terminal of your own:
mimlys-card-untrusted = This project isn't trusted, so Tekstide does not answer for it. To answer, run one of these in a terminal of your own:
mimlys-decision-sending = Sending your answer to mimlys…
mimlys-decision-done = { $decision ->
    [approve] Approved.
    [reject] Rejected.
   *[reject-halt] Rejected, and the task halted.
} mimlys has your answer.
mimlys-decision-elsewhere = This request was answered elsewhere, or asked again, so your answer decided nothing. This is what the task waits for now.
mimlys-decision-unknown = mimlys did not answer in time, so Tekstide does not know whether your answer was taken. This is what the task shows now.
```

`mimlys-refused` from Part 1 shows any other refusal.

### Tests for Part 2

**Unit:**
- the note's count in code points: 500 `U+1F600` are accepted, 501 are refused, and 250 `e` +
  `U+0301` pairs plus one `e` are refused;
- a note of `--halt` is passed as `--note=--halt`;
- the decision's argv for each button.

**Shell:**
- focus starts on the note field;
- over 500, every button is off;
- one decision at a time;
- each closing outcome writes its row and shows its line;
- an `authorized` row that cannot be written follows command approval's rule;
- no buttons in a Restricted project.

**End to end** (the CI job):
- approve completes the action, and the closing row is `applied`;
- **a grant from a second process, then approve with the old id:** `blocked`, `decided_elsewhere`,
  then the new card is shown;
- **two decisions at once from two runners:** exactly one `approval.decided`, and the other is
  `decided_elsewhere`;
- **a note of `--halt` on approve:** mimlys's `approval.decided` carries that note, and the task is
  not halted;
- reject and halt halts the task.

**Ablations, each red on its own test:**
1. the decision sent with the id read when the dialog opened, not the one on screen;
2. a `state` refusal closed as `failed`;
3. the note passed as two arguments.

## Captures, for each part

Use a nested niri and throwaway state, with the real mimlys from its checked archive on the fake
backend.
- **Part 1:**
  - the surface with one task waiting;
  - the Start dialog with the tier line;
  - the card at 100% and 150%, with a long argument scrolled;
  - the asked-again card;
  - a plan waiting;
  - the daemon-not-running line;
  - the quit question with its new line.
- **Part 2:**
  - the card in a trusted project, focus on the note;
  - the note over 500;
  - the elsewhere line after a grant from a terminal;
  - the card in a Restricted project.

## Evidence, for each part

- the changed files;
- the tests, named;
- the ablations, each log read for compile errors first;
- `cargo fmt --check`, clippy, and the tests of both crates, through the heat guard, with each run's
  duration and peak;
- `cargo doc` with CI's flags;
- CI at the full sha, every job run, **the new job included**;
- **Part 1 only:** the poll's measured cost (*Following*), and the list of readers of the audit
  store (*The audit*);
- **for me:** what the book must now say. I write the configuration's `[mimlys]` section, the
  mimlys page's new part, the privacy page's audit lines, the keyboard reference, *What works
  today* and the CHANGELOG.
