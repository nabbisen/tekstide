---
title: "The local machine's CPU and heat budget: what this project's own practices cost, and what to move to CI"
status: "**Superseded in its rules by the owner, 2026-11-30**: the Local Machine Resource Rules in `.git-exclude/rules/project-instructions-rust.md` now govern every heavy local run (CI as the full matrix, `nice -n 19`/`ionice -c 3`, half the cores at most, an 85 °C pause / 70 °C resume heat guard, one heavy run at a time). Where this document and those rules differ, **the rules win**. What stays here is what the rules do not say: this project's own conflicts with them, and the measurements. Originally an assessment, 2026-11-30, measured at `0d356f5`."
created: "2026-11-30"
---

# The local machine's CPU and heat budget

The owner relayed a finding from another project on this machine: its dev team kept the CPU near
100% for long stretches, with temperatures near the limit, when CI was available for most of that
work. This document asks the same question of **this** project. **The answer is yes: this project
has done the same thing, and in one recorded case did it on purpose.**

## The machine, measured

- **32 logical cores** (`nproc`).
- **Nothing caps cargo's parallelism.** There is no `.cargo/config.toml` in this repository and none
  in the user's home. So every `cargo build`/`cargo test` here starts up to 32 parallel `rustc`
  jobs, and the test harness runs tests on 32 threads by default.
- **The machine is shared, and it is loaded by others right now.** At the time of writing, the
  largest CPU consumers were a `qemu-system-riscv` process at ~99% of a core and an `xtask` build at
  ~40% — **neither belongs to this repository** (`git ls-files` holds no `xtask`). Each project's
  team sees only its own load, so the pressure stacks without anyone deciding it should.
- Temperature: `Tctl` read **68.9 °C** at a load average of about 2–4. The chip throttles itself
  before it damages itself, so a short peak is not an emergency. **Sustained hours at the thermal
  limit are the problem**: they age the cooling and power components, and throttling silently slows
  the machine, which matters for the next section.

## What this project's own practices cost

**1. A full workspace suite, locally, before almost every review request.** 12 of the last 20 review
requests report one (often with `clippy --all-targets --all-features` as well). CI's `gate` and
`macos-measurement` then run the same suite again on every push. Since every review already waits
for CI and checks its results per job, **the local full run is mostly duplicate evidence**.

**2. Ablations always compile and run the whole workspace.** `rfcs/handoffs/ablate.sh:82` runs
`cargo test --workspace --all-targets --no-fail-fast "$@"`. Extra arguments narrow which tests
*run*, but never what *compiles*. Most ablations ask a narrow question — does this one guard go
red? — and pay for the whole workspace to answer it.

**3. Repeated runs and deliberate synthetic load, locally.** The flake register records the practice
in its own words (`rfcs/handoffs/test-process-leak.md`): *"16 `yes` spinners (load ~9), 25 runs, 0
failures; 40 more spinners (load ~18), 20 more runs, 0 failures"*. That is up to 40 busy-loop
processes held across 45 full-suite runs. It also records 13-, 15-, 17- and 20-run repetitions of
the full suite. **This is the most heat-intensive thing anyone can do to a CPU, and it was done on
purpose.**

It was also **ineffective**. The same record says those 45 runs *"produced zero reproductions"*, and
concludes that *"CPU contention alone does not reproduce it"*. The heat bought no evidence.

**4. Release builds and measurement harnesses.** `cargo run --release` for the
`052-file-explorer` harness, the editor-latency baselines (100,000-line fixtures), and the
explorer's hostile fixtures (100,000-entry directories). Legitimate when a measurement is the
deliverable, and every one of them is a full release build plus a sustained workload.

**5. The reviewer drives some of this — me.** My reviews have required ablations, re-runs and fresh
measurements, and they never said where to run them or how narrowly. Where I re-verified locally,
I mostly ran a single named test (`cargo test -p tekstide --bin tekstide agent_run_launch_refusal`
at review 717), but a review demand without a budget invites the full-workspace version.

## The part that matters beyond heat: evidence taken on a loaded machine is wrong

This project's guards include wall-clock measurements: latency ceilings, the explorer's breadth
ratio, and containment timing. **A measurement taken while another project's `qemu` holds a core,
or while the chip is throttling, measures the machine, not the code.** The macOS breadth-ratio
retirement (review 714) already showed load pushing both noise and signal in opposite directions
until no bound could separate them. On this machine the same thing happens invisibly: nobody
records what else was running.

So respecting the CPU and getting valid evidence turn out to be the same rule: **heavy and timing
work goes where the conditions are known.**

## Since written: the owner's rules govern, and what they leave to this project

The owner answered this document the same day with rules, not a decision on each recommendation:
`.git-exclude/rules/project-instructions-rust.md`, *Local Machine Resource Rules*. **They govern;
the recommendations below are kept as the reasoning that preceded them.** How they line up:

