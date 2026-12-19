---
title: "Dependency advisories: what we carry, why, and what retires it"
status: "Register. Opened 2026-09-12, before `0.18.0`'s cut. Reviewed every release."
rfc_file: "none — maintenance register, like `test-process-leak.md`"
target_milestone: "M12"
created: "2026-09-12"
---

# Dependency advisories

**Why this exists.** Until 2026-09-12 this project had **no dependency advisory scan and no step in
the release checklist for one**, through seventeen releases. The gap was found when the snora team
told five other teams — explicitly not us — that their own first scan had found two real
denial-of-service CVEs in `quick-xml`, reached through `iced` → `winit` → `wayland-scanner`. That is
**iced's graph, not snora's**, so it applied to us and we were not on the letter.

**We were already clean, by luck rather than by process.** The dependency-currency slice's
`cargo update` on 2026-09-10 had lifted `wayland-scanner` to `0.31.11` and `quick-xml` to `0.41.0`
— the fixed versions — two days before the advisory reached us. A routine maintenance slice closed a
vulnerability nobody here knew about. That is a good outcome and a bad process: nothing would have
told us if it had gone the other way.

## The gate

**Since 2026-12-19: `cargo deny --locked check advisories`,** configured by `deny.toml`, in
`.github/workflows/advisories.yml`. It runs when the dependency set or the check changes, for every
release candidate, and by hand on a specific signal (*2026-12-19* below). It **fails** on any
vulnerability, on any unmaintained, unsound or yanked finding that `deny.toml` does not ignore by
name, and on an ignore that no longer matches anything.

*Until 2026-12-19 the release gate was `cargo audit`,* which exits non-zero only on a vulnerability
and leaves `unmaintained` and `unsound` as warnings to read. The sections below that quote
`cargo audit` output are that history, and they stay as written.

**The pass condition is: zero vulnerabilities, and every other finding is a row of this register.**
A finding that is not here is a new advisory, or a dependency change that pulled one in. A row here that no longer appears has been retired upstream and must be deleted, not left
to rot: a register that keeps rows past their own justification is the state-asserting-text failure
`ARCHITECTURE.md` records.

## What we carry, as of 2026-09-12 (`0.18.0`, 418 crates)

**Zero vulnerabilities.** Three warnings, all from `iced`'s graph, none of ours, none with a
published fix:

| Advisory | Crate | Class | Reached by | Reachability here |
| --- | --- | --- | --- | --- |
| `RUSTSEC-2024-0436` | `paste 1.0.15` | unmaintained | `metal` | **None on Linux.** `metal` is macOS-only; the crate is in `Cargo.lock` (which records every platform) and in no Linux build. Same shape as the 29 `windows*` crates. |
| `RUSTSEC-2026-0192` | `ttf-parser 0.25.1` | unmaintained | `fontdb`, `owned_ttf_parser` | Run time, font parsing on the default text path. |
| `RUSTSEC-2026-0253` | `lru 0.16.4` | **unsound** | `cryoglyph` → `iced_wgpu` → `iced_renderer` → `iced` | Run time, GPU text rendering. **Verified as a normal (non-dev, non-build) dependency of `tekstide` on Linux** with `cargo tree -e normal -i`. |

**`lru` cannot be cleared, and that is now confirmed upstream rather than inferred.** snora's
2026-09-12 correction states that `cryoglyph` holds it below the patched `0.18.2` and has no release
that lifts it, so neither they nor we can move it. **Verified here, not taken on their word:**
`cargo update -p lru --dry-run` locks **0 packages**. The retirement condition for this row is
therefore **a `cryoglyph` release that lifts its `lru` bound**, not merely "a published fix" — the
fix exists and is unreachable.

Reachability is also sharper than this register first recorded: the use-after-free needs a stored
key whose `Drop` **panics**, with unwinding enabled. That is not a realistic path for this
application, and it is memory corruption on a run-time path, which is why it stays named here and
is not folded in with the two unmaintained rows.

