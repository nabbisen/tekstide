# Release Checklist

This checklist applies before creating a tag or package for a Tekstide release.

## Scope

- [ ] Confirm the intended release scope in RFCs or a release-scope decision record.
- [ ] Confirm README and changelog describe the same implemented and deferred scope —
      check **every** `readme` target named by a published crate's manifest, not only
      the workspace root. For this workspace that means `README.md` (`tekstide`, via
      `readme = "../../README.md"`) **and** `crates/tekstide-core/README.md`
      (`tekstide-core`, via its own `readme = "README.md"`). The per-crate page went
      two releases (`0.4.x`, `0.5.0`) without a check because this item didn't say
      which README, and it is the page crates.io actually renders for that crate.
- [ ] Confirm crate versions match the intended tag.
- [ ] **The `tekstide-core` pin in `[workspace.dependencies]` is this release's version, not `"0"`.**
      Bumped with the version, every release (RFC-056 PR-056-A). `the_workspace_pins_tekstide_core_to_its_own_version`
      fails if they disagree, so this box is a check that the test ran, not a thing to remember. **Read the
      published-shape manifest, too:** `tar xzOf target/package/tekstide-<v>.crate tekstide-<v>/Cargo.toml | grep -A1
      'dependencies.tekstide-core'` must say the release's own version.
- [ ] Confirm future-work themes are preserved in the changelog or follow-up tracking.

## Corrections

- [ ] **A correction names the re-check, not only the correction.** If a release corrects a
      claim the product previously made, the entry must say what a reader who *relied on* the
      old claim should now do — not only what the truth is. Adopted 2026-08-19 after the snora
      team reported that a withdrawn claim of theirs had already propagated into three
      downstream projects' accessibility work, none of whom learned of the withdrawal from the
      release notes that withdrew it. Our own `0.11.1` transcript correction had the same gap
      and was amended retroactively.
- [ ] If the correction concerns data on a user's disk, say **where it is** and **what removes
      it**, in the entry itself — not only in the README it points at.
- [ ] **A published release section's wording may be clarified after the fact; its claims may
      not change.** Added 2026-10-14, review 567, after `0.37.0`'s own entry was edited post-publish
      for the first time in this changelog's history (`c43384b`, reworking a forward reference to
      RFC-028 that an invariant test correctly flagged once that RFC had a real file to check
      against). The edit was the right call there — the words changed, not the fact they described
      — but the distinction is easy to blur under a green-check pressure to "just fix it." If a
      claim turns out to have been wrong, it gets a **dated correction underneath**, the same shape
      `future-work.md` and the RFCs already use for exactly this. A quiet edit to what a release
      actually claimed is never the remedy, no matter how small the diff looks.

## Run It

- [ ] **Launch the built binary as a first-time user and look at the screen.** No arguments,
      a fresh `XDG_STATE_HOME` (`XDG_STATE_HOME=$(mktemp -d) ./target/release/tekstide`).
      **The release binary, not a debug build** — this gate exists to look at the artifact that
      ships. Confirm the first screen names **only actions that exist**, and that a user who has
      read nothing can tell what to do next.

      Reference for what a correct first screen looks like, and for how to record one:
      [`first-run-correction/evidence/cold-start-empty-board.png`](./first-run-correction/evidence/cold-start-empty-board.png)
      and its
      [sidecar](./first-run-correction/evidence/cold-start-empty-board.md), which states the
      launch command in full. That capture is a reference, taken from a debug build after
      `0.12.1` shipped; it does **not** discharge this gate for any release.

      **Record the launched binary's own `sha256sum` beside the capture, every release (review
      716, found at `0.42.0`'s own candidate).** The first screen names no version, so when a
      release changes nothing about it — as `0.42.0` did not — a fresh capture is byte-identical
      to the previous release's own file (confirmed: `0.42.0`'s capture hashed the same as
      `0.41.0`'s). Identical pixels do not mean the gate was skipped; they mean two different
      binaries drew the same screen, which a reader cannot tell apart from a stale file copied
      forward without this. One command (`sha256sum target/release/tekstide`), named in the
      evidence `README.md` next to the image, ties the capture to the binary that produced it
      even when nothing visible changed.

      **Every box in this file stays unchecked.** It is a per-release template: a ticked box
      here would assert "done" for every future release, which is the same
      state-asserting-text failure `ARCHITECTURE.md` records. Tick a copy, or record the run in
      the release's own evidence — never here. (Response 293 promised to tick this one on
      evidence landing; that promise was wrong and is withdrawn.)
- [ ] **Open the project you launch from a scratch directory, never a real one.**
      `mktemp -d`, a fixture file or two inside it, and nothing else. The Run It gate captures
      screenshots, this repository is public, and the close confirmation and Project Board both
      render a project's **canonical path** on purpose. `0.14.0`'s own gate run pointed the
      binary at a directory under `$HOME` and committed three screenshots carrying the
      operator's username and home layout; they were pushed before the owner caught it. Every
      screenshot committed before that had used a `/tmp` fixture — the practice was real and
      unwritten, which is exactly why it broke. See `ARCHITECTURE.md`, "A committed screenshot
      may only ever show throwaway state."
- [ ] **Release evidence goes in `.git-exclude/release-evidence/<version>/`, not in the
      repository.** A release's gate record is for the owner and the team, not for
      publication, and it is the document most likely to carry a real path or a real project
      name. Only per-RFC evidence that a fixture can produce belongs under
      `rfcs/handoffs/<rfc>/evidence/`.
- [ ] **`./target/release/tekstide --help`** prints usage and exits, rather than treating the
      flag as a path.
