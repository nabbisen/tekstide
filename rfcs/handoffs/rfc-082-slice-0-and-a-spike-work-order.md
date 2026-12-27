# Work order: RFC-082, slice 0's facts and slice A's spike

**Ordered 2026-12-27, by the reviewer.** Read first:
- `rfcs/accepted/082-extensions-and-mimlys-the-first.md`, all of it. Its last three sections
  (*Verified on acceptance*, *Revised by the mimlys team's answer*, *mimlys 0.16.0 released*) are
  the design as it stands.
- mimlys's `docs/src/reference/cli.md` and `configuration.md`, in the owner's copy at
  `.git-exclude/projects/mimlys`, tag `0.16.0`.

**Both parts are one review request, 770. Neither writes product code.** Scripts and logs stay in
`.git-exclude/release-evidence/rfc-082-770/`. The book page is mine: give me facts, not text.

## How to run mimlys

- **mimlys 0.16.0 from its release archive for Linux,** checked against `SHA256SUMS` and with
  `gh attestation verify <archive> --repo nabbisen/mimlys` before anything is unpacked. Say both
  results.
  - Not `cargo install`: CI will pin the archive (RFC-082, V2), and the spike measures what CI will
    run.
- **The scripted backend:** `kind = "fake"`, so no model runs and the machine stays cool. If the
  fake cannot produce something a question needs, say so; do not run a real model.
- **Throwaway everything:** `HOME`, the XDG directories, mimlys's data directory, and the project.
  The real store and the real daemon must never be touched.
  - Every process you started is gone at the end. Say so, by pid.

## Part 1: slice 0's facts (for the book page *mimlys in a Tekstide terminal*)

Run mimlys as an AI CLI profile in a Tekstide terminal: a nested niri, a throwaway state, and
today's `main`.
1. **The smallest configuration that works:** an `[agent.profile.<id>]` whose `command` is the
   **absolute path** (RFC-082 V1).
   - Does `mimlys-worker` have to sit beside `mimlys`? What does Tekstide's path rule do to it?
2. **mimlys's approval prompt in Tekstide's terminal:**
   - does each key it offers work;
   - is the card drawn whole at 80 columns.

   One screenshot of the card.
3. **In an untrusted project,** what stops it, and what the user sees.
4. **The quit question with a task waiting for approval:** what it counts and says, and what is left
   of the task afterwards (`task show --json`). Do this once embedded and once through a daemon.

## Part 2: slice A's spike: twelve questions, answered by running

For each answer, give the command, its exit code, and **the JSON exactly as printed.** The ids are
synthetic, so nothing needs hiding.

1. **Starting:**
   - `mimlys run --detach --json` and `task new --json`: what each prints, and what each needs;
   - **does `--detach` require a daemon,** and does `serve = "on_demand"` start one by itself?
2. **An embedded task without a terminal:**
   - can one be driven by `task new`, then `approve`, then `task resume`, with no daemon at all;
   - where is it asked: is it ever asked in no place, or in two?
3. **Seeing a request:**
   - `events <task> --follow --json`: the `approval.requested` line;
   - `task show <task> --json`: `pending_approval` whole, with `approval_id`, `rendered`,
     `model_reason`, `arguments`, the declared effect and whether it can be undone.
   - **Which of the two is the source of truth** for the card shown, and can they disagree in time?
4. **A stale card:**
   1. make a request be asked again under a new id, by a grant from a second shell;
   2. then `approve <task> --approval <old id>`.

   Give the `state` document, its `detail.approval_id`, the exit code, and that no event was
   written. **Pass the full id, never a prefix.**
5. **The first answer wins:** two `approve` calls with the same id, at once. What each prints.
6. **The follower's cost:** one `events --follow --json` per waiting task.
   - Resident memory, idle CPU over 60 s, and open descriptors, for 1 and for 10 tasks.
   - **Does the follower exit by itself** when its task ends, and when the daemon restarts or
     stops?
7. **What `rendered` and `model_reason` can carry:**
   - make the fake model put an ANSI escape, a bidi control, a newline and a 10 000-character
     argument into a call;
   - what reaches `rendered`, `model_reason` and `arguments`, byte for byte;
   - **does mimlys sanitize any of it?** Tekstide must show it unchanged *and* safely, so this
     decides the dialog's rendering.
8. **The note:** is the 500 limit characters or bytes? What does 501 do?
9. **Plan-first tasks:**
   - a task created with `--plan-first`: `pending` and `plan` in `task show --json`, and
     `approve --plan VERSION`;
   - **is a plan a second kind of card** the dialog would have to show?
10. **Quitting, measured (RFC-082, V5):**
    - embedded: the fake model made to take 10 s on a step, then the first stop signal, and what is
      left after 3.2 s, Tekstide's sweep;
    - served: the client killed while the task waits, and what mimlys's own commands then show.
11. **The version:**
    - `mimlys --version` and `status --json`: the exact field Tekstide reads to refuse anything
      before 0.16 (V7);
    - what an older mimlys prints for the same call. Use 0.15.0's archive, checked the same way.
12. **The scope:**
    - how `run` and `task new` are told the project;
    - `task show --json`'s `scope`, against the project's canonical path, through a symlinked
      folder (V6).

## Report

- **Each answer as a fact,** with its evidence's path.
- **The design questions the facts settle,** as facts, not choices:
  - daemon or embedded;
  - one follower per task, or something cheaper;
  - what the dialog must do to `rendered`;
  - whether plans are in slice A.

  I decide them and write slice A's order.
- **What you could not answer, and why.**
- **No CI run is needed** for this request: nothing in the tree changes.