**`lru` is the one to watch, and it was not on snora's original list of three.** Its class is *unsound*, not
*unmaintained*: a potential use-after-free if a `Drop` implementation panics inside
`LruCache::pop()`. We do not call it — nothing in either crate depends on `lru` directly — so
reaching it requires `cryoglyph` to pop an entry whose drop panics during text rendering. That is
remote, and it is not nothing.

**Accepted, all three**, because none has a published upgrade and none is reachable by a path this
product controls. **Each retires when upstream fixes it**, which the gate detects by the row
disappearing.

## Our gate was checked against someone else's failure, and the reason it holds is worth keeping

snora's 2026-09-12 correction: their `cargo-deny` gate had reported *"three advisories, all
unmaintained"* while silently omitting three **unsound** ones, including `lru`. The cause was that
`cargo-deny`'s `unsound` setting is a **scope** (`all`/`workspace`/`transitive`/`none`), not a lint
level, and **its default excludes transitive dependencies** — and every crate in a library's graph
is transitive. An absent key behaving as a permissive default, which checking *values* would never
have caught.

**Checked here, and it does not apply — for a reason, not by luck.** This gate uses `cargo audit`,
where the classes are always reported and only the **exit code** varies: `--deny` controls what
*fails*, `--no-yanked` exists to *disable* a check that is otherwise on. Our own scan found `lru`
when theirs did not. The release checklist already says **read the warnings, do not trust the exit
code** — which is the same lesson, written before their letter arrived, and it is what makes this
gate sound rather than lucky.

**So the thing to protect is the absence of configuration.** Adding a `deny.toml` or an
`.cargo/audit.toml` to this repository would introduce exactly the class of mistake described above:
a file full of keys, one of which is missing, defaulting permissively and silently. **If a config
file is ever wanted here, it must come with an assertion that every advisory class is set
explicitly** — snora's own fix, which now refuses to run when a class is unset, because the failure
was never a wrong value but an absent key.

## What this register must not become

- **A place to silence a vulnerability.** Vulnerabilities are not accepted here; they are fixed, or
  the release does not go. This register is for `unmaintained` and `unsound` warnings only.
- **A list nobody reads.** The reachability column is the point. "It is transitive" is not a reason;
  *which build, which path, and can a user reach it* is.

## 2026-09-16 — snora's follow-up: the two fixes never reached us through them

Letter: `.git-exclude/upstream/snora/receive/260912-0.49.0/snora-advisory-followup-2026-09-16.md`.
**No reply needed**; their standing ask (tell them what our scan finds that their list misses) is
unchanged. Everything below was checked here, not taken from the letter.

- **We already carry both fixed versions**: `memmap2` **0.9.11** and `event-listener` **5.4.2**, from
  the `0.18.0` dependency-currency slice, before this letter arrived. Nothing to run.
- **Their central point holds for us, and more simply than for the teams it was written for.** Both
  crates reach us through `iced` — `memmap2` via `fontdb` → `cosmic-text` → `cryoglyph` →
  `iced_wgpu`, and `event-listener` via `zbus` → `mundy` → `iced_winit` — and **we do not depend on
  snora at all** (checked every manifest). "Upgrade snora and the fixes arrive" was never a route we
  had.
- **`RUSTSEC-2026-0190` (`anyhow`, unsound) does not apply here.** `anyhow` is in neither our graph nor
  our lockfile: `cargo tree -i anyhow --target all` answers *"did not match any packages"*. Recorded
  because a reader of their letter would otherwise go looking for it.
- **Their `paste` correction says what this register already said.** Our row reads "none on Linux;
  the crate is in `Cargo.lock`, which records every platform, and in no Linux build" — which is the
  distinction they are drawing between a graph scan and a lockfile scan. `paste` 1.0.15 still enters
  only through `metal`, macOS-only.
- **`cargo audit` today: the same three allowed warnings** — `paste` (unmaintained), `ttf-parser`
  (unmaintained), `lru` 0.16.4 (unsound). `lru`'s retirement condition is unchanged: a `cryoglyph`
  release that lifts its `lru ^0.16` bound.