- [ ] **Every expensive, normally-skipped real-UI pass still runs once, on the release commit.**
      `.git-exclude/rules/project-instructions-gui-common.md`'s Test Optimization Rules let a
      costly pass (an upgrade test, a large download, a full end-to-end flow) skip when the code
      it exercises did not change — but "still runs at least once per release" is the other half
      of that rule, because a path filter that misses a path otherwise skips a pass silently
      forever. **No pass in this project is currently skip-gated on an unchanged-code filter**
      (`ci.yml`, `release.yml` and `docs.yml` each run unconditionally, by their own stated
      design — see each workflow's "no `paths:` filter" comment) and Post-Publish Verification's
      own install/download checks below already run unconditionally every release, not
      skip-gated at all. This box exists for the day a tier-2 real-UI pass (PR-076-D3's own
      follow-up, "GUI evidence prerequisites") is built with that optimization: confirm it ran on
      this release's own commit before checking this box, and name which pass(es) did.

This section exists because nothing above it opens a window. Every other gate here checks
internal consistency — do the tests pass, does it compile, does the package contain the right
files — and `0.12.0` passed all of them while shipping a Project Board that rendered
"Add Project" and "Open from path" as inert labels for actions that do not exist, with nine
live keybindings named nowhere in the running application. That state shipped in **twelve
releases**, `0.4.0` through `0.12.0`, and was found by the owner running the program.

There was even a passing test over those exact strings: it asserted they resolved to real
catalog text rather than to the raw key. A correct test of the wrong property — the shape of
the claim, never its truth.

Ninety seconds. Run it.

**macOS, review 653: this release takes RFC-028 *Acceptance* option (2) for the first macOS
artifact — no Apple hardware is available, and the label in the release notes (`CHANGELOG.md`'s
`0.38.0` entry) discloses that this gate was not performed on macOS, rather than leaving the gap
silent. This section's own requirement for Linux is unchanged and still every-release-required**:
nothing about Linux gets weaker because macOS shipped behind a label.

## Required Gates

**Branch protection: decided 2026-10-29, and deliberately partial.** `done/029`'s own advisory line
("branch protection remains an unconfigured repository setting") and its qa-evidence's "the gate it
is meant to be are two different things until branch protection is" now have an answer, so nobody
re-raises it: **force pushes blocked and deletions restricted, status checks deliberately not
required.** The reasoning is this project's own workflow. A push cannot be blocked by a check that
has not run, since CI runs *on* the push; the only coherent reading of "require status checks" is
"this commit already has passing checks", which forces every change through a branch and a pull
request. This project pushes to trunk on serialised turns on purpose. So the two settings that cost
no workflow change are taken -- they insure against the one accident nothing else recovers from --
and the third is refused. **Enforcement of a red gate therefore lives here, in this checklist, run
by a human before tagging**, which is already true of Linux and must not be written up as anything
stronger.


**Run the release gate in a fresh clone, not in a reviewer's working tree. Added 2026-10-14, at
`0.37.0`, after the working-tree gate went red 3 of 3 for a reason that had nothing to do with the
release.** `real_repository_filesystem_scan_cost_headless_benchmark` asserts that the default change
detection policy returns `Complete` for *this repository* -- and it means the directory it is run in,
not the repository's tracked content. The scanner excludes exactly `.git/`, `node_modules/`
and `target/` **by directory name at any depth** (`IGNORED_DIRECTORY_NAMES`), and nothing else: so
`.git-exclude/`, which holds this project's whole review correspondence and is gitignored with zero
tracked files, is **walked and counted**.

**Corrected 2026-10-14, review 572 -- this paragraph originally blamed the wrong set, and the dev
team inherited the error from it.** It said "4,345 entries in `.git-exclude/` alone against the
default cap of 4,096," which is a raw `find` count, not what the scanner sees: roughly 1,450 of
those entries sit inside two stray `target/` directories (`.git-exclude/tmp/audit-open-probe/
target`, `.git-exclude/tmp/pubcheck/target`) that the exclusion list skips by name. `.git-exclude/`'s
own scanner-visible share is about **2,900 -- under the cap on its own**. What crosses the cap is
**the whole tree, and only just**: measured the same day, **4,067** scanner-visible entries against
the limit of **4,096**, about 1% over. The correspondence is what pushes it over, but the margin is
tens of entries, not thousands -- so this failure **comes and goes with a few dozen files**, and a
later reader whose tree happens to pass has not found that the cap stopped mattering. The same
commit in a fresh clone scans **1,203** entries by the same count and passes. The dev team's own
gate had been green hours earlier; the line was crossed by the correspondence of this release's own
review rounds.

**Nothing is wrong with the product here, and that was checked rather than assumed**: a bounded scan
is reported to the user as *"Partial -- the scan itself was bounded at { $limit } entries; more
changes may exist and were never counted"* (`change-review-detection-status`), which the catalog's own
comment forbids collapsing into "nothing changed".

So the failure is the instrument, and a fresh clone is the better instrument regardless: it is what
`ci.yml` checks out and what a user downloads, it carries no agent state, and -- unlike a `git
worktree`, whose `.git` is a file -- that same benchmark runs correctly in it (see `ablate.sh`'s own
header). `git clone --no-hardlinks <repo> <dir>` and run the gate there; the registry cache is shared,
so the build is not the cost it looks like. **This is guidance, not a new ceremony**: pruning the
ignored content would work too, but `.git-exclude/` belongs to whoever wrote it and will cross the
line again next release. The test itself wanting to measure tracked content rather than a working
tree is a real follow-up, recorded with the rest.

**Follow-up landed, 2026-10-14, review 574.** `real_repository_filesystem_scan_cost_headless_benchmark`
no longer asserts `Complete` unconditionally — it now checks the **honesty invariant** (`Complete`
only when genuinely under the cap, `Partial { limit }` only when the count genuinely reached it),
which a working tree's own correspondence cannot fail. The tracked-content question this paragraph
exists to answer moved to its own test,
`the_default_scan_cap_has_comfortable_headroom_over_tracked_content`, measured against `git
ls-files` plus every distinct ancestor directory those files imply (975 tracked files, 230
directories, 1,205 projected entries against the 4,096 cap — comfortably under the 75% warning
line this test asserts, not merely under the cap itself). **This guidance is no longer required**:
the working-tree gate no longer fails for this reason, in this tree or any other. Gating in a
fresh clone remains good practice for the reasons above (no agent state, matches what `ci.yml`
checks out), just not a requirement this specific failure forces any more.

**When a whole family of tests goes red with one message shape, read `cargo --version` before
anything else. Added 2026-11-13, reviews 673/674.** Cargo `1.100.0` moved unit-test executables from
`target/<profile>/deps/<exe>` to `target/<profile>/build/<crate>-<hash>/out/<exe>`, which broke six
copies of a test helper that located a spawned `[[bin]]` by walking a fixed two levels up from
`current_exe()`. Thirty-seven tests failed locally, and CI went red on a *correct* commit the
morning its runner image updated `1.99.1` -> `1.100.0` — **a red with no commit to blame**, which is
the most expensive kind. The reviewer spent an hour on two wrong diagnoses first (an unbuilt
`[[bin]]`, then a polluted `target/`) before checking the toolchain; a cold `CARGO_TARGET_DIR`
reproducing a failure exactly is the signal that it is not local state. The helper is now one shared
searching implementation (`tekstide_core::test_support::spawned_helper_binary_path`) rather than six
fixed-depth copies, so the next layout change is one edit — but the diagnostic lesson is the part
worth keeping: **a failure that arrives without a commit arrives from the environment.**

- [ ] `git status --short` shows no unintended changes.
- [ ] `git diff --check`
- [ ] `cargo fmt --check`
- [ ] `cargo test --doc --workspace` — **added 2026-10-07.** `--all-targets` **excludes doctests by
      design**, so the `compile_fail` guard on `WatchEvents` (review 458, the one that catches a future
      `#[derive(Clone)]` on a type whose whole safety rests on not being clonable) had **never been run
      by this gate**. It ran for the first time in the reviewer's `0.29.0` verification, which uses
      `--workspace` — that is the entire 1,824-vs-1,822 difference between the two counts. Both
      commands are needed: `--all-targets` for examples and benches, `--doc` for doctests.
- [ ] `cargo test --all-targets`
- [ ] `cargo clippy --all-targets --all-features -- -D warnings`
- [ ] `cargo build --release --locked`
- [ ] `cargo package -p tekstide-core --locked`
- [ ] **`cargo package --workspace --locked`** — the workspace package, which pairs both crates locally and verifies the app
      against **this** release's core. **Replaces `cargo package -p tekstide --locked --no-verify`, which can no longer
      pass for any release** (found packaging `0.27.0`): the pin (RFC-056 PR-056-A) makes `tekstide` require
      `tekstide-core = "^<this release>"`, and packaged alone it resolves core from crates.io, where that version does not
      exist until it is published — *"failed to select a version for the requirement `tekstide-core = \"^0.27.0\"`"*.
      That is the pin working, not a defect, and it retires the note below about one release in which the step breaks and
      the next in which it heals: it now breaks **every** release, so do not run it. Verify contents from the workspace
      package's `target/package/*.crate`. (`cargo package -p tekstide-core --locked` above is unaffected.)
- [ ] ~~`cargo package -p tekstide --locked --no-verify`~~ — retired, see the step above; the note that follows is kept for
      the history of the arrangement it describes. **This step breaks for exactly one
      release whenever `tekstide`'s `[dev-dependencies]` starts using a `tekstide-core`
      feature that the *previously published* core does not have**, and it heals itself the
      release after. Corrected 2026-08-28: the `0.15.0` note below said it "cannot run at
      all until `tekstide-core`'s new version is published", which read as permanent. It is
      not — `0.16.0` packaged fine, because `tekstide-core 0.15.0` was by then on crates.io
      carrying the `test-support` feature that broke `0.15.0`'s own attempt. Expect it, do
      not fix it, and use the workspace dry-run's unpacked package directory that release. `tekstide`'s `[dev-dependencies]` enables `tekstide-core`'s `test-support`
      feature (RFC-043 PR-043-A). Packaging `tekstide` alone resolves core from crates.io — the
      *previous* release — which does not have that feature, so resolution fails before any
      compile: *"package `tekstide` depends on `tekstide-core` with feature `test-support` but
      `tekstide-core` does not have that feature."* **Do not "fix" this by removing the feature
      from the dev-dependency** — that would silently disable the leak guard for the whole
      `tekstide` crate's tests, which is the exact defect PR-043-A's own postmortem records.
      Verify package contents from `cargo publish --workspace --dry-run`'s own unpacked
      `target/package/tekstide-<version>/` instead; it builds the same contents that will be
      uploaded. Amended 2026-08-27, when this step stopped being able to pass. The original note
      follows and still applies to the *API* half of the same version-range arrangement:
      **`--no-verify` is required, not
      optional.** Without it this gate **cannot pass** for any release that adds
      `tekstide-core` API. The dependency is declared `version = "0"` (deliberately, for
      development cost), so packaging `tekstide` alone resolves core from crates.io — the
      *previous* release — and compiles the new binary against the old library. `0.10.0`
      produced 31 errors this way, every one of them naming API that release had just
      added. It is an artifact of the version range, not a defect, and the only thing
      this gate can honestly check is package **contents**. Pairing is checked by the
      workspace dry-run below, which is why that is the real gate. Do **not** "fix" a
      failure here by pinning the dependency to the current minor version — that trade
      was considered and rejected by the owner.
- [ ] `cargo publish --workspace --dry-run --locked`

For crates.io releases, use the workspace publish flow:

1. `cargo package -p tekstide-core --locked`
2. `cargo package --workspace --locked` (not `-p tekstide` alone: the pin makes that fail until core is published)
3. `cargo publish --workspace --dry-run --locked`
4. Publish with `cargo publish --workspace --locked`.

The workspace dry-run is the release-candidate gate for same-workspace dependency pairing. Individual package checks are still useful for package contents, but they are not the final publish-order model.

**Package the workspace, never `tekstide` alone, for any release that added `tekstide-core` API.**
Added 2026-09-23, from `0.22.0`'s own reviewer's first attempt: `cargo package -p tekstide` *by
itself* (even with `--no-verify` on the `cargo package` step for `tekstide`, if the *verification*
step is run separately against that lone package) resolves `tekstide-core` from crates.io — the
*previous* release, which does not have this cycle's new methods — and fails with seven `E0599`s
naming exactly the API this cycle added. `cargo publish --workspace` (and its own `--dry-run`) pairs
both crates locally first and passes; a single-crate `cargo package -p tekstide` run, run to double
check something after the fact, will not. Not a defect — the same version-range arrangement the note
above already describes, from the other end.

## Package Smoke

- [ ] **No `.rs` file outside `src/`, `tests/`, `examples/`, `benches/`.** Added review 445, RFC-057
      PR-057-D: `crates/tekstide/typing-measurement-sample.rs` had lived at the crate root since the
      `0.4.0` candidate — deliberately excluded from compilation (cargo only builds `src/`,
      `examples/`, `benches/`, and *direct children* of `tests/`, never a crate-root file), but that
      placement was also invisible to every mechanical scan and every reviewer's file-list diff for
      twenty-three releases. It is real, load-bearing content (`include_str!`-ed into the
      typing-measurement surface, `crates/tekstide/src/shell.rs`'s own `TYPING_MEASUREMENT_DOCUMENT`)
      that **must** ship in the package for the crate to build from the published tarball — deleting
      it would have broken that surface. Relocated instead, to `tests/fixtures/typing-measurement-sample.rs`:
      a *subdirectory* of `tests/`, so cargo still never auto-builds it as its own integration test
      binary (only direct children of `tests/` get that treatment), and it now reads correctly in a
      directory listing. The check: `tar tzf target/package/<crate>-<version>.crate | grep -E
      '\.rs$'` and confirm every path starts with one of the four directories above — run against
      **both** packages, since either crate could grow a stray file the same way this one did.
- [ ] Inspect generated package contents for missing README, license, Cargo manifests, and
      source files. **Name the files and check the archive, not the repository.** `LICENSE`
      and `NOTICE` live at the workspace root; cargo only auto-includes them from the
      *package* root, so for fourteen releases both published crates shipped without either
      — an Apache-2.0 §4 gap, since the licence and NOTICE are required to travel with the
      distribution. Copies now sit in `crates/tekstide/` and `crates/tekstide-core/` and
      must stay in sync with the root originals. The check is
      `tar tzf target/package/<crate>-<version>.crate | grep -iE 'LICENSE|NOTICE'`, and it
      must be run against the generated archive: this item existed and was ticked every
      time, because "license" read as "is the crate licensed" rather than "is the file in
      the tarball." Same failure shape as the README item above, which had to be amended
      for the same reason.
- [ ] Build or test from generated package artifacts rather than only the working tree.
      **Two things fail from an unpacked package and are not defects — measured at `0.17.0`, after
      they cost the cutter ten minutes each.**

      **(a) Build the binary targets first — all of them, by name of none.** Corrected 2026-10-11
      at `0.34.0`: this step said `cargo build --offline --bin reference_adapter`, naming the one
      helper binary that existed when it was written. RFC-058 added a second,
      `src/bin/project_process_probe.rs`, and three of its own tests then failed from the unpacked
      package with *"expected the project_process_probe binary at …/target/debug/project_process_probe"*
      — four failures where this box says to expect one, for a release with no packaging defect at
      all (both `[[bin]]`s are in the archive and in its generated manifest). **Run
      `cargo build --offline --bins`**, which needs no amendment the next time a helper binary is
      added. The original note follows. `cargo test` in
      `target/package/tekstide-core-<version>/` fails **ten** tests with *"expected the
      reference_adapter binary at …/target/debug/reference_adapter; the `[[bin]]` target may not
      have built"* — and `--all-targets` does **not** fix it. Those tests shell out to a real
      adapter process. Run `cargo build --offline --bin reference_adapter` first, then test: 745
      pass. The bin source *is* in the archive (`src/bin/reference_adapter.rs`, with an explicit
      `[[bin]]` in cargo's generated manifest); nothing is missing from the package.

      **(b) Two tests cannot pass from a package, by construction — corrected 2026-11-12, at
      `0.39.0`'s candidate cut; this box named only one from `0.18.0` through `0.38.0`.**
      `real_repository_filesystem_scan_cost_headless_benchmark` and, since review 574 added it,
      `the_default_scan_cap_has_comfortable_headroom_over_tracked_content` both call the same
      shared helper, `this_repository_root()` (`crates/tekstide-core/src/project/tests/
      change_detection.rs`), which asserts it is measuring a real repository and walks up looking
      for `.git/`. An unpacked package is not a repository, so **both** fail with the identical
      message, *"must be measuring a real repository with a real .git/, found none"* — not a
      regression, and not two independent findings, but one shared by-construction limitation
      that review 574's own new test inherited the moment it reused the helper. That is the pair
      doing their job — refusing to report a benchmark or a tracked-content count for something
      that is not a repository, which is the correct behaviour and the reason both are written
      that way.

      **So the pass condition for this box is: everything passes except (b)'s two tests.** Stated
      as a shape rather than a count, corrected at `0.18.0` for the same reason this correction
      exists now: this line read *"745 passed, 1 failed"*, which was `0.17.0`'s measurement and
      went stale the moment a slice added a test — `0.18.0` measured **757 passed, 1 failed**,
      and `0.39.0` measures 1188 passed, 2 failed, both named above. A count here is
      state-asserting text about a number that changes every release. Any failure other than
      these two named tests is a real finding.
- [ ] Confirm package output does not include `.git/`, `.git-exclude/`, local agent config, `target/`, or temporary state.
- [ ] Confirm crates.io package pages and README badges describe the intended release scope and do not overclaim the full AI CLI workbench.
- [ ] Any distributed prebuilt binary must ship with `NOTICE` alongside it. Releases assembled as project-structure tarballs satisfy this automatically because `NOTICE` sits at the archive root; a bare binary uploaded on its own does not.

## Dependency Advisories

- [ ] **The advisory check, at the candidate's commit** (since 2026-12-19; see
      `dependency-advisories.md`, *2026-12-19*). Dispatch `advisories.yml` at the candidate's
      exact commit, and check that the run's `headSha` is that commit. **Pass: the run is green.**
      It fails on any vulnerability, on any unmaintained, unsound or yanked finding that `deny.toml`
      does not ignore by name, and on an ignore that no longer matches. **Name the run id and its
      sha in the release record.** A row in the register that no longer appears is retired, and it
      must be **deleted** from the register and from `deny.toml` in the same commit.

      *Until 2026-12-19 this gate was `cargo audit`. The history below is about that tool, and it
      stays as written.*

      **Added 2026-09-12, before `0.18.0`. There was no advisory scan in this project for seventeen
      releases.** The gap was found because the snora team told five *other* teams that their own
      first scan had found two real DoS CVEs in `quick-xml`, reached through `iced` → `winit` →
      `wayland-scanner` — iced's graph, not snora's, so it applied here and we were not on the
      letter. **We were clean only because the dependency-currency slice's `cargo update` two days
      earlier had already taken the fixed versions.** Nothing would have told us if it had not.

      `cargo audit` exited non-zero on a vulnerability; `unmaintained` and `unsound` were warnings
      that did not fail it. **Read the warnings — do not trust the exit code alone.** (That is why
      `cargo-deny`, which fails on them unless a register row ignores them, replaced it.) That is the same
      shape as the filtered-gate rule in `test-process-leak.md`: a green summary that hides what you
      needed to see.

- [ ] **`deny.toml`'s `ignore` list matches `dependency-advisories.md`**, one entry per row. The
      advisory check fails on an advisory that is not ignored and on an ignore that no longer
      matches, but nothing compares the two files with each other.

## The Book Against The Changelog

**Added 2026-10-07, after `0.28.0` shipped a contradiction.** Its changelog said *"The editor has undo
and redo"* and `docs/src/users/what-works-today.md` said *"The editor has no undo."* — same release,
same tag. The reviewer's verification checks the gate, the archives, the advisories and the
post-publish install, and read neither document against the other.

Two shapes, both found by the implementer rather than by the gate:

- **A negative claim going stale.** *"The editor has no undo"*, and *"Not built"* still listing a file
  watcher.
- **A number drifting.** The keyboard reference printed fifteen chords while the policy held eighteen.
- **A word quietly widening.** Found at review 472, in `0.30.0` itself. `[open]` shipped at `bd88978`
  meaning *the* open file — one row. RFC-065 PR-065-B made it set membership, so several rows carry
  it at once, and both sentences describing it still read in the singular. **The two boxes above
  could not have caught this**: they start from the release's own **Added** section, and the slice
  that changed the meaning wrote nothing there. A capability that is renamed, widened or narrowed
  leaves no trace in *Added* — only in the diff.
- **A one-directional fix making it worse.** Found at review 473, fixing the row above. The book's
  chord rows were corrected to "the active document" while `locales/en.ftl` kept "Save the open
  file" — the string the Help modal and `--help` actually print. Before the fix both were stale and
  *agreed*; after it they contradict each other. **Correcting a description without correcting the
  program's own words does not half-fix the drift, it creates a new one.** Fix both sides in one
  commit or neither.

- **A document claiming the release event itself, before it happened.** Found at review 522, in
  `0.34.0`'s own candidate. The candidate cut wrote `CHANGELOG.md`'s status line as *"released
  2026-10-11"* — a date guessed from the day the cut was made — and the four other status places
  followed it, seven claim sites in five documents, with no tag, no `release-0.34.0.md` and nothing
  on crates.io. `0.33.0`'s candidate had written *"candidate, not yet published"* correctly, so this
  was a departure from a working convention, not a missing one. **The invariant could not catch it,
  and passed 19/19 while every site was false**: `rfcs_named_by_released_sections` takes
  `CHANGELOG.md`'s own status line as the definition of released, so a false changelog does not fail
  the check — it obliges the other four documents to agree with it. A consistency check anchored on
  one of the documents it checks cannot see them all being wrong together. **Ground truth for
  "released" has to be something only the publish writes** — the tag, or
  `rfcs/handoffs/release-<version>.md`.

- [ ] For every capability this release's **Added** section names, search
      `docs/src/users/what-works-today.md` for a claim that it does not exist — *"no X"*, *"There is
      no X"*, *"Not built"*.
- [ ] **`docs/src/introduction.md` — the landing page — joins this sweep.** Added 2026-10-13,
      RFC-029 PR-029-F, D8: it is published as the book's own root (`index.html`), the first page a
      visitor reaches, and carries the platform and no-screen-reader statements itself rather than
      only pointing at pages that do. Read it against the same **Added** section the first bullet
      above reads `what-works-today.md` against — a stale claim here is the same defect as a stale
      book page, reaching readers who open neither README nor book chapter.
- [ ] For every count the book states, check it against the thing that holds the count, not against
      the last edit of the sentence.
- [ ] Run it in the other direction too, from the diff rather than the changelog: for every
      user-visible word this release's commits touched — a marker, a status word, a label — read
      every sentence that describes it. `git log -p <previous tag>..HEAD -- crates/tekstide/locales`
      and the surface modules name the words; the book and the module's own doc comment hold the
      sentences. A meaning that widened and a sentence that stayed singular is the same defect as a
      stale negative claim, and arrives with no changelog line to start from.
- [ ] **Point that sweep at `locales/en.ftl` by name, as a grep, not as a reading step.** Added
      2026-10-09 after the shape landed a third time: at RFC-065 review 473 the book's chord rows
      were corrected while `en.ftl` kept "Save the open file"; at RFC-027 review 495 the book and the
      privacy page dropped "only after a crash" while three on-screen refusal strings kept it. Both
      times the instruction above was followed and both times it stopped at the documents. **Take
      the words whose meaning the slice changed and `grep` them in `en.ftl`** — one command, and it
      would have found every one of these.

The mechanical version is scheduled: `what-works-today.md` carries **no** invariants while the
configuration page carries three, and that asymmetry is why one drifted and the other did not.

## Standing Watches

Checked every release, because a watch that depends on someone remembering is not a watch.

- [ ] **Accessibility: has `iced` gained an accessibility bridge?** One command: `cargo tree -p tekstide | grep -i accesskit`. A non-empty result means RFC-014 R2 is reopenable and the owner should be told — screen-reader support is a real social need, not a nice-to-have, and the only reason it is out of scope is that the substrate offers no path to it. If the result is empty, tick this having *run* it, not having assumed it.
- [ ] **Every committed measurement harness re-run against the build being shipped.** `ls -d rfcs/handoffs/*/measurement` names them. For each: `cargo run --release --locked`, compare its `CHECK` lines against the newest committed `results-run*.txt`, and commit a new dated results file. A harness whose `Cargo.lock` pins an old `tekstide-core` cannot be built with `--locked` at all, and that refusal is itself the finding: review 612 found a 24x regression in the explorer's capped scan that had been live and uncaught for a month, because the only check measuring it had last run against `0.23.0` while the product shipped `0.37.0`. A measurement nobody re-runs is a number, not a check. **Corrected, review 716, `0.42.0`'s own candidate: the `--locked` refusal is only loud when the harness depends on `tekstide-core` by version.** This project's own harness depends on it **by path** (`tekstide-core = { path = "../../../../crates/tekstide-core" }`), so the build always compiles the real local source regardless of what `Cargo.lock` names — `0.41.0`'s own `results-run8` genuinely measured `0.41.0`'s code, correctly. What silently drifted instead was the *lock entry itself*: it still read `tekstide-core 0.40.0` through the entire `0.41.0` cycle, including the commit whose own message said it was re-running this harness, and nothing refused. **Run `cargo update -p tekstide-core` (or confirm the lock already names this release's version) as its own explicit step, every release, for any harness that is a path dependency** — do not rely on `--locked` to catch what it can only catch for a version-pinned one.
- [ ] **No git configuration from outside the repository reaches a read, on every supported platform.** The gate's R6 guarantee is that only the repository's own effective configuration is read (`runtime/git.rs`), and it is enforced by environment overrides in `spawn_git_command`. Those overrides were **measured insufficient on macOS** (review 621): Apple's git reads a `gitconfig` bundled in the Xcode toolchain that `GIT_CONFIG_SYSTEM` does not suppress, and its `credential.helper` withheld the content answer for every repository on every macOS machine -- review 407's own defect, through a door R6 did not close. So verify it per platform rather than assuming it: in a fresh repository, under the product's own environment, `git config --list --show-origin --null` must report **no** origin outside that repository. A guarantee stated in a comment and never re-measured on a new platform is how this one survived a release.
- [ ] **Every containment guard has been shown to FAIL, on every supported platform.** A guard that has only ever been seen passing is not known to work; it may be unable to fail. Measured, review 625: on macOS `session_confirmed_empty` returns `true` whenever libproc cannot enumerate the session -- which it could not, for a live PTY child -- so `RunningTerminal::drop`'s SIGKILL escalation and `assert_session_is_empty` were both inoperative there, and review 608's "42 containment failures cleared" was the assertion losing the ability to fail, not containment beginning to work. So per platform: leak a process deliberately (a backgrounded job with `trap '' HUP`) and confirm the guard goes **red**. `rfcs/handoffs/ablate.sh` is the shape; a green guard is evidence of nothing until its red has been seen on that platform.
  **Confirmed on macOS, 2026-10-21/22 (RFC-028 D5 ablation pieces 1-3, `rfcs/handoffs/test-process-leak.md`'s own dated entry)**: `runtime::terminal::tests::a_live_hup_immune_backgrounded_job_is_reported_as_a_session_member`/`a_real_close_kills_a_live_hup_immune_backgrounded_job` are now the standing `trap '' HUP` job this item asks for, pinned in code rather than built ad hoc each time. Piece 3 ran the actual suppression on the real macOS runner (`termination.rs`'s own `signal_session_survivors` call, temporarily replaced, pushed, reverted the very next commit) and got exactly the red this item asks for: `SessionConfirmedEmpty { confirmed: false }`, `OrphanedUnknown`. **This dated observation does not stand in for re-running the check**: re-do the same suppress/confirm-red/revert procedure each release rather than trusting that a guard shown broken once in the past is still breakable the same way now. **Since RFC-080 slice A (`f4a56714`, review 733), `signal_session_survivors` no longer exists:** suppress the `signal_candidates` call inside `termination.rs`'s `sweep_session` instead. Once slice B puts `Drop` on the same function, that one suppression covers both paths. Until then `Drop`'s own `signal_candidates` call still kills the job after the close, which leaves `request_terminate`'s `confirmed: false` red intact but means a test that checks the job *after* the runtime is dropped will not go red. **Since slice B (`b75034ff`, review 734) that caveat has expired:** `Drop` runs the same sweep, so the one suppression disables both paths. On Linux the red is now `Drop`'s guard panicking inside `request_terminate` (*"RunningTerminal::drop's own containment sequence for session … finished, but a real re-enumeration afterward still found: Some([…])"*), not `confirmed: false`. Either red is the guard working. The macOS red has not yet been seen in this shape; the next release's Standing Watch run is where it is.
  **Open as of 2026-11-16, and this watch is not dischargeable by a green run until it closes
(review 683 round 3).** `a_real_close_kills_a_live_hup_immune_backgrounded_job` -- the standing job
this item names -- went red once on `macos-measurement` (run 43779370314 attempt 1, commit
`8a9da38`, a doc-comment-only change; green on attempt 2 with no code change) and is recorded in
`test-process-leak.md` as an intermittent. The red's shape is the one review 625 warned about rather
than a signal race: the assertion that failed is the *second* one, so
`SessionConfirmedEmpty { confirmed: true }` was emitted while the backgrounded process was still
alive by a check that already excludes zombies and `P_WEXIT`, and the log shows the session leader
absent from `list_all_pids`'s bulk output with the enumeration returning `0 member(s) found`. Three
explanations remain open -- an exit-path read earlier than `P_WEXIT` (harmless), the job escaping the
session before the sweep, or the enumeration under-reporting a live member (review 625's own defect
class) -- and a passing rerun distinguishes none of them. The test's failure path now captures
`getsid`/PPID, a bounded re-poll and what the enumeration saw (`85103df`), so the next natural
occurrence answers which candidate it was.

  **Correction, 2026-11-17 (review 688): the next natural occurrence cannot answer it, and three
have now passed without doing so.** That instrumentation is
`diagnose_surviving_background_job`, which is `#[cfg(target_os = "macos")]` and is called from
exactly one place — `a_real_close_kills_a_live_hup_immune_backgrounded_job` itself
(`runtime/terminal/tests.rs:1367`). Every capture this subject has ever had came from a *different*
test tripping the same guard inside `RunningTerminal::drop` — `activating_accept_writes_the_real_
pasted_content_and_closes_the_dialog` (review 650), `ablation_polling_only_visible_panes_would_
miss_the_hidden_ones_output` (review 657), and `terminal_session_limit_headless_n_pane_wake_
throughput_benchmark` (macOS 2026-11-08, Linux 2026-11-17) — so three of the four verbatim
captures, plus review 649 round 2's own two uncaptured firings, were on Linux, where that function
does not compile at all. The drop-time guard's own per-survivor hook is
`report_pid_p_stat_via_sysctl`, whose non-macOS body is `{}` (`launch.rs:1429`) — so a Linux
capture yields the one-line assertion message and nothing else, which is exactly what the
2026-11-17 capture yielded, identical in information to the first one from 2026-10-29 (review
650).
**Required to make the plan work: fill that empty Linux body** with the same three reads the macOS
diagnostic takes — `getsid(pid)` (portable, and already what production's own
`live_member_of_session` trusts), `/proc/<pid>/stat`'s state and ppid fields (this platform's
enumeration already reads `/proc`), and the bounded re-poll — since it is already the hook called
per survivor on the branch about to panic, and needs no new call site. Until then, "the next
natural occurrence answers it" is true only of a test and a platform that have never produced one.

  **Landed, 2026-11-17 (`be8381c`): the Linux body is filled.** The same three reads, through