| here | the rules | difference |
|---|---|---|
| R1, cap at 8 jobs machine-wide | **half the cores at most** per heavy run, via `CARGO_BUILD_JOBS`/`-j` and `RUST_TEST_THREADS`/`--test-threads` | **16 on this machine**, set per run rather than in `~/.cargo/config.toml`. R1's number is withdrawn. |
| R1, "`nice` is no substitute" | `nice -n 19` **and** `ionice -c 3`, **plus** the core cap | consistent: priority for responsiveness, the cap for heat |
| R2, no routine full local suite | the same: `fmt --check`, `clippy` and `cargo test -p` on the changed crates; CI runs the rest | none |
| R3, repetition and load only on CI | CI as a manually started job "when CI can run it reasonably"; one heavy run at a time | the rules do not name synthetic load; this project's own practice is why it is named here |
| R5, stamp measurements | **report the duration and the peak temperature** of every heavy pass | the rules ask for less than R5 (no load average), and apply to every heavy pass, not only measurements |
| — | **the heat guard**: pause at 85 °C, resume under 70 °C, through a guard script | not in this document; the rules are stronger |
| — | **one heavy run at a time**: wait while the load average is above half the cores | not in this document |
| — | **no duplicate builds; stop what stalls** | not in this document |
| R6, my reviews name scope and place | — | mine; unchanged |

### What the rules leave to this project to fix

- **`ablate.sh` contradicts them as written.** It always runs `cargo test --workspace --all-targets
  --no-fail-fast` locally (`rfcs/handoffs/ablate.sh:82`), and the rules say not to run the whole
  workspace suite locally when CI runs it on the same commit. It needs a narrow mode (`-p <crate>`,
  a named test) as its default, and a whole-workspace ablation goes to CI — which is already how the
  containment Standing Watch is ablated every release. Its clean-tree refusal stays as it is.
- **The flake register's method has to change.** Its repeat-the-suite and `yes`-spinner experiments
  are exactly what the rules move to CI or forbid by the one-heavy-run rule.
- **The heat guard needs a script, and none exists on this machine.** The rules ask for "a wrapper
  that waits, throttles, pauses and reports". Here the CPU sensor is `k10temp`'s **`Tctl`**, with
  per-die `Tccd1`/`Tccd2`. The two dies can differ by about 40 °C — measured at the same moment:
  `Tccd1` 87.6 °C and `Tccd2` 48.4 °C — so a guard must read the hottest (`Tctl`), never an
  average. **Since 2026-12-01 the script exists:** `rfcs/handoffs/heat-guard.sh` (`37f6069`,
  review 722). Review 722 also found a gap in this project's own throttling. `nice -n 19` is
  relative, and the shells here run at niceness −4, so every "lowest priority" run before review
  722 ran at 15. Review 722 requires the guard to set an absolute 19.
- **The release checklist's local runs are the allowed kind**: re-running the measurement harness,
  the release build, and the Run It gate are "what CI can't". They are now throttled and must report
  duration and peak temperature.

### Measured while writing this section

At 23:23, **`Tctl` read 88.4 °C** at a load average of 6.75. That is above the rules' 85 °C pause
line. The heat came from other projects: a process using about six cores and the `qemu` process
from earlier, and none of the three `cargo` processes then running had its working directory in this
repository. **Under the rules, no heavy run of ours could have started at that moment.** That is the
guard working as intended, and it shows why the guard has to check the temperature itself: the load
average looked moderate while the CPU was over the line.

## Recommendations, for the owner's decision

**R1. Cap cargo's parallelism on this machine.** `[build] jobs = 8` in `~/.cargo/config.toml` caps
every project on the machine, not only this one, which is where the problem actually lives — so it
is a machine-level setting and the owner's to make. The repository-level alternative
(`.cargo/config.toml` here) would also apply to every contributor and to CI. That is harmless on CI,
because the setting is a ceiling, but it is the wrong place for a fact about one desktop. **Niceness
is not a substitute**: `nice` changes who gets the CPU, not how hot it runs. Only less concurrent
work lowers the heat.

**R2. No full workspace suite locally as routine.** Before pushing: `cargo fmt --check`, `cargo
clippy`/`cargo check` **for the changed crate**, and the named tests that cover the change — the
"narrow, low-noise invocation" `ablate.sh`'s own header already recommends. The full suite is CI's
job. The cost: a red `main` becomes slightly more likely, and on this project's serialised trunk it
is cheap to fix. Every review already waits for CI and reads its jobs, so nothing is lost as
evidence.

**R3. No repetition loops and no synthetic load on this machine, ever.** CI already accepts
`workflow_dispatch` (`ci.yml`), so a dispatchable job taking a test name and a repeat count is a
small addition. A runner is a disposable VM: heat there costs nobody's hardware. On a public
repository the standard runners cost nothing; macOS minutes are the expensive ones and should stay
deliberate. **The 45-run experiment is the precedent for why**: it heated this machine for an
answer it never produced.

**R4. Ablations scoped to the property.** Narrow by default (`-p <crate>`, a named test). The full
workspace only when the question really is *"does anything else go red"*, and then on CI — which is
already how the containment Standing Watch is ablated every release. That is the model to copy, not
the exception. `ablate.sh` gains a narrow mode; its clean-tree refusal stays exactly as it is.

**R5. Measurements only as a deliverable, and stamped with their conditions.** When a release build
or a timing measurement is the point, record the load average and `Tctl` before and after, beside
the result. A measurement without its conditions cannot be compared with the next one, which is the
same reason `0.42.0`'s Run It evidence now records the binary's own hash.

**R6. Reviews say where and how narrow.** From me, from now on: every demand for an ablation, a
re-run or a measurement names its scope (one test, one crate, or the workspace) and its place (local
or CI). I would rather ask for the narrow local check plus the CI run than for anything larger.

## What I have not done

Nothing has been changed: no `.cargo/config.toml`, no edit to `ablate.sh` or `ci.yml`, and no
instruction to the dev team. R1 is a machine setting, R2–R4 change the dev team's workflow, and both
are the owner's to authorise. R6 is mine, and it takes effect with my next review.
