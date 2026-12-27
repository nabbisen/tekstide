# Work order: an AI CLI run's terminal can be seen and typed into

**Ordered 2026-12-27, by the reviewer, after review 770.** One review request: **771**. This comes
before RFC-082's slice A: every AI CLI profile depends on it, and mimlys's does too.

## The defect, confirmed by reading

`Ctrl+Alt+A` starts an AI CLI run whose terminal is never shown.
- `attempt_prepared_agent_run_launch` pushes the run's pane, but never assigns it a visible slot,
  so it keeps the `Hidden` a session starts with (`domain/terminal.rs:94`).
- Keystrokes go to the `Primary` session only (`shell.rs`, `active_terminal_focus`).
- The session bar's entries are text, not controls.

So the run's terminal can be neither seen nor typed into.
- **An interactive AI CLI cannot be used at all.** Every real one is interactive.
- The book says the run is "in a project-owned terminal", which reads as one you can use.
- **A second plain terminal hides the first, and the same is true of it:** nothing brings a hidden
  terminal back.

Found in review 770 (`.git-exclude/release-evidence/rfc-082-770/shots/p1-12-card-in-terminal.png`,
`p1-14-typed-v-in-terminal-mode.png`).

## What to build

1. **An AI CLI run's terminal is shown and takes the keyboard at launch,** exactly as `Ctrl+Alt+T`'s
   terminal does:
   - it becomes `Primary`, and the session that held `Primary` becomes `Hidden`, as today;
   - the project shows its terminal, as `Ctrl+Alt+T` does.
2. **Any terminal of the project can be brought back,** by keyboard and by pointer.
   - **Two actions, rebindable:**
     - `next_terminal`, `Ctrl+Alt+PageDown`;
     - `previous_terminal`, `Ctrl+Alt+PageUp`.
   - Each makes the next or previous session, in the session bar's order, `Primary`, and wraps
     around. With one session or none, they do nothing.
   - **The session bar's entries become buttons** that make their session `Primary`.
   - An exited session can be brought back too, to read what it printed.
3. **"Grant Trust…" in `Ctrl+Alt+U` is reachable by `Tab`.** Today only a pointer reaches it.
4. **The first-launch confirmation for a bare command** says `found on:`, which is false: those are
   the places Tekstide will look, and nothing was found yet. The text is also hard-coded English in
   `configured_profile_resolved_executable`.
   - It becomes an `en.ftl` message, word for word:
     ```
     { $command }, looked for in { $searched }
     ```
   - **After "Launch it", a refusal must be seen.** Review 770 saw no message on screen after a bare
     `mimlys` was not found. Find where `agent_run_launch_notice` is drawn, and make it visible from
     wherever a launch can be started. Say where that was.
5. **The AgentRun report shows a transcript's line breaks as line breaks.**
   - An LF, or a CR followed by an LF, is a new line.
   - Every other control character stays a visible marker, a lone CR included.

   Today each break shows as `<U+000D><U+000A>`, so a whole card is one run-on paragraph
   (`p1-13-agentrun-report.png`).

## Strings

- The two new actions in the keyboard reference, word for word:
  - `keyboard-help-next-terminal` = `Show the next terminal of this project`
  - `keyboard-help-previous-terminal` = `Show the previous terminal of this project`
- The confirmation text above.
- No other text changes.

## Tests

- **A run's terminal is `Primary` after launch,** and a key reaches its process. Use the controlled
  test executable, as today's launch tests do.
- **With three sessions,** next and previous cycle through all three and wrap. With one session,
  nothing happens.
- **A session-bar button makes its session `Primary`.**
- **Tab reaches "Grant Trust…"** in Trust Settings.
- **The confirmation's text:** no `found on`, and the new words.
- **A launch refusal is visible** in each place a launch can start.
- **The report:** LF and CR LF are line breaks; a lone CR, ESC and a bidi control are markers.

**Ablations, with `ablate.sh`, each red on its own test:**
1. the run's terminal is left `Hidden`;
2. next does not wrap;
3. the report escapes LF again.

## Captures

Use a nested niri and throwaway state, with the controlled test executable as the profile.
- the run's terminal shown after `Ctrl+Alt+A`, with typed input echoed in it;
- two terminals, switched by `Ctrl+Alt+PageDown` and by a click;
- Trust Settings with "Grant Trust…" focused by `Tab`;
- the AgentRun report of a run that printed several lines.

## Evidence

- the changed files;
- the tests, named;
- the ablations, each log read for compile errors first;
- `cargo fmt --check`, clippy and the tests of both crates, through the heat guard, with each run's
  duration and peak;
- `cargo doc` with CI's flags;
- CI at the full sha, with every job run;
- **for me:** what changed that the book must say (*What works today*, the keyboard reference).