`process_stat` (extended with a `ppid` field rather than duplicated) for the `/proc/<pid>/stat`
read and a bounded liveness re-poll that does not depend on the `cfg(test)`-only
`process_is_alive`/`is_gone_or_going` (unreachable from the `feature = "test-support"` build this
diagnostic must also compile under). Verified against a real spawned-then-killed child, not only
read: a live match, a deliberate session mismatch, and a gone-within-microseconds exit each
produced the expected line. "The next natural occurrence answers it" is now true of this platform
too — it was not, for three captures, until this landed.

**This item has a second exit that does not require waiting for a recurrence, and that exit is the
one to take (added 2026-11-16, review 683 round 4).** Candidate 3 is readable in the code now:
macOS `processes_in_session` (`launch.rs`) iterates `list_all_pids()`'s bulk snapshot and checks each
pid, then re-checks **the session leader, and only the session leader**, when it was absent from that
snapshot -- review 633's own "absent from the bulk output is not departure" fix. A non-leader member
absent from the snapshot gets no such re-check, because there is no way to re-check a pid the
enumeration never named; the code therefore depends on `proc_listallpids` being
complete-or-`None`. That dependence is real (`list_all_pids` does return `None` on truncation,
`written_bytes >= capacity_bytes`), so the gap is narrow -- but it is an assumption about a kernel
API, not something the code verifies, and it is exactly the assumption the attempt-1 log would
falsify. The existing `TEST_FORCE_ENUMERATION_FAILURE` hook forces the `None` path only; nothing can
currently inject a reply that looks complete and omits a live member, which is the one state that
produces that log. **So: add that injection and assert `processes_in_session` does not answer
`Some([])` -- i.e. that `session_confirmed_empty` cannot claim emptiness -- when a known-live member
is missing from the snapshot.** Either outcome closes this item: a refusal shows the guard is sound
for the shape observed, and a `true` confirms candidate 3 without waiting for the kernel to repeat
itself. Pure decision against a fixed reading, the same instrument `decide_gone_or_going` was pulled
out for, and it needs no Apple hardware.