## 2026-09-17 — snora 0.50.0: their list describes their graph, not ours

Letter: `.git-exclude/upstream/snora/receive/0.50.0/snora-advisory-scope-2026-09-16.md`. **No reply
needed**, and they are stopping advisory-by-advisory notes. The durable rule is now in their threat
model: *anything snora publishes describes snora's graph, never a bound on an adopter's.*

**Checked against our graph, as they ask:**

- **`anyhow` (`RUSTSEC-2026-0190`)**: absent — `cargo tree -i anyhow --target all` matches no package,
  and it is not in `Cargo.lock`. Their corrected advice does not change anything for us.
- **`crossbeam-epoch`** (reached through iced's `image` feature in another team's graph): absent. We
  enable iced's `tokio` and `advanced` features only.

**The rule matches how this register already works**: every row here was judged against our own graph
with `cargo tree`, never taken from an upstream list.

## 2026-10-06 — RFC-026 slice B: `notify` 8.2.0 adopted (review 452)

**What was added, and why.** `notify` (default features off) watches the project's expanded folders
for changes, so the explorer and an open document can see a file created, renamed or deleted without
the user reopening anything. Non-recursive per-directory watches only. Evaluation: `rfcs/handoffs/026-file-watcher/d4-notify-evaluation.md`.

**Linux build (what ships and runs), five new crates:**

| Crate | Version | Licence | Role |
| --- | --- | --- | --- |
| `notify` | 8.2.0 | CC0-1.0 | the watcher |
| `notify-types` | 2.1.0 | MIT OR Apache-2.0 | event types |
| `inotify` | 0.11.5 | ISC | the Linux backend |
| `inotify-sys` | 0.1.8 | ISC | its FFI |
| `mio` | 1.2.4 | MIT | notify's event loop |

**Lock-only, not built on Linux (`Cargo.lock` records every platform):** `kqueue` 1.2.1 and
`kqueue-sys` 1.1.2 (BSD and macOS); `windows-sys` 0.60.2, `windows-targets` 0.53.5, eight
`windows_*` 0.53.1, and `wasi` 0.11.1 (Windows). None is compiled into a Linux build.

**Re-check row — the 9.0 line.** `notify` 9.0.0 has been in release candidates since 2026-01-25
(newest `9.0.0-rc.5`, 2026-08-30, MSRV 1.88, under our 1.90 floor). Retirement condition for the
8.x pin: a stable 9.0 release and a migration, or a reason to stay. **Not a release-date check.**

**What `notify` does when the kernel refuses another watch** (read from `src/inotify.rs`, 8.2.0): a
non-recursive `watch()` returns an error to the caller and records nothing. Our code treats **any**
refusal the same way — see RFC-026 review 452, C1. A panic on notify's event thread is not contained
by the library; our wrapper catches it per call.

**Gate at adoption:** `cargo audit` — zero vulnerabilities; the warnings are the three already in this
register (`paste`, `ttf-parser`, `lru`), with no new one.

## Three new rows, 2026-10-20 (`0.38.0`'s cycle, 436 crates)

**Zero vulnerabilities; six warnings.** The snora team's 0.53.0 letter named three new advisories
they expected our scan to report. **Verified here by running the gate, not taken on their word** --
`cargo audit` against this lock: `paste`, `ttf-parser` and `lru` as already registered, plus:

| Advisory | Crate | Class | Reached by | Reachability here |
| --- | --- | --- | --- | --- |
| `RUSTSEC-2026-0370` | `zvariant 5.15.0` | unmaintained | `zbus` -> `mundy` -> `iced_winit` -> `iced` | **Linux only.** Run time, system colour-scheme detection. |
| `RUSTSEC-2026-0371` | `zbus_names 4.3.4` | unmaintained | same chain, plus `zbus_macros` | **Linux only.** Same. |
| `RUSTSEC-2026-0372` | `zvariant_derive 5.15.0` | unmaintained | same chain (proc-macro) | **Linux only.** Build time. |

