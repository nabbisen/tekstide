---
title: "The local machine's CPU and heat budget: what this project's own practices cost, and what to move to CI"
status: "**Assessment, 2026-11-30, at the owner's question** after another project on this machine was found holding the CPU near 100% load and near its thermal limit. **Recommendations only, awaiting the owner's word**: every rule below changes how the dev team works, and two of them are machine-level settings that are the owner's to make. Measured at `0d356f5`."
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