**Taken, 2026-11-16: `decide_processes_in_session` pulled out (the same split
`decide_gone_or_going` got), fed exactly this scenario, and the answer is `Some(vec![])` --
confirmed, not a refusal.** A bulk list that never names a genuinely alive, non-leader member
cannot be recovered: nothing re-checks a pid the enumeration never produced, for the structural
reason stated above (only the leader's own pid is known in advance). This is now a permanent,
named test
(`runtime::terminal::tests::processes_in_session_cannot_recover_a_live_member_the_bulk_list_never_named`),
pinning the system's *current* behavior under that input, with two companion tests
(`decide_processes_in_session_adds_the_leader_from_its_own_fallback_when_alive`,
`…excludes_a_leader_that_is_only_leaving`) exercising the other two `SessionLeaderState` outcomes so
all three are covered, not only the dangerous one.

**What this confirms, and what it does not.** It confirms the logical consequence is real: *if*
`list_all_pids`'s own real `proc_listallpids` call ever returns a reply that is not a truncation
failure and still omits a genuinely alive, non-`P_WEXIT` process, containment silently reports that
session empty. It does **not** confirm that input shape is reachable on a real machine -- that is
an empirical question about a kernel API this pure-function test cannot settle, and the attempt-1 log
this item started from is consistent with it but does not prove it either (it is equally consistent
with the session leader itself being the only thing misread, which review 630's own prior fix already
covers for the leader specifically). **No production behavior was changed.** There is no fix landed
here, because there is no general fix available without either (a) a way to ask `proc_listallpids`
"are you sure this is complete" that this project has not found, or (b) a product decision about what
to do when that assurance cannot be had -- refuse more often than today (cost: more support, grace
periods that risk being taken against processes that were never actually missed), or accept the
residual risk as already-reasoned-through (cost: stated, not merely assumed). That decision belongs
to the owner, not to whoever happened to write the test that made the question checkable.

**So this item's own exit is partially taken, not closed.** The empirical ambiguity ("was this run's
own red the kernel race or something else") is resolved: it no longer matters which, because the
logical gap exists either way. What is still open is the product decision named above. Read a green
`macos-measurement` run as before -- **possibly a guard that has lost the ability to fail** -- until
that decision is made and, if it changes anything, reflected in `decide_processes_in_session`'s own
tests.

  **The named condition is satisfied as of 2026-11-18 (review 710's own correction).** The product
decision was taken that day in three parts; part 1 (the honest close notice) shipped in the `0.41.0`
candidate, and RFC-078 was accepted as the precautionary closure. So **this clause no longer blocks
a release**, and reading it as a blocker -- which its wording invites -- would hold a tag on
something already done. What stays open is narrower and does not gate a release: the unexplained
question of what makes a bulk-visible session member stop matching its own session while still
alive, plus the still-untaken cheapest step toward it (the enumeration log prints `members.len()`
and discards the pids). **Unchanged and still per-release, separately from all of the above:** the
suppress/confirm-red/revert procedure two items up, on *both* platforms -- that one is not
dischargeable by any decision, only by a fresh red.

**Two corrections to the framing that decision should be made against (review 683 round 5).**

*First, there is no backstop, so "accept the residual as explicit" is not the mild option it looks
like.* Before weighing the tradeoff, check whether signalling the process **group** would catch a
member the enumeration missed — the kernel resolves group membership, so it needs no list. It would
not, and `launch.rs:684-688` already says why in its own words: a backgrounded job started inside the
shell gets its *own* process group but stays in the same session, *"which is exactly why session id,
not process group id, is what the kill above ... cannot reach."* For exactly the class of process
this item is about, **the session enumeration is the only containment mechanism there is**, and a
member absent from it is never signalled by anything. The residual is therefore not "a confirmation
that overclaims"; it is "a process survives a close, silently."

*Second, there is a third option, and it is the recommended one.* Review 633's leader fallback works
because the leader's pid is **known in advance**. Every *previously enumerated* member's pid is
equally known — from the previous enumeration. So: remember the pids the last enumeration reported
for a session, and on a later enumeration re-check directly, exactly as the leader is re-checked, any
previously-seen pid now absent from the bulk list, instead of reading absence as departure. One
direct check per vanished pid, only on the vanishing path, so emptiness does not become harder to
confirm in the common case — which is what the "refuse emptiness more often" option costs. The
information is available in precisely the scenario at issue:
`a_live_hup_immune_backgrounded_job_is_reported_as_a_session_member` asserts that
`processes_in_session` *does* report that job as a member, so in the failing run its pid had been
seen. **Known limit, to be documented rather than claimed closed:** a member never seen in any
enumeration stays invisible, because nothing can re-check a pid that was never named. Strictly
smaller residue than today's, not zero.

This changes production containment behaviour and adds per-session state, so it wants a decision
record rather than a slice.

**Correction, 2026-11-16 (review 683 round 7): the recall design above does not address the red that
prompted this item, and shipping it must not be read as discharging this watch.** The two framings
above were written from a twelve-line window around the panic. Reading run `43779370314`'s full
attempt-1 log — **66 enumerations, not one** — refutes the bulk-omission hypothesis:

```
reads:        1      2 .. 63            64, 65, 66
members:      3      2  (x62)            0, 0, 0
bulk pids:  137     136/137 throughout   137     <- never short, never empty
leader 6712: present  absent (re-checked directly on 65 of 66 reads)
```

`list_all_pids` never returned a short list, including on the three reads that found nobody; members
were found *within* the bulk list for 62 consecutive reads and then stopped. So the final zero came
from members ceasing to satisfy `live_member_of_session` — not from the bulk list ceasing to name
them. **Session-member recall triggers on absence from the bulk list, which never happened here**, and
after the round-6 safety fix it re-checks with `live_member_of_session`, the very predicate that
returned false. RFC-078 remains worth accepting as a *precautionary* closure of a confirmed-reachable
logic gap; it is not the fix for this observation.

**So this watch stays open on a different question than the one above:** what makes a member stop
matching its own session while still alive. `live_member_of_session` answers `Some(false)` only on
`ESRCH`, `getsid != session_id`, or `is_gone_or_going` — and the assertion four milliseconds later
established the tracked pid was alive and not `is_gone_or_going`. The round-4 diagnostic captures
`getsid` against the session id, which is the discriminator, so the next occurrence answers it.

**Cheapest thing that would have avoided six rounds of this, and the one that was done first:** the
enumeration log used to print `members.len()` and discard `members`. **Done in `de4e0e3`,
2026-11-16** (review 683 round 7) — it now prints `done, {} member(s) found: {members:?}`, so a
future red says *which* member vanished instead of only how many. **Corrected 2026-11-21, review
713: this paragraph stood in the present tense for five days after the work landed**, and the
reviewer read it as current state rather than checking `launch.rs` — carrying "still untaken" into
`release-0.41.0.md`, RFC-077's Final Acceptance Decision and `release-0.42.0-scoping.md`, where it
became a line item of an authorised release scope. The dev team caught it by reading the tree.
State-asserting text, in the document that warns about state-asserting text.

  **The product decision above was made 2026-11-18, and the option list it was made against was
incomplete.** All three options concern the *predicate*; none concerned what the user is told.
Traced: `confirmed` is read at `shell.rs:6084` and reaches exactly one destination, the audit
record `SafeCloseDecision::Closed { terminal_session_confirmed_empty }`, which
`audit/integration.rs:1379` turns into `AuditOutcome::Applied`/`Failed`. Nothing else consumes it
and **nothing branches on it**. Meanwhile `locales/en.ftl:1432`, shown before the click whenever a
running process is a reason to confirm (`project_close_dialog_names_running_processes`, under
RFC-034 D4's "say it before the click" rule), promises *"Anything started from these terminals ends
too, including a backgrounded job."* So the dialog makes an unconditional promise naming the exact
class this gap concerns, and the close then says nothing when it could not be verified. **Option
(a)'s own cost line — "cost: stated, not merely assumed" — is therefore false as written:** stated
in this handoff, contradicted at the surface.

  **Decision taken (owner, 2026-11-18), three parts in order.** (1) Make the claim honest where the
claim is made: split `SessionConfirmedEmpty`'s single `confirmed: bool` into the reasons
`termination.rs`'s three push sites already distinguish, and surface exactly one — *a session we
tried to empty had survivors or could not be ruled empty* — never the bare bool, which also means
"no live pane", "enumeration could not run" and "the user detached deliberately". (2) Accept
RFC-078 as a precautionary closure with its known limit documented. (3) RFC-078 does **not**
discharge this watch: recall triggers on absence from the bulk list, which run `43779370314` shows
never happened. Part 1 is what gates 0.41.0; parts 2 and 3 do not.

  **Part 1 is safe to do — it has no actuator — but it must fix one defect first.**
`terminate_project_live_work` initialises `let mut terminal_session_confirmed_empty = true;`
(`shell.rs:6133`). Every assignment below it follows this project's "never a hopeful default" rule
(the `(false, false)` branch at D11/review 501, both `= false` continues, the `&=`); the
**initialiser** does not, and the empty-loop case bypasses all of them. `running_processes` counts
active agent runs with no active terminal of their own (`project/session.rs:2264-2277`), so a
project whose only live work is such a run opens the modal, takes the terminate branch, finds
`live_terminal_ids` empty, never executes the loop, and returns `true` — audit `Applied`,
"confirmed empty", with no enumeration ever run, and `&& closed` does not mask it. Vacuously true
in the overclaim direction. Fix the initialiser, or give the vacuous case its own reason, before
anything surfaces this flag. Constraints on the notice itself, and its shape as an eighth typed
`*_notice` on `State`: `.git-exclude/reviewed/tekstide-containment-watch-product-decision-review.md`.

  **Part 1 landed 2026-11-18 (`676d32d`), reviewed at 695, with two required follow-ups and one
residual that must stay written down.** The defect is fixed: `terminate_project_live_work` returns
`TerminalSessionConfirmation` (`NothingToCheck`/`Confirmed`/`NotConfirmed`) instead of a `bool`
initialised at `true`, and the audit record's written values are byte-identical in every reachable
case (verified case by case — `any_checked = true` sits at the top of the loop body, so a
pane-less terminal still reads `NotConfirmed`, as the old `= false` did). The notice itself
(`ContainmentNotice`, zero fields, no pids or command names) renders in `status_bar` — accepted:
`project_board_notifications` is route-scoped and `active_project_status_fields` project-scoped,
and by the time this is known the project that raised it is gone.

  Required follow-ups: **(i)** the notice is **set-only** — `if closed && should_notify() { … =
Some(…) }` with no `else`, and nothing writes `None` — so in an always-rendered status bar it
persists for the session and is actively false after the next clean close. Clear it at the top of
`apply_project_close_confirmation`. (`save_all_notice`'s "never cleared" precedent does not
transfer: that one renders inside `surface::editor::view`, which disappears with the project and
the route.) **(ii)** `NothingToCheck::for_audit_record()` must be `false`. As landed it is `true`,
correct in the record only because `&& closed` masks it on the blocked branch — which is exactly
what D11 (review 501) required not be relied on, in a comment this change deleted ("a value that is
wrong but currently masked is exactly the shape that produced review 490's own data-loss defect").
The same change also stops the durable record claiming `terminal_session_confirmed_empty: true` for
the vacuous case, which part 1 otherwise leaves overclaiming one surface over from the one it fixed.

  **Named residual, not to be rediscovered:** even with (ii), the audit record has no honest arm for
"there was nothing to confirm" — `AuditOutcome` offers `Applied`/`Failed`/`Cancelled`/`Blocked`, and
`Failed` implies an attempt (the RFC-066 D10 reasoning already in `safe_close_decision_record`).
Expressing it needs a new outcome, or an outcome no longer derived from this single bool, and both
touch records already on disk, where the deserializer is the writer nobody lists. Out of scope for
part 1.

  **Part 1 is discharged, 2026-11-18 (`1b870eb`, reviewed at 695 round 2).** Both required
follow-ups landed and were verified: the notice is cleared unconditionally as the first statement
of `apply_project_close_confirmation` (and the function has no early return, so every path either
re-raises it or leaves it cleared), and `for_audit_record()` is now `matches!(self,
Self::Confirmed)` with D11's reasoning restored in the method's own doc. No test churn, for the
reason the review predicted and then checked: `attempt_close_project_tab`'s `SafeToClose` branch
writes no `SafeCloseDecision` record at all, so an idle close never wrote `Applied` to flip.
**Nothing in part 1 gates 0.41.0 any longer.**

  One consequence on record: narrowing `for_audit_record()` to `Confirmed` enlarges the
`AuditOutcome::Failed` population by one more case than part 1's own two — a live terminal that
exits on its own between the dialog opening and `Close` being pressed now yields `NothingToCheck`
and records `Failed` where it used to record `Applied`, for a close where nothing went wrong. The
right value for the *field*, the wrong word for the *outcome*: the named residual above, not a new
defect, and a reason to close that residual eventually rather than to restore the masked `true`.

  **Parts 2 and 3 taken, 2026-11-18: RFC-078 is accepted** (`rfcs/accepted/078-session-member-recall-when-the-bulk-enumeration-stops-naming-a-known-member.md`,
D1 as written, no slice begun, delivery-plan row added, `rfcs/README.md` updated). Accepted as a
**precautionary** closure of a separately confirmed logic gap, and part 3 is recorded in the RFC's
own *Decided on acceptance* section rather than only here: **it does not discharge this watch.**
Recall triggers on absence from the bulk list, and run `43779370314`'s full 66-enumeration log
shows the list was never short — so this watch stays open on its own question, what makes a
bulk-visible member stop matching its own session while alive, which the round-4 diagnostic's
`getsid` capture is the discriminator for.

  Two things the acceptance binds rather than leaves to the implementation slice, both carried into
the RFC's acceptance section: the recall re-check is `live_member_of_session`, never a
membership-blind oracle (a reused pid would otherwise reach `signal_candidates(..., SIGKILL)` on
this shared machine — a review finding made before implementation, not after); and the recalled set
is updated after *every* enumeration that returns `Some(members)`, which the RFC's own Risks
section names as the cache-consistency failure that still compiles and still passes a test written
against the easy case. **Known limit, to be quoted as the RFC states it** — "never named by an
earlier enumeration of *this same close*", not "never seen over the session's life", because no
enumeration runs outside a close — and the Risks section requires it in the implementing commit
message and the release note, not only in the document.

  **Still open on this watch after parts 1-3:** the unexplained question above — what makes a
bulk-visible member stop matching its own session while still alive. **Corrected 2026-11-22: this
paragraph claimed the cheapest step toward it "remains untaken — the enumeration log prints
`members.len()` and discards the pids". The pids have been printed since `de4e0e3`, 2026-11-16**
(`launch.rs:1004`, `"processes_in_session: done, {} member(s) found: {members:?}"`). This is the
**second** correction of this same claim and the second time a correction inside this one file did
not reach a sibling instance: review 713 found it in four documents and fixed the paragraph above
on 2026-11-21, and this paragraph survived it. The diagnostic that will answer the watch's next
occurrence is in place; what is outstanding is an occurrence to read it on.

- [ ] ~~**Both AUR packages' `pkgver` match the version just released.**~~ **STRUCK 2026-11-22: the owner dropped AUR support; the alternative named is Flathub (`flathub-distribution-assessment.md`). Nothing was ever published, so this gate never had a subject.** Original text kept below for the history only — do not run it.
- [ ] *(struck, see above)* **Both AUR packages' `pkgver` match the version just released.** `tekstide` (source, from crates.io) and `tekstide-bin` (from the Linux release asset) are two separate AUR packages as of 2026-10-21; a bump to one is not a bump to the other. This project has already shipped with the AUR package a release behind (reviews 561-562), which is why this is a watch and not a trusted step: check both package pages against the released version, and treat a mismatch as unfinished release work. Scope, constraints and the schedule for doing this from CI instead: `aur-ci-publishing.md`. **Corrected 2026-11-12: there are no package pages to check yet.** Both names were booked with placeholder content on 2026-10-21 and deleted, so neither package exists; until the first publication lands, this watch has nothing to compare against. At 0.39.0 it is discharged by "First publication" below instead; from the release after that it reads as written. Read the state from the AUR's own RPC rather than the web pages, which sit behind bot protection and could not be read by tooling on 2026-11-12: `curl 'https://aur.archlinux.org/rpc/v5/info?arg[]=tekstide&arg[]=tekstide-bin'`.
- [ ] **Public accessibility wording unchanged.** README, release notes and the book's landing page (`docs/src/introduction.md`) say Tekstide has **no** screen-reader support. Not "limited", not "planned", not "partial".

## Review

- [ ] Create a release-candidate review request package.
- [ ] Include observed gate output summaries.
- [ ] Include known limitations and deferred themes.
- [ ] Receive an accepted review response before tagging.
- [ ] **Write the acceptance into the handoff pack's own `## Final Acceptance Decision`, before
      tagging.** Added 2026-10-11, review 526, after finding that section blank in every pack that
      has ever carried it — RFC-065, RFC-066, RFC-027 and RFC-067, four shipped releases. The
      review responses live in `.git-exclude/reviewed/`, which `.gitignore` excludes, so the
      repository held no record of any acceptance decision or its reasons. Tick the box, name the
      review rounds, and write what the acceptance rests on, which defects were found and fixed,
      and what was deferred rather than fixed. The untracked response is correspondence; the pack
      is the record.
- [ ] **Move the RFC's `rfcs/README.md` row from the `## Accepted` table to `## Implemented`, not
      only its link and status text.** Added 2026-11-22, after `0.42.0`'s own publish did the link
      (`./accepted/` -> `./done/`) and the status sentence and left the row sitting under
      `## Accepted`, where RFC-078 stayed for a day. `rfc_docs_invariants` cannot see it: the row's
      link still resolves and its status text still agrees with its folder, so every check passes
      while the first place a reader looks for startable work advertises a shipped RFC. RFC-077's
      own publish did move it (`10f7949`), so the convention existed and only the checklist did not
      say it. **Candidate invariant, cheap and not yet written:** no row whose link points into
      `done/` may appear under `## Accepted`, and vice versa.
- [ ] **Confirm no document yet claims the release.** Added 2026-10-11 after review 522. The
      candidate's status lines say *"candidate, not yet published"* in every one of the five places;
      the flip to *"released"* belongs to the publish commit, with the tag and the post-publish
      check behind it. `rfc_docs_invariants`'
      `the_newest_release_claimed_in_the_changelog_has_a_publish_record` enforces this for
      `CHANGELOG.md` against `rfcs/handoffs/release-<version>.md`, a record only a publish writes —
      so the gate already covers the place that matters. For the four other status places, sweep the
      **status-line shape, not the version string**:
      `grep -rnE "^(Status:|status:).*[Rr]eleased" --include="*.md" rfcs/` and read each hit against
      whether that version actually published.
- [ ] **Corrected 2026-10-11, review 523 — the first version of this item was a check that could
      not fail on its own defect.** It said to grep `released (as )?.?<version>`. Against the
      `0.34.0` candidate that matched six of the seven false sites and **missed `CHANGELOG.md:5`**,
      whose line read `Status: **released 2026-10-11.**` — a date, no version string. The one
      document every other invariant treats as ground truth was the one the grep could not see, and
      a changelog-only slip is the most likely form of this mistake because the cut starts there. A
      pattern built from the version is the wrong shape; the status line is the thing being
      claimed.

## Post-Publish Verification

- [ ] **Download both published `.crate` files and compare their *contents*, not their bytes.** A
      `.crate` is a gzip envelope; the published and local archives differ byte-wise every time.
      `tar xzf` both and `diff -r` the extracted trees.

      **Added 2026-12-05, at `0.43.0`: compare against the tagged commit, not `target/package/`.**
      `cargo publish --workspace` does not overwrite `target/package/<name>-<v>.crate`. At `0.43.0`
      those archives were from the candidate's dry run (`c22a0a8`), three rounds before the tag. A
      diff against them listed exactly the files changed since, and said nothing about the publish.
      Compare each published file with `git show <tag>:<path>`. `Cargo.toml.orig` is the crate's
      manifest. `LICENSE` and `NOTICE` come from the root, and so does a `readme = "../../README.md"`.
      Check the generated `Cargo.toml`, `Cargo.lock` and `.cargo_vcs_info.json` by the rules below.

- [ ] **Two differences are expected, and neither is a defect. Anything else is.** Added 2026-09-12,
      after `0.18.0`'s verification produced both and they read alarming for about a minute:

      **(a) `Cargo.lock` differs in the `tekstide` package, and the published one is the correct
      one.** `cargo package -p tekstide` resolves `tekstide-core` from **crates.io** — the
      *previous* release — because the new one is not published yet, so the local archive's
      lockfile carries the previous release's transitive versions. `cargo publish --workspace`
      publishes core **first**, so the published `tekstide`'s lockfile resolves against the new
      core. At `0.18.0` the local archive said `libsqlite3-sys 0.37.0` and carried `rsqlite-vfs`;
      the published one said `0.38.2` and dropped it, matching the working tree. This is the same
      version-range arrangement the `cargo package -p tekstide` note above describes, seen from the
      other end.

      **So the check is not "published == local". It is: the published `tekstide` lockfile names
      the version of `tekstide-core` just published, and its transitive versions match the working
      tree's `Cargo.lock`.**

      **(b) `.cargo_vcs_info.json` names the commit `cargo publish` ran from, which is HEAD — not
      the tag**, if any commit landed between the reviewed candidate and the publish. At `0.18.0`
      it named the flake-register commit one past the tag. Content is unaffected; provenance
      metadata points one commit later. **Publish from the tagged commit if you want them to
      agree**, or accept it knowingly — but do not discover it after the fact twice.

- [ ] **Install it the way a beginner would, on a machine without `cargo` on `PATH`.** Added
      2026-10-13 (RFC-029). The one-liner the README leads with, run for real against the artifact
      this release just published — not a local mock, not the four-line form, and not read from the
      page and assumed. Then run the installed binary and check `--version` reports this release.
      **This is the check that the release actually reaches a user who has no Rust toolchain**,
      which is the whole point of RFC-029; every other step here verifies something narrower. It
      sits after publishing for the same reason `cargo install` does: the artifact has to exist
      first.
- [ ] **Run `rfcs/handoffs/post-publish-check.sh <version>` for the release just published AND for the previous
      one** (`--no-install` for the two structural checks alone; without it the script also builds the release
      with `cargo install tekstide --version <v>` into a temporary root, which is a full build). Added by
      RFC-056 PR-056-A. **It exists because `0.26.0`'s own verification checked only `0.26.0`**, and the defect
      was in `0.25.0`: every published `tekstide` up to `0.26.0` pinned its core as `version = "0"` (any `0.x`),
      so `cargo install tekstide --version 0.25.0` resolved the *newest* core and stopped compiling on three
      non-exhaustive `match`es the day `0.26.0` was published. A new core can break an old app, and **only an old
      app shows it** -- so the previous release is not optional. Three checks: the app's `tekstide-core`
      requirement is this release's own version and not `"0"`; the app archive's `Cargo.lock` names the *matching*
      core; and the install builds. **A pre-`0.27.0` release fails the first check by construction** (its metadata
      is frozen and cannot be repaired), so for those the script's failure is the expected record of the defect,
      not a new one.
- [ ] `LICENSE` and `NOTICE` present in **both published** archives, and `NOTICE` names the
      versions actually shipped. Checked against the download, not the local package directory.

## Tagging

**The publish record names who actually ran the commands, not who authorised them. Added
2026-11-14, review 676, after the same misattribution shipped in two consecutive release records.**
`release-0.39.0.md` and `release-0.40.0.md` each stated that `cargo publish`, the tag and the
GitHub release "were the owner's own actions"; in both releases the owner **authorised** and the
reviewer **executed**. The first was corrected on 2026-11-12 and the correction did not reach the
second, which is the part worth a checklist line: **before writing a release record, read the
previous one's own dated corrections.** Authorisation and execution are different facts, and in a
three-party project the record is the only place that distinction survives.

- [ ] Tag name matches the release version.
- [ ] Tag points at the reviewed release commit.
- [ ] Post-publish/post-tag package or artifact verification is recorded.

## Release Artifacts

RFC-029 PR-029-C, D5 (Linux); RFC-028 D7, PR-028-F (macOS, `aarch64-apple-darwin` only): every
published artifact has a published checksum. `.github/workflows/release.yml` runs automatically
on the version tag pushed above — nothing here is a manual step unless the workflow itself
failed.

- [ ] `.github/workflows/release.yml` ran for this tag and succeeded — **both jobs**, `artifacts`
      (Linux) and `artifacts-macos`, checked in the Actions tab, not assumed from the tag
      existing or from one job's own green check.
- [ ] **`artifacts-macos` depends on `artifacts` (`needs:`) so it never races to create the
      release, but that dependency has a failure mode of its own**: if `artifacts` succeeds and
      `artifacts-macos` then fails, the GitHub Release for this tag already exists and already
      carries the Linux asset — a real, downloadable release, missing only the macOS one. Check
      both jobs individually, not only the workflow run's overall conclusion.
- [ ] The GitHub Release for this tag carries, from the Linux job: `tekstide-x86_64-linux`,
      `tekstide-x86_64-linux.sha256`, `NOTICE`, `LICENSE`. From the macOS job:
      `tekstide-aarch64-macos` and `tekstide-aarch64-macos.sha256` (the macOS job does not
      re-upload `NOTICE`/`LICENSE` — the Linux job already owns them on this release).
- [ ] **Downloaded, not just listed**: `gh release download <version> && sha256sum -c
      tekstide-x86_64-linux.sha256` reports `OK` against the actual downloaded Linux file, and
      `shasum -a 256 -c tekstide-aarch64-macos.sha256` reports `OK` against the actual downloaded
      macOS file (macOS ships no `sha256sum`; this is the asset's own verification command, not a
      Linux substitute for it).
- [ ] `./tekstide-x86_64-linux --version` reports this release's own version.
- [ ] **The macOS staged-artifact smoke test ran in CI, before upload, review 653.** `release.yml`'s
      `artifacts-macos` job now runs `tekstide-aarch64-macos --version` on the *staged* binary and
      asserts it names this release's own tag, before uploading it. Discharged by pointing at that
      run's own log (the `Smoke-test the staged artifact before it is published` step) — no Apple
      hardware needed for this box specifically, since it runs on the GitHub-hosted macOS runner.
      This proves the uploaded bytes execute and report the right version; it does not prove the
      *downloaded* file runs, which is the next box.
- [ ] **`./tekstide-aarch64-macos --version` reports this release's own version — on a Mac, after
      downloading it.** Still impossible without real Apple hardware, which is the same dependency
      the Run It gate's own answer settles. **Not merely left unchecked and silent**: RFC-028
      *Acceptance* option (2), taken 2026-10-31, means this release's notes explicitly disclose
      that no human has run the downloaded binary, so this gap is named rather than looking like a
      skipped step nobody noticed. A gap that is named is not the same as a gap that is missing.
- [ ] **The checksum is described only as what it is** (`what-the-installer-must-not-do.md` §3):
      *verified against its published checksum*, in the release notes and anywhere else it is
      mentioned. Never *secure*, *safe*, *signed*, or unqualified *verified* — this binary is not
      byte-reproducible from a fresh clone (measured at the `0.36.0` tag: two independent
      `--locked` builds of the identical source produced different SHA-256 sums), so the checksum
      proves the download arrived intact, not that the release can be independently rebuilt. True
      of the macOS binary for the same reason; not separately measured there, since the cause
      (build-path-derived debug info) is toolchain-level, not platform-specific.

## First Release With A macOS Artifact — discharged and removed

**Both boxes ticked and the section deleted at the `0.38.0` release, 2026-11-01, as its own
text instructed.** What it required is done and recorded elsewhere, so nothing here depends on
memory: the three platform-claim sentences now say *"Linux, and macOS on Apple Silicon"* with
what is and is not verified beside them (`README.md`, `docs/src/introduction.md`,
`docs/src/users/getting-started.md`), and the B1 socket-path fix landed with both headroom
diagnostics promoted to real assertions against the real ambient `$TMPDIR`. See
`release-0.38.0.md` for that release's own record. **This heading stays for one release and is
then deleted too** — a reader of the next cut should not wonder what used to be here.

## AUR Package — WITHDRAWN 2026-11-22

**The owner dropped AUR support on 2026-11-22 and named Flathub as the alternative. Do not run
anything in this section.** It is kept because the procedure below was worked out the hard way —
the orphan/restore/adopt sequence the AUR's own hook forced after the two names were booked and
deleted — and that knowledge should not be lost to a decision that was never about the procedure.
**Nothing was ever published to the AUR**, so no user-facing install path changed when this was
withdrawn. The replacement channel is assessed in
[`flathub-distribution-assessment.md`](./flathub-distribution-assessment.md), which raises two
findings the owner must weigh first: Flathub rejects "overly permissive configurations", and this
product needs host-spawn and host-filesystem permissions to do its job; and Flathub's own policy
states that a manifest may not be AI-generated or AI-assisted, which would make that artefact the
owner's to author alone.

Two packages, two separate procedures below — item 396 above is the standing watch that both
`pkgver`s match the release; this section is what makes that true.

### First publication -- 0.39.0 only

**Neither package exists on the AUR, and both procedures below are written as bumps.** The two names
were booked with placeholder content on 2026-10-21 and deleted; publication is deferred to 0.39.0
(decided 2026-11-12, `aur-ci-publishing.md`). At 0.39.0 these are therefore *first publications*,
which is a different sequence from every release after it. It is written down because an unwritten
step discovered during a cut is how `0.37.0`'s own gate went red for a reason that had nothing to do
with the release.

**Corrected 2026-11-12, during the publication itself: a push does not restore a deleted package,
and the sequence below is what the AUR actually requires.** The first draft of this subsection said
clone, rebase, push. The clone part was right — the repository survives deletion and the booking
commit is in it — but the push was declined by the AUR's own hook, in as many words: *"tekstide was
deleted; pushing does not restore it."* No rebase was needed either; a clone gives an ordinary
branch and the new commit sits on top of the booking commit cleanly.

- [ ] For each of `tekstide` and `tekstide-bin`: clone `ssh://aur@aur.archlinux.org/<pkgbase>.git`.
      **Expect the booking commit, not an empty repository** — a deleted package's repository
      "typically remains available" (AUR submission guidelines), so the usual "you appear to have
      cloned an empty repository" warning will *not* appear.
- [ ] `ssh aur@aur.archlinux.org restore <pkgbase>`. **It comes back as an orphan**, carrying its
      old content — so whatever was deleted is publicly visible again from this moment until the
      real content is pushed. Keep that window short: have the new `PKGBUILD` and `.SRCINFO` built,
      `makepkg`-proven and `namcap`-clean *before* running this, not after.
- [ ] `ssh aur@aur.archlinux.org adopt <pkgbase>`. **This files a request; it does not make you the
      maintainer.** *"A Package Maintainer must grant it before you become the maintainer"* — a
      third party, on their own schedule, through the `aur-requests` list.
- [ ] **Wait for the grant. Until then the push is refused**, with
      *"<pkgbase> is orphaned … a Package Maintainer must grant it before you can push."* This is a
      real dependency on someone outside this project and it is the reason a first publication
      cannot be scheduled inside a release's own window. Plan it as its own step, after the release.
- [ ] Once adoption is granted: `git push origin master`, and set
      `git config user.name`/`user.email` **in each clone, before committing**, if the global git
      identity is not the one that should appear on a public package page. The guidelines warn this
      is "very difficult to change after pushing"; at this project's own booking commits the
      identity used was the GitHub `users.noreply.github.com` address, and the real publication
      commits match it deliberately.
- [ ] After both pushes, confirm both packages are actually live, from the RPC rather than the web
      pages: `curl 'https://aur.archlinux.org/rpc/v5/info?arg[]=tekstide&arg[]=tekstide-bin'` must
      report `resultcount: 2`, with each `Version` matching this release. A `0` here means the push
      did not create the package, whatever the push appeared to say. **The RPC also lags**: a
      restore was not visible through it minutes afterwards, so treat a `0` immediately after an
      action as unknown rather than as a failure, and re-check.
- [ ] **Delete this subsection once both packages are live.** From the next release on, the
      per-package procedures below are the whole of it -- a first-publication path left standing is
      the same state-asserting-text failure the Run It section records.

### `tekstide` (source)

RFC-029 PR-029-E, D6: `packaging/aur/PKGBUILD` builds from the `tekstide` crate's own crates.io
tarball, not from a GitHub release asset — it is not blocked by anything above, but it does go
stale every release, since `pkgver` is pinned, not tracked.

- [ ] After `cargo publish --workspace` above has actually landed the new version on crates.io:
      bump `pkgver` to match, reset `pkgrel` to `1`, replace `sha256sums` with the new tarball's own
      sum (`curl .../api/v1/crates/tekstide/<v>/download | sha256sum`), and regenerate `.SRCINFO`
      (`makepkg --printsrcinfo > .SRCINFO`).
- [ ] `makepkg --noconfirm -f` builds clean from the bumped `PKGBUILD`, and the packaged
      `usr/bin/tekstide --version` reports the new version. Run this for real, from a real
      `makepkg` invocation — not a bare `cargo build`, which does not see this distro's
      `makepkg.conf` and will not catch the `CFLAGS`/`-flto` defect the build already carries a
      fix for.
- [ ] `namcap PKGBUILD` and `namcap <built package>` both clean of anything beyond the
      implicitly-satisfied-glibc/gcc-libs warnings every Rust package gets.

### `tekstide-bin` (prebuilt)

`packaging/aur/tekstide-bin/PKGBUILD` builds from the Linux release asset
(`tekstide-$CARCH-linux`, uploaded by `.github/workflows/release.yml`) rather than from source — it
has no build step at all, so it cannot go stale the same way the source package's own `CFLAGS` fix
can, but its `pkgver`, `source=` URLs and `sha256sums` are tied to a real, already-published
release and so cannot be filled in before one exists. **Must only ever point at a release that has
already landed**, never at the one still being prepared.

- [ ] After this release's own assets are uploaded (the Linux binary, `LICENSE`, `NOTICE` all
      present under `https://github.com/nabbisen/tekstide/releases/download/<v>/`): bump `pkgver`
      to match, reset `pkgrel` to `1`. The three `source=` URLs resolve automatically from `pkgver`;
      only the three `sha256sums` need recomputing, from the real downloaded assets
      (`curl -fsSL <url> | sha256sum`), never carried forward from a prior release.
- [ ] Regenerate `.SRCINFO` (`makepkg --printsrcinfo > .SRCINFO`, from inside
      `packaging/aur/tekstide-bin/`).
- [ ] `makepkg --noconfirm -f` completes (fast — an unpack-and-install, not a build; if it is slow,
      something is being built that should not be) and the packaged `usr/bin/tekstide --version`
      reports the new version.
- [ ] `namcap PKGBUILD` and `namcap <built package>` both clean of anything beyond the
      implicitly-satisfied-glibc/gcc-libs warnings every Rust package gets.
- [ ] `ldd` against the real downloaded binary still matches `depends` — read it fresh each
      release, not carried forward from the source package's own list, even though the two have so
      far matched exactly (same binary, same build).

### Both packages

- [ ] Nothing here publishes to the real AUR. That is the owner's own account and action.