All three are dated 2026-10-16 and all three are `unmaintained`, not vulnerabilities. Their
ID-to-crate mapping in snora's letter is correct.

**The chain, printed rather than described** (`cargo tree --invert -p zvariant@5.15.0 -e normal`):

```
zvariant 5.15.0 <- zbus 5.19.0 <- mundy 0.2.3 <- iced_winit 0.14.0 <- iced 0.14.0 <- tekstide 0.37.0
```

`mundy` is the crate snora's letter does not name, and it is the one that matters: `iced_winit`
declares it under `[target.'cfg(target_os = "linux")'.dependencies.mundy]`, so **these three are
compiled on Linux only** -- the exact inverse of `paste`'s macOS-only shape above, and worth stating
plainly now that macOS is about to ship: on a macOS build they are lock-only and never built.

We reach them because `linux-theme-detection` is in **`iced` 0.14's own default feature list**
(`iced/Cargo.toml`, mapping to `iced_winit/linux-theme-detection` = `dep:mundy` + `mundy/async-io` +
`mundy/color-scheme`), and the workspace takes `iced` with defaults on
(`features = ["tokio", "advanced"]`, no `default-features = false`).

**Retirement conditions -- three, and one of them is ours.** (1) `zvariant`/`zbus_names` maintained
again or replaced inside `mundy`; (2) `mundy` dropping `zbus`; or (3) **us** turning off
`linux-theme-detection`. The third is available today and is *not* a cleanup: it would cost system
light/dark following on Linux, which is product behaviour and therefore a decision, not a
tidy-up. It is recorded here so nobody takes it as a quick win in a dependency slice.

**Accepted by ID for `0.38.0`.** The gate's pass condition is now **zero vulnerabilities and exactly
six warnings** -- `paste`, `ttf-parser`, `lru`, and these three. A seventh is a finding.

## 2026-10-31 -- the `0.38.0` candidate cut's own run found two more; one fixed, one recorded

**A seventh warning did arrive, and this register's own rule caught it rather than letting it
ride into the release unexamined.** `cargo audit` against the candidate cut's lockfile reported
**eight** warnings, not six: the six above, plus `tokio 1.53.1` (`RUSTSEC-2026-0386`, **unsound**
-- `AsyncFd::new` and related constructors violate I/O safety, dated 2026-10-13) and
`clipboard-win 5.4.1` (**yanked**, no advisory id).

**`tokio` fixed, not accepted -- a published fix existed and was reachable, unlike `lru`.**
`cargo tree -e normal -i tokio@1.53.1` shows it reached through `iced_futures` -> `iced` with no
platform `cfg` at all, so it is a normal dependency on every target this project builds, not a
lock-only entry. `cargo update -p tokio --dry-run` resolved to `1.54.1`, inside the advisory's own
patched range (`>=1.53.3`) -- the opposite of `lru`'s own situation, where the same dry-run check
locks zero packages. Applied for real: `tokio 1.53.1 -> 1.54.1`, `Cargo.lock` only, no source
change. `cargo audit` afterward: seven warnings, `tokio` gone. Full workspace suite re-run after
the bump (`tekstide-core` 1164/0/4, `tekstide` 785/0/8, `rfc_docs_invariants` 25/0) clean, same as
before it.

**`clipboard-win` recorded, not fixed -- same shape as the `windows_*`/`metal`/`kqueue` family
already dismissed above, verified the same way rather than assumed from the name.**
`cargo tree -e normal -i clipboard-win@5.4.1` (current platform) finds nothing; `--target all`
shows the real chain: `clipboard-win` <- `window_clipboard` <- `iced_winit` <- `iced` <-
`tekstide`, and `window_clipboard`'s own manifest gates `clipboard-win` to Windows only. **None on
Linux or macOS** -- the crate exists in `Cargo.lock` (which records every platform) and in
neither build this project ships. A yanked version with zero reach here costs nothing to carry;
retires if `window_clipboard` ever bumps past it, which nothing here depends on.

