# Work order: the advisory check, defined by its purpose

**Ordered 2026-12-19, by the reviewer, on the owner's decision of the same day.** The definition and
its reasons are in `rfcs/handoffs/dependency-advisories.md`, *2026-12-19 -- the advisory check is
defined by its purpose, not by a timer*. Read that section first.

Report as one review request, with its own number.

## The change

1. **`.github/workflows/advisories.yml`: the triggers.**
   - **Remove `schedule:`.**
   - **Add `push:` on `main` and `pull_request:`,** each with this `paths:` list:
     - `Cargo.lock`
     - `**/Cargo.toml`
     - `deny.toml`
     - `.github/workflows/advisories.yml`
     - `.github/scripts/install-cargo-deny.sh`

     If you find another file that changes which crates `cargo-deny` sees, add it, and say why.
   - **Keep `workflow_dispatch:`.** It serves the release candidate and a specific signal.
   - The job itself, `cargo deny --locked check advisories`, is unchanged.
2. **Its header comment,** replacing the current one, exactly:

   ```yaml
   # Security-advisory check of the dependency set (rfcs/handoffs/dependency-advisories.md,
   # "2026-12-19 -- the advisory check is defined by its purpose, not by a timer").
   #
   # Purpose: a release's dependencies carry no known vulnerability, and every unmaintained,
   # unsound or yanked finding is a register row with its reason.
   #
   # Runs when it has something to answer, never on a timer:
   #   - a push or pull request that changes the dependency set or this check (the paths below):
   #     a red belongs to that commit, which chose the crates;
   #   - the release candidate, dispatched by the release checklist: the release does not go
   #     until it is green;
   #   - a specific signal, dispatched by hand: an advisory naming a crate in our graph.
   #
   # Not in the per-push gate: the advisory database changes without any commit of ours, so an
   # unrelated commit would turn red.
   #
   # What fails it: any vulnerability; any unmaintained or unsound advisory, or yanked crate, that
   # `deny.toml` does not ignore by name; and an ignore entry that no longer matches anything.
   ```

3. **`ci.yml`, the comment above the `dependencies` job.** Replace *"Advisories are deliberately
   not here; `advisories.yml` runs them weekly."* with this, exactly:

   > Advisories are deliberately not here: the database changes without any commit of ours.
   > `advisories.yml` runs them when the dependency set changes, and for each release candidate.

4. **Search for anything else** that runs, reads or names the weekly run: workflows, scripts, tests,
   `CONTRIBUTING.md`. List each hit with the exact line. Change only those in workflow files and
   scripts. **Do not edit** `README.md`, `docs/`, `CHANGELOG.md` or `rfcs/`: those are mine, and I
   correct them when your change lands.

## Evidence

- **The push of this change triggers the workflow by its own path,** because the workflow file is
  in its own list. Name the run and its conclusion.
- **A commit that touches none of the paths starts no advisories run.** My next documentation
  commit will show it. You need not make one.
- **A manual dispatch at your commit:** name it.
- **No local build is needed.** If you run `cargo deny` locally, do it through the guard, and report
  its duration and peak.

## Withdrawn with this order

**The rule that every review request names the latest scheduled `advisories` run** (`rfc-081-work-
order.md`, item 745.4). From now on, a review request names an advisories run only when its own
commits changed the dependency set or the check.

## Round 1: done, 2026-12-19 (review 749)

`ce15e89a` is accepted.
- Its own push ran the check by path (`50417659722`, green), and a dispatch at it is green
  (`50417708485`).
- CI `50417659685` and docs `50417659803` are green at the same commit.
- **The root `Cargo.toml` line: kept.** It is redundant only if `**/` matches the root. An extra
  line costs nothing; a missed root manifest is the failure this change must not have.

## Round 2 (ordered in review 749): `deny.toml`'s header

`deny.toml:5` still says the advisories are checked weekly. Replace that line with these two,
exactly:

```toml
# - `.github/workflows/advisories.yml` checks `advisories` when the dependency set or this file
#   changes, for every release candidate, and by hand on a specific signal; never on a timer.
```

- **Change nothing else in the file.**
- **Evidence:** `deny.toml` is in the check's own path list, so this commit starts an advisories
  run. Name it and its conclusion.
- No local build.
- Report it as a dated heading in `749-…md`.

## Done, 2026-12-19 (review 749 round 2)

`a376f28c` is accepted: `deny.toml`'s header says what is true.
- The commit started the check through `deny.toml`'s own path: `50450760578`, green.
- So the trigger is shown firing on the workflow file, firing on a configuration file, and *not*
  firing on a commit outside the list (`ff01512d`).
- **`ci` `50450760650` was still queued at acceptance.** Its `dependencies` job reads `deny.toml`.
  The reviewer reads its conclusion when it finishes, and a red reopens this order.
