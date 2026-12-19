<img src="https://raw.githubusercontent.com/nabbisen/tekstide/main/assets/tekstide-logo.png" alt="Tekst IDE" width="160">

# Tekst IDE

![Status](https://img.shields.io/badge/status-early--implementation-orange)
[![license](https://img.shields.io/crates/l/tekstide.svg)](https://github.com/nabbisen/tekstide/blob/main/LICENSE)
[![crates.io](https://img.shields.io/crates/v/tekstide.svg?label=tekstide)](https://crates.io/crates/tekstide)
[![docs.rs](https://img.shields.io/docsrs/tekstide?version=latest)](https://docs.rs/tekstide)
[![Dependency Status](https://deps.rs/crate/tekstide/latest/status.svg)](https://deps.rs/crate/tekstide)
[![crates.io](https://img.shields.io/crates/v/tekstide-core.svg?label=core)](https://crates.io/crates/tekstide-core)
[![docs.rs](https://img.shields.io/docsrs/tekstide-core?version=latest)](https://docs.rs/tekstide-core)
[![Dependency Status](https://deps.rs/crate/tekstide-core/latest/status.svg)](https://deps.rs/crate/tekstide-core)

Tekst IDE (`tekstide`) is a local-first, multi-project workbench for supervising terminal-based AI development workflows.

**Documentation: [the Tekstide book](https://nabbisen.github.io/tekstide/).** Start with
[What works today](https://nabbisen.github.io/tekstide/users/what-works-today.html), which states the limits as plainly as the
capabilities.

## What it looks like

The Project Board: every project you have opened, what each one is allowed to do, and what it is
doing right now. A project starts **Restricted** — the chips under it are the automations Tekstide
refuses to run until you grant trust, named individually rather than summarised.

<img src="https://raw.githubusercontent.com/nabbisen/tekstide/main/assets/screenshots/project-board.png" alt="Tekstide's Project Board, showing one project with its trust state, counts, and the automations blocked until trust is granted" width="860">

Inside a project: the file tree stays beside whatever you are doing, and terminals run in the same
window. `Ctrl+Alt+M` switches the main area between the editor and the terminals; the explorer does
not go away when you do.

<img src="https://raw.githubusercontent.com/nabbisen/tekstide/main/assets/screenshots/workspace.png" alt="A Tekstide project open, with the file explorer on the left and a running terminal on the right" width="860">

*Both screenshots are from `0.36.0`, taken against a throwaway demo project.*

## What it does

- **Several projects at once**, each with root-bound file access, a read-only explorer that
  watches the disk, a text editor with undo/redo that will not silently overwrite a file changed
  on disk, and its own tab.
- **Real terminals per project**, behind a conservative output-security policy, with a confirmation
  dialog for any multi-line paste.
- **AI CLI runs under workspace trust.** A project starts Restricted, and launching an AI CLI takes a
  deliberate grant. Each run's output is captured to a bounded local transcript.
- **Review what a run changed**: the files it touched, and their content as it is now.
- **A durable local audit trail** of trust decisions, terminal sessions, refused pastes, and more.

## What it does not do yet

It is early. Read these before relying on it:

- **Linux, and macOS on Apple Silicon.** macOS is verified by its full test suite and a rendered
  window capture on real hardware in CI; no human has interactively used it yet.
- **No screen-reader support**, for the life of the `iced` substrate decision.
- **The real Claude Code CLI has never been exercised by this project's tests.** Every automated
  proof uses a controlled test executable.
- **Command approval is reachable from configuration, and still not useful to most people.** A
  profile can declare `adapter = true` to speak Tekstide's own approval protocol, but no shipping
  AI CLI does — only this project's own test adapter does — and the model is cooperative, not
  enforced: Tekstide does not intercept execution.
- **No before/after diff** — the change model exists; nothing renders it yet. Terminal input
  latency is not verified against its target.

The full list, with the reasons, is [What works today](https://nabbisen.github.io/tekstide/users/what-works-today.html). Deferred
work is tracked in [Deferred work](https://nabbisen.github.io/tekstide/contributors/future-work.html).

## Quick Start

To supervise an AI CLI run you need an AI CLI of your own — the built-in profile runs `claude`
(Claude Code), looked for in `$HOME/.local/bin`, `/usr/local/bin` and `/usr/bin` (macOS also
`/opt/homebrew/bin`). Everything else — projects, explorer, editor, terminals — works without one;
[Getting started](https://nabbisen.github.io/tekstide/users/getting-started.html) has the detail.

The installer below installs one binary to `$HOME/.local/bin/tekstide` and touches nothing else —
no shell rc edit, no `sudo`, no repository added. Linux x86_64, or macOS on Apple Silicon; see
[What works today](https://nabbisen.github.io/tekstide/users/what-works-today.html) for every
other platform's status.

```sh
curl -fsSL https://raw.githubusercontent.com/nabbisen/tekstide/main/install.sh | sh
tekstide /path/to/project
```

Arch Linux users can build the `PKGBUILD` in
[`packaging/aur/`](https://github.com/nabbisen/tekstide/tree/main/packaging/aur) (not yet
published to the AUR itself). `cargo install` and
the step-by-step verified form are documented **equivalents**, not a safer choice, since every form
here fetches code from the same server:

```sh
cargo install tekstide
```

The step-by-step form, verified by hand instead of by the script: on Linux, the asset is
`tekstide-x86_64-linux`; on macOS (Apple Silicon), `tekstide-aarch64-macos`, verified with
`shasum -a 256 -c` instead of `sha256sum -c`.

```sh
curl -LO https://github.com/nabbisen/tekstide/releases/latest/download/tekstide-x86_64-linux
curl -LO https://github.com/nabbisen/tekstide/releases/latest/download/tekstide-x86_64-linux.sha256
sha256sum -c tekstide-x86_64-linux.sha256
mkdir -p ~/.local/bin
install -m 755 tekstide-x86_64-linux ~/.local/bin/tekstide
```

Unlike the installer, these steps do not check whether `~/.local/bin` is on your `PATH`. If typing
`tekstide` answers `command not found`, add it yourself (for example
`export PATH="$HOME/.local/bin:$PATH"` in your shell's startup file), or run
`~/.local/bin/tekstide` directly.

`tekstide` with no argument opens an empty Project Board with a field to type or paste a path into,
and a **Browse...** button for choosing a folder. A project you opened before is remembered on the
board. You can open several at once:

```sh
tekstide /path/to/project /path/to/another
```

`tekstide --help` prints usage and every key binding. More in
[Getting started](https://nabbisen.github.io/tekstide/users/getting-started.html).

### Building from a checkout

```sh
cargo run -p tekstide
cargo run -p tekstide -- /path/to/project
```

## Keys worth knowing first

| Binding | Action |
| --- | --- |
| `Ctrl+Alt+P` | Open the Project Board |
| `Ctrl+Alt+T` | Launch a terminal in the active project |
| `Ctrl+Alt+M` | Toggle Content / Terminal mode |
| `Ctrl+Alt+U` | Open Workspace Trust for the active project |
| `Ctrl+Alt+K` | Open the keyboard reference, from anywhere |

On macOS, press ⌘ wherever this table says `Ctrl`. Everything else is in `tekstide --help`, the
in-app Help modal, and the
[Keyboard reference](https://nabbisen.github.io/tekstide/users/keyboard-reference.html).

## Local data and privacy

Tekstide is local-first: **it does not send project data anywhere.** It writes under
`$XDG_STATE_HOME/tekstide` (`~/.local/state/tekstide` if `XDG_STATE_HOME` is unset):

- **`recent-projects.json`**: the projects you opened, and a display-only hint of their trust state;
- **an audit store**, created the first time you open a terminal;
- **transcripts of AI CLI runs**, containing whatever the AI CLI printed — **including anything it
  quoted from your files.** Plain terminals are not recorded. Capture is bounded: 32 MiB per
  transcript, 256 MiB per project, 1 GiB overall;
- **a small record beside each transcript (`run.json`)**: the run's id, profile, prompt summary,
  timestamps and ids, and the classification and notes you write on it — no output. It is what lets a
  reopened project list its earlier runs.

Trust Settings (`Ctrl+Alt+U`) can decline capture for a project's future runs and purge its
transcripts **and their run records**, including those from earlier runs. Purge leaves two kinds of file in place: a
transcript that was still being written when the project opened, and transcripts whose project is no
longer in the recent list. **Deleting the `transcripts/` directory removes everything.**

Transcripts are also removed **without being asked**: one past the configured retention age
(`transcript_retention_days`, 30 by default) is deleted when you open its project or launch an AI CLI
run in it. Nothing runs on a timer. The project board says what was removed. **Retention removes the
transcript and leaves the run's record**, which holds your notes; a purge removes it.

A report you **export** from the AgentRun Report is written where you say, as a new file, and is then
outside Tekstide's reach: purging does not remove it.

What each file can contain, and how to remove it:
[Local data and privacy](https://nabbisen.github.io/tekstide/users/local-data-and-privacy.html).

## Configuration

`$XDG_CONFIG_HOME/tekstide/config.toml` (or `~/.config/tekstide/config.toml`) is optional. You can
rebind the keyboard shortcuts, set the colors, the font family and sizes, how much scrollback a
terminal keeps, and whether the file explorer draws the files Git says are ignored; a value that would make the window's own text unreadable, or a terminal too large, is not used (the terminal's text colors are fixed for a dark background, and not measured),
and the Project Board says which and why. AI CLI profiles and their limits are settable too, and
nothing a configuration file defines runs without a deliberate act. **A project can never supply
configuration** — only the file in your own configuration directory is read. `Ctrl+Alt+C` applies a
change without a restart. See
[Configuration](https://nabbisen.github.io/tekstide/users/configuration.html).

## Project

- [Changelog](https://github.com/nabbisen/tekstide/blob/main/CHANGELOG.md): what shipped in each release, and what each release does not do.
- [Roadmap](https://github.com/nabbisen/tekstide/blob/main/ROADMAP.md) and the [RFC index](https://github.com/nabbisen/tekstide/blob/main/rfcs/README.md).
- [Contributing](https://github.com/nabbisen/tekstide/blob/main/CONTRIBUTING.md): the gate, the RFC lifecycle, and the evidence conventions.

Licensed under the terms in [LICENSE](https://github.com/nabbisen/tekstide/blob/main/LICENSE); see also [NOTICE](https://github.com/nabbisen/tekstide/blob/main/NOTICE).

The licence of every Rust crate Tekstide can be built with is checked in CI with `cargo-deny`,
against an allow-list of permissive licences and MPL-2.0; GPL and LGPL are refused. Security
advisories are checked with `cargo-deny` whenever the dependencies change, and for every release
candidate.
Bundled assets and C sources are listed by hand in `NOTICE`.