**The gate's pass condition for `0.38.0`'s own tag is now zero vulnerabilities and exactly seven
warnings** -- the six already accepted, plus `clipboard-win`. An eighth, or a `tokio` warning
reappearing, is a finding.

## 2026-11-12 -- the `0.39.0` candidate cut's own run found a real vulnerability and two more
warnings; the vulnerability fixed, one warning fixed, two accepted

**A real vulnerability this time, not only warnings -- `cargo audit` exited non-zero.**
`libsqlite3-sys 0.38.2` (reached by `rusqlite 0.40.2` -> `tekstide-core` -> `tekstide`, a direct,
normal, every-platform dependency: the audit store) carried `RUSTSEC-2026-0459`
(CVE-2026-119375, 6.8 medium, the bundled C SQLite), dated 2026-10-30, fixed at
`libsqlite3-sys >= 0.39.0`. **Checked before assuming a lockfile refresh would do it**:
`cargo update -p rusqlite --dry-run` locked zero packages, because `rusqlite 0.40.2` pins
`libsqlite3-sys` at exactly `0.38.2` -- the same shape `lru`'s own row above describes, a bound
no dry-run update can cross. `rusqlite 0.42.0` (the newest published version; its own manifest
confirmed, not assumed, before bumping: `libsqlite3-sys = "0.39.0"` on every target) needed a
manifest change, not a lockfile one -- `rusqlite = "0.40"` raised to `rusqlite = "0.42"` in the
root `Cargo.toml`. Resolves to `libsqlite3-sys 0.40.0`, inside the patched range. Full workspace
suite re-run after the bump (`tekstide-core` 799/0/8, `tekstide` 1190/0/4, plus doctests and
`rfc_docs_invariants` 28/0) clean, `cargo fmt --check` and `cargo clippy -- -D warnings` both
clean, same as before it. **`cargo audit` afterward: zero vulnerabilities.**

**Two new warnings arrived in the same run.** `pin-utils 0.1.0` (`RUSTSEC-2026-0441`,
unmaintained, dated 2026-10-01) and `rustix 1.1.4` (`RUSTSEC-2026-0486`, **unsound** -- the
extended-attribute functions mark unwritten bytes as initialized when given a zero-length
buffer, dated 2026-10-27).

**`rustix` fixed, not accepted -- a published fix existed and was reachable, the same shape
`tokio` took at `0.38.0`'s own candidate.** `cargo tree -e normal -i rustix@1.1.4` shows it
reached through `alacritty_terminal`, `async-io`/`async-process`/`async-signal`, `calloop`,
`x11rb`, `wayland-backend` and more -- the whole windowing/terminal graph, every platform this
project builds, not a lock-only entry. The advisory's own patched range is `>= 1.1.6`;
`cargo update -p rustix@1.1.4 --dry-run` resolved to `1.1.6`, inside it (the `0.38.44` rustix
also present in the graph is a separate, unaffected major line -- the advisory's own text says
so: *"The 0.38 series ... is not affected"*). Applied for real, `Cargo.lock` only, no manifest or
source change. `cargo audit` afterward: `rustix` gone, both the vulnerability and this warning
cleared in the same pass.

**`pin-utils` accepted, unreachable -- verified, not assumed from `cargo tree`'s default empty
answer.** `cargo tree -e normal -i pin-utils@0.1.0` printed nothing with no `--target` flag,
which asks only about the host target and can misread "not reached here" when the real answer is
"reached on a target this run didn't ask about." Checked both ways: `--target all` finds it
through `wasmtimer` -> `iced_futures` -> `iced` -> `tekstide`; `iced_futures`'s own manifest gates
the dependency `[target.'cfg(target_arch = "wasm32")'.dependencies.wasmtimer]` -- **wasm32 only**,
a target this project does not build for either platform it ships. Same shape as `paste`'s own
macOS-only row above, the mirror image of it: a target this project never builds, not merely one
build among several.

