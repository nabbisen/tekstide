---
title: "Release record — 0.43.0"
status: "Published 2026-12-05. Tagged `0.43.0` at `68ac93d` and published from that commit."
---

# `0.43.0` — Nothing To Confirm Is Not A Failure

## What this release is

- **RFC-079.** A project close with no terminal session to check is now recorded, shown and filtered
  as *Nothing to confirm*, not *Failed*. The audit store moves to schema 4 by a rebuild migration.
  An earlier build refuses a v4 store whole. Old *Failed* rows are not relabelled. The CHANGELOG
  says all three.
- **The AI CLI lookup.** A file that cannot run no longer ends the search. The "no AI CLI found"
  message says what was looked for.
- **The licence gate.** `cargo-deny` runs in CI and weekly. `pin-project-lite` moves off a yanked
  version.
- **Test and tooling fixes** under *Internal*.
- **A correction to a claim the product has made since containment shipped.**
  - *Closing ends what those terminals started* was stronger than the code guarantees. The sweep
    does not repeat until nothing is left, so a process forked during it can survive. By reading of
    the code, the close can then still report the session as confirmed empty.
  - The page, the CHANGELOG and the close dialog now say only what is known. The dialog line is
    written so that whatever part of it is visible is true on its own (review 731 rounds 2 to 4).
  - The code fix is an RFC the reviewer writes next. It is named in the work order's "Not in this
    order" list.

## Published

`cargo publish --workspace --locked`, core first:

- **`tekstide-core 0.43.0`**, `2026-12-04T22:59:44.996332Z`;
- **`tekstide 0.43.0`**, `2026-12-04T22:59:49.155867Z`, four seconds later.

That is 2026-12-05 in the project's local time. Both were read back from the crates.io API
(`https://crates.io/api/v1/crates/<name>/0.43.0`) with `yanked: false`, not inferred from `cargo`'s
exit status.

The run went through `heat-guard.sh`:

- it waited 1456 s for other projects' builds, which had the machine at 95 °C;
- it then ran for 17.2 s at niceness 19, peaking at 57.4 °C, with no pause.

The dry run before it, on the same commit, took 9.4 s and peaked at 69.5 °C.

**Tagged `0.43.0` at `68ac93d`.** The tag is annotated and signed; `git tag -v` reports a good
signature. It was pushed before the publish, and the publish ran from that same commit with a clean
tree.

## Who authorised and who executed

**The owner authorised; this assistant, the reviewer, executed.**

- The owner answered "Yes" on 2026-12-04 to tagging once the documentation round landed with green
  CI.
- The owner was asked again when that round grew to include a compiled dialog line. The answer was
  to fix it in `0.43.0`.
- The tag, its push, the dry run and `cargo publish --workspace --locked` were all run by this
  assistant.

`release-0.42.0.md` was read first, as the Tagging section requires. It carries no dated
corrections.

## Review

The candidate (`e29df2b`) was accepted in review 731. **After acceptance, CI on a
documentation-only commit went red on macOS:** the containment guard fired, the first instrumented
firing of it (`3666012`, run `47248162888`). Review 732 analysed it:

- one `SIGKILL` pass over one enumeration's list;
- a fork during the pass can survive it;
- an empty reading can confirm a session empty while a member is alive.

This is not new in `0.43.0`. What followed:

| Round | Commit | Change |
| --- | --- | --- |
| 2 | `9190b63` | Corrected the page, the CHANGELOG and the core README. |
| 3 | `c17898b` | Replaced the reviewer's wording with the dev team's more careful wording, and corrected the dialog line. At 150% text size the new line was cut off, with its exceptions out of sight. |
| 4 | `68ac93d` | Shortened the dialog line, claim first and exceptions after, so no visible part claims more than the whole. |

**Two defects found in the reviewer's own work, both corrected before the tag:**

- My first public wording claimed one pass and "rare in testing". A project close can make two
  passes, and no tested close left a process running.
- I had recorded that quitting is `Drop` only. That holds for a window close only. Per the dev
  team's reading of `winit`/`iced_winit`, which was not run, macOS `Cmd+Q` and an unhandled signal
  run no sweep at all. Corrected in the register and the work order (`75f615b`).

## Gate evidence

`.git-exclude/release-evidence/0.43.0/` holds the record, untracked by design:

- the Run It capture and its binary's `sha256` (on the candidate's tree);
- the containment Standing Watch's fresh red on both platforms (`0527354`, reverted by `c22a0a8`,
  with `git diff e29df2b c22a0a8` empty);
- the close-dialog captures for rounds 3 and 4.

**On the release commit `68ac93d` itself:**

- **CI.** `ci` `47355453570`, with `gate`, `dependencies` and `macos-measurement` all success, and
  `docs` `47355453545`, success. Read by the reviewer.
