---
title: "Release record — 0.44.0"
status: "Published 2026-12-21. Tagged `0.44.0` at `873d7aa` and published from that commit."
---

# `0.44.0` — Asking Before Quitting

## What this release is

- **RFC-081.** Closing the window, `Cmd+Q` on macOS, or closing a project asks first when something
  would be lost, and does not ask for an idle shell. After *Quit* the window sweeps once, with one
  bound, and says so if anything could not be confirmed.
- **RFC-080.** The containment sweep repeats until two readings in a row find nobody, `Drop` runs the
  same sweep, and quitting by `main` returning, `Cmd+Q` or `SIGTERM`/`SIGINT`/`SIGHUP` runs one exit
  sweep over every live terminal session.
- **Security.** No AI CLI run starts in a project that is not trusted, whatever its profile (a profile
  from the user's own configuration could run in a Restricted project from `0.12.0` through `0.43.0`).
  A revoke of trust always takes effect, also while the audit store cannot be opened.
- **Messages that said something untrue,** corrected before the cut: `agent_run_limit` counts runs
  still active, a failed configuration reload says it was not reloaded, and on macOS a socket path that
  is too long says to set `TMPDIR`.
- **Removed:** the Project Board's count and list of *blocked automations*, which named nine automations
  Tekstide does not have; `packaging/aur/`.
- **The quit dialog says what it knows (D12, decided by the owner on 2026-12-21):** *"All terminals
  close, and the jobs in them end, including backgrounded ones."* A process started with `setsid` is
  not one of a terminal's jobs and is not ended.
- The CHANGELOG's `0.44.0` section is the full list.

## Published

`cargo publish --workspace --locked`, core first:

- **`tekstide-core 0.44.0`**, `2026-12-21T00:34:43.253625Z`;
- **`tekstide 0.44.0`**, `2026-12-21T00:34:47.070727Z`, four seconds later.

Both were read back from the crates.io API (`https://crates.io/api/v1/crates/<name>/0.44.0`) with
`yanked: false`, not inferred from `cargo`'s exit status. That is 2026-12-21 in the project's local
time.

The run went through `heat-guard.sh`:

- it waited 337.4 s for other projects' builds and for the machine to cool;
- it then ran for 14.7 s at niceness 19, peaking at 64.9 °C, with no pause.

The dry run before it, on the same commit, took 2.8 s and peaked at 59.0 °C.

**Tagged `0.44.0` at `873d7aa`.** The tag is annotated and signed; `git tag -v` reports a good
signature. It was pushed before the publish, and the publish ran from that same commit with a clean
tree.

## Who authorised and who executed

**The owner authorised; the implementation agent executed, at the reviewer's order.**

- The reviewer's response to review 756, round 2, records that the owner authorised the release on
  2026-12-21 and orders the tag, the publish and the checks.
- Before the tag, the executing agent asked the owner in the session to confirm those publishing steps,
  because the authorisation was a sentence in a file. The owner answered *yes, publish now*.
- The tag, its push, `cargo publish --workspace --locked`, the downloads and the checks below were run
  by that agent. The owner decided D12 and authorised the release.

`release-0.43.0.md` was read first, as the Tagging section requires. It carries no dated corrections.

## Review

Review 756, round 1, read the candidate `b936d85b` and accepted it, with **one product string to change**
and ten findings from the *Book Against The Changelog*:

- **Nine were corrected in the text** (`2b8f622e`): the roadmap pointer, `Cmd+Q` tested through the menu
  and not by a key press, a signal that was ignored at start stays ignored (`nohup tekstide`), one error
  line for each terminal not confirmed, a grant that cannot be saved as well as one that cannot be
  recorded, a failed re-read is *not reloaded*, the close paragraph no longer uses *running* undefined,
  the quit section says a process that left its session is beyond reach, the board's alt text names every
  count.
- **One was also a product string, and became D12** (`873d7aa`): the dialog's claim that *everything
  started from them ends* (finding 9) was stronger than the code. In the same commit, a comment in the
  same file (finding 6) that still quoted an old dialog was replaced. These two edits to
  `crates/tekstide/locales/en.ftl` are the only edits to the frozen code after the candidate. Round 2 accepted it as the release commit.
- The status bar's *running* (any live session) against the quit text's *running something* is left as it
  is for this release: a lifecycle word, not untrue.

## Gate evidence

`.git-exclude/release-evidence/0.44.0/` holds the record, untracked by design. On the release commit
`873d7aa`:

- **CI.** `ci` `50696408137` (`gate`, `dependencies`, `macos-measurement`, all success; Linux app 897 and
  core 1298 passed, macOS app 895 and core 1301 passed) and `docs` `50696409966`, success.
- **The advisory check, at the release commit's exact sha.** `advisories.yml` dispatched, run
  **`50696439021`**, `workflow_dispatch`, `headSha` `873d7aaabbddfe76e3cac2f05bbadbf4166cbafb`, success.
  The candidate's own was `50680178266` at `b936d85b`.
- **The binary.** `cargo build --release --locked` on `873d7aa`, `tekstide 0.44.0`, `sha256sum
  target/release/tekstide` **`4c8dbe8eb267c60fc846a520ed857636e84fca36e6e247a75c1151b423fa459e`**, read
  in the running process too. The quit question was read on it: the new line, the focus on Cancel;
  Return kept the window open, Tab then Return ended the window and the `sleep 601` in it. It replaced
  the candidate's `c8edb0a5…`.
- **The containment Standing Watch, fresh red on both platforms,** with the RFC-080 repeating `SIGKILL`
  pass suppressed (`2388c9d7`, `signal_candidates` in `sweep_session_capped`): CI run `50684313239`,
  `gate` 25 failing tests and `macos-measurement` 25, 23 common, among them
  `a_real_backgrounded_job_is_dead_after_a_real_close`,
  `linux_runtime_uses_sigkill_fallback_for_a_job_that_ignores_sighup`, and, as a consequence, the drop
  guard's own red in `terminal_session_limit_headless_n_pane_wake_throughput_benchmark`. Reverted by
  `7e6b0fa2` (`git diff b936d85b 7e6b0fa2` empty), `ci` `50686892618` all success.
- **Git configuration from outside the repository.** The product environment reads only the repository's
  own `.git/config` on this machine and on both runners. **The `gate` runner's control no longer shows
  `/etc/gitconfig`** (5 entries at `0.43.0`, none now): the runner image no longer has the file. The
  control still sees outside files on macOS (Xcode's `gitconfig`, `~/.gitconfig`), so the watch still
  means what it did.
- **The measurement harness** re-run (`c4fb1891`, `results-run11-2026-12-21.txt`): 21 `CHECK` lines, the
  same 21 verdicts as run 10.
- **`cargo audit`:** 437 crates, 9 allowed warnings, the register's nine; `deny.toml` nine; equal.
- **The release commit's packaging,** re-run after D12: `cargo package -p tekstide-core --locked` (229
  files), `--workspace` (61 for the app), `cargo publish --workspace --dry-run --locked`, both uploads
  aborted only for the dry run. Unpacked `tekstide-core`: 1296 passed, 2 failed (the two by-construction
  ones), run on the candidate; the D12 change is one catalogue line in the app.

**Not re-run on `873d7aa`:** the containment watch, the harness and the README screenshots (the sweep and
the board did not change in the D12 commit), and the unpacked-package test.

## Post-publish verification

**Both `.crate` files** were downloaded from `static.crates.io`. Their `sha256` match the API and the
archives packaged locally before the publish:

- `tekstide-core`: `749bfa6ec5929913094c47e27f4270b047653ee34e8f09df4f1d78365ace1f3a`
- `tekstide`: `a9ec7fc4ee626eca244dfb3a5a1d8928e2585a9868c0ed6b998dd9ba8c1b63e1`

Both were extracted and compared **file by file against `git archive 0.44.0`**:

- `tekstide-core`: 226 of 226 files identical, apart from the three generated ones.
- `tekstide`: 58 of 58 identical, apart from the three generated ones. `README.md` is the root README
  (`readme = "../../README.md"`).

`Cargo.toml`, `Cargo.lock` and `.cargo_vcs_info.json` are generated and are checked separately:

- **(a)** The published `tekstide` lockfile lists the same 437 packages, with the same versions, as the
  working tree's `Cargo.lock`, and takes `tekstide-core 0.44.0` from crates.io.
- **(b)** Both `.cargo_vcs_info.json` files name `873d7aaabbddfe76e3cac2f05bbadbf4166cbafb`, the tagged
  commit.

**Further checks:**

- **The packaged app manifest** requires `tekstide-core = "0.44.0"` in both dependencies and
  dev-dependencies.
- **`LICENSE` and `NOTICE`** are present in both downloaded archives and identical to the root's;
  `NOTICE` names `rusqlite 0.42.0` and `libsqlite3-sys 0.40.0`, the versions in `Cargo.lock`.
- **`post-publish-check.sh <v> --no-install`** passes for `0.44.0` and for `0.43.0`. Each app pins its
  own core, and each lockfile names the matching core. The `cargo install` builds were not run: a full
  build is CI's job under the owner's resource rules.
- **The beginner-path install** remains the owner's action, as at `0.43.0`.

## Release artifacts

`.github/workflows/release.yml` ran for the tag, run **`50701042670`** at `873d7aa`.

- **Both jobs succeeded:** `artifacts` (`156449757742`) and `artifacts-macos` (`156459264285`), each
  checked separately.
- **Both staged-artifact smoke steps** ran and print `tekstide 0.44.0`.
- **The release is public:** `draft=false`, `prerelease=false`, published `2026-12-21T00:55:26Z`.

| asset | size |
| --- | --- |
| `tekstide-x86_64-linux` + `.sha256` | 30 200 824 B |
| `tekstide-aarch64-macos` + `.sha256` | 17 316 816 B |
| `LICENSE`, `NOTICE` | 11 338 B, 1 521 B |

**Both checksums were verified by downloading the artifacts and running `sha256sum -c` against the
published `.sha256` files:**

- Linux `c3036f97dc1b66fe4a803ee8fdde1c6b76f5971f8672c6fff9bdb4169df27a46`: OK.
- macOS `bc0d81e2d887c17d07aa7da71da84b7c3600f8ce5439f022fc2f3c388b89ffe9`: OK. (`sha256sum -c` read the
  published file with the path edited to the download; the asset's own `shasum -a 256 -c` was not run,
  there being no Mac here.)

The downloaded Linux artifact reports `tekstide 0.44.0`. The macOS artifact was verified against its
published checksum only. RFC-028 *Acceptance* option (2) applies: this project has no Apple hardware, and
no human has run the downloaded macOS binary. The checksum is described only as what it is: the download
arrived intact.

## Known limitations, deferred rather than fixed

- **Real macOS behaviour is untested by anyone:** a real `Cmd+Q` key press (CI tests it through the menu
  on its runner), the Dock's Quit, and logout. Neither the Dock nor logout asks.
- **A process that left the session** (`setsid`, a process that keeps forking faster than an enumeration)
  is beyond the sweep; the dialog and the book now say so.
- **The status bar's *running*** means any live session; the quit and close text says *running
  something*. Not untrue, and not changed here.
- **The containment Standing Watch stays open.**
- **The scrollbar contrast gap** is still unscheduled and is the owner's call.
- **macOS Run It:** `0.39.0`'s disclosure covers this release, unchanged.
