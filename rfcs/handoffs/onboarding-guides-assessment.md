---
title: "Are the new-user and installation guides kind and easy enough? — assessment, 2026-11-30"
status: "**Assessment, written at the owner's question on 2026-11-30.** Verdict: **honest and unusually careful; not yet kind.** Six findings, ranked, each with the cheapest fix. Finding 1 is the one that matters: nothing in any user-facing document tells a new user they need an AI CLI, which one, or where it must live — and the in-app failure says only *\"No AI CLI found. Install one and try again.\"* Reviewed at `37412e0`. No guide was edited: these are product documents, so the edits are the dev team's."
target_milestone: "M14"
created: "2026-11-30"
---

# The new-user path, read as a newcomer would meet it

Read in the order a new user actually arrives: `README.md`, then
`docs/src/introduction.md`, then `docs/src/users/getting-started.md`, with the pages they send a
reader to. Measured against the product's own behaviour where a claim could be checked.

**What is already good, stated first because it is unusual.** The install instructions say exactly
what the installer touches (`one binary`, no rc edit, no `sudo`, no repository) and promise to
announce it if that ever changes. Four install forms are offered and the documentation refuses to
call any of them safer than the others, *"since every form here fetches code from the same server"*
— most projects would have sold the manual one as the secure choice. The macOS quarantine step is
explained in advance, with the reason it is expected rather than a fault. `install.sh` itself checks
whether the target directory is on `PATH` and prints what to do when it is not. None of that is
table stakes, and none of it should be lost while fixing what follows.

## Finding 1 — the headline capability has no path a new user can walk

**The product's one-line pitch is supervising AI CLI runs. No user-facing document says you must
already have an AI CLI, which one, or where Tekstide looks for it.**

Measured:

- The built-in profile looks for the command **`claude`**
  (`crates/tekstide-core/src/agent/profile.rs:151`) in `$HOME/.local/bin`, then `/usr/local/bin`,
  then `/usr/bin` on Linux (`:110`); on macOS, `$HOME/.local/bin`, `/opt/homebrew/bin`, then the
  same two.
- When it is absent, the user is told: **"No AI CLI found. Install one and try again."**
  (`crates/tekstide/locales/en.ftl:560`). True, and it names neither the CLI, nor the directories
  searched, nor where to get one.
- `getting-started.md`'s section *"Before an AI CLI run will start"* covers **trust** only. It ends
  *"With trust granted, `Ctrl+Alt+A` launches an AI CLI run"* — which is not what happens if no
  `claude` is on those paths.
- The only mentions of Claude Code in user-facing text are a **limitation** — *"The real Claude Code
  CLI has never been exercised by this project's tests"* (`README.md:55`,
  `what-works-today.md:158`) — so a reader learns the name of the tool they need from a sentence
  about test coverage.

A newcomer therefore installs cleanly, opens a project, grants trust through two deliberate acts,
presses `Ctrl+Alt+A`, and is told to install something unnamed. Every step before the last one is
well documented; the step that makes the product the product is not documented at all.

**Cheapest fix, and it is small:** one short *Prerequisites* block in `getting-started.md` before
*Install* — the product supervises an AI CLI you install yourself, the built-in profile looks for
`claude` on these paths, here is where Claude Code comes from, and a configuration file can point at
a different one. Then extend the in-app string to name the command and the directories it searched:
the message has the profile in hand, so it can say what it looked for. **A refusal that names what
it wanted is the difference between a dead end and an instruction.**

## Finding 2 — the cautious reader gets less help than the trusting one

