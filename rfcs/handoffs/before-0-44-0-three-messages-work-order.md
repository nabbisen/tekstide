# Work order: three messages that tell users something untrue, before `0.44.0`

*Ordered 2026-12-20. The owner's decision D11 (`open-items-for-the-owner.md`): fixed before `0.44.0`.
I confirmed each one by reading the code, while preparing the text from review 753. **The freeze is
lifted for exactly these changes.** The commit that lands them becomes the frozen commit. Request
755, one for all three.*

## 1. `agent_run_limit` counts runs that have ended

**Now:**
- `ProjectSession`'s launch check (`session.rs:834`) compares `self.agent_runs.len()` with the limit.
  `agent_runs` is never pruned in a session.
- So every run started since the project was opened counts, finished ones included.
- The refusal says *"Agent run limit reached ({ $limit } running) — close one to start another."*
  Closing does not help; only reopening the project does.

**Required:**
- **The limit counts runs that are still active, by `agent_run_status_is_active`,** the rule the quit
  question already counts (`quit_inventory`). One definition of a running agent run, not a second.
- **The refusal's text stays true as it is.** Check it reads so: *"({ $limit } running) — close one"*
  is now what the check does.
- **A published-crate behaviour change** (`tekstide-core`). Say so in the request; the changelog is
  mine.

**Tests:**
- With a limit of 1:
  - a second launch is refused while the first run is active;
  - it is allowed once the first has ended (`Completed`, `Failed` and `Cancelled` each);
  - a `ReviewReady` run does not count.
- The ablation: put back `agent_runs.len()`, and the *"allowed once ended"* test goes red.

## 2. After a failed reload, the board says *"defaults in force"*

**Now:**
- The line is `project-board-configuration-ignored`: *"Configuration: ignored, defaults in force.
  The problem is at { $key }."*
- At startup that is true.
- After a reload that fails, `reload_configuration` (`shell.rs:13160`) keeps the store's `current`,
  so the settings from before the reload stay in force, but the board says *"defaults in force"*.

**Required:**
- **A failed reload shows its own line, and the startup line is unchanged.** Exact text, new key
  `project-board-configuration-reload-ignored`:

  ```
  Configuration: the file was not reloaded. The settings from before stay in force. The problem is at { $key }.
  ```
- Record which one happened where the diagnostic is stored, so the board cannot pick the wrong line.
- Comment the new key like its neighbours.

**Tests:**
- A bad file at startup shows the startup line.
- A good file, then a bad file reloaded, shows the reload line, and the settings from the good file
  are still in force.
- The ablation: always pick the startup line, and the reload test goes red.

## 3. On macOS, a too-long socket path gives advice that cannot help

**Now:**
- `agent-run-launch-refused[approval-socket-path-too-long]` says *"…Set XDG_STATE_HOME to a shorter
  path and try again."*
- On macOS the approval socket is under the per-user temporary folder, not under `XDG_STATE_HOME`
  (`channel_dir_under`, `#[cfg(target_os = "macos")]`, `approval/channel.rs`).

**Required:**
- **On macOS, the refusal names what decides the path there.** New key
  `agent-run-launch-refused-socket-path-macos`:

  ```
  Couldn't start: the path of your temporary folder is too long for the approval socket. Start Tekstide with TMPDIR set to a shorter path, and try again.
  ```

- **First, confirm the advice is true. Report what you found before using the text.** The macOS
  directory must come from `std::env::temp_dir()`, which reads `TMPDIR` when it is called.
  - If the path is decided some other way, stop, and report what decides it.
  - If it is so, a test on macOS shows that setting `TMPDIR` changes the socket directory. That runs
    on CI's macOS runner.
- **Linux's text is unchanged.** The choice between the two texts is made where the platform is
  already known, with `cfg`. Do not decide it by reading an environment variable.

**Tests:**
- The macOS text is used on macOS and the Linux text on Linux. Each is a `cfg`-gated test.
- The `TMPDIR` test above.

## Not in this order

- **The book, and the changelog entries, are mine.**
- **Nothing else enters `0.44.0`.**

## Checked against the owner's philosophy

- **Not misunderstood:** each message says what is true, and its advice works.
- **Clean:**
  - item 1 reuses the one rule for an active run, rather than adding a second;
  - item 2 records the fact the board needs, rather than guessing it;
  - item 3 decides by platform at compile time, where the platform is already known.
- **Safe:** no limit is loosened beyond what its own words promised. The configuration rules are
  unchanged.
