---
title: "Dependency licence gate: cargo-deny in CI, under the owner's licence policy"
status: "**Scoped 2026-12-02 by the reviewer**, at `05bfb40`, on the owner's licence decision of the same day. This is work-order item 5 (`0.43.0-work-order.md`). The dual-licence reading was confirmed by the owner the same day. **Landed 2026-12-03 (`27ca976`) and accepted in review 727**; the public sentence below was corrected on acceptance."
target_milestone: "M14"
created: "2026-12-02"
---

# Dependency licence gate

## Why

The owner asked whether we can say: *"The dependencies and their licences are checked with
`cargo-audit` and `cargo-deny`."* Today we cannot:

- **`cargo audit` is run by hand, at release time only.** It is a release-checklist gate, and its
  result must match `dependency-advisories.md` exactly.
- **`cargo deny` is not configured.** There is no `deny.toml` and no CI job.
- **No tool checks the licences of all 437 crates.** Licences were checked by hand when the
  substrate was adopted (RFC-014, C13), and the checklist confirms that `LICENSE` and `NOTICE` are
  in the archives.

This item makes the sentence true. It also makes the owner's policy a check that CI enforces, not a
rule people have to remember.

## The owner's policy (decided 2026-12-02)

> Our app stays at Apache-2.0. MPL-2.0 can be accepted. However, GPL and LGPL never.

**How this document reads the policy:**

- **GPL and LGPL mean every version and variant:** `GPL-*`, `LGPL-*`, and `AGPL-*`, which belongs to
  the same family. Under an allow-list, all of them are refused automatically.
- **A crate licensed with an `OR` is used under the permissive licence it offers.** Two crates in
  the graph today offer a GPL-family licence only as one alternative:
  - `self_cell 1.3.0`: `Apache-2.0 OR GPL-2.0-only`;
  - `r-efi 5.3.0` / `6.0.0`: `MIT OR Apache-2.0 OR LGPL-2.1-or-later`.

  We take `self_cell` under Apache-2.0 and `r-efi` under MIT or Apache-2.0. No GPL or LGPL term
  applies to us. **`self_cell` cannot be avoided:** `cosmic-text` requires it, and `cosmic-text` is
  the text engine of `iced`, our GUI substrate. If the owner meant "never, even as an unused
  alternative", the substrate itself is excluded.

  **Confirmed by the owner, 2026-12-02:** "pure GPL and pure LGPL are never permitted in this
  project." So the rule refuses a crate whose *only* terms are GPL-family. A crate that also offers
  a permissive alternative is used under that alternative. `cargo-deny` evaluates an `OR`
  expression this way: it passes when one alternative is on the allow-list. The guard test in step 4
  of "The work" still keeps every `GPL`-containing identifier off the allow-list itself.

## Measured inventory (`cargo metadata --locked`, all targets, at `05bfb40`)

437 packages. Every one has a `license` field. The licences that appear:

`MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `Zlib`, `ISC`, `BSD-2-Clause`,
`BSD-3-Clause`, `BSL-1.0`, `CC0-1.0`, `Unlicense`, `Unicode-3.0`, and the two GPL-family
alternatives above. **No MPL-2.0 crate is in the graph today.**

## The work

1. **`deny.toml` at the workspace root.**
   - **`[licenses]`**: an **allow-list** of exactly the permissive licences measured above, plus
     `MPL-2.0`. Anything not on the list fails, including a permissive licence that is new to us.
     A new licence is a decision to make, not a silent pass. A comment block quotes the owner's
     policy and its date.
   - **`[bans]`**: `wildcards = "deny"`. Set `multiple-versions = "warn"`, not `deny`: `iced`'s graph
     carries duplicates that we do not control.
   - **`[sources]`**: deny unknown registries and unknown git sources.
   - **`[advisories]`**: see item 3.
2. **A CI job: `cargo deny check licenses bans sources` on every push.** It is deterministic: it
   changes only when `Cargo.lock` or `deny.toml` changes. Pin the `cargo-deny` version the same way
   the workflows pin their actions, and say how that pin is updated.
3. **Advisories stay out of the per-push gate.** The advisory database changes without any commit
   of ours. A per-push advisory gate turns unrelated commits red, which this project has been
   bitten by before. Instead:
   - **a scheduled weekly job** runs `cargo audit` (or `cargo deny check advisories`);
   - **the release-checklist gate stays.**

   Whichever tool runs it, the ignore list must equal `dependency-advisories.md`, one entry per
   register row, with the row named. Before configuring `cargo-deny`'s advisories, read the register's section "Our gate was
   checked against someone else's failure". `cargo-deny`'s `unsound` setting is a *scope*, not a
   lint level, and its default leaves out transitive crates. That is how snora's gate missed `lru`.
   If `cargo deny check advisories` is used, set `unsound = "all"` explicitly, and show that
   `lru` is reported.
4. **A guard against the easy fix.** When CI goes red on a GPL crate, the cheapest fix is to add
   that licence to the allow-list. Add a test, in the `tekstide` crate's `tests/` next to
   `rfc_docs_invariants`, that parses `deny.toml` and fails if the allow-list contains any SPDX
   identifier containing `GPL` (so `GPL-*`, `LGPL-*` and `AGPL-*` are all caught). The test's
   message quotes the owner's policy and its date.

## Evidence for the review request

- The CI job is green on the push. Name the run id.
- **Ablation, one local `cargo deny` run each, no cargo build:**
  - remove `Zlib` from the allow-list: the job fails, naming the three `Zlib`-only crates;
  - add `GPL-2.0-only` to the allow-list: the guard test from step 4 of "The work" goes red.
- `cargo deny` is not a build, but run it through `heat-guard.sh` anyway, since the rules apply to
  every local run.

## What this does not cover (say so in any public sentence)

`cargo-deny` reads crates' `license` fields. It does not see:

- **assets embedded in crates**, such as `iced_graphics`'s `Iced-Icons.ttf`, which is compiled into
  the binary;
- **bundled C sources**, such as SQLite, which is public domain and already in `NOTICE`.

These stay tracked by hand in `NOTICE`. The claim we can make, **corrected on acceptance (review
727)**:

> "The licence of every Rust crate Tekstide can be built with is checked in CI with `cargo-deny`,
> against an allow-list of permissive licences and MPL-2.0; GPL and LGPL are refused. Security
> advisories are checked with `cargo-deny` every week and with `cargo audit` before every release.
> Bundled assets and C sources are listed by hand in `NOTICE`."

**Three corrections to the sentence as first scoped:**

- **The weekly tool is `cargo-deny`, not `cargo audit`.** `cargo audit` 0.22.2 can ignore advisory
  ids only. Two register rows are yanked crates with no id, so a weekly `cargo audit` run could not
  fail on a new yank and pass on the two known ones.
- **"Every crate Tekstide can be built with", not "every dependency".** `Cargo.lock` lists 437
  packages. `cargo-deny` checks 420, the set that `cargo tree --target all --all-features` reaches.
  The other 17 are in the lock but are built on no target with any feature. Their licences would
  pass anyway, but the sentence must not claim more than the check covers.
- **The last sentence is required.** This section's heading says that what `cargo-deny` cannot see
  is to be said in any public sentence.

The README and docs wording goes in with the item's CHANGELOG line, at the 0.43.0 cut.

## Superseded in part, 2026-12-19

**Item 3's weekly job is withdrawn** by the owner's decision: *"It shouldn't be something you run
on a regular basis."* The advisory check now runs when the dependency set or the check changes, for
every release candidate, and by hand on a specific signal. `cargo audit` left the release gate. The
definition is in `dependency-advisories.md`, *2026-12-19 -- the advisory check is defined by its
purpose, not by a timer*.

**The claim above is corrected** in `README.md` and *Security decisions* to: *"Security advisories
are checked with `cargo-deny` whenever the dependencies change, and for every release candidate."*
The quoted sentence above is left as it was accepted, as the record.