- **`cargo audit`, re-run the morning of the tag.** 437 crates, zero vulnerabilities, 9 allowed
  warnings, which are the nine in `dependency-advisories.md`.
- **`cargo publish --workspace --dry-run --locked`,** re-run because packaged files changed after the
  candidate's dry run. Both packages were verified, and both uploads were aborted only for the dry
  run.
- **`Cargo.lock` and every manifest** are unchanged since the candidate (`git diff e29df2b 68ac93d`).

**Not re-run on `68ac93d`: the release build and Run It.** The changes since the candidate are one
Fluent line, comments and documentation. The round 4 capture is a debug build of `68ac93d`, with its
`sha256` recorded beside it, and shows the new line in the running app.

## Post-publish verification

**Both `.crate` files** were downloaded from `static.crates.io`. Their `sha256` match the API:

- `tekstide-core`: `ec066f256663a0838a8676afdca7339cd33f39c968f6013125b8fea32feefec7`
- `tekstide`: `a8f48e31a2a7c5a9501fd2b745aad73dade90ae9bf62a2addd0d053ca7398f19`

Both were extracted and compared **file by file against `git show 68ac93d:`**:

- `tekstide-core`: 217 of 217 files identical.
- `tekstide`: 53 of 53 identical. `README.md` is the root README (`readme = "../../README.md"`), and
  it is identical to the root README at `68ac93d`.

`Cargo.toml`, `Cargo.lock` and `.cargo_vcs_info.json` are generated, and are checked separately
below.

**Why not against the local package directory:** `target/package/*-0.43.0.crate` were packaged on
2026-12-04 from `c22a0a8`, the candidate's tree. `cargo publish --workspace` did not overwrite them.
A diff against them shows exactly the files changed since, and nothing about the publish. The
checklist says to compare against "the local package trees". After a candidate has moved, that is
the wrong reference: compare against the tagged commit.

**The two expected differences:**

- **(a)** The published `tekstide` lockfile differs from the working tree's in one place: it takes
  `tekstide-core 0.43.0` from crates.io, with the checksum of the crate just published. Every
  transitive version matches.
- **(b)** Both `.cargo_vcs_info.json` files name `68ac93dbf552d355e4289405fa7f5e91afbb41e8`, the
  tagged commit.

**Further checks:**

- **The packaged app manifest** requires `tekstide-core = "0.43.0"` in both dependencies and
  dev-dependencies.
- **`LICENSE` and `NOTICE`** are present in both downloaded archives, and `NOTICE` is identical to
  the root.
- **`post-publish-check.sh <v> --no-install`** passes for `0.43.0` and for `0.42.0`. Each app pins
  its own core, and each lockfile names the matching core. The `cargo install` builds were not run:
  under the owner's resource rules, a full build is CI's job.
- **The beginner-path install** remains the owner's action, as at `0.42.0`.

## Release artifacts

`.github/workflows/release.yml` ran for the tag, run `47439467993` at `68ac93d`.

- **Both jobs succeeded:** `artifacts` and `artifacts-macos`, each checked separately.
- **Both staged-artifact smoke steps** print `tekstide 0.43.0`.
- **The release is public:** `draft=false`, `prerelease=false`.

| asset | size |
| --- | --- |
| `tekstide-x86_64-linux` + `.sha256` | 30 062 576 B |
| `tekstide-aarch64-macos` + `.sha256` | 17 159 120 B |
| `LICENSE`, `NOTICE` | — |

**Both checksums were verified by downloading the artifacts and running `sha256sum -c`:**

- Linux `928e8d03a3dfdebda10877de27aca57ec38753e6e63d50e2a3d60c16f7b582b3`: OK.
- macOS `8897e107e1322077d5abe503239bb9d4900a10f32e2f07a3c93fc92b3fab3a8a`: OK.

The downloaded Linux artifact reports `tekstide 0.43.0`. The macOS artifact was verified against its
published checksum only. RFC-028 *Acceptance* option (2) applies: this project has no Apple hardware.

## Known limitations, deferred rather than fixed

- **The containment sweep does not repeat.** It is the next RFC, and its questions are in the work
  order.
- **Quitting by `Cmd+Q` or by a signal runs no sweep.** A job that ignores `SIGHUP` survives either,
  by design and not by a race. This was read, not run. It is a named question for that RFC. No public
  sentence claims anything about quitting.
- **A modal dialog's body can be cut off, and no key scrolls it.** It was seen at 150% text size in a
  760×560 window, and a long project path reaches it at any size. It is recorded in the work order
  for the owner to schedule.
- **The scrollbar contrast gap** is still unscheduled and is the owner's call.
- **The containment Standing Watch stays open.** The `process_is_alive` reap race is fixed, but it
  is not shown to have caused any occurrence.
- **macOS Run It:** `0.39.0`'s disclosure covers this release, unchanged.