**`async-executor` recorded, not fixed -- found from `0.38.0`'s own `clipboard-win` row's method,
same conclusion.** `cargo tree -e normal -i async-executor@1.14.0` (and `--target all`, same
result): `async-executor 1.14.0` <- `zbus 5.19.0` <- `mundy 0.2.3` <- `iced_winit` <- `iced` <-
`tekstide` -- the identical `mundy` chain the `zvariant`/`zbus_names`/`zvariant_derive` row above
already traces, which that row's own text already establishes as **Linux only**
(`iced_winit`'s `[target.'cfg(target_os = "linux")'.dependencies.mundy]`). Reached at run time on
Linux, through the same system-colour-scheme-detection feature, not a build-only or lock-only
entry. A yanked version with no published advisory id, same shape as `clipboard-win`; retires if
`zbus` or `mundy` ever moves off it, which nothing here depends on.

**The gate's pass condition for `0.39.0`'s own tag is now zero vulnerabilities and exactly nine
warnings** -- the seven already accepted (`paste`, `ttf-parser`, `lru`, `zvariant`, `zbus_names`,
`zvariant_derive`, `clipboard-win`), plus `pin-utils` and `async-executor`. `rustix` and the
`libsqlite3-sys` vulnerability are both gone, not merely unmentioned. A tenth warning, or either
of those two reappearing, is a finding.

## 2026-12-03 -- a tenth warning, found while building the licence gate; fixed

`cargo audit` reported **ten** warnings against the register's nine: the new one was
`pin-project-lite 0.2.17`, **yanked** (no advisory id). `cargo tree -e normal -i
pin-project-lite@0.2.17 --target all` shows it reached through `zbus`, `futures-lite`,
`futures-util` and more under `iced` -> `tekstide`.

**Fixed, not accepted**, as `tokio` and `rustix` were: `cargo update -p pin-project-lite@0.2.17`
locked one package, `0.2.17 -> 0.2.19`. `Cargo.lock` only. `cargo audit` afterward: zero
vulnerabilities and the same nine warnings. **The pass condition is unchanged: zero vulnerabilities
and exactly those nine.** I did not look up why `0.2.17` was yanked.

## 2026-12-03 -- `deny.toml` now exists; this register is its `ignore` list

The licence gate (`dependency-licence-gate.md`) added `deny.toml`, so the section above that says
**"the thing to protect is the absence of configuration"** no longer describes the repository. Its
condition for a config file is met this way: `crates/tekstide/tests/dependency_policy.rs` fails if
`unmaintained`, `unsound`, `yanked` or `unused-ignored-advisory` is missing or weakened.

- **When it runs** (since 2026-12-19; until then, weekly): `.github/workflows/advisories.yml` runs
  `cargo deny check advisories` on a push or pull request that changes the dependency set or the
  check, for every release candidate, and by hand. It fails on any vulnerability, on anything not
  ignored by name, and on an ignore that no longer matches.
- **At release:** the same check, dispatched at the candidate's commit. `cargo audit` left the gate
  on 2026-12-19.
- **Keeping the two files equal is by hand.** Adding or retiring a row here means changing
  `deny.toml`'s `ignore` list in the same commit. The nine current rows:

| `deny.toml` ignore entry | Row |
| --- | --- |
| `RUSTSEC-2024-0436` | `paste`, unmaintained |
| `RUSTSEC-2026-0192` | `ttf-parser`, unmaintained |
| `RUSTSEC-2026-0253` | `lru`, unsound |
| `RUSTSEC-2026-0370` | `zvariant`, unmaintained |
| `RUSTSEC-2026-0371` | `zbus_names`, unmaintained |
| `RUSTSEC-2026-0372` | `zvariant_derive`, unmaintained |
| `RUSTSEC-2026-0441` | `pin-utils`, unmaintained |
| `clipboard-win@5.4.1` | `clipboard-win`, yanked |
| `async-executor@1.14.0` | `async-executor`, yanked |

A yanked entry names a version, so a different yanked version of the same crate is a new finding.

## 2026-12-15 -- the scheduled run was red for a week, and nobody looked

**What happened.** The weekly `advisories.yml` run failed on 2026-12-07 at `a021d4c2`: RUSTSEC-2026-0649
and -0650 in `serde_json` 1.0.151. It failed again on 2026-12-14 at `ed2ba845`, with RUSTSEC-2026-0659
and four yanked crates added. The dev team found it on 2026-12-15, by looking at it while doing
something else.

**Why nobody saw it.** The per-push gate runs `cargo deny check licenses bans sources` and leaves out
advisories on purpose, so that a push stays deterministic. That choice is right, but it means the
one job that watches advisories reports where nobody looks. **The same shape as 2026-09-12:** the
scan existed, and nothing made anyone read it.

**What changes.** Every review request now names the latest scheduled `advisories` run and its
conclusion. A red run is the first item of that request's report, not a note at its end. The fix
itself is ordered as item 745 in `rfc-081-work-order.md`. This register gets its row only if
something has to be carried, and a vulnerability never is.

**Resolved, 2026-12-15 (745).**
- `serde_json` 1.0.157; `serde`, `serde_core` and `serde_derive` 1.0.230; `ab_glyph` 0.2.33;
  `owned_ttf_parser` 0.25.3.
- **None of the three advisories was reachable in any released build.** `raw_value` was off, no
  `RawValue` was used, and no type has a `bool`-keyed map. RUSTSEC-2026-0650 was reproduced only
  with the feature on.
- The manual run `49432078460` at `0fe236de` is green. **No row is added.** The next scheduled run
  is the confirmation.

## 2026-12-19 -- the advisory check is defined by its purpose, not by a timer

**Decided by the owner, 2026-12-19:** *"It shouldn't be something you run on a regular basis."* A
check's content and triggers are defined from its context and purpose.

**Why the timer is withdrawn.** The weekly run existed so that a per-push advisory check would not
turn unrelated commits red. That was a reason against one trigger, not a reason for a timer.
- **In practice it warned nobody early.** It was red for a week, and nobody saw it.
- **The fix for that was another routine.** The 2026-12-15 rule had every review request name the
  latest weekly run. It is withdrawn with the timer.

**The purpose:** a release's dependencies carry no known vulnerability, and every unmaintained,
unsound or yanked finding is a row of this register, with its reason. A change to the dependencies
must not bring in a finding unseen.

**One check, `cargo deny --locked check advisories` with `deny.toml`, run at three triggers:**

| Trigger | Why then | What a red means |
|---|---|---|
| **A push or pull request that changes the dependency set or the check itself:** `Cargo.lock`, any `Cargo.toml`, `deny.toml`, the workflow, or the `cargo-deny` installer | That commit chooses the crates. | The crates it chose carry a finding. The red belongs to that commit. |
| **The release candidate,** dispatched by the release checklist, with the run named in the release record | The candidate decides what users receive. | The release does not go until it is resolved. |
| **A specific signal,** dispatched by hand: a letter from another team, or a published advisory that names a crate in our graph | There is something particular to check. | Whether a patch release is needed. |

**What this gives up, stated:** between releases, a new advisory against crates we did not change
is not seen until one of the three triggers. A fix reaches users only through a release, and every
release is checked.

**`cargo audit` leaves the release gate.** One check with one definition. `cargo audit` cannot
ignore a yanked crate by version, which two rows of this register need. `cargo-deny` already fails on
anything not ignored by name, and on an ignore that no longer matches.

**The order** is `rfcs/handoffs/advisory-check-work-order.md`. **Landed 2026-12-19 as `ce15e89a`
(review 749).**
- The push that changed the workflow started the check by its own path: run `50417659722`,
  `advisories ok`.
- A manual dispatch at the same commit, `50417708485`, is green.
- The text was corrected after it landed, so no page described a check that was not yet true:
  this register's lines, the release checklist, the licence-gate specification, `README.md` and
  *Security decisions*. `deny.toml`'s header comment is corrected by the dev team, with the text
  given in review 749.