`install.sh` checks `PATH` and prints *"add it yourself (for example: `export
PATH=...`), or run `$install_dir/tekstide` directly"* (`install.sh:102-108`). Good.

But the **hand-verified form** — the one both guides offer to a reader who would rather not pipe a
script into `sh` — ends at `install -m 755 tekstide-x86_64-linux ~/.local/bin/tekstide`
(`README.md:98`, `getting-started.md:44`) and says nothing about `PATH`. Neither guide mentions
`PATH` anywhere; the word appears in no user page.

So the reader who takes the careful route, on a distribution that does not put `~/.local/bin` on
`PATH`, types `tekstide` and meets `command not found` — with no guide to tell them why, while the
reader who piped to `sh` was told exactly what to do. **The inversion is backwards from the
documentation's own instincts**, which elsewhere go out of their way not to reward trusting the
script.

**Fix:** one line after the manual steps, matching what the installer already says.

## Finding 3 — the limits arrive before the way in

`README.md` reaches **Quick Start at line 67**. Before it: eight badges, a one-sentence
description, two screenshots, five capability bullets, and then *"What it does not do yet"* — six
bullets and seventeen lines of limitation, including *"no human has interactively used it yet"* and
*"still not useful to most people"*.

Every one of those statements is true and this project is right to publish them. But a reader
deciding whether to spend five minutes meets the case against the product before the command that
would let them try it, and the honesty is cheapest to accept **after** someone has seen the thing
work.

**Fix, which costs no honesty:** move `## Quick Start` above `## What it does not do yet`, and leave
a one-line pointer where it was (*"It is early — the limits are below, and worth reading before you
rely on it"*). Nothing is deleted, nothing is softened, and the limits still precede any claim of
fitness for real work.

## Finding 4 — two different "start here", and the recommended one is a reference chapter

`README.md:16-18` sends a new reader to **What works today** — a 329-line chapter whose own second
paragraph is *"Read the limits as closely as the capabilities"*. `introduction.md:50` sends the same
reader to **Getting started**. Both are defensible; together they are a fork with no signpost, and
the README's choice points a first-time visitor at the densest page in the book.

**Fix:** make the README's "start with" line point at Getting started for *using* it and keep What
works today as the second sentence, which is also what `introduction.md` already does.

## Finding 5 — there is no first five minutes

Both guides are organised as reference sections — Install, paths, keys, trust, building. Neither
walks a reader through one successful first session: open a folder, see the board, notice the
project is Restricted, grant trust, launch a terminal, know it worked. There is no statement of what
success looks like, so a reader cannot tell a working install from a half-working one.

**Fix:** a short numbered walkthrough at the top of `getting-started.md`, five steps, ending in an
observable result. The material already exists on the page; what is missing is the order and the
"you should now see…".

## Finding 6 — nothing says the product is useful without an AI CLI

The framing is AI-CLI-first from the first sentence of every document. The capability list does lead
with projects, explorer, editor and terminals, but **no page says plainly that it is worth running
without an AI CLI at all** — and after finding 1's dead end, a newcomer without `claude` has every
reason to conclude the application is not for them.

**Fix:** one sentence in *Prerequisites* — the editor, explorer and terminals work with no AI CLI
installed; the AI CLI is what the agent-run features need.

## What Flathub changes, now that it is the chosen channel

The owner is proceeding with Flathub publication. That changes **who** these guides are written for,
and it sharpens finding 1 rather than adding a new one:

- **The audience stops being developers.** Every install form documented today assumes a terminal:
  `curl | sh`, `cargo install`, `install -m 755`, `cargo run -p tekstide`. A reader who arrives from
  a software centre has installed nothing by hand and will not be helped by any of the four.
- **Finding 1 gets harder, not just more important.** Per
  [`flathub-distribution-assessment.md`](./flathub-distribution-assessment.md), inside a Flatpak
  `$HOME/.local/bin` and `/usr/bin` resolve **inside the sandbox**, so the host's `claude` is not on
  any path the built-in profile searches. Whatever the guides end up saying about installing an AI
  CLI, the sandboxed answer is a different answer — and it depends on the permission question that
  assessment says to settle with Flathub first.
- **The AUR pointers are about to be wrong.** `README.md:79-81` and `getting-started.md:24-27` still
  offer the `packaging/aur/` PKGBUILD. Neither sentence is false today (both say it is not published
  to the AUR), but AUR support is withdrawn and the PKGBUILDs' own fate is still the owner's open
  question. Whoever adds a Flathub section should settle those two paragraphs in the same change.

**Recommendation:** do findings 1 and 2 now — they are small, they are not about Flathub, and
finding 1 is a dead end in the product's main path today. Hold the rest for the change that adds the
Flathub section, so the guides are restructured once for the audience they will actually have.

## What this assessment did not do

It edited no guide. `README.md` and everything under `docs/src/` are product documents: this is a
review for the dev team to act on, not a rewrite. It also did not touch `packaging/aur/*` or the
in-app string in `en.ftl`, both of which finding 1 proposes changing.
