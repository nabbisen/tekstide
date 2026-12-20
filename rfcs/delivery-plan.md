# Tekstide Delivery Plan

Date: 2026-07-28
Covers: M8 through M14 (`0.4.x` → `1.0.0`)
Companion to: [`../ROADMAP.md`](../ROADMAP.md)

This is the ordered RFC queue for the remaining work, with the requirements gap analysis that justifies it. It answers one question for a developer: **what do I pick up next, and what do I read first?**

## How to pick up work

1. Find the next RFC in [§ RFC Queue](#rfc-queue) whose status is *Accepted* and whose dependencies are met — or equivalently, look in `rfcs/accepted/`, which holds exactly those (RFC-037, 2026-08-19).
2. Read the RFC in **`rfcs/accepted/NNN-*.md`** — that is where startable work lives (RFC-037). `rfcs/proposed/` is for RFCs still under review, `rfcs/done/` for shipped ones.
3. Read its handoff pack at `rfcs/handoffs/NNN-*/README.md` — that file is the entry point and links everything else in reading order.
4. Implement one slice from the handoff's `task-breakdown-pr-plan.md`.
5. Record evidence in the handoff's `qa-evidence.md` and tick `acceptance-qa-checklist.md`.
6. Open a review request under `.git-exclude/review-request/`.
7. Do not start the next slice until the current one is accepted, unless the plan says slices are parallel.

**RFCs are authored just-in-time, not all up front.** An RFC written now for M13 would be stale by the time it is implemented, and RFC-014's substrate outcome constrains every GUI RFC after it. The queue below fixes scope, order, and dependencies; the documents get written as their blockers clear.

## Requirements Gap Analysis

Performed 2026-07-28 against `tekstide-requirements-v0.md` and the implemented surface in `crates/tekstide-core`. This is what the milestone plan is built from.

### Implemented

| Area | Requirements | Status |
| --- | --- | --- |
| Project lifecycle | `REQ-PROJ-001`..`009` | Model complete, and every one of them now has a surface. **`REQ-PROJ-009` returns to this row (RFC-058, PR-058-B/C, 2026-10-10)**: a real OS `flock` under `<state_root>/project-locks/<project_id>.lock` (`tekstide_core::project_lock`), process-visible and released the instant its holder's process ends including a real crash, proven against a real `SIGKILL`; a second instance that finds the project locked does not open a duplicate session, sends the holder a real knock over a local `AF_UNIX` socket, and the holder's own `request_user_attention` call is worded so it never claims a raise, switch or focus the compositor did not perform — `handoffs/058-one-process-per-project/qa-evidence.md` |
| Text document | `REQ-EDIT-001`, `002`, `004`..`007` | Model complete, **an open set of documents with one active** (RFC-065 PR-065-A/B, 2026-10-07 — see the `004` correction in this same cell for the set itself; the open-and-switch model replaces the single-document one this row used to describe). **`REQ-EDIT-002` was half met** (the cursor-position readout existed; no line numbers) **and is met by RFC-057 PR-057-C (2026-09-29)**: real line indices in a gutter sized to the whole file, so the text column does not shift as a file crosses a power of ten — `handoffs/057-editor-essentials/evidence/pr-057-c/`. **`REQ-EDIT-004` was half met**: the requirement says "dirty *buffers*", plural, and the product had only ever had one, so `dirty_file_count` could only ever return 0 or 1 — a count that was never wrong for being unable to be, not a count of a real plural **and is met by RFC-065 PR-065-B (2026-10-07)**: the open set is real, `open_buffer_count`/`dirty_file_count` count every open document, and the close dialog counts the same way through the same field (D10) — `handoffs/065-multi-document/qa-evidence.md` |
| File explorer | `REQ-FILE-001` | Bounded read model **and a rendered tree with per-file Git badges** (RFC-030 PR-030-C). **`REQ-FILE-005` was moved out 2026-09-23** (the scanner collapsed a fixed `[.git, node_modules, target]` list and read no `.gitignore` at all) **and is met by RFC-055 (implemented and closed 2026-09-25; `0.26.0`) with evidence it is reachable**: inside a repository the explorer asks git which entries are ignored, marks them `[ignored]`, and `explorer.show_ignored` (`REQ-FILE-006`) draws or hides them — `handoffs/055-explorer-ignore-rules/evidence/`, seven release captures. **Not complete without saying so: a global ignore file named by `core.excludesFile` is not honoured** (git runs without the user's configuration), so half of "user ignore configuration" is out of reach until that is decided |
| Terminal sessions | `REQ-TERM-001`..`010` | Linux runtime complete; no renderer |
| AgentRun | `REQ-AGENT-001`..`018` | Launch, lifecycle, transcript, review complete. **`011` and `015` were moved out 2026-09-23** (no final report or handoff note existed — grepped: no producer, no surface — and `AgentRun` carried no run classification field at all) **and are met by RFC-056 (implemented and closed 2026-09-25; `0.27.0`) with evidence they are reachable**: on the AgentRun Report a person classifies a run (six values and a label of their own), writes notes that only they write, and exports a report that keeps their words apart from the run's — `handoffs/056-agentrun-report/evidence/pr-056-d/`. A run also survives closing the app as a record, and says when it does not know how it ended |
| AI CLI profiles | `REQ-CLI-001`..`005` | Model complete; code-defined only, not user config |
| Diff/review | `REQ-REVIEW-001`..`005` | Models complete; no rendered surface |
| Workspace trust | `REQ-SEC-001`..`006` | Complete at model level |
| Command safety | `REQ-SEC-010`, `011`, `014`, `015` | Paste classification and audit complete |
| Environment/secrets | `REQ-SEC-020`..`026` | Complete |
| Terminal security | `REQ-SEC-030`..`033` | Boundary complete; rendering deferred |
| Filesystem safety | `REQ-SEC-040`..`043` | Complete |
| Session recovery | `REQ-RECOVER-001`..`005` | Recent projects and run records restore. **`002` and `005` are met by RFC-027 (`0.31.0`, all three slices implemented and gated as of 2026-10-09; not yet released)** — the RFC's own job was deciding what the two hedges mean rather than inheriting them (its own Summary). **"Where safe" (`002`) was decided to mean**: the disk file is re-snapshotted and compared at recovery time, never assumed — unchanged restores the buffer dirty, changed or gone are offered through the *existing* `ExternalChanged`/conflict/deleted machinery, no new vocabulary minted (D5). **"Where technically feasible" (`005`) was decided to mean**: durability proven against a real `SIGKILL` of a real process and a real restart, never a `simulate_crash()` helper (D6) — `a_real_sigkill_leaves_the_crashed_instances_own_recovery_record_intact` (`recovery::tests`). Evidence: `handoffs/027-crash-recovery/qa-evidence.md`, `handoffs/027-crash-recovery/evidence/pr-027-c/` |
| i18n and text safety | Project rules, UI/UX §18 | **Complete** — catalog, locale fallback, pluralization, shared text-safety primitive, and mechanical enforcement. Translation *content* and runtime locale switching remain out of scope (RFC-016 closed 2026-08-01) |
| Configuration system | `REQ-CONFIG-001`..`007` | **Complete as of RFC-054 (2026-09-24).** The mechanism was RFC-023's and RFC-045 reached it; **RFC-054 made keybindings, theme colours, font family and size, and terminal scrollback settable**, closing `REQ-CONFIG-006`, `007`, `NFR-UX-004` and `REQ-TERM-004`. Each bad value falls back on its own with the board naming it; `Ctrl+Alt+C` applies all of it live. `transcript_retention_days` is enforced (RFC-049) |
| Command approval | `REQ-AGENT-012`, `013`; `REQ-SEC-012`, `013` | **Model complete and audited; headless and unreachable** — no adapter-spawn pathway, no dialog. Cooperative, not enforced. RFC-021 closed 2026-07-30 |

### Not implemented

| Area | Requirements | Milestone |
| --- | --- | --- |
| **Desktop GUI** — every rendered surface | External design §3, UI/UX baseline | M8-M11 |
| **`.gitignore` in the explorer, and an `ignored` badge** — the scanner collapses a fixed directory list; `git status` is invoked without `--ignored` | `REQ-FILE-005`, part of `002` | **Implemented by RFC-055 (closed 2026-09-25; `0.26.0`)** — `REQ-FILE-005` (except `core.excludesFile`), `REQ-FILE-006` and the `ignored` category of `002` |
| **AgentRun report/handoff note, and run classification** | `REQ-AGENT-011`, `015` | **Implemented by RFC-056 (closed 2026-09-25; `0.27.0`)**, with evidence a user can reach both: `handoffs/056-agentrun-report/evidence/pr-056-d/` |
| **Process-visible project lock** — two Tekstide processes can hold the same project root with no conflict signal | `REQ-PROJ-009` | unscheduled (2026-09-23) |
| **Syntax highlighting** | `REQ-EDIT-003` | M10 remainder, unscheduled. **Undo, the line-number gutter and a visible caret — this row's original three — are all implemented by RFC-057 (closed 2026-09-30; `0.28.0`)**: `REQ-EDIT-002` moved to the complete row above; undo is `NFR-REL-005`'s, and no `REQ-EDIT` names it (the gap is written up, not minted, in RFC-057's own Closed section). Syntax highlighting stays an owner decision, not a silent deferral |
| **Secret-like environment redaction** — `RedactionClaimScope` has one variant and no pattern set | `REQ-SEC-023` | **split 2026-10-11 — audit half in RFC-059, log half reserved as RFC-068.** Met *structurally* for audit views — `audit_events` has no free-text column, so no view over it can leak a value. **Unscheduled for logs**, where a transcript holds raw run output: needs its own RFC, because a content scanner that misses a secret is worse than no claim |
| **File watcher** | `REQ-FILE-003`, `004` | M13 |
| **Multi-document** — one active document only | External design §3.4 | M13 |
| **Syntax highlighting** | `REQ-EDIT-003` | M10 (optional) |
| **Crash / unsaved buffer recovery** | `REQ-RECOVER-005` | **Implemented by RFC-027 (`0.31.0`; all three slices gated as of 2026-10-09, not yet released)** — see the Session recovery row above for what "where safe"/"where technically feasible" were decided to mean. **This row's own `REQ-RECOVER-005` was always correct but incomplete**: the RFC's own requirements are `REQ-RECOVER-002` *and* `005` (its own Status line), and `002` was never added to this row when it was written — disclosed here rather than left to look like a gap the RFC itself introduced |
| **Audit producers** — ~~7~~ ~~3~~ ~~2~~ **0** of 12 families unwired as of 2026-09-12. `safe_close_decision` was wired by RFC-039 D2's close dialog; `sensitive_config_changed` by RFC-045 PR-045-C's two confirmation surfaces. **Every family has a producer** | `REQ-SEC-014` | Done |
| **LSP** | `REQ-LSP-001`..`005` | Deferred beyond 1.0 by design |
| **Cross-platform** — Linux only | `NFR-PORT-001`..`003` | M14 |
| **Documentation** — `docs/` absent | Project rules | **Split 2026-08-01 at the owner's direction ("as soon as possible").** Minimal user documentation → **M9, alongside RFC-017**. Full `docs/src` mdBook by persona stays with RFC-029 (M14). |
| **CI** | — | M14 |
| **Pre-rendered English in `tekstide-core`** — 5 sites the catalog cannot reach; `ProjectBoardRow::trust_label` renders today, from two independent sources (`WorkspaceTrust::label()` and `recent_project_row`'s hardcoded literal) | RFC-016 §Enforcement | **M9, alongside RFC-017** — scheduled 2026-08-01. Small (`ProjectBoardRow` exposes `WorkspaceTrust` and an equivalent for the recent-project path; the shell selects catalog keys). Not deferred to RFC-019/020: the string renders **today**, and M10 is two milestones away. No RFC needed — the same treatment as the RFC-004 redaction gap. |
| **Environment secret redaction** — RFC-004 states the policy; no pattern set exists in code | RFC-004 | M12 (with configuration) |

**Note on the redaction gap.** Found during PR-021-C review (response 110): RFC-004 says Tekstide "may redact known secret-like environment variable values," and the RFC-021 handoff told the developer to reuse "the secret-like patterns already used for environment redaction." No such pattern set is implemented. RFC-021's classifier carries its own `SECRET_LIKE_PATH_PATTERNS`, deliberately **not** shared: that list matches filesystem path components (`.ssh`, `.aws`), while redaction needs environment *variable names* (`AWS_SECRET_ACCESS_KEY`, `GITHUB_TOKEN`). These are different pattern kinds and must not be consolidated into one list where half the entries are inert in each use. Whichever RFC implements environment redaction authors its own.

### Audit producer coverage

**Re-checked against the code 2026-08-19, at RFC-031's closeout — the table below had been
stale in four rows.** `paste_blocked` and `plain_terminal_observation` were recorded as having
no producer long after RFC-017/RFC-018 gave them one, and `command_approval` was recorded as
having no caller after RFC-022 gave it a real audited producer. **Re-checked again 2026-09-12, at RFC-045's closeout: all twelve families have producers.**
Ten had them at RFC-033's closeout; `safe_close_decision` was wired by RFC-039 D2 and
`sensitive_config_changed` by RFC-045 PR-045-C, which gave RFC-023's two built-and-uncalled
producers the confirmation surfaces they were waiting for.

| Family | Producer | Owner |
| --- | --- | --- |
| `trust_change` | wired, real user callers (RFC-032) | — |
| `managed_process_lifecycle` | wired | — |
| `root_access_blocked` | wired | — |
| `audit_store_recovery` | wired (in `audit/recovery.rs`, not the coordinator) | — |
| `paste_blocked` | wired (RFC-018) | — |
| `plain_terminal_observation` | wired (RFC-017) | — |
| `command_approval` | wired, with a real producer as of RFC-022 — but exercisable only by the reference adapter, since no shipping AI CLI speaks RFC-021's protocol | — |
| `restricted_mode_blocked` | **wired 2026-08-19 (RFC-031)** | — |
| `project_added` | **wired 2026-08-19 (RFC-031)** | — |
| `safe_close_decision` | **wired (RFC-039 PR-039-C)** — `record_safe_close_authorized` then `record_safe_close_decision`, both called from the real project-close dialog (`shell.rs`). Stale here until 2026-09-12: this row still said "blocked on a dialog that does not exist" long after RFC-039 D2 built one | — |
| `sensitive_config_changed` | **wired 2026-09-12 (RFC-045 PR-045-C)** — both producers called from the real confirmation surfaces: `_increase` when a user confirms a configuration-defined profile's first use or a weakening reload, `_reduce` when a reload tightens | — |
| `transcript_purge` | **wired 2026-08-19 (RFC-033)** — records the purge and its scope, never a path or a byte count | — |

**Nothing renders the audit store.** Every row above describes what is *recorded*, not what any
user can see; there is no view of it at all.

## Release Schedule

**Set 2026-09-24, from the 2026-09-23 audit.** Ordering rule: **a thing the product says that is not
true is fixed before a thing the product does not yet do.** Version targets track actual releases and
carry no dates — a release ships when its RFC closes and the gate is green three times.

| Release | RFC | What it closes | Why here |
| --- | --- | --- | --- |
| `0.23.0` | **053** What The Window Says Is True | The six GUI defects: an `RFC-017` placeholder shipped in Terminal mode; modals clipping with `Close` unreachable; the status bar wrapping at narrow widths against its own one-line PTY invariant; Change Review saying "no changes" while the bar says `2 changed`; `unknown` where zero is known; `0 dirty files` beside `2 changed` | Smallest, most urgent. Every item is the product telling a user something untrue, and one of them breaks an invariant the code claims and does not hold |
| `0.24.0` | **052** A File Explorer A User Can Read | `REQ-FILE-001` (a real tree), and the `[DIR]`/`[FILE]` rendering | Accepted. The owner raised it; the audit found the deeper half |
| `0.25.0` | **054** User Configuration Completion | `REQ-CONFIG-006` (keybindings), `REQ-CONFIG-007` (theme, fonts, scrollback), `NFR-UX-004`, `REQ-TERM-004` — **and M12 itself** | M12's own scope names these six; three never shipped. Fourteen releases added surfaces and none added a setting |
| `0.26.0` | **055** Ignore Rules In The Explorer | `REQ-FILE-005`, `REQ-FILE-006`, the `ignored` badge of `REQ-FILE-002` | Directly after the tree: expansion makes RFC-052 D7's fixed collapse list load-bearing, and this is what replaces it |
| `0.27.0` | **056** AgentRun Report And Classification | `REQ-AGENT-011` (final report / handoff note), `REQ-AGENT-015` (classify a run) | Both were recorded as implemented and never existed. They are also the product's own pitch: what did this run do, and what do I hand on |
| `0.28.0` | **057** Editor Essentials | `REQ-EDIT-002`'s line-number gutter, a visible caret, and **undo** — which no requirement names, and which `NFR-REL-005` assumes | "Multi-document editing" is a 1.0 expectation; an editor with no undo cannot carry it |
| `0.29.0` | **026** File Watcher | `REQ-FILE-003`, `004`, `NFR-PERF-007` | **Split from the document model 2026-10-07** — the watcher is complete and measured, the document model has not started, and an RFC spanning two releases trips the released-RFC invariant |
| `0.30.0` | **065** The Multi-Document Model | the single-document limit; `REQ-EDIT-004`'s counts across an open set | RFC-026's other half, with its own number so each closes with its own release |
| `0.31.0` | **027** Crash Recovery and Unsaved Buffer Persistence | `REQ-RECOVER-002`, `005` | Unchanged in order: you recover *buffers*, plural, so it always followed the document model |
| `0.32.0` | **066** A Refused Close Must Not Have Already Terminated | — (repairs the close path `REQ-PROJ-004` already claims) | **Inserted 2026-10-08 at the owner's direction.** A defect live in `0.30.0`: confirming a close with an unsaved file terminates the project's running terminals and then does not close it, silently **Riding alongside, test-only: the `test-process-leak.md` disposition pass** scheduled at review 497 and due now — nineteen rows, ~3 failures in 17 full-workspace runs, most sharing one diagnosed cause. Same arrangement as the rows 2/5 fix, which rode during RFC-027's own cycle without an RFC of its own. |
| `0.33.0` | **067** The Sidebar Is Not A Mode | — (a UX defect in what the project tab already offers) | **Inserted 2026-10-08 at the owner's direction.** Switching to terminals takes the file tree away and leaves a sentence explaining its own absence |
| `0.34.0` | **058** A Project Held By One Process | `REQ-PROJ-009` | Two Tekstide processes can hold one project root today and neither knows |
| `0.35.0` | **059** Seeing The Audit | `REQ-SEC-025`, and the gap that **nothing renders the audit store** | Twelve families record and nothing shows one; `query` and the whole purge API already exist with no production call site |
| `0.36.0` | **060** Command Approval A User Can Reach | `REQ-AGENT-012`, `013`; `REQ-SEC-012`, `013` | **A 1.0 blocker** |
| `0.37.0` | **029** | Docs, CI, and release automation; every performance budget | M14, first of that milestone |
| `0.38.0` | **028** | `NFR-PORT-001`..`003` — macOS support | M14, second of that milestone; the 1.0 candidate band |
| `0.40.0` | **074** Capability Boundaries — The Gate, And The First Two Moves | — (no requirement names it; it is what makes the rest of M14 reviewable) | **Inserted 2026-10-17 at the owner's direction, decided by the architect.** `tekstide-core` is one strongly connected component of ten modules and `project/` holds six separately-authored capabilities plus the orchestrator. **Written as RFC-074 and accepted 2026-11-03**; the figures quoted when this row was inserted (42 internal edges, ~33k of 40k production lines) were October's and are superseded by that RFC's own re-measurement, which is the number any later reader should use. It goes **before** the final security review (whose worth equals the worth of the structure it reviewed), **before the Windows-support RFC** (Windows has no containment design to port — it is built from scratch into `runtime`/`approval`/`project`, three of the ten tangled modules), and **before the update-check RFC** (this product's first outbound network request, a new threat surface that should be *born* isolated rather than retrofitted). It goes **after RFC-028**, which is two compile errors from done and is landing `cfg` arms in four of those same modules. Goal definition and the three design decisions: the architect's own `tekstide-structure-goal-definition.md`. |

| ~~after the capability-boundaries RFC~~ **withdrawn 2026-11-22** | ~~**AUR Publishing From CI**~~ — **the owner dropped AUR support 2026-11-22 and named Flathub as the alternative**; the replacement work takes a number when its document is written, and no number is held for it | — (no requirement names it; `NFR`-adjacent release automation) | **Reserved 2026-10-21, after the owner registered both AUR packages** (`tekstide` and the new `tekstide-bin`) and stated the expectation that they be integrated with GitHub Actions CI. It is an RFC rather than a chore because it puts a **write credential for a public package repository** into CI, where today both `cargo publish` and the AUR push are the owner's own actions — that moves a security boundary, not just some typing. It goes **after the capability-boundaries RFC**, which relocates modules between crates: a packaging change that pins paths and feature flags across that move would be written twice. `tekstide-bin` does not exist in this repository yet. Scope, the must-nevers, and what stays the owner's: [the scope note](./handoffs/aur-ci-publishing.md), **now withdrawn**. **Withdrawn 2026-11-22 by the owner's own decision, before any work: nothing was ever published to the AUR** — both names were booked with placeholder content and deleted (2026-11-12), so neither existed and neither was held, and no user-facing install path changes. The replacement channel is **Flathub**, assessed in [the Flathub assessment](./handoffs/flathub-distribution-assessment.md), which raises two findings the owner must weigh before anything is scoped: Flathub rejects "overly permissive configurations" and this product needs host-spawn and host-filesystem permissions to do its job at all; and Flathub's own policy states a manifest may not be AI-generated or AI-assisted, which would make that artefact the owner's to author alone. **The credential objection that blocked the AUR plan does not transfer** — Flathub builds on their infrastructure, so no publishing credential of ours enters our CI. |

### `what-works-today.md` has no invariants, and it drifted (2026-10-07)

**`0.28.0` shipped its changelog saying "The editor has undo and redo" and its book saying "The editor
has no undo."** Same release, same tag, verified against both at `0.28.0`. The configuration page has
three mechanical invariants — every rebindable action with its chord, every theme role and font key,
the scrollback cap — and has never drifted. `what-works-today.md` has none, and carried a false
negative claim for a whole release, plus a chord count stale by three.

The release checklist now carries a directed human step. **The mechanical version is unscheduled:** an
invariant that cross-checks the book's *"not built"* and *"no X"* claims against what the code
provides. Written down because the asymmetry — three invariants on one page, none on the other — is
the whole explanation for which page drifted.

### A live data-loss defect, found authoring RFC-065 (2026-10-07; RFC-065 accepted the same day)

**Opening a second file discards the first's unsaved edits, silently, in `0.29.0` as shipped.**
`Action::Open(path)` → `open_active_project_text_document` → `app.rs:466` → `session.rs:1472` →
`content.rs:190`, which is `self.active_document = Some(document)`. **No `dirty`, `unsaved` or
`confirm` appears anywhere on that chain** — checked function by function, zero hits in all four.
There is no prompt, no refusal, and no record; the document carrying the edits is simply replaced,
and its undo history goes with it.

**`NFR-REL-005` enumerates three causes of accidental loss — external file changes, close events,
process termination — and this is a fourth.** The requirement lists rather than generalises, which is
why neither the requirement, the audit, nor six releases of review caught it.

**Not patched separately.** RFC-065 is already next, and the open set removes the defect by
construction rather than guarding it; **its slice A is the repair, shipping first and alone**. If
RFC-065 slips, a refusal or a prompt is the interim.

### The split point, decided 2026-10-07: the watcher ships as `0.29.0`, the document model as `0.30.0`

**RFC-026 named this as a planned option rather than leaving it to be discovered, and the evidence now
decides it.**

**The watcher is finished and the document model has not started.** `REQ-FILE-003` is captured live,
`REQ-FILE-004` is measured four conditions in one frame with its control, and `NFR-PERF-007`'s batching
turned 4,003 notices into 3 scans. Slice D has not begun, and review 464 handed it a design question
before its first line: `refresh_external_state` reads the **whole file**, so with an open set a burst
touching N documents is N whole-file reads in one drain window. That deserves thinking, not a rush to
meet a release boundary.

**Nothing is reordered by this.** RFC-027 recovers *buffers*, plural, so it always followed the
document model; the split adds a boundary between two things that were already sequential, and moves
`027`, `058`, `059` and `060` down one.

**The RFC splits too, and that is not bookkeeping.** A released changelog section may not name an RFC
still in `accepted/` — the invariant carried from RFC-053's late closure. An RFC spanning two releases
would either trip it or force `0.29.0`'s changelog to describe its own subject without naming it. The
honest resolution is that two halves with different requirements, different risks and now different
releases should have been two RFCs: **RFC-026 is the watcher and closes with `0.29.0`; RFC-065 is the
multi-document model and closes with `0.30.0`.**

### Reserved RFC-064: does `iced::widget::text_editor` replace what RFC-057 built by hand? (2026-09-29)

**Asked by the owner at RFC-057's font ruling — "any iced widget or other element useful in this
case?" — and the answer is yes, in the version we already use.** `iced_widget 0.14.2` ships
`text_editor`, with `Content::{with_text, text, cursor, line, lines, line_count, selection,
perform}`, plus `font(..)`, `line_height(..)`, `wrapping(..)` and `highlight(..)`/`highlight_with(..)`.

**What it would bring:** a caret placed from **real font metrics**, so the 0.6 approximation and its
measured ~51-column failure disappear for *any* family — which is exactly the problem that prompted
the question; **selection, word/line/select-all, click and drag**, closing the four-key vocabulary gap
measured at RFC-057; **soft wrap as a setting** rather than a rewrite; and **syntax highlighting
(`REQ-EDIT-003`)**, the one gap the owner has carried as an open 1.0 decision. No new third-party
dependency — it is iced's own crate.

**What it would cost, stated as plainly:** `Content` owns the text, while `TextDocument` owns it today
along with dirty tracking, external-change detection, save, snapshot hashing and undo.
`Content::text()` returns a whole `String`, which is the same O(file) copy per read that `0.28.0`
deliberately left out — to be measured, never assumed. It would retire much of PR-057-B and -C (rows,
the viewport, the gutter's alignment, the caret element). And **D8's "one drawn line is one assertable
string" goes away**, because the widget draws internally — the property that has caught most of this
project's GUI defects, named as a risk in both RFC-052 and RFC-057.

**Undo survives either way**: `text::editor::Action` has no `Undo` variant, so PR-057-D's operation
log transfers rather than being wasted.

Evaluated under RFC-052 D3's rule — measured against our properties, read from what it **draws** — not
adopted on a feature list. Not scheduled; it touches three open items at once, which is why it gets a
number rather than a note.

### Accessible names are blocked at the substrate — and what is available instead (2026-09-26)

**Measured, not taken on report.** `iced 0.14.0`'s manifest declares no accessibility feature, and
`accesskit`/`accessib` appear **nowhere** in the crate source. snora's own migration guide says the
same in its words: *"iced 0.14 has no accessible-name API for buttons, and snora has no accessibility
tree."* So accessible names are unavailable to **us**, not merely absent from snora, and no component
library can supply what the toolkit does not have. `README.md`'s standing limitation and RFC-014 R2's
`accesskit` watch remain exactly the right instruments.

**What is available, and was not being used.** `iced 0.14` ships two features this workspace does not
enable — `selector` (→ `iced_selector 0.14.0`, already in the registry graph) and `tester`
(→ `iced_tester`). `iced_selector` exposes `id(..)`, `is_focused()`, and
`Target::visible_bounds() -> Option<Rectangle>`.

That last one is the machine-readable form of the question RFC-053 answered by eye: a modal clipping
its own `Close` out of reach was found by taking a screenshot and looking at it, and
`visible_bounds()` returns `None` for a widget an ancestor has clipped — the same question, as a
value. `is_focused()` answers *where does the keyboard actually go*, which is the accessibility story
we do have.

**Corrected 2026-09-26, by snora, and confirmed by reading the crate.** This note first claimed
`visible_bounds()` covered clipping generally. It does not: it catches a widget clipped **by an
ancestor**, and **not text overflowing its own box**. snora measured the case our own letter led them
to — a 400-character unbroken string in a toast, silently cut off, with `bounds()` and
`visible_bounds()` both reporting 288.0 × 18.2 — and the API confirms the mechanism, since
`iced_selector::Text` carries only `bounds` and `visible_bounds` and **no natural size**. So the
selector cannot answer the question we actually have open: **`0.26.0` ships "a long filename is
clipped at the sidebar's right edge with no marker"**, which is text overflowing its own box, not an
ancestor's clip.

**What does work, given to us by snora: compare the string's natural (unconstrained) size with its
rendered size.** That turns the overflow-marker work — reserved at review 432 as wanting its own
small RFC — from "we would need a mechanism" into "the mechanism is known", and it applies equally to
RFC-057's data-dependent gutter width (R5). Scheduled with RFC-063 rather than separately.

One loose end for RFC-063 to settle: `iced 0.14`'s manifest declares `tester = ["dep:iced_tester"]`,
while snora refers to `iced_test::selector`. Neither crate is vendored here, so the name is
unconfirmed — resolve it at evaluation rather than repeating either.

**Reserved as RFC-063**, to be evaluated under RFC-052 D3's rule — measured against our properties,
adopted only if all of them hold. It serves our own verification, not users, and it is **not** a
substitute for accessible names.

### Owner-requested, unscheduled: two rows at the top of the window (2026-09-26)

Relayed through the dev team at review 438, while the owner was watching a test window: split the top
of the window into **two rows** — menus and the title logo above, the project tabs below. Nothing was
changed for it in RFC-056; it is a frame-layout change, it invalidates every GUI capture that shows
the top of the window, and it wants its own small slice rather than a corner of someone else's.
Recorded here the way the Project Board's cards were, so it is not absorbed invisibly.

**Done, RFC-057 PR-057-E (2026-09-29).** The title and the top bar's global actions (Trust Settings,
Help) now share one row; the project tab strip is the row below it. Every prior GUI capture in
RFC-057's own evidence packs that shows the top of the window is named as superseded on the header
only (`qa-evidence.md` § PR-057-E) — none were retaken, since none were evidence *for* the header.


**Ruled by the owner 2026-09-29, and neither of the two options I put up.** *"In my mental model, the
fonts should be configured by users. However, only when it is reasonable… I agree with you that the
default font should be fixed-width one."*

**The editor body stays user-configurable, and its default becomes fixed-width.** This is better than
either option I offered, and for a reason worth writing down: it puts the **correct** behaviour on the
path nobody has to choose. A monospace face has one advance width, so `CHAR_WIDTH_FACTOR = 0.6`
becomes right by construction for every user who does not change it, and the ~51-column caret loss
measured at review 444 stops being something the product ships by default. A user who does set a
proportional family still gets it, and inherits an approximation the book already discloses with its
measured number. Nothing is taken away from anyone.

**To implement:** the editor body's default face becomes fixed-width while continuing to honour a
configured `family`; `configuration.md`'s paragraph and the `0.28.0` changelog describe that, and the
review-444 disclosure stays, reframed as the consequence of a choice rather than a default.

**Done (2026-09-29).** `Theme` gains `editor_font()` alongside `font()` -- same `family` resolution,
different fallback (`Font::MONOSPACE` instead of `Font::DEFAULT`); the editor body's four text
elements (both sides of the caret, the plain-row case, the gutter number) take it instead of the
interface's own `ui_font()`. Held, not just measured: `the_default_editor_font_is_monospace_and_
the_width_approximation_holds_for_it` (`editor_column_width.rs`) asserts zero overflow against real
`iced` layout -- `8.400` px/char measured, `8.400` approximated, `0.0%` off. Captured live at the
same column (81) review 444's own `07-` capture lost the caret at: the caret is visible
(`evidence/font-ruling/01-…`). `configuration.md` and the changelog corrected.

### Owner decision, ruled 2026-09-29: does the editor's font family include the body, now that it has column arithmetic? (2026-09-29, RFC-057 review 443)

**Not decided in PR-057-C, and not blocking PR-057-D.** `docs/src/users/configuration.md` says the configured font family
applies to the interface's own text *"including the editor's,"* and that the terminal and file tree keep a fixed-width face
*"because a column of code has to line up whatever you read prose in."* That reason was written before the editor had a gutter
or any column arithmetic of its own; PR-057-C gave it both, and its horizontal window (Q2) now depends on an **approximated**
character width to keep the cursor visible while scrolling sideways. Falsified against real `iced` text layout at the default
face (`crates/tekstide/src/shell/tests/editor_column_width.rs`, review 443's required Q3): a line of narrow characters never
loses the cursor, but a line of wide ones can leave it **~51 columns outside the window that is actually drawn** — captured
live, the caret vanishes while the header still reports a real column number (`handoffs/057-editor-essentials/evidence/pr-057-c/06-`,
`07-`).

Two ways to close the gap, and the choice is the owner's because it withdraws or keeps a shipped, documented behaviour:

- **The editor body joins the terminal and the tree on the fixed-width side.** The book's own stated reason already applies to
  it. Cost: a user who sets a proportional family stops getting it in the editor.
- **Keep the promise as written and measure real text** rather than approximating it, so a proportional face works without this
  gap. More work; the only option that keeps the configuration page's sentence true as written.

Implementer's recommendation: the first — the principle is already in the book, and the editor now meets its own premise for it.
Whichever is chosen, the changelog and `configuration.md` must describe the one behaviour that ships, not both.

### Requirements gap: no `REQ-EDIT` names undo (2026-09-29, RFC-057 PR-057-D, D4)

**Disclosed, not minted.** PR-057-D ships undo/redo — operations, not snapshots (D3), bounded at 500 edits with the bound
stated when reached, restoring text and cursor, and recorded so it cannot reach back across an external-change reload. No
`REQ-EDIT` requirement names it: `REQ-EDIT-001`/`-002` cover opening and line numbers, `REQ-EDIT-003` covers syntax
highlighting (still an owner decision, unrelated). `NFR-REL-005` is the closest existing text and only *assumes* undo exists,
the same gap the task breakdown named going in (`what-the-editor-must-not-do.md` §3's own four-row table is the actual
specification this slice was built against, in the requirement's absence).

Not treated as blocking, and not fixed by writing a new `REQ-EDIT` row into the requirements document from inside this
implementer's own slice — minting a requirement is the owner's call, not something a PR should back into to make its own
checklist read clean. Revisit when the owner next touches `REQ-EDIT`'s numbering (or names this the moment to).

### Requirements gap: no `REQ-` names multi-document (2026-10-08, RFC-065 D8)

**Disclosed, not minted, the same treatment undo got at RFC-057 D4.** RFC-065 ships the open set
(opening a second file no longer discards the first's unsaved edits), a keyboard switcher
(`Ctrl+Alt+F`, D5) and save-all (`Ctrl+Shift+S`, D6). The roadmap's 1.0 minimum list names
"multi-document editing"; no `REQ-` requirement does. `REQ-EDIT-001` covers opening, editing and
saving "files," singular or plural, with no distinction; `REQ-EDIT-004`'s "dirty *buffers*"
(plural) is the closest existing text, and this RFC is what first makes that plural true rather
than vacuously met by one document (D3) — but it only *assumes* several buffers can exist, same
as `NFR-REL-005` only assumed undo existed before RFC-057. Nothing names the switcher or save-all
at all; D8 named this going in, the same way `what-the-editor-must-not-do.md`'s own table named
undo's absence before RFC-057 wrote it.

Not treated as blocking, and not fixed by writing a new `REQ-` row into the requirements document
from inside this implementer's own slice — minting a requirement is the owner's call. Revisit when
the owner next touches `REQ-EDIT`'s numbering, the same moment that would also settle undo's.

### Open question: does exporting a report deserve an audit record? (2026-09-25, RFC-056 D11)

**Decided *not* in RFC-056, and recorded rather than dropped.** Exporting a report writes
project-derived paths outside the state directory. RFC-031 completed the twelve audit families and
every one has a producer; a thirteenth brings its own retention and purge obligations, and RFC-033's
rule that a record names no path would leave it saying "a report was exported" without saying where —
which is most of what would make it worth having. Revisit with RFC-059 (*Seeing The Audit, And
Redacting It*, `0.32.0`), where the question of what a record is *for* is already on the table.

### A pinned older release no longer installs (2026-09-25, `0.26.0` post-publish)

**Found by resolving a pinned *older* release during `0.26.0`'s post-publish check, not the one just
published.** `cargo install tekstide --version 0.25.0` fails to compile: it resolves
`tekstide-core 0.26.0` and dies on three `E0004` non-exhaustive patterns, because every published
`tekstide` carries `[dependencies.tekstide-core] version = "0"` — *any* `0.x` — which opts out of
Cargo's own rule that `0.26` and `0.25` are incompatible.

`--locked` does not rescue it: the app archives' own lockfiles name the **previous** core
(`0.24.0` → core `0.23.0`, `0.25.0` → core `0.24.0`), because the app was packaged before its core
was on the registry. `0.26.0`'s lock names core `0.26.0` and is correct — `cargo publish --workspace`
uploads core first, then re-packages the app.

`0.26.0` itself installs correctly and nothing is yanked; the documented `cargo install tekstide` path
was never affected. **Required for `0.27.0`:** pin `tekstide-core = { version = "0.27.0", path = … }`
in `[workspace.dependencies]` and bump it each release, and add two post-publish gate steps — install
the new version into a temporary root, and assert the app archive's lockfile names the matching core.
Published versions cannot be repaired; `0.27.0`'s changelog says so.

**Correction, 2026-09-25 (RFC-056 PR-056-A, measured against the registry): cause B above is wrong for the *published* archives.** The app archives' lockfiles on crates.io name the **matching** core — `0.24.0` → core `0.24.0`, `0.25.0` → `0.25.0`, `0.26.0` → `0.26.0`, read with `curl` and `tar` from `static.crates.io` — and **`cargo install tekstide --version 0.25.0 --locked` builds** (`Installed package tekstide v0.25.0`), while the same command without `--locked` fails with the three `E0004`s. What named the *previous* core was the **local** `target/package` archive, which is packaged before its core is on the registry (`release-checklist.md`'s own note on why the published and local lockfiles differ). So the defect is cause A alone, and **`--locked` is a working remedy for older releases**, which the `0.27.0` changelog now says. The `--locked` install is also what the new post-publish check's lockfile step verifies.

### `NFR-PERF-003` names a file the product can refuse (2026-09-26, RFC-057 PR-057-A)

`NFR-PERF-003` measures typing latency in a **100,000-line file**; `DEFAULT_MAX_EDITABLE_BYTES` is
**4 MiB**. Measured at PR-057-A: 100,000 lines fit only if the average line is **under 41.9 bytes**,
and the implementer's first fixture — 51 bytes a line, an ordinary figure for source — was refused,
over by 905,696 bytes. The requirement and the cap disagree for most real files. **Neither number was
changed**; recorded for the owner, who owns whether the cap rises or the requirement is restated.

### A budget test that measures the machine (2026-09-25, RFC-055 review 434)

**`shell::tests::change_review_content_view_build_cost_by_line_count_measurement` builds 100,000
`iced` text elements and asserts wall-clock under 500 ms.** It has a register row from review 338 and
it cost RFC-055's last slice three attempts at a clean triple. Measured at review 434, over three
green runs: the load at each run's start was **3.51, 7.14, 12.39**, climbing with nothing else
starting — **the suite's own parallelism generates most of the load the test then fails on**, so its
own advice to "rerun on an idle machine" has no idle machine to offer once the suite is running.

A test that measures the machine on a shared machine teaches its readers to read a red gate as
weather. It should assert a **ratio against a reference workload timed in the same process**, so contention cancels, rather than an absolute millisecond count.

**Scheduled 2026-10-06, into `0.29.0` (RFC-026), after a fourth episode.** It has now cost a gate attempt at `0.26.0`, at the `0.28.0` candidate, at the architect's own `0.28.0` verification, and at RFC-026 PR-026-A's review 451 — where the implementer flagged that the count was high enough to schedule rather than record again. **They were right, and recording it a fourth time instead of scheduling it would be using a finding as a substitute for a decision.** It rides `0.29.0` the way the `0.26.0` pin fix rode RFC-056: a defect repair in a release that is not about it. The two halves both have worked examples — `editor_typing_latency_baseline_100_000_lines` for *publish the number, assert nothing*, and snora 0.52.0's CI for *ten times the work must cost under thirty times the time*.

**And it is no longer only about flaky gates (2026-10-07, RFC-026 slice B).** Across occurrences the
overshoot was **503 ms at load 21.5** (0.6 % over) and **892 ms at load 19.0** (78.4 % over) — load
fell while the overshoot grew by two orders of magnitude. That is not contention alone: it is either
single-sample variance or something in that path got slower since `0.28.0`, and **we cannot currently
tell which**. A ratio against an in-process reference separates them — a changed ratio means changed
code, a changed absolute means a changed machine. One absolute number carries both and distinguishes
neither.

**A worked example now exists (2026-09-26, RFC-057 PR-057-A):** `editor_typing_latency_baseline_100_000_lines` is `#[ignore]`d, prints p50/p95/p99 per stage, and **asserts nothing about speed**, so the gate cannot depend on the machine. That is the shape the change-review budget test should take. **And the ratio half has an outside precedent (2026-09-29): snora 0.52.0 asserts bounded work as *ten times the toasts must cost under thirty times the layout time*, in release, in CI — measured 11.6–12.0, with a deliberate quadratic edit caught at 92.** Two projects arrived at the same technique independently; ours is still unscheduled.

### Two rules the release sequence now carries (2026-09-25, RFC-055 PR-055-C)

**The lifecycle move is part of the release commit sequence**, beside the version bump and the
changelog promotion — not tidying afterwards. RFC-053 shipped as `0.23.0` and sat in `accepted/`
through two further releases because nothing related a release to a folder.
`an_rfc_a_release_names_lives_in_done` now does.

**A released changelog section may not name an RFC that still has a document in `accepted/` or
`proposed/`** — including a forward-looking mention, and including one that only becomes a violation
later, when someone writes that reserved number into `proposed/`. The remedy is to reword the
released section, never to move an unshipped RFC into `done/`. A release-*candidate* section may name
its own in-flight RFC; the check reads released sections only.

### Unplanned work, recorded so it is not invisible

**The Project Board's cards (2026-09-24, `0.24.0`).** Owner-requested while testing RFC-052, outside
that RFC and with no RFC of its own: the cards scroll and follow the keyboard, the already-open
project says `Open now`, and nine equal lines became a heading, a path and badges. The 2026-09-23
audit listed board legibility as covered by nothing; it is now done except **B1** (a recent card shows
five `unknown` badges) and **B2** (the blocked-automation list repeats on every card), both required
at review 424. `0.23.0`'s changelog claim that this was "later work that no scheduled RFC covers" is
corrected in `0.24.0`.

### Found by a measurement of the gate (2026-09-25, RFC-055 PR-055-A)

**The Git gate's cost is 96 % build output.** Measured on this repository: 239,259 worktree entries,
of which **229,384 are `target/`**. The gate's recursive `.gitattributes` walk descends all of it,
which is ~115 ms of a ~115 ms gate, and its 1,000,000-entry fail-closed budget is being spent on a
directory git itself ignores. The walk could skip what git ignores — using RFC-055's own query. That
is RFC-030's ground, not RFC-055's; unscheduled, and recorded here so the number is not rediscovered.

### Found by a death certificate (2026-09-24, RFC-054 PR-054-A)

**A project can hold several terminals and only the `Primary` one receives keystrokes**, with nothing
that switches between them (`active_terminal_focus`, a deliberate narrowing from RFC-017;
`CycleVisibleTerminalSession` has no handler and now says so in its `Dead` certificate). The model
meets `REQ-TERM-001`/`005`; a user meets "I can make a second terminal and cannot type into it".
Unscheduled — it needs a feature (per-pane focus, or a cycle action with a handler), not a chord.

### Decisions the owner still owns

- **Syntax highlighting (`REQ-EDIT-003`) is not in the 1.0 minimum list.** It is the one gap large
  enough that shipping `1.0.0` without it is a product judgement, not a scheduling one. Say so before
  M14, not during it.
- ~~**Whether `snora` replaces our own UI layer**~~ — **decided 2026-09-26: no, and the substrate
  stays `iced`.** Two rounds of correspondence settled it on evidence rather than preference. snora's
  own assessment of our five requirements: accessible names **blocked at the substrate**, hardcoded
  chrome sizes **not met**, verbatim text and bounded work *"met, but nothing asserts either"*,
  colour-alone and both-renderer contrast *partly met*. Verified independently: `iced 0.14.0` declares
  no accessibility feature and `accesskit` appears nowhere in the crate, so accessible names are
  unavailable to **us**, not merely absent from snora. The owner also asked whether to leave GUI for a
  TUI; measured, `tekstide-core` (69,243 lines) has **no `iced` dependency** and the GUI crate is
  21,544 production lines, so the move is affordable — but it would withdraw `REQ-CONFIG-007`'s font
  settings, make our 4.5:1 contrast assertions unverifiable (the user's terminal owns the palette),
  drop RFC-018's scrim cap, and nest our PTY grid inside someone else's terminal. **Approved
  2026-09-26: stay on `iced`.** The accessibility gain was the one real argument on the other side and
  it is partial and unmeasured; RFC-014 R2's `accesskit` watch remains the instrument.

  **Re-checked 2026-09-29 against snora 0.52.0, and the decision stands — but the reasons narrowed.**
  Four of our six items moved: **sizes are met**, enforced by the literal-size scan we described to
  them; **verbatim text is met**, using our own fixture (a bidi override, a newline, a control
  character) found by exact content; **bounded work is asserted**; colour-alone is met for the states
  snora draws. The August disqualifier — chrome whose label sizes are literals would fail a test we
  already have — is gone. What still blocks adoption is three things, none of them taste:
  **accessible names**, which neither project can fix on `iced 0.14`; **renderer coverage**, since
  their CI renders tiny-skia only and we ship where the GPU path may not start; and the structural
  one — their own caveat that the harness gives **frame hashes, not pixels**, so a conformance record
  of theirs cannot answer RFC-052 D3's question, which is what a widget *draws*. We would still have
  to measure that ourselves, which is most of the cost of owning the components. Nothing of ours was
  affected by their narrowed ABDD claim: grepped, and our colour-alone rule is RFC-015/019/025's, not
  theirs.
- **Order.** This schedule puts truth before features and settings before file-layer work. Any row can
  be moved; moving one is a scope decision, and it belongs in this table rather than in a commit.

### Release cycle policy

Stated here because it has been practice for fourteen releases and was never written down.

**M14 scope, 2026-10-12 (owner's direction: prebuilt binaries, Microsoft Store, AUR, and the
install docs).** `cargo install` is the only install this product offers, and it asks an unskilled
user for a Rust toolchain and a compile. The owner's instruction settles the goal; this note
settles the order, and records one constraint the owner has to decide.

**The platform cost is lopsided, and the cheap half is not the one that was asked for.** Measured,
not estimated: **30 unix-specific lines across 12 files**, and the PTY is hand-rolled on
`libc::openpty` in a single module (`runtime/terminal/pty.rs`). Six real seams —
`pty.rs` (`openpty`), `approval/channel.rs` (`AF_UNIX`), `project_lock.rs` (`flock`,
`PermissionsExt`, `DirBuilderExt`), `runtime/terminal/launch.rs` (`CommandExt`, process groups),
`termination.rs` (`ExitStatusExt`, signals), and the `0o700`/`0o600` modes.

- **macOS crosses all six for free** — every one is POSIX and present on macOS.
- **Windows crosses none of them.** ConPTY for the terminal, named pipes for the approval channel,
  `LockFileEx` for the lock, Job Objects for process groups, no signals at all, and ACLs instead of
  file modes. **Windows is the whole of RFC-028's cost**, and it is what the Microsoft Store needs.

**Order, and why.**

1. **RFC-029 first** — build/test CI (there is none today; `.github/workflows` holds only
   `docs.yml`), release automation producing prebuilt binaries with published checksums, AUR
   packaging, the rewritten *Quick Start*/*Install*, and the landing page. This answers the owner's
   actual complaint on the platform that already works, and builds the CI every later channel
   needs. **Nothing here waits for cross-platform.**
2. **RFC-028 second**, as two separate slices: macOS (nearly free) and Windows (the real work).
3. **The Microsoft Store is its own RFC, not a slice of 029** — reserved as **071**. It depends on
   RFC-028's Windows half, needs MSIX packaging and a publisher identity the owner holds, and has
   its own update story: a Store-installed app is updated by the Store, which changes what a
   "check for updates" answer may say.
4. **Check for updates — reserved as 070**, the owner's own counter-proposal to an auto-updater
   (see `future-work.md`). Small, and it belongs after there is something to update *to*. The
   install-channel point above is now one of its decisions: the right answer differs for Store, AUR
   and `cargo install`, and the product must not guess.
5. **The NFR verification band** closes M14.

**The constraint the owner has to decide: nobody can verify macOS.** This project's standard is a
real run on real hardware — the Run It gate exists because `0.12.0` passed every mechanical check
while shipping inert buttons. A CI matrix gives compile-and-test evidence on macOS and Windows
runners, and that is worth having, but it is not the standard this project holds itself to for
anything a user looks at. The owner has Windows (they intend to publish to the Store). **If nobody
has a Mac, then claiming macOS support would be a claim with no evidence behind it**, which is the
one thing this project consistently refuses. Three honest options: ship Windows and Linux and say
so; ship macOS as *builds and passes tests in CI, unverified on real hardware*, named that plainly;
or find someone to run it. The reviewer recommends the first or second, never silence.

**Scheduling note, 2026-10-08.** Two insertions this day (**066**, **067**) each moved the queue down one, so **RFC-060 — a 1.0 blocker — has slipped from `0.34.0` to `0.36.0`.** Recorded because the reviewer schedules releases and the owner should not discover a two-release delay to a 1.0 blocker by reading a table. Both insertions are defensible on their own (066 repairs live work loss; 067 removes interface rather than adding it) and either can be moved behind 060 on request.

1. **One RFC per release**, by default. A release exists to carry a closed RFC to users, not to batch.
2. **A release ships when the gate is green three consecutive times** on the full workspace with
   `--no-fail-fast`, `fmt` and `clippy -D warnings` clean, and every required review finding closed.
   An open required finding blocks the release; it never becomes a known issue.
3. **Minor bump per release while `0.x`.** Patch releases are reserved for **correcting something
   already published that is now false** — a claim in a shipped changelog, README, or crates.io page.
4. **Every changelog owns its own limits.** *What this release does not do* is not optional, and a
   claim that a previous release made and this one falsifies goes in a **Corrected** section with what
   a reader who relied on it should do now.
5. **The candidate is the dev team's; verification is mine; publishing is the owner's authority.** I
   re-run the gate independently, re-measure the Rust minimums, read both archives, and check the
   rendered crates.io README after publishing. Under standing authorisation I tag and publish; without
   it, the candidate waits.
6. **Package the workspace, never a single crate**, between a core API addition and its publish —
   `cargo package -p tekstide` alone resolves the published core and fails.

## RFC Queue

Status values: **In progress** · **Next** · **Queued** · **Blocked**

| RFC | Title | Milestone | Depends on | Headless | Status |
| --- | --- | --- | --- | --- | --- |
| 014 | Desktop GUI Substrate and Terminal Rendering Strategy | M8 | — | no | **Closed 2026-08-01.** Decision `iced` + Option A; R1/R6 discharged by RFC-015, R4-R7 carried to RFC-017. Moved to `done/` |
| 015 | Application Shell and Rendered Surface Model | M8 | 014 | no | **Implemented and closed 2026-08-01.** `0.4.0` (B/C/D/F/G) + `0.4.1` (E, focus indicator, C4). Moved to `done/`. RFC-014 R1 and R6 discharged |
| 016 | Internationalization and Localization | M8 | 014 | partly | **Implemented and closed 2026-08-01** (PR-016-B/C/D/E/F). Moved to `done/` |
| 017 | Terminal Renderer and Immersion Mode | M9 | 014, 015 | no | **Implemented and closed.** In `rfcs/done/`. *(Row corrected 2026-09-16: it still read "Accepted 2026-08-01 — next up" long after the RFC closed — the same state-asserting drift this project keeps finding, in the file that answers "what is startable work".)* |
| 018 | Rendered Paste Protection and Trusted UI | M9 | 017 | no | **Implemented and closed 2026-08-10** (`0.5.1`). PR-018-G, the carried-forward background scrim, landed 2026-08-12 (`0.7.0`) |
| 019 | Editor and Explorer Surfaces | M10 | 015 | no | **Implemented and closed 2026-08-11** (`0.6.0`) |
| 042 | Change Content Legibility | M12 | 041, 024, 018 | no | **Implemented and closed 2026-08-26.** Moved to `done/`. Found by the `0.14.0` release gate, not the suite. Lines are lines; the frame and the file-row list sit outside the content's scroll region; the content type lives behind a module boundary so rendering it outside its container is a compile error; over a measured 4,000-line bound the preview refuses whole rather than truncating. Three review rounds — the first two found guards that passed while I defeated the property they named |
| 034 | Change Review Actions and Review State | M12 | 020, 012, 042 | no | **Implemented and closed 2026-08-26.** Moved to `done/`. RFC-012's `transition_change_set_review_state` finally has a caller. Two controls offering an opinion, never a fact; one sentence carrying finality, session-scope and "no file is touched", each clause independently guarded; reachable by mouse and by `a`/`r`. No audit record, and the successor question — should the audit store record a user's decision about generated code? — is written down rather than left to be rediscovered |
| — | Audit-store test isolation | M12 | — | no | **Scoped 2026-08-26**, third of three for `0.15.0`, ahead of the doc invariants because it corrupts the evidence every other slice is accepted on. Measured, not hypothesised: parallel 6–23 failures per run, serial 444/444 clean, raising the query window made it worse. 23 test call sites share one SQLite store resolved from the real environment — and with `XDG_STATE_HOME` unset the suite writes the developer's own audit store. Handoff: `handoffs/audit-store-test-isolation.md` |
| — | The suite assumes it owns the machine | M12 | — | no | **Scoped 2026-08-26.** Two test defects, one cause: the suite treats a shared machine as its own. `open_real_agent_run_state_root` is the last production consumer of `AppStatePathProvider::linux_default()` a test can reach, so `transcripts/` and `approval/` still land in a real `$HOME` — worse than the audit-store version was, because RFC-033 shows users a retained-bytes count and offers a purge, both now including test debris. Plus a wall-clock assertion that failed 6 of 7 runs at load 59.7 while its own message says a failure cannot be load. Handoff: `handoffs/suite-assumes-it-owns-the-machine.md` |
| 044 | Surface-Local Keyboard Affordances | M12 | 039, 040, 016 | no | **Implemented and closed 2026-08-27.** Moved to `done/`. The gap was inexpressible, not unnoticed: `control_coverage`'s domain excluded closing a project and `ControlCoverage` had no `MouseOnly` arm. A production registry of fourteen surface actions, a test-only exhaustive mirror so an undecided action fails to compile, `Delete` closing the highlighted tab through the button's own path, and Help/`--help` generated from that one registry. One gap counted, one closed, zero remaining |
| — | PTY master fd inheritance | M12 | — | **yes** | **Scoped 2026-08-26. Security fix, ahead of RFC-043 and not gated on it — no product decision in it.** `OpenPty::new` uses `libc::openpty` with no `O_CLOEXEC` and `spawn_pty_child` closes no master, so every child inherits every PTY master open in the parent; one live `/bin/sh` measured holding 27. A PTY master is read/write access to that terminal, so an AI CLI agent in one project's terminal can read and inject into another's. Crosses RFC-009's boundary in shipped code. Handoff: `handoffs/pty-master-fd-inheritance.md` |
| 043 | Terminal Process Containment | M12 | 008, 009, 013 | **yes** | **Implemented and closed 2026-08-27.** Moved to `done/`. Session-scoped termination, master-close before `SIGHUP` on both paths, zombies excluded from the survivor scan, and the safe-close audit field read from a real session re-scan instead of inferred from an outcome variant that could not see a sibling process group. Eight review rounds; the leak guard from PR-043-A caught two of the regressions in PR-043-B within days of being built. Orphans 28 → 0, measured |
| 035 | Change Detection Coverage and Disclosure | M12 | 012, 020 | no | **Implemented and closed 2026-08-25.** The `.git/hooks`/`.git/config` supervision hole closed and `max_changed_paths` stops discarding a list it computed. Items 3 and 4 (mid-run triggers, baseline surviving the application) stay deferred. **Added to this queue retroactively at Final Acceptance** — authored, accepted, implemented and closed without ever appearing here, the third instance of the bookkeeping gap RFC-032's own row records |
| 036 | Dormant Capability Closure | M12 | — | no | **Implemented and closed 2026-08-28.** Moved to `done/`. A decision per orphan with a measured count and D4's search shape. Nine functions off the published surface into `0.16.0`, named individually; four kept against RFC-045; zero wired, stated as a finding. Found two shipped defects its own opening argument predicted — an agent-run launch writes no durable audit record (RFC-046), and a corrupted audit store fails silently while the interface reports "Calm" (RFC-047) |
| 049 | Transcript Retention Enforcement | M12 | 011, 033, 045 | **yes** | **Implemented and closed 2026-09-16.** Moved to `done/`. Three slices; **C** split into the independent list, the triggers and disclosures, and a follow-up. The first slice here that deletes a user's data without being asked: two triggers a user causes, no timer. **D8′** (liveness from `AgentRun.status`), **D4′** (an exhausted budget disables capture for that run and says so), **D6** (policy removals audited distinctly from a user's purge). Review-found: the adapter launch site nothing tested, a cleanup that failed at everything recording nothing, and two tests that did not hold the property they were filed under. Blocked mid-slice by RFC-050, which had to make purge reach earlier runs first |
| 048 | AgentRun Termination Records | M12 | 046, 043, 013 | **yes** | **Implemented and closed 2026-09-16.** Moved to `done/`. Two slices. The trail states how a run ended and states nothing for a detached one. No schema change: the phase and its ordering already existed. **Found during implementation**: the producer existed with only test callers, and production dropped the launch's operation id — both architect errors of the same shape (asserting from shape, not callers) |
| 051 | Recovering the Recent-Project List | M12 | 032, 047, 050 | **yes** | **Implemented and closed 2026-09-16.** Moved to `done/`. Three commits: the store, the product, and the deletion of the method the first commit made dormant. Quarantine before overwrite; recover from one previous-good copy, written only from a list that loaded; whole-file or nothing; recovered and reset are different sentences. Trust is still re-verified against the audit store, so recovery restores identities and never grants. Ships with RFC-048 in `0.20.0` |
| 050 | Transcripts From Earlier Runs | M12 | 011, 033, 049 | **yes** | **Implemented and closed 2026-09-16.** Moved to `done/`. Three slices, in order: the writer's lock and a transcript's origin; loading from disk with purge and the figures following it; and the notices. Fixes the purge defect shipped from `0.12.0` through `0.18.0`, disclosed at `c2f5092` and corrected in the changelog when the fix landed. **D3′**: purge skips a file only when this session does not own its writer. **D6′**: unclaimable directories come from a corrupt `recent-projects.json` resetting every project id. Review-found follow-ups: the adapter launch site's guard, three notice wordings |
| 045 | Configuration Reachability | M12 | 023, 036 | no | **Implemented and closed 2026-09-12.** Moved to `done/`. RFC-023's configuration system has a production caller: `boot()` loads the file before CLI project paths open, the project board says when it was ignored or carries an unknown key, `agent_run_limit` reaches `set_resource_limits`, and **no configuration-defined executable runs without a confirmation naming its resolved path** (D4/§5) — recorded as `config_policy_increase`, with `Ctrl+Alt+C` re-reading the file and RFC-023's tighten-applies / weaken-waits asymmetry finally reaching a surface. D3′ narrowed the file to the keys with a consumer and refuses the rest **by name**. Unblocks RFC-025. **Three of its own decisions were corrected during implementation** — D3′'s refusal wording for the settings configuration must never grant, D5's registry, and D9's "consumer waiting" (a struct field, not an enforcer: the retention key stays, but no text may claim transcripts are kept for N days until RFC-011's purge reads it) |
| 046 | Managed AgentRun Audit Trail | M12 | 013, 036 | **yes** | **Implemented and closed 2026-09-10.** Moved to `done/`. Sequenced after RFC-047 PR-047-D, as planned. Three slices: **A** made the producer (renamed `launch_managed_agent_run` → `launch_audited_agent_run`) safe to call — `append_observation`, not `append_required`, so a launch never depends on the audit store (D1); **B** made becoming audited lose nothing — `AuditedAgentLaunch` now carries the approval endpoint production already returns (D2); **C** wired production to call it. **Found during review**: the wiring's first cut crashed the app on a `Plain` profile or an out-of-charset profile id — fixed by exposing the producer's own admission checks as `plan_is_auditable` so the caller routes around them before the plan is consumed. No termination record (D3, RFC-048 reserved); only Restricted Mode's existing refusal stays audited (D5) |
| 047 | Audit Store Corruption Recovery | M12 | 013, 004, 036 | **yes** | **Implemented and closed 2026-09-09.** Moved to `done/`. D1 resumes and records; D2 auto-recovers (`recover()` is `fs::rename`, quarantines rather than deletes) and surfaces the quarantined path; D3 gives `AuditHealth` its first reader, on screen only when degraded; D4 declines to refuse and says so before the click instead, since a broken store makes a run unrecorded, not more dangerous. **PR-047-D, found during review**: `AuditHealth::status` was a latch (a transient failure degraded a session permanently) — open and write failures now clear independently, and `failure_count` survives as session history. Three review-caught instances of one defect shape (a claim adjacent to what was measured, never caught by a test that only asserted presence) are named in the risk document so a fourth is pattern-matched, not rediscovered |
| 041 | Change Content Preview | M12 | 024, 020 | no | **Implemented and closed 2026-08-26.** Moved to `done/`. RFC-024 built and gated content access in `0.7.0`; it sat with zero production callers for six releases because `add_detected_generated_change_set` discarded the `DetectedChanges` it needed. A change review row is now a real button and renders the file's content per change kind, with a stale baseline refusing and naming why. Content preview, not a diff — the two-sided case stays blocked on RFC-030, disclosed on the surface itself, not cancelled |
| 040 | Affordance Completion | M12 | 039 | no | **Implemented and closed 2026-08-25.** Moved to `done/`. Visible controls 3 → 11 of 13; every modal completable by mouse. **Originally accepted 2026-08-25, first of three scheduled together.** RFC-039's audit: three of thirteen live actions have a visible control, and every one of the nine modals is keyboard-only for its own decision. The audit becomes a test in the first slice so the rest is measured rather than asserted |
| 020 | Diff Review and AgentRun Report Surfaces | M10 | 015, 024, **adapter-spawn** | no | **Implemented and closed 2026-08-25.** Moved to `done/`. Both surfaces ship; the change review surface is metadata-only and diff content stays unrendered. Unblocks RFC-034. Previously: **AgentRun report shipped in `0.12.0`; the change review surface scheduled 2026-08-25 and UNBLOCKED** — scoped that day: a real `ChangeSet` exists in production, `change_sets()` is public, and `bounded_summary` already carries `omitted_changed_file_count` and `detection_status`. Route, render arm and visible control are the remaining work. **This RFC's own slice letters are swapped** and the handoff is named by surface instead. Superseded below: **Model complete, both surfaces BLOCKED** (2026-08-15, response 200). The transcript reader landed and is reviewed. Neither surface can be built: nothing in production creates an `AgentRun` (`launch_agent_run_with_runtime` and `add_agent_run` have no production caller) or a `ChangeSet` (`crates/tekstide` has zero references to change sets, baselines, or detection). Both would render nothing, forever. Real prerequisite is the adapter-spawn pathway, below |
| 021 | Command Approval Model and Adapter Capability | M11 | — | **yes** | **Implemented headless and fully closed 2026-07-30. Moved to `done/`. Not reachable by any user until the adapter-spawn slice lands** |
| 022 | Adapter Spawn and the Command Approval Surface | M11 | 015, 021 | no | **Implemented and closed 2026-08-17.** Moved to `done/`. Retitled from the reserved "Security Dialogs and Audit Producer Completion" — the dialog and the spawn pathway proved inseparable (an adapter whose requests nobody can answer is useless or dangerous), and audit-producer completion split out to RFC-031. **Not reachable by any real user**: no shipping AI CLI speaks RFC-021's protocol, so `Managed` is exercisable only by the reference adapter, a test artifact |
| 032 | Workspace Trust Granting | M11 | 004, 013, 022 | no | **Implemented and closed 2026-08-17.** Moved to `done/`. Authored just-in-time 2026-08-17 after RFC-022's closeout found that `grant_project_trust` had no production caller, so every project was permanently `Restricted` and RFC-022's whole agent-run chain was unreachable behind it. **Added to this queue retroactively at Final Acceptance** — it was authored, implemented and closed without ever appearing here, the same bookkeeping gap that produced the RFC-024/030 collision. **It has now happened twice more**: RFC-034, RFC-035 and RFC-036 were accepted 2026-08-18 and none appeared in this table until 2026-08-25, by which time RFC-035 had been implemented and closed. The gap is not that people forget — it is that nothing checks. Every other index in this repository has a mechanical guard (`rfc_docs_invariants`); this table has none |
| 031 | Audit Producer Completion | M11 | 013, 004 | partly | **Implemented and closed 2026-08-19.** Moved to `done/`. `restricted_mode_blocked` and `project_added` wired, each proven from a real user path; `safe_close_decision` scoped out, blocked on a dialog that does not exist. **The last M11 item** |
| 033 | Transcript Lifecycle Controls | M11 | 011, 013 | no | **Implemented and closed 2026-08-19.** Moved to `done/`. Per-project capture opt-out, purge and retained-bytes visibility. Closes the limitation `0.11.1` published on a privacy claim |
| 039 | Interaction Model and Visible Affordances | M12 | 003, 005, 038 | no | **Implemented and closed 2026-08-25.** Moved to `done/`. Tab strip, switching, a route home, and closing a project with a real confirmation. Its own audit found three of thirteen live actions have a visible control — carried to RFC-040. **Originally accepted 2026-08-24**, after the owner reviewed RFC-038's first slices and named the real gap: no workflows, no button or link to open a project, close it, or return to the entrance. Five buttons exist application-wide and none on the entry surface; `close_project` has no production caller. Sequenced after RFC-038 and ahead of RFC-020/034 — a change-review surface is worth less than the ability to move between projects at all |
| 038 | First-Run and Project Entry | M12 | 005, 015 | no | **Implemented and closed 2026-08-24.** Moved to `done/`. The in-app route to open a project exists: path field, folder browser, one-key reopen, and a Help modal. Breaking change to `tekstide-core` (`ProjectBoardEmptyState`'s dead fields); `0.13.0` prepared, unshipped. **Originally accepted 2026-08-24 as the first M12 item.** The product has no in-app way to open a project — `add_project_from_path`'s only production caller is a CLI argument — so every capability below is gated behind a terminal invocation. Found by the owner running the `0.12.0` binary, three weeks and twelve releases after the empty state shipped naming two actions that do not exist. Scheduled ahead of RFC-020 PR-020-C: a second surface on an unenterable product is worth less than the door |
| 023 | Configuration System | M12 | — | **yes** | **Implemented and closed 2026-08-22.** Headless, exactly as this row warned: it shipped alone and *is* the zero-reachable-surface shape `0.7.0` nearly hit — accepted deliberately in its §Scoping addendum, with the consumer slice named and left unscheduled, rather than discovered at closeout. Three items it owned were re-homed to RFC-036 in the closing commit. **Carries two now-named gaps**: `OpenTrustSettings` aside, every navigation action with `KeybindingStatus::Configurable` and a `None` binding is *dead*, not pending — `OpenApprovalHistory` and `SwitchActiveProject` among them (see `future-work.md`) |
| 024 | Diff Preview Policy | M10 | 012 | **yes** | **Implemented and closed 2026-08-11** (`0.7.0`). Authored out of order as RFC-020's content-access prerequisite; carried RFC-012 Amendment 1, a breaking change |
| 030 | Git Integration | M12 | 012 | **yes** | **Implemented and closed 2026-09-23.** Moved to `done/`. Headline of `0.22.0`. Four slices: **A** the adversarial fixture and the configuration gate (both candidate mechanisms were measured executing a repository-named clean filter, so the decision became which repositories we read at all); **B** the status bar's branch and dirty count, computed off the UI thread and refreshed at project open and at each managed process's end, with the cadence disclosed; **C** per-file explorer badges, `-z` path handling and the board row fed from the same summary; **D** how `git` is located and the version check cached. Six review-found defects, every one found by running the code rather than reading it |
| 025 | Notifications | M12 | 023 | partly | **Implemented and closed 2026-09-22.** Moved to `done/`. Headline of `0.21.0`. Two slices: **A** gave the four ad-hoc board notice mechanisms one `Notification` model with two lifetimes and a kind-ordered render, with their own tests passing unmodified — the projections left behind are `#[cfg(test)]`, so production cannot bypass the model and still compile; **B** added REQ-NOTIFY-002's status-bar fields and REQ-NOTIFY-003's actionable labels, absent at zero, read from `ProjectRuntimeSummary`, with Git state reading "not available" until RFC-030. One checklist box stayed unticked: a live pending-approval capture, which the shipped product has no path to produce (see the Command approval row) |
| 052 | A File Explorer A User Can Read | M12 remainder | 030 | no | **Implemented and closed 2026-09-24.** Moved to `done/`. `0.24.0`. Four slices: **A** the hostile fixture and D3′ by measurement (the candidate widget draws raw bidi names, has no badge slot and lays out 100 000 rows in 2.2 s; `ItemTree` ruled out because it hardcodes the font size RFC-054 makes configurable); **B** the tree — expansion in place, the scan off the render thread, virtualisation rather than a cap, nothing hidden silently; **C** folders first, text-symbol icons, `[open]`, monospace; plus an owner-requested **Project Board** rework carried alongside. Three defects found by live capture and none by unit tests, including a scroll request set and never consumed |
| 053 | What The Window Says Is True | M12 remainder | — | no | **Implemented and closed 2026-09-24; released as `0.23.0` (`dfc5208`).** Closed three releases late — it sat in `accepted/` through `0.24.0` and `0.25.0` and was caught while measuring for RFC-055; the lapse and the check that would have caught it are in the RFC's Closed section. **Accepted 2026-09-24 with the schedule; D1–D9 decided on acceptance.** `0.23.0`, and the first thing built under the authorised schedule. Six measured defects, each the product saying something untrue: a shipped `RFC-017` placeholder, modals clipping their own `Close` away at 760×560, a status bar wrapping at 520px against the one-line invariant `content_area_height` uses to size every PTY, Change Review contradicting the Git state in one frame, `unknown` where zero is known, and two facts both called dirty/changed. D3 measures the rendered bar height; D9 adds the internal-identifier scan, with doc comments staying legal |
| 054 | User Configuration Completion | M12 | 023, 045 | no | **Implemented and closed 2026-09-24. M12 closes with it.** `0.25.0`. Three slices: **A** keybindings and the `Configurable`/`None` repair (`RuleBinding` a three-variant sum, `Dead` carrying a reachability claim, a collision refusing every participant to a fixed point); **B** theme colours at 4.5:1 with the measured ratio, font family by name looked up in the renderer's own database, bounded sizes, the live font via one recorded process-global; **C** the scrollback cap **measured** — 12,000 lines, fewer on a wider pane, the allocator probe catching the author's model wrong three times |
| 055 | Ignore Rules In The Explorer | M12 remainder | 052 | no | **Implemented and closed 2026-09-25.** `0.26.0`. [Handoff pack](./handoffs/055-explorer-ignore-rules/README.md). Three slices and a follow-up to each. The explorer collapsed a three-name array and read no `.gitignore`; it now asks git which entries of each folder are ignored (`check-ignore`, bounded by the rows drawn, every path prefixed `./` at one function — a file named `:(glob)evil.log` aborts a batch) and marks them `[ignored]`. **The acceptance's budget was 50× wrong**: the full gate also walks every `.gitattributes` (~87 ms here, 96 % under `target/`), so the query asks only the gate's *configuration* half; and **`check-ignore` runs `core.fsmonitor`**, which is why a repository the gate does not accept is never asked. Unknown is a value twice (`IgnoreAnswer`, `ExplorerIgnoreState`) and the scan carries which rule decided. `explorer.show_ignored` (default off) hides ignored *files*, counted; an ignored *folder* keeps its row; dotfiles are never hidden. The entry's name now comes before its words (review 432 Q1). **`REQ-FILE-005` is implemented with one sentence attached: `core.excludesFile` is not honoured (RFC-062).** `REQ-FILE-006` and the `ignored` category of `REQ-FILE-002` are implemented plainly |
| 056 | AgentRun Report And Classification | agent remainder | — | partly | **Implemented and closed 2026-09-25.** `0.27.0`. [Handoff pack](./handoffs/056-agentrun-report/README.md). Four slices and a follow-up: **A** the `0.26.0` pin fix, alone and first — the finding it was written from was half wrong and the implementer corrected it against the registry (`--locked` is a working remedy; the defect is `version = "0"` alone); **B** the record — `agent-run-<id>/run.json`, versioned, atomic, written on every change; **a restored run is held apart from every lifecycle reader** (the launch limit, change attribution and the running/failed counts would each have had to remember it) and a run killed with the app says it does not know its ending; **C** purge takes the record by exact name and removes the directory only if it is then empty — the third-file test (`run.json.corruption-notes`, which a prefix match eats) was written before the code that deletes; **D** the classification, the notes and a report that keeps the user's words, Tekstide's facts and the run's text apart *in the file*. **Retention leaves the record** (review 438) and the purge dialog names runs, transcripts and records; the transcript quote stays in the export by default (review 439). **Captured live with no environment variable** — classify, note, export, close with the run still going, reopen, purge. `REQ-AGENT-011` and `REQ-AGENT-015` are implemented. **D11 stays open**: whether an export deserves an audit record, below |
| 057 | Editor Essentials | M10 remainder | — | no | **Implemented and closed 2026-09-30.** Moved to `done/`. `0.28.0`. [Handoff pack](./handoffs/057-editor-essentials/README.md). Five slices and the owner's font ruling: **A** the baseline, measured before anything changed — p95 14.285 ms → 7.876 ms at 100,000 lines after B; **B** rows bounded by the viewport (`TextViewport { first_visible_line }` had **no reader since RFC-006**); **C** the gutter and a caret that is a widget, never a character, plus the horizontal window — its own `CHAR_WIDTH_FACTOR` approximation **falsified rather than defended**: `W` overflowed by 50.91 columns at the proportional default; **D** undo, by operation, bounded and stated when the bound is reached, with a pre-existing `Clean`-detection latch found and fixed on the way; **E** the owner's two-row header. **The owner's font ruling** made the editor body default to fixed-width — the same approximation now measures **0.0 % off** for anyone who configures nothing, and the risk is disclosed, not removed, for whoever configures a proportional family. `REQ-EDIT-002` is met; `NFR-REL-005` records undo; `NFR-PERF-003` has a measured number for the first time. **The requirements gap — no `REQ-EDIT` names undo — is written up, not minted.** |
| 058 | A Project Held By One Process | M13 tail | 026 | **yes** | **Implemented and closed 2026-10-11; released as `0.34.0` 2026-10-11.** Moved to `done/`. `REQ-PROJ-009`: two Tekstide processes could hold one project root and neither knew, and `RFC-027`'s own recovery records — keyed by project id and path alone — let them silently clobber the same file. Three slices: **A** reproduced the clobber against two real, overlapping processes before anything was designed against it; **B** a real OS `flock`, process-visible, proven released against a real `SIGKILL`ed holder and proven to fail open rather than refuse when it cannot decide who holds a project; **C** a second attempt is refused rather than opened as a duplicate, addresses the holder over a real `AF_UNIX` knock, and asks for attention — never claiming a raise, switch or focus happened, since a Wayland window cannot bring itself to the front. A real, narrower hazard found and deliberately left out of scope: two processes can still race to *create* the audit database for the first time, recorded in `future-work.md` beside its own review-503 finding rather than left for D1's "already protected" claim to appear to cover it. [Handoff pack](./handoffs/058-one-process-per-project/README.md) |
| 059 | Seeing The Audit | pre-1.0 | 013 | partly | **Implemented and closed 2026-10-12; released as `0.35.0` 2026-10-12.** Moved to `done/`. `REQ-SEC-025`, tracked for the first time, and the gap that **nothing rendered the audit store**: `AuditStore::query` and `purge_all_records`/`purge_project_records` were already written and tested, with zero production call sites. Three slices: **A** an enumeration test, derived from the type, proved every family-and-outcome combination lands and comes back, and found and fixed a real two-process livelock racing to *create* the audit database for the first time (a real `flock`, the same primitive RFC-058's project lock already established); **B** the audit view, a new top-level destination (`Ctrl+Alt+V`) filtering on exactly `AuditQuery`'s own fields with no free-text search, leading with a disclosure naming which question it answers; **C** purge, per-project and global, each confirmation naming its scope, its real count, and — found while building it, not assumed — that purging a project's audit records also revokes its trust, now stated before the purge runs. `REQ-SEC-023` met structurally for audit views only; the log-content half is unmet and is **RFC-068**. [The RFC](./done/059-seeing-the-audit.md). [Handoff pack](./handoffs/059-seeing-the-audit/README.md) |
| 060 | Command Approval A User Can Reach | pre-1.0 | 021, 022 | partly | **Implemented and closed 2026-10-12; released as `0.36.0` 2026-10-12.** Moved to `done/`. A **1.0 blocker**: the dialog and protocol were finished and no configuration could ever produce a `Managed` profile. Four slices: **A** `ConfiguredAiCliProfile` gains `adapter: ConfiguredAiCliAdapter`, structurally incapable of representing `Managed` without a declared adapter — proven by a worktree ablation that a future third variant fails to compile rather than half-deciding the pair; **B** D3's cooperative-not-enforced sentence, found already shipped under RFC-022 two months earlier, reaches a real user for the first time, and the D4 sweep corrected two stale *unreachable* claims PR-060-A had just made false; **C** the whole path demonstrated once, for real — a real adapter process, a real proposal, the real dialog, a real decision, and the resulting `command_approval` records read back through `0.35.0`'s own audit view, not a direct query; **D** a real failure mode found while capturing C (a too-long `XDG_STATE_HOME` overflowing the approval socket's path) named with its own refusal message, ablated to prove the fix. No adapter for any real AI CLI ships this release — RFC-069 is reserved for that, not started |
| 061 | A Bound On Combining Marks Per Cell | terminal boundary | 009, 018 | partly | **Reserved 2026-09-24 at review 429.** `alacritty_terminal` gives every cell with a combining mark its own heap allocation, so output that puts one on every cell costs about **four times** as much a row: a 12,000-line pane at 200 columns reaches roughly 200 MB against a 64 MiB budget. Bounded, not unbounded, and disclosed in the book — but the bound belongs at the terminal boundary, where escape sequences are already filtered. **The per-cell limit must be chosen against real Devanagari, Arabic, Hebrew and Vietnamese**, not against Zalgo, and the honest long-term bound is **bytes, not lines** — the allocator probe RFC-054 built is what makes that possible |
| 062 | Honouring `core.excludesFile` | explorer ignore tail | 055 | partly | **Reserved 2026-09-25 at review 433.** `check-ignore` runs with `GIT_CONFIG_GLOBAL=/dev/null` — the right guarantee, against the repository's configuration — so a user's own `core.excludesFile` is not applied and Tekstide and their `git status` can disagree in both directions. The shape to accept: ask git for the value with a read-only `config --get` (no index, so no `core.fsmonitor`) and pass it on `check-ignore`'s argv, **not** a Tekstide-side key, which would be a second place to say the same thing. It changes a stated guarantee and wants a threat model of its own |
| 026 | File Watcher | M13 | 019 | partly | **Implemented and closed 2026-10-07; released as `0.29.0`** — closed hours late, caught by `an_rfc_a_release_names_lives_in_done` rather than by the reviewer who wrote the memory about it. **Accepted 2026-09-30; D1–D8 as written, plus D9–D12** — D9 pins “the ones that count” to `open_buffer_count()`/`dirty_file_count()`, each `u32::from(<one Option>)` with one reader; D11 proves the batching against a simulated stream **before** the dependency, so the dependency is judged against an existing number; D12 records what the evaluation must carry (`notify 8.2.0`, MSRV 1.77, **CC0-1.0**, last stable 2025-08-03). [Handoff pack](./handoffs/026-file-watcher/README.md). Four slices: **A** the batching, **B** the watcher and its dependency, **C** the change arriving, **D** the open set. It was `Blocked` on RFC-019, which shipped. `0.29.0`, M13 proper. [The RFC](./done/026-file-watcher.md). Re-measured at authoring, and two facts postdate the scheduling: **RFC-055 made every directory scan ask git** (the gate's configuration half ~1.3 ms plus one `check-ignore` ~1 ms), so an event storm is a subprocess storm and D3's batching is a requirement, not a nicety; and **RFC-055's ignore answer makes the watch scope affordable** — 18,974 directories in this repository, **1,485** without the ignored ones, and `ExplorerTree::expanded` already tracks what the user opened (D1). **No watcher crate is in the graph at all**, so D4 is the first added dependency in many releases, judged by RFC-052 D3's rule. `active_document` has **74 production call sites**; D6 keeps its meaning and makes only the *open set* plural. The split point — watcher as `0.29.0`, multi-document as `0.30.0` — is stated in the RFC rather than discovered. |
| 065 | The Multi-Document Model | M13 | 026 | partly | **Implemented and closed 2026-10-08; released as `0.30.0` 2026-10-08** — closed at the candidate, deliberately before publish, the opposite of RFC-026's own late close above. **Accepted 2026-10-07; D1–D9 as written, plus D10–D13.** `0.30.0`. Split from RFC-026 when the watcher shipped alone. **Slice A repairs a data-loss defect live in `0.29.0`**: `Action::Open` reaches `active_document = Some(document)` through four functions and **none mentions `dirty`, `unsaved` or `confirm`**, so opening a second file discards the first's edits and its undo history silently. `NFR-REL-005` names three causes and this is a fourth. **`REQ-EDIT-004` says "dirty *buffers*"** while `dirty_file_count` can only return 0 or 1 — now met for its own plural. D10 and D13 remove work: the close dialog is already fed by that same count, and RFC-026's paired-control harness is reused unchanged. [The RFC](./done/065-the-multi-document-model.md). [Handoff pack](./handoffs/065-multi-document/README.md) |
| 066 | A Refused Close Must Not Have Already Terminated | M13 | — | **yes** | **Implemented and closed 2026-10-09; released as `0.32.0` 2026-10-09** — closed at the candidate, the same discipline RFC-065's and RFC-027's own rows above set. **Accepted 2026-10-08; D1–D5, D3 decided (refuse up front).** `0.32.0`. Repairs a defect live in `0.30.0`: confirming a close that then refused anyway killed real, running terminal work before saying no. **D10's own audit fix found a second, independent bug**: a `Blocked` safe-close write passed the Rust-level validator and still produced zero records, rejected by the audit store's own SQL `CHECK` constraint — fixed with a real schema migration (`AUDIT_SCHEMA_VERSION` `2 -> 3`), the same shape RFC-013 Amendment 1 established, not a workaround. [The RFC](./done/066-a-refused-close-must-not-have-already-terminated.md). [Handoff pack](./handoffs/066-refused-close/README.md) |
| 067 | The Sidebar Is Not A Mode | M13 | — | **yes** | **Implemented and closed 2026-10-09; released as `0.33.0` 2026-10-10.** **Accepted 2026-10-08; D1–D6, plus D7–D9.** `0.33.0`. The sidebar no longer matches on `ProjectMode`; the explorer renders in both modes. Activating a file in Terminal mode switches to Content mode and shows it (D7), and a real production bug was found and fixed so that only an explicit activation does so, never a background open or RFC-027's own recovery offer (D8). The switch's own render cost was measured, not assumed (D4): tens of microseconds either way, roughly three orders of magnitude under this project's "a user would notice" yardstick — D5 answered on that measurement: build nothing further. [The RFC](./done/067-the-sidebar-is-not-a-mode.md). [Handoff pack](./handoffs/067-sidebar-not-a-mode/README.md) |
| 068 | Redacting What A Run Prints | pre-1.0 | 011, 059 | partly | **Reserved 2026-10-11**, split out of RFC-059 on acceptance. `REQ-SEC-023`'s log half: a transcript holds raw run output, and the AgentRun Report exports 16 KiB of it to a user-named path. The single question is what claim about that content can actually be kept — a scanner that misses one secret is worse than no claim, which is why `RedactionClaimScope` still has one variant |
| 069 | An Adapter For A Real AI CLI | pre-1.0 | 021, 022, 060 | no | **Accepted 2026-11-15; D1 withdrawn the same day — no bridge is shipped; `0.41.0` shipped without it.** The RFC was recommended on four requirements, none of which asks for it: `REQ-AGENT-013` is a prohibition on *claiming* enforcement, satisfied by declining the claim, and the other three are scoped to adapter-mediated commands already satisfied by RFC-021/022/060. Scheduled, after RFC-074's first slice and RFC-073 closed in `0.40.0`. The approval pathway is complete and inert: `reference_adapter` is the only program that has ever spoken the protocol, and `ConfiguredAiCliAdapter::Managed`'s own doc says declaring it does not make it true of the program. D2 makes the first slice a **measurement of the upstream interface with no product code**, because an RFC that guesses at an interface it has not seen gets rewritten. [The RFC](./accepted/069-an-adapter-for-a-real-ai-cli.md). **Reserved 2026-10-12**, on RFC-060's acceptance (D9). RFC-060 makes the approval pathway reachable for anyone who writes an adapter; this is the one that makes it real for a user who has not. Its single question is what this project can promise about an interface it does not control — an upstream hook that changes shape without warning is the risk, not the writing of the adapter |
| 070 | Check For Updates | M14 | 029 | no | **Reserved 2026-10-12.** The owner's own counter-proposal to an embedded auto-updater: a button, pressed deliberately, that asks crates.io and **reports, never installs**. This product's first outbound network request, so `local-data-and-privacy.md` documents what it reveals. Must not guess how the user installed — the right answer differs for the Microsoft Store (the Store updates it), AUR (the package manager does) and `cargo install` |
| 071 | Windows Packaging And The Microsoft Store | M14 | 028 | no | **Reserved 2026-10-12**, on the owner's direction. Depends on RFC-028's Windows half, which is where that RFC's whole cost sits. MSIX packaging and a publisher identity the owner holds; its own update story, since a Store-installed app is updated by the Store. Not a slice of 029: 029's channels all work on Linux today and must not be blocked behind Windows |
| 072 | A Non-Blocking Job For Quarantined Tests | M14 | 029 | **yes** | **Reserved 2026-10-14, review 553.** RFC-029's own D1 (`rfcs/done/029-documentation-ci-and-release-automation.md:49`) requires a quarantined test to still run, in a separate job that is **read, not ignored**, with a reason stated — `ci.yml` shipped one job and none of RFC-029's six slices built it; nothing in the RFC's acceptance checklist caught the gap either. The single question is not the mechanism (a second workflow job running `-- --ignored` is the obvious shape) but the population: `-- --ignored` currently selects a dozen tests in this workspace, most of them measurements and hand-run diagnostics rather than quarantined-flake rows, and a job that read all of them would be red for reasons that are not findings on its first day — the exact failure this RFC's own D1 exists to prevent. Needs a convention separating the two populations, plus an invariant keeping the job's own list from drifting silently from `test-process-leak.md` as rows are added |
| 027 | Crash Recovery and Unsaved Buffer Persistence | M13 | — | **yes** | **Implemented and closed 2026-10-09; released as `0.31.0` 2026-10-09** — closed at the candidate, deliberately before publish, the same discipline RFC-065's own row above set. **Accepted 2026-10-08; D1–D11 as written, plus D12–D15.** `0.31.0`. Three slices; the content-writing slice carries its own purge. **A real data-loss defect was found and fixed during its own review** (490/491), not after shipping: a recovered document whose file was both changed and oversize could save directly over it, fixed by guarding on `Conflict` state rather than how a snapshot encodes absence. The offer is driven by the record's own presence, never the marker (Amendment 1, verified against the real binary). [The RFC](./done/027-crash-recovery-and-unsaved-buffer-persistence.md). [Handoff pack](./handoffs/027-crash-recovery/README.md) |
| 028 | Cross-Platform Support — macOS | M14 | most | partly | **Implemented and closed 2026-10-31; released as `0.38.0` 2026-11-01.** Moved to `done/`. Six Linux-only mechanisms in the process/PTY/IPC layer got macOS replacements, one latent `notify` feature-gate bug was fixed regardless of any new code, and GUI/clipboard/fonts/locale needed no change at all. D4's own socket-path relocation needed a second, measured fix after shipping (review 651/652 B1: both the approval and attention socket filenames truncated to fit `sun_path`'s real limit on an ordinary macOS session, not merely an unusual one). D7/D8: the macOS CI job is fully blocking and the first macOS release artifact ships; D9 ports the keybinding layer's Command/⌘ modifier. **The Run It gate takes RFC-028 *Acceptance*'s own option (2)**: no Apple hardware available to this project, CI's own evidence (full suite, a rendered window capture, the staged artifact's own `--version` smoke test) accepted as sufficient, disclosed in the release notes rather than implied as parity with Linux. Windows reserved as its own future RFC: macOS keeps RFC-043's containment design with different system calls, Windows has no process groups or POSIX signals to port it onto. [The RFC](./done/028-cross-platform-support.md) |
| 029 | Documentation, CI, and Release Automation | M14 | — | **yes** | **Implemented and closed 2026-10-14; released as `0.37.0` 2026-10-14.** Moved to `done/`. First of M14. Six slices: **A** the flake dispositions, closing a third live row the task breakdown had not named; **B** the first build/test CI job, advisory only until branch protection is configured (an owner decision, not made here); **C** release artifacts and checksums, measured non-reproducible rather than assumed either way; **D** the one-liner installer, truncation safety proven by truncating it at eight cutoff points; **E** AUR packaging, which found and fixed a real `-flto=auto`/`rust-lld` defect under `makepkg`, plus the install-page rewrite; **F** the landing page's own platform and no-screen-reader statements. **D15** (decided after acceptance): `0.37.0`'s own tag produces the first release artifact, not a `workflow_dispatch` against `0.36.0`. **D1's second sentence was not built by any slice**: a quarantined test is meant to run in a separate job that is read, not only skipped, and `ci.yml` shipped one job with no such thing — found at review 553; it needs its own RFC, which takes a number when it is written. [The RFC](./done/029-documentation-ci-and-release-automation.md). [Handoff pack](./handoffs/029-ci-and-distribution/README.md) |
| 073 | Locales That Survive Installation | M14 | — | no | **Implemented and closed 2026-11-14, as part of the `0.40.0` release, published 2026-11-14** — closed at the candidate, deliberately before publish, the same discipline RFC-076's own row set. Every non-`en` catalog used to resolve from a build-time path, so it worked where it was built and silently fell back to English everywhere else; `0.39.0` made the affected channels primary (the README's own one-liner, and `tekstide-bin`, which repackages that binary). The fix removes the runtime path rather than adding a second place to look. Accepted 2026-11-12, the same day it was proposed. [The RFC](./done/073-locales-that-survive-installation.md). [Handoff pack](./handoffs/073-locales-that-survive-installation/task-breakdown-pr-plan.md). **Reserved 2026-10-20, RFC-028's own text.** Added to `rfcs/README.md`'s reserved table only on 2026-11-03, at RFC-074's authoring — the reservation had lived for two weeks in a closed RFC's prose and in no table, which is the collision shape that table exists to prevent. Scoping is the architect's. |
| 074 | Capability Boundaries — The Gate, And The First Two Moves | M14 | 028 | no | **Implemented and closed 2026-11-14, as part of the `0.40.0` release, published 2026-11-14 — D1 through D5, the first slice.** D6–D8 moved to RFC-077, carried forward as already-accepted decisions, because this RFC spanned more releases than one and a released section naming an RFC asserts it shipped in that release. Both owner-level questions are answered: the slot is `0.40.0`, and the published API may change shape in it (Stage 1 is API-compatible by construction; Stage 2 takes `test_support` out of the production graph). Accepted 2026-11-03, proposed the day before, after RFC-028 closed and `0.38.0` shipped. `tekstide-core` was one strongly connected component of ten modules, `domain` (the tier that must depend on nothing) reached the hub by seven identical `use crate::project::ProjectId;` lines, and `test_support` sat inside the production component on two single references. **The gate was built before any move and its bound ratcheted with the stage that earned it** — Stage 1 moved `ProjectId` to T0 re-exported, 10 → 9; Stage 2 took `test_support` out, 9 → 8, exercising D5's isolation rule for the first time. Three review rounds hardened the gate's own fifth assertion against three different real evasions before it was trusted. [The RFC](./done/074-capability-boundaries.md). [Handoff pack](./handoffs/074-capability-boundaries/task-breakdown-pr-plan.md) |
| 075 | Sending The Attention Knock | pre-1.0 | 058 | no | **Reserved 2026-10-19, RFC-028 review 603; that reservation was withdrawn 2026-10-22 (`61f7a43`, RFC-058's own correction section) and the number has since been re-established by use rather than by decision — it is cited in four documents, and `rfcs/README.md`'s own section states the resolution: this number stays because it is referenced, and no new number is reserved ahead of its document. Corrected 2026-11-22 while scoping `0.43.0`, which found the withdrawal had outlived itself by a month.** RFC-058's own closeout claimed the lock holder is addressed "over a real `AF_UNIX` knock" (D10); what shipped binds the listener and renders the claim, but nothing in any real open path — the three GUI call sites or the CLI — ever calls `project_lock::attention::request_attention`. Only a standalone diagnostic probe does. Three open questions, which is why this is its own RFC rather than a slice of either RFC-028 or RFC-058: where the call belongs (the natural site is `AppState::add_project_from_path_protected`'s own `HeldByAnother` arm, where `state_root`/`project_id` are already in scope); what the user is told when a knock is attempted and fails, as opposed to never attempted; and whether to attempt one at all on a platform or configuration where the attention socket cannot bind. The outcome belongs on `ProjectOpenOutcome::Blocked` itself, not on `ProjectOpenBlockedNotice` independently — every call site already builds the notice from the outcome, and a second, independently-tracked bool would repeat the exact two-copies defect this RFC's own review found and fixed in `max_socket_path_len`. |
| 076 | Readable By Default | pre-1.0 | — | no | **Implemented and closed 2026-11-12, as part of the `0.39.0` release, published 2026-11-12** — closed at the candidate, deliberately before publish, the same discipline RFC-065's/RFC-027's/RFC-066's own rows set. **Accepted 2026-11-03**, the same day it was proposed; D1-D5 all implemented, first slice D1+D2. Proposed 2026-11-03, at the owner's direction after they asked whether the view layout, typography and colour could be kinder to older readers. Measured rather than impressionistic: colour is already enforced at WCAG AA in `config/appearance.rs` and a configured pair below the floor is refused, so `NFR-UX-003` is met by machinery; the defaults (body 14 / heading 16 / status 13) sat at the bottom of a range allowing 32 px with the status bar the smallest text in the product; and **no in-app text-size control existed at all** -- `NFR-UX-004`'s configurability is met by `config.toml`, so this RFC went past the requirement for a population no requirement names. D1 one scale factor through `iced 0.14`'s own `scale_factor` (whole UI, so hit targets grow with the type), with its top-bar control (D4); D2 raised the defaults to body 16 / status 16 / heading 20, **which amends external design §4.2's authored 14 px**; D3 the default theme held to WCAG AAA with the enforced AA floor unchanged; D5 the scale persists in state, never written into the user's own `config.toml`. Independent of the macOS gate, unlike RFC-074's staging. [The RFC](./done/076-readable-by-default.md). [Handoff pack](./handoffs/076-readable-by-default/task-breakdown-pr-plan.md) |
| 077 | The Capability Split | M14 | 074 | no | **Implemented and closed 2026-11-21; released as `0.41.0` 2026-11-21, and moved to `done/` at that publish, not at the candidate cut** (`every_pack_status_field_agrees_with_its_rfc_folder`'s own doc comment: a `done/` folder asserts published, by this project's own convention). Eight capabilities carved out of `project/` (`recent`, `root`, `explorer_tree`, `watch`, `change_detection`, `metadata`, `diff`, `workspace`), `MAX_PROJECT_CAPABILITY_SUBMODULES` 11 → 2, genuine reach 33 → 24, `MAX_LARGEST_SCC_SIZE` held at 0 throughout, no published path moved. Two real safety findings surfaced on the way, which is D7's own rationale rather than a side effect: `ValidProjectRoot` named a validation its public fields did not enforce, and `TerminalPane::launch` claimed one it never performed. Record: [the D7 scoping and closeout](./handoffs/077-the-capability-split/d7-scoping-derived-from-measured-internal-coupling.md). **Accepted 2026-11-03 by inheritance; split out of RFC-074 on 2026-11-12 at the owner's direction.** D6 one capability = one external contract + one grant decision + one threat surface; D7 `project/` splits into orchestration plus its capabilities; D8 staging order derived from measured cut cost, not preference. The `project/` split changes no published symbol: every façade re-export stayed |
| 078 | Session-Member Recall When The Bulk Enumeration Stops Naming A Known Member | M14 | 043, 028 | no | **Implemented and closed 2026-11-21; released as `0.42.0` 2026-11-21.** Accepted 2026-11-18. A precautionary closure of a macOS-only containment gap confirmed by measurement, not by an incident: `processes_in_session` re-checks a pid directly in exactly one case, the session leader, so a live non-leader member the bulk `proc_listallpids` scan never names is read as departed — `decide_processes_in_session`'s own pure-function test returns `Some(vec![])` for that input, i.e. containment reports the session empty while a process survives, and for a backgrounded in-session job the session enumeration is the only containment mechanism there is. Two decision bullets bind the implementation rather than being left to it: the recall re-check is `live_member_of_session`, never a membership-blind oracle (a reused pid would otherwise be signalled on a shared machine — a review finding before implementation, not after), and the per-session recalled set is updated after *every* enumeration that succeeds, which the Risks section names as the cache-consistency failure that still compiles. **Known limit, to be quoted as the RFC states it:** a member never named by an earlier enumeration of *this same close* stays invisible — wider than "never seen over the session's life", because no enumeration runs outside a close. **Does not discharge the containment Standing Watch**, whose own red the full 66-enumeration log refutes recall as an explanation for. [The RFC](./done/078-session-member-recall-when-the-bulk-enumeration-stops-naming-a-known-member.md) |
| 079 | An Honest Audit Outcome For A Close With Nothing To Confirm | M14 | 059, 066, 078 | **yes** | **Implemented and closed 2026-12-05; released as `0.43.0` 2026-12-05.** Implemented 2026-12-03 (`f3bd5ea`). Accepted 2026-11-22 by the owner; D1–D4 as written, the three acceptance-time decisions decided by the architect on acceptance. `0.43.0`'s own scope. A close where no terminal session was ever enumerated is durably recorded as `AuditOutcome::Failed` — the same arm as a session checked and not confirmed empty — and RFC-059's audit view has an **outcome filter the user cycles**, so a user filtering for failures is shown ordinary closes. The three states exist internally (`TerminalSessionConfirmation`, introduced precisely because a bool could not express "checked nothing") and are collapsed to a bool one call before the record is written. **Corrected on acceptance: the cost is a schema migration, not one variant** — a new outcome must join four lists, two of which are unguarded (`valid_safe_close`'s `_ => false`, which would make the record fail validation and never be written; and the SQL `CHECK` baked into the table, which an existing store cannot accept without a `MigrationStep`). The precedent is `RFC_066_SAFE_CLOSE_BLOCKED_MIGRATION`, which exists because the previous new outcome for this same family hit exactly this. Not a defect on the refused-close branch, verified: `Failed` there matches `SafeCloseDecision::Blocked`'s own documented contract. [The RFC](./done/079-an-honest-audit-outcome-for-a-close-with-nothing-to-confirm.md) |
| 080 | A Containment Sweep That Repeats, And Quitting That Runs It | M14 | 043, 078, 079 | yes | **Implemented 2026-12-07 (`4b17e8ff`, slices A to D), in the `0.44.0` candidate cut 2026-12-21 (not yet published); moves to `done/` only at the publish.** Accepted 2026-12-05 by the owner, all three acceptance-time decisions as recommended. Found in reviews 731 and 732: the containment sweep makes one `SIGKILL` pass, one empty reading confirms a session empty, and quitting by `Cmd+Q` or a signal runs no sweep. Four slices, A-D, each its own review; the public text (D) changes only to what the implementation's evidence shows. [The RFC](./accepted/080-a-containment-sweep-that-repeats-and-quitting-that-runs-it.md) |
| 081 | Asking Before Quitting | M14 | 039, 066, 080 | no | **Implemented 2026-12-19 (slice E, `9f11fdca`; every slice A to E done), in the `0.44.0` candidate cut 2026-12-21 (not yet published); moves to `done/` only at the publish.** Accepted 2026-12-07 by the owner, all five acceptance-time decisions as recommended. Proposed the same day, as RFC-080 *Decided on acceptance* item 3 asked, and revised against the owner's design philosophy. The window close asks when something would be lost (not for an idle shell), keeps unsaved text, sweeps once with one bound, and says so if anything could not be kept or confirmed; `Cmd+Q` routed to the same question, spike-gated. Five slices, A-E. |
| 082 | Extensions, And mimlys The First | pre-1.0 | 021, 022, 069 | no | **Accepted 2026-12-19 by the owner**, with every recommendation; not yet implemented. Data extensions and integrations first; no third-party code in Tekstide's process. mimlys is the first integration: slice 0 (a book page) in the release after `0.44.0`; slice A (one approval question, in Tekstide's dialog) after mimlys's frozen contract (its 0.16) and its answer on approving by id; slice B (its tasks on the board); slice C (one review of a promotion), decided after B. |
| 083 | Themes, And A Theme Switcher | pre-1.0 | 054 | no | **Accepted 2026-12-19 by the owner**, with every recommendation; not yet implemented. T0 first: everything drawn takes a theme role (the terminal, the scrollbar), after an inventory, which fixes U8 and D4 of the open list. Then three built-in themes (dark unchanged as the default, light, high contrast at 7:1), `[theme] base`, a picker that writes that one key, the system's setting after a spike, and theme files as data. |

### Scope notes per RFC

- **015 Application Shell** — window, Content/Terminal mode layout, mode switching, focus model and keyboard routing, theme/typography primitives, Project Board surface. Defines the rendered-surface contract every later surface RFC builds on.
- **016 i18n** — string catalog format, locale loading and fallback, the rule that no user-facing string is hardcoded, and pluralization/RTL policy. Must land in M8; retrofitting extraction across a built UI is far more expensive than designing it in.
- **017 Terminal Renderer** — cell grid, the RFC-009 interposition strategy chosen by RFC-014, scrollback, selection, split policy from real font metrics, session bar.
- **018 Paste Protection and Trusted UI** — real paste-event wiring, rendered confirmation dialog, trusted-UI separation with screenshot evidence. Closes the RFC-009 deferral.
- **019 Editor and Explorer** — editing on RFC-006 models, line numbers, cursor, dirty state, explorer tree, optional syntax highlighting.
- **020 Diff Review and AgentRun Report** — rendered surfaces over RFC-012 change models and RFC-011 transcripts. Both render untrusted content and must say so.
- **021 Command Approval** — adapter capability contract, approval policy, risk classification, approve/deny/edit semantics, and the audit correlation. **Headless and unblocked.** The dialog is RFC-022's job.
- **022 Security Dialogs** — trust, safe-close, destructive confirmation, Restricted Mode blocked-action surfacing, plus wiring four audit producers.
- **023 Configuration** — file format, schema, atomic validation, diagnostics, hot-reload policy with the security-sensitive-settings rule, and moving AI CLI profiles from code-defined to user configuration.
- **030 Git Integration** — repository detection, branch, dirty state, per-file status. Must honor the subprocess safety rules already specified in RFC-012 (reviewed non-project-local executable, no shell, deterministic argv, sanitized environment, no workspace hooks, bounded time/output).
- **025 Notifications** — domain model, levels, actionable wording, and surfacing in Project Board and status bar.
- **026 Watcher and Multi-Document** — debounced watching, batching under churn, multi-document model replacing the RFC-006 single-document limitation, overwrite confirmation.
- **027 Crash Recovery** — unsaved buffer persistence and labelled recovery on restart.
- **028 Cross-Platform** — PTY, watcher, process groups, config paths, clipboard on Windows and macOS, with per-platform evidence.
- **029 Documentation, CI, Release Automation** — `docs/src` mdBook by persona, CI gates and build matrix, release automation. **Scope added 2026-10-08 at the owner's direction**, because a build matrix produces artifacts but names no channel to get them to anyone: **AUR packaging**, an **installer script** (verified form first — checksum, then run), and a **landing page**, which is a truth surface under the book's own discipline and carries the Linux-only and no-screen-reader statements. **Minimal user documentation was pulled forward to M9** (owner, 2026-08-01); RFC-029 keeps the full mdBook.

**Minimal user documentation — M9 scope, and why it is small.** Handoff: [`handoffs/minimal-user-documentation.md`](./handoffs/minimal-user-documentation.md). `0.4.1` is installable from crates.io and starts a GUI, so there are now users who are not contributors. README's Quick Start still says `cargo run -p tekstide`, which is a *contributor* instruction — someone who ran `cargo install tekstide` has no correct command anywhere. Five items, none of them design work:

1. **Fix Quick Start for installed users** (`cargo install tekstide`, then `tekstide`), keeping the from-checkout instructions clearly marked as such.
2. **Keyboard reference.** `Ctrl+Alt+P` (Project Board), `Ctrl+Alt+M` (mode switch), `Tab`/`Shift+Tab` (focus cycle), `Esc`/`Enter` in modals. These exist and are documented nowhere a user would look.
3. **What Tekstide does and does not do today** — largely assembling what README's Current Status and the changelog already say honestly.
4. **Where local state lives** (recent projects, audit store) and how to purge it. A privacy-relevant question a user can currently only answer by reading source.
5. **A pointer to known limitations**, so the honest disclosures are reachable from the README rather than only from RFC closeouts.

## Scheduling Recommendation

### Current, as of 2026-07-30

**Do not cut a release now.** There is no user-visible change to describe, and RFC-021's honesty constraint makes even naming it awkward — the model, protocol, channel, classifier, and coordinator are complete and tested, and none of it is reachable. A `0.3.1` would spend its release notes saying so.

**Next, in this order:**

1. **RFC-016 PR-016-C** (text safety) — owner-approved to lead RFC-016, and it now also retires the duplicate-escaping debt described under Release Cycle Tracking. Adopt `approval::coordinator::display_argv`'s escaping as the canonical shared primitive; make `approval` call it.
2. **RFC-015** (application shell) — the M8 spine. Everything in M8-M10 waits on it.
3. **RFC-016 PR-016-B, D, E** — catalog plumbing, after the shell exists to hold it.

**`0.4.0` remains M8**, unchanged. The version/milestone mapping in ROADMAP stays; the correction is to work the milestone that bears the version, not to renumber.

### `0.4.0` / `0.4.1` split — decided 2026-07-30

Owner delegated the call, allowing either and accepting `0.4.1` if it is better and safer. **Decision: the Project Board stays in `0.4.0`; the mode-switching scaffolding moves to `0.4.1`.**

The framing in the original question was wrong, and checking the current binary is what showed it. `crates/tekstide/src/main.rs` is 40 lines that print `shell.render_text()` and exit — `0.3.0` is a non-interactive CLI, and Project Board *state* (`ApplicationShell`, `recent_project_state`) already exists in `tekstide-core`. So PR-015-D is a **rendering** slice over state that is already built and reviewed, not a new-feature slice.

That inverts the safety argument:

- **Deferring the board makes `0.4.0` a GUI window with chrome and nothing in it.** A user could launch it and do less than `0.3.0`'s CLI already does. A release that regresses observable function is the composition failure recorded above, one layer up — and it would be the second consecutive cycle with nothing a user can reach.
- **Deferring the board buys no safety**, because the security-critical slice is PR-015-C (input routing and the three message classes), and it is *upstream* of PR-015-D. The board renders through the routing model, so it cannot ship ahead of that gate. Cutting D would ship a window, not a smaller risk.

**`0.4.0` contents:** PR-016-C (text safety, canonical shared primitive) → PR-015-B (window, layers, chrome, theme and i18n seams) → PR-015-C (input routing, focus, modal exclusivity — probed empirically) → PR-015-D (Project Board over existing state) → PR-015-F (R1 latency, warm startup) → PR-015-G (closeout).

**`0.4.1` contents:** PR-015-E (mode switching, Content-mode sidebar and main-area scaffolding) and the `NFR-PERF-002` mode-switch evidence that depends on it.

### Two M8 scope errors found while deciding this

Both are mine, from the M8-M14 restructure on 2026-07-28.

1. **"Theme and typography primitives; configurable font family and size plumbed through"** — user-configurable typography needs RFC-023 (configuration system, M12). M8 can build the primitives and the plumbing seam; it cannot deliver user configuration. ROADMAP wording corrected.
2. **`NFR-PERF-002` (mode switch) as an M8 review gate** — mode switching in M8 switches between the Project Board and an empty content area, because Terminal Mode has no terminal until M9. Measuring it in M8 measures scaffolding. The gate moves to `0.4.1` with PR-015-E, and the substantive mode-switch measurement belongs in M9 when there are two real modes.

### Original (2026-07-28), retained for the reasoning

**Start RFC-021 and RFC-023 now, in parallel with the RFC-014 spike.** Both are headless, neither depends on the substrate, and both remove risk from later milestones:

- **RFC-021 (command approval)** is the product's central safety promise and the largest honesty gap in the current release. Building and proving the model now means M11 only has to render a dialog over an already-reviewed policy, instead of designing the policy under UI pressure.
- **RFC-023 (configuration)** unblocks AI CLI profiles as user data — currently a documented RFC-010 limitation where profiles are code-defined only — and is a prerequisite for the `sensitive_config_changed` audit producer.

Sequencing these behind the GUI would leave the two most product-defining gaps until last, when schedule pressure is highest. That is the wrong order for work whose correctness matters most.

**RFC-030 (Git) and RFC-027 (crash recovery)** are also parallel-ready and can absorb capacity whenever GUI work blocks.

## Release Cycle Tracking

Added 2026-07-30 after the owner asked whether release cycles were being watched. They were not — the review queue was being run slice by slice with no cadence measurement. This section is the correction, and it is reviewed every cycle.

### Observed cadence

| Release | Date | Interval |
| --- | --- | --- |
| `0.1.0` | 2026-07-06 | — |
| `0.2.0` | 2026-07-17 | 11 days |
| `0.3.0` | 2026-07-28 | 11 days |
| *(unreleased)* | — | 2 days elapsed |

**Cadence is not the problem.** Two releases at an 11-day interval, and the current cycle is 2 days old. Nothing is late.

### Composition is the problem

33 commits since `0.3.0`. Releasable user-visible surface in them: **zero.**

- ~20 commits are RFC-021 (M11), which closes headless — no adapter-spawn pathway, so neither `ApprovalCoordinator` nor `inject_token_into_environment` has a production caller.
- ~8 are RFC-014's GUI spike, in a crate marked `publish = false`.
- ~5 are RFC and roadmap documents.

A release cut today would be indistinguishable from `0.3.0` for a user. ROADMAP §"Why M8 Was Split" names this exact failure mode — *"accumulating unreleased work, which is the failure mode that produced three unreleased milestones before `0.3.0`"* — and M8, the milestone that bears `0.4.x`, has had **zero implementation commits** since the substrate decision was accepted. At two days this is a trajectory, not yet a failure. It is the trajectory that section was written to prevent.

### Sequencing cost incurred: duplicate text-safety escaping

RFC-016 Open Question 1 reserves for PR-016-C: *"Should the escaping function live in `tekstide-core` (shared with RFC-021's approval model) or remain shell-local?"* RFC-016 §Risks states: *"escaping belongs to the shared untrusted-text render path, not to each surface."*

Response 115 Required A directed a full `Cc`+`Cf` category escaping implementation into `approval::coordinator::display_argv`, pre-empting that reserved decision and creating the second implementation RFC-016 warns against. **This is the reviewer's error, not the implementers'** — requiring escaping in E1 was correct because `display_command` was being constructed there unsafely, but it should have been required as a call into a shared primitive, with PR-016-C sequenced first. PR-016-C had already been owner-approved to lead RFC-016 on 2026-07-29 at 17:06; RFC-021 implementation began at 17:09 instead.

**Consequence:** PR-016-C must adopt `display_argv`'s escaping as the canonical implementation and `approval::coordinator` must call it, rather than PR-016-C building a parallel one. Recorded as required scope for PR-016-C, not as a later cleanup.

### Metrics to carry each cycle

1. **Releasable-surface ratio** — commits producing user-visible change ÷ total. Currently 0/33.
2. **Milestone/version alignment** — is the milestone bearing the next minor version the one being worked? Currently no: M11 was worked, M8 bears `0.4.x`.
3. **Review rounds per slice** — RFC-021: 5 implementation slices, 8 review requests, **1.6 rounds/slice**. Each extra round found a real defect (including the duplicate-proposal-id approval-laundering bug), so this is not waste — but estimates for remaining RFCs should assume 1.6×, and none did.
4. **Next-release contents** — named before the cycle starts, not discovered at the end.

### Standing rule

**A cycle may not consist entirely of headless work.** Headless parallel tracks exist to de-risk later milestones (ROADMAP §Parallel Tracks), not to become the only track. When a cycle's work is entirely unreachable by a user, either the release-bearing milestone gets capacity in the same cycle or the cadence commitment is explicitly suspended with the owner's agreement.

### Cycle review: `0.16.0` → present, measured 2026-09-06

24 commits, nine days, no release. **The longest gap since `0.11.0`** — the six releases from
`0.11.0` to `0.16.0` ran at 1–3 day intervals. One RFC (047) accounts for the whole period.

1. **Releasable-surface ratio: 5/24 (~21%).** Not the `0.3.0` failure mode — RFC-047 shipped real
   user-visible behaviour (the board's degraded and recovery-disclosure lines, the two D4
   confirmations, the recovery itself) plus the README logo fix. The other 19 are RFCs, risk
   documents, checklists, correspondence records and the flake register. Acceptable for a cycle
   carrying one security RFC; not acceptable twice in a row.
2. **Milestone/version alignment: yes.** M12 bears `0.17.0` and RFC-047 is M12. This metric was the
   one failing at `0.3.0`; it is clean now.
3. **Review rounds per slice: 2.7 (8 requests / 3 slices), against a 1.6 baseline** — and the
   criterion this metric carries **fails for the first time.** Metric 3 says extra rounds are not
   waste *because each one found a real defect*. PR-047-A: 1 round. PR-047-B: 2 rounds, both
   finding real defects (the dropped quarantine path, the untested branch). **PR-047-C: 5 rounds,
   of which the last three found nothing** — attempts 4, 5 and 6 chased a live GUI capture that
   ended in option 3, accepted on unit-test evidence. Three commits with zero product change.
4. **Next-release contents named before the cycle: partly.** RFC-047 was scoped in advance;
   `0.17.0`'s contents were never stated as a set, and PR-047-D was added mid-cycle by review.

**The diagnosis is not "too slow".** It is that a single unreproducible evidence capture consumed
four review rounds and roughly a third of the cycle, and **the reviewer never questioned the
measurement instrument** — `screenshot-window` returns rc=0 while writing no file, the frame arrives
via the clipboard, and whether that read was live went unchecked for three rounds while three
successive input-side hypotheses were tested instead.

### Standing rule: evidence capture is bounded

**A live-evidence gap converts to a documented gap after three review rounds.** The slice proceeds
on its ablated unit-test evidence, with the gap named in `qa-evidence.md` and the checklist box left
unticked. Reopening it needs a new variable, not another attempt.

**Before the second round, verify the instrument, not the subject.** If a capture or probe returns
an unexpected result twice, the next test is whether the measurement is live — not a third
hypothesis about the thing being measured. A discriminator is only as good as the instrument it is
read through.

This is not a rule against thoroughness: PR-047-B's two extra rounds each found a real defect and
were worth every relay. It is a rule against *unbounded* thoroughness on a question that has stopped
converging.

### Cycle review: `0.4.1` → present, measured 2026-08-08

**Cadence is healthy. Composition has the same failure as the `0.3.0` cycle, for a different reason.**

45 commits in 6 days since `0.4.1`. **Releasable user-visible surface in them: zero.**

RFC-017 delivered a real, filtered, PTY-backed terminal renderer — grid, split policy, session bar, input, audit producer — and **every part of it is behind `TEKSTIDE_TERMINAL_DEMO`**. No keybinding, command, or UI affordance launches a terminal. A user running HEAD sees exactly what `0.4.1` gave them. PR-017-E disclosed this honestly at the time ("no real terminal-creation UX"), and it was correct not to absorb that into a rendering slice; the gap is that nothing scheduled it afterwards.

Against the four metrics:

1. **Releasable-surface ratio: 0/45.** Same figure as the `0.3.0` cycle's 0/33, and this time it is not headless work — it is *reachable-by-nobody* work, which the standing rule covers in spirit but names less precisely. **Amend the rule's wording accordingly**: the test is whether a user can reach it, not whether it has a GUI.
2. **Milestone/version alignment: good, and improved.** M9 bears `0.5.x` and M9 is what was worked. The `0.3.0` cycle failed this (M11 worked, M8 bore `0.4.x`); this cycle does not.
3. **Review rounds per slice: 2.3** (16 requests ÷ 7 slices), against RFC-021's 1.6. **PR-017-G alone consumed 6** (requests 154–159). Excluding it: 10 ÷ 6 = **1.67**, on the established baseline. The process is not degrading — one measurement slice on a shared, heavily loaded machine (swap exhaustion, then a dual-GPU EGL failure) absorbed the entire overrun, and produced real findings while doing it.
4. **Next-release contents: not named before the cycle.** Nobody stated what `0.5.0` contains. That is the metric that would have caught items 1 and 3 early, and it is the one still not being run.

**Recommendation: terminal-launch UX before RFC-018.**

`rfcs/future-work.md` §Terminal / PTY Runtime already lists *"Add app/UI commands for launching, selecting, and closing terminals"* — known, unscheduled. Three reasons to schedule it now rather than after RFC-018:

- **`0.5.0` cannot honestly claim terminal support while no user can open a terminal.** Standing Constraint 3 (honesty over completeness) makes that a release-notes problem, not just a product one.
- **RFC-018's evidence inherits the gate.** Spoofing resistance proven against a demo-gated terminal is weaker evidence than against one a user opened, and RFC-018's whole purpose is adversarial proof.
- **Two consecutive M9 RFCs of terminal work with nothing reachable** is the trajectory the standing rule exists to interrupt, and it would be the third such cycle in the project's history.

Small slice, plausibly one PR against RFC-008's existing lifecycle API — `AppState::attach_terminal_session` and `assign_terminal_visible_slot` already exist and are exercised, so this is wiring a command to reviewed code rather than new runtime work.

## Standing Constraints

Every RFC in this queue inherits these. They are not restated in each document.

1. **No product code may depend on a GUI substrate until the RFC-014 decision record is accepted.**
2. **The RFC-009 accepted-sequence boundary is not widened without an explicit reviewed decision and a threat-model amendment.**
3. **Honesty over completeness.** Every release states which audit producers are wired, that command approval does not exist until M11, and that support is Linux-only until M14.
4. **No colour-only status.** `NFR-UX-002` applies to every rendered surface.
5. **Untrusted content stays untrusted.** Terminal output, transcripts, diffs, Git metadata, and file contents are rendered as data, never as trusted chrome.
6. **Release at every milestone.** See the ROADMAP tracking rules.
7. **A published-API break is allowed when the result is better, and is batched.** Owner ruling,
   2026-10-17: breaking `tekstide-core`'s published surface needs no per-instance permission — the
   standard is whether the change is reasonable and leaves the product better, which is the same
   standard everything else here is held to. What remains required is the *shape* of the break:
   batched into the release that carries it (RFC-036's own precedent, *"deletion of published API
   is on the table deliberately, batched into one release"*), named in one changelog entry with old
   and new spellings, never dribbled across releases. Measured 2026-10-17, so the cost is on
   record: crates.io reports **no external reverse dependency** on `tekstide-core` — the only one is
   this workspace's own crate — against 808 total downloads, 766 of them recent, which is this
   project's own CI and installs. That window closes at `1.0.0`, where the promise changes.

## Maintenance

This plan is reviewed like product scope. When a milestone completes, mark its RFCs implemented, re-check the gap analysis against the requirements, and re-confirm the queue order before starting the next one.

## Owner decisions, 2026-08-11

Recorded here because a decision that lives only in conversation is one nobody can act on later.

1. **The RFC-018 background scrim is accepted.** It needed only acceptance — the design, the rationale, and the evidence (`01` vs `05`'s content-dependent reversal) are already in `rfcs/future-work.md` and RFC-018's closeout. A small slice against the existing modal layer; no new RFC.

2. **Readiness-driven terminal I/O is to be scheduled.** `future-work.md` sizes it as its own slice with P1/P2 re-enumeration and re-ablation, plausibly an RFC-009/RFC-017 amendment rather than a patch — so scheduling it means scoping it first, which is the architect's. It is the only open item a user can currently feel: three terminals, ~374 KB/s, `NFR-PERF-004` unmet.

3. **Amendments to closed RFCs stay with the architect as design authority.** Confirmed after RFC-006 Amendment 1 (decided directly) and RFC-012 Amendment 1 (raised and authorised). The distinction that matters is not "closed RFC" but **cost**: additive and invariant-preserving is the architect's; anything with a migration, a retention change, or a breaking API removal comes to the owner. RFC-012 Amendment 1 was correctly escalated on the last of those.

4. **The crates.io page corrections ride the next release.** Both are already correct in the published artifacts; only the rendered pages were unverified, and a release re-renders them.

5. **`0.7.0`: as soon as reasonable, not as soon as possible.** The version is already forced to a minor bump by RFC-012 Amendment 1's breaking removal. What is missing is reachable surface — 20 commits since `0.6.0` touched `crates/tekstide/` zero times, so a release today would be indistinguishable from `0.6.0` for a user. It cuts when items 1 and/or 2 land, or when RFC-020 makes RFC-024 reachable.

## Re-plan, 2026-08-15 — the bottleneck is adapter-spawn, not rendering

Authorised by the owner the same day, on the architect's recommendation, after response
200 found that **neither of RFC-020's surfaces can be reached**.

### What was found

Nothing in production creates the two things RFC-020 renders:

- **`AgentRun`** — `launch_agent_run_with_runtime` (`project/session.rs:376`) and
  `add_agent_run` (`:318`) have zero production callers; every call site is a test.
  `crates/tekstide`'s only references are an i18n dormancy annotation and
  `NavigationAction::OpenCurrentAgentRunDetail`, which returns `None`.
- **`ChangeSet`** — `crates/tekstide` contains zero references to change sets, review
  baselines, or generated-change detection. `add_detected_generated_change_set` has no
  production caller. `NavigationAction::OpenDiffReview` also returns `None`.

Built as scheduled, both surfaces would render nothing, forever — the
zero-reachable-surface failure the standing rule exists to catch, three days after it
gated `0.7.0`.

**This was the architect's error**, and a repeat: the same assumption went unchecked on
RFC-024 (diffability assumed without confirming the inputs existed), was recorded as a
lesson, and recurred one RFC later at larger scale. The convention that would have caught
it now exists in [`../ARCHITECTURE.md`](../ARCHITECTURE.md) §Evidence conventions —
*reachability comes before correctness*.

### The accumulation this exposed

**Four reviewed capabilities are dark behind one missing pathway:**

| Capability | State | Blocked by |
| --- | --- | --- |
| RFC-021 command approval | implemented, headless, closed | adapter-spawn |
| RFC-024 diff content | implemented, shipped `0.7.0`, no surface | adapter-spawn (no `ChangeSet` producer) |
| RFC-011 Amd. 1 transcript reader | implemented, reviewed | adapter-spawn (no `AgentRun`, so no transcript) |
| RFC-020 both surfaces | not built | adapter-spawn |

This is now the project's dominant risk. It is not that any one thing is wrong — every one
of those is correct and reviewed. It is that **the project keeps building models nobody can
see**, and each one added to the pile was individually justified.

The adapter-spawn pathway has been named in `future-work.md` as a standing theme since
2026-08-01. It was never scheduled.

### Decisions

1. **`0.8.0`'s spine becomes readiness-driven terminal I/O.** It is the only available work
   that improves something a user can reach today — terminals launch via `Ctrl+Alt+T`, and
   the latency floor, the ~374 KB/s throughput ceiling and the terminal-count limit are all
   felt. It was already scoped for `0.9.0`, so this moves it forward rather than inventing
   new work. Owns `NFR-PERF-004`. Architect scopes it as an RFC-009/RFC-017 amendment;
   the amendment comes to the owner, since it changes an invariant two slices were built to
   prove.

2. **Adapter-spawn becomes the M11 priority**, ahead of the rest of M11. It is what makes
   the four capabilities above reachable, and every milestone spent elsewhere adds to the
   pile rather than reducing it.

3. **RFC-020 stays open, model-complete, surfaces blocked.** It is not withdrawn and not
   re-scoped: the surfaces are correct work scheduled against inputs that do not exist yet.
   It resumes when adapter-spawn lands.

4. **M10 does not close** on RFC-020's closeout as previously planned, because the
   milestone's second half cannot be delivered. What M10 delivered — RFC-019's editor and
   explorer, RFC-024's diff policy, the transcript reader — is real; what it did not is
   recorded here rather than absorbed silently.

### Re-plan status, 2026-08-15 (end of day)

**Decision 1 is delivered.** RFC-017 Amendment 1 (readiness-driven terminal I/O) was
authored, authorised by the owner, implemented across PR-A1-A through PR-A1-D, and closed
the same day. `0.8.0` now has a spine that a user can feel: the 50 ms tick, the 10 ms sleep
and the terminal-pane truncation path are gone; throughput moved from ~374 KB/s to
~17.4-18 MB/s; `terminal_session_limit` was re-derived from a fresh headless N-pane
measurement rather than carried, 3 → 6.

**`NFR-PERF-004` remains not met**, for the second time and on better evidence: the
structural cause is removed, but "met" needs an *upper* bound on the end-to-end path, and
the previous "not met" only ever needed a *lower* one. See `future-work.md`
§Readiness-driven terminal I/O — including an **open owner question** on whether a
criterion we cannot verify under our own measurement discipline should be restated in terms
we can bound (RFC-015's `input-to-state-change`) or accepted as permanently unverified.

**Corrected 2026-08-17: there was no open owner question, and the paragraph above states
the boundary wrongly.** `NFR-PERF-004` already excludes compositor and GPU present time —
its own text says so, made explicit 2026-08-15 by RFC-017 Amendment 1, and
`ARCHITECTURE.md` §Evidence conventions applies the same rule to every `NFR-PERF-*`
figure. The "upper bound on the end-to-end path" framing describes a superseded reading of
the criterion. What remains is **a measurement**, on a machine that is not swapping, under
the bounded-output load the requirement names — not a decision, and nothing from the
owner. The stale note in `future-work.md` is corrected there too; both are kept rather
than deleted because the correction is the record.

**Decision 2 (adapter-spawn as M11 priority) has gained a hard prerequisite**, found while
this work was underway: `TerminalReader` has no transcript hook, and the path that had one
is no longer on the ingress. Recorded in `future-work.md` as blocking. Do not start
adapter-spawn without re-homing transcript capture.

**Still true**: RFC-020's two surfaces remain blocked, model-complete, waiting on
adapter-spawn. M10 does not close.

### Re-plan status, 2026-08-16

**Decision 2's named prerequisite is discharged.** RFC-011 Amendment 2 closed 2026-08-16:
transcript capture is re-homed onto the readiness-driven reader, with the ordering proven by
direct observation and a per-mode failure policy tested against a genuinely unwritable
transcript.

**Adapter-spawn is still not ready to start, and this is the part worth reading.** The
amendment discharged *one named blocker*. Checking what else it needs — done by the
implementing slice rather than assumed — found at least two more, neither touched by this
work:

- nothing launches an AI CLI as an adapter;
- ~~`TerminalEnvironmentPolicy::ExplicitAllowlist` is rejected by the Linux runtime.~~
  **Corrected 2026-08-16: adapter-spawn does not need it.** Delivering the capability token
  is `command.env(APPROVAL_TOKEN_ENV_VAR, token)` — *setting* a value Tekstide generated.
  `ExplicitAllowlist(Vec<String>)` is a list of **names with no values**, which can only mean
  *inheriting* variables from Tekstide's own environment. The type is decisive: a generated
  token's value cannot be expressed as a name in a `Vec<String>`, so that variant is
  structurally incapable of delivering it. The runtime already does `.env_clear()` plus five
  fixed `.env(...)` calls (`launch.rs:482-487`); the token is a sixth, inheriting nothing.

  **The two questions separate, and only one belongs to adapter-spawn:**

  - *May the runtime set one additional variable to a value Tekstide itself generated?* —
    what adapter-spawn needs. A real question (a token in a child's environment is readable
    by that child and anything it spawns, which constrains scoping and lifetime), but not a
    tradeoff against usefulness, and it touches no inheritance.
  - *May a child inherit named variables from Tekstide's environment?* — the genuine
    security-versus-usefulness question, sharpened by RFC-004's redaction policy having no
    implemented pattern set. **Adapter-spawn does not force it**, and it can stay rejected
    until something actually wants inherited environment.

  Recorded because this entry previously asserted the boundary change was required, which
  would have put a decision to the owner that the design does not need — and would have
  invited weakening an allowlist boundary for a reason that turns out not to apply.

So adapter-spawn needs **scoping** before implementation — architect work, and the next
thing on the critical path. Until it lands, RFC-021's command approval, RFC-024's diff
content, RFC-011 Amendment 1's transcript reader, and RFC-020's two surfaces all remain
correct, reviewed and unreachable.

**The distinction this records**: "my prerequisite is discharged" and "the thing it blocked
is ready" are different claims. Conflating them is exactly how RFC-020's surfaces came to be
scheduled as `0.8.0`'s spine.

**Next release is `0.9.0`, not `0.8.1`** — `TranscriptWriterConfig` gained a public `mode`
field, a breaking change to `tekstide-core`. Field additions are how this gets missed, since
the reflex is to look for removals.

### RFC-022 closed, 2026-08-17 — what M11 now has, and what it does not

RFC-022 is implemented and closed. The adapter-spawn pathway, token delivery, the approval
dialog, the arrival model and the `ApprovalHistory` surface are all built and proven end to
end against production code.

**It does not make command approval reachable by a real user**, and the RFC says so in its own
Status. No shipping AI CLI speaks RFC-021's protocol, so `Managed` can only ever be exercised
by the reference adapter — a test artifact. The pathway is proven; the ecosystem does not
exist. Anyone reading "command approval shipped" into this is reading more than the record
says.

**What it unblocks — corrected 2026-08-17, hours after being written wrong.** The sentence
here originally read that RFC-020's two surfaces become reachable because "a real `AgentRun`
can now be created." **Both halves are false, and checking took one grep:**

- **`add_detected_generated_change_set` still has zero production callers.** Nothing runs
  change detection, so no `ChangeSet` can exist and RFC-020's change-review surface is
  **still blocked**, exactly as response 200 found it. **Superseded 2026-08-18 by the
  `change-detection-wiring` handoff** (Slices A–D, `9d55cb8`/`8f0abff`): it has a real
  production caller now. A real agent run captures a filesystem baseline before its process
  spawns, and on that run's real terminal exit a real `ChangeSet` is created, strongly
  associated with the run, listing the files it actually changed — proven end to end from a
  real key press. **RFC-020's surfaces still render nothing**: this produces their input, so
  the change-review surface is **buildable, not reachable**, and that distinction is the
  whole point rather than a hedge. Disclosed limitations travel with it — exit is the only
  completion trigger, so a long interactive session reports nothing until it ends; the
  baseline is in-memory, so it does not survive the application; and `.git/`, `target/` and
  `node_modules/` are excluded from detection by design.
- **No `AgentRun` can be launched by a real user either.** `Ctrl+Alt+A` refuses with
  `WorkspaceDiscoveryBlocked` for every project, because the Claude Code profile honestly
  declares `MayDiscoverWorkspaceFiles` and every project is permanently `Restricted` —
  `grant_project_trust` still has **zero production callers** (PR-022-D's finding,
  re-verified). **Superseded 2026-08-17 by RFC-032**, authored in direct response to this
  bullet: trust is now grantable through `Ctrl+Alt+U` → `TrustSettings` → the confirmation
  dialog, so this gate is passable and an agent run using such a profile launches for real
  in a trusted project. The bullet is kept rather than deleted because the correction
  history above is the point. *(Its original reason — that the other half, no `ChangeSet`,
  still stood — was itself superseded on 2026-08-18; see the bullet above. Both halves of
  the paragraph this note corrects are now false, each fixed by the RFC or handoff its own
  correction prompted, which is the delivery plan working as intended rather than a third
  error.)*
  **Noted at RFC-032's own Final Acceptance**: this paragraph sat false for the length of
  RFC-032's implementation, inside the very passage complaining that reachability claims
  get written without checking. The closeout that fixed the underlying gap updated the RFC,
  `rfcs/README.md`, the handoff pack and `future-work.md` — and not this file. **Updating
  `delivery-plan.md` belongs in the closeout gate**, alongside those four.

**So RFC-022 discharged a prerequisite without making anything user-reachable.** What it
genuinely unblocked is narrower and worth stating exactly: the *machinery* for an `AgentRun`
exists and is proven, so RFC-020's report surface has a code path that can produce inputs —
once something can grant trust.

This is the fourth time in this project that a claim about what is reachable was written
without checking it against the code, and the third by this document's own author. The check
is always cheap; the habit of writing the optimistic reading first is the defect.

**Still open, and recorded rather than carried silently:**

- **The active-project-change promotion trigger**, blocked on project-switching existing
  anywhere in the GUI — `switch_active_project` still has no production caller.
- **The reachability audit** (`future-work.md`): seven instances of a correct, reviewed
  capability in `tekstide-core` with no route from `crates/tekstide`. RFC-022 alone found
  four, and building the first reader of one of them surfaced **two real shipped defects**.
  That is the strongest evidence yet that the audit is worth scheduling rather than
  discovering the eighth the same way. **Run 2026-08-17** (`handoffs/reachability-audit.md`):
  **104 of 132 candidates dormant**, of which 30 are compiler-plausible true orphans — a
  floor, not a count, since the remaining 74 call chains were not traced to their roots. Its
  two priority items are discharged (terminal `resize`; trust granting, as RFC-032). The rest
  stands open in `future-work.md`.
- **RFC-021's protocol has no client surface**, and a rejected adapter cannot tell why. Both
  become real the moment anyone writes a genuine adapter, which is what RFC-022 was building
  toward.
