# Roadmap

What Tekstide is building towards, milestone by milestone. **The current state comes first; the
history is at the end.** The ordered schedule lives in
[`rfcs/delivery-plan.md`](rfcs/delivery-plan.md#release-schedule), and a schedule change belongs
there. Its rule: **a thing the product says that is not true is fixed before a thing the product
does not yet do.**

## Where we are, 2026-12-21

- **The latest release is `0.44.0`, *Asking Before Quitting*** (2026-12-21).
  - It carries **two security fixes** for released versions. It also asks before quitting or closing
    loses anything, and corrects what the product said untruly.
  - The [changelog](CHANGELOG.md)'s `0.44.0` section lists it all.
- **Next:** the terminal's cursor, which no screen draws today, then the first slice of themes
  (RFC-083).
- **Milestones M4 to M13 are complete.** **M14, Release Readiness, is the current one.**
- **1.0 is not near.** Windows support and the final security review are each large, and neither
  has started.
- **Command approval** is reachable from configuration since `0.36.0` (RFC-060).
  - **No AI CLI speaks its protocol yet.** The adapter for a real one was withdrawn by the owner
    (RFC-069 D1).
  - [*What works today*](docs/src/users/what-works-today.md) says what that means for a user.

## What comes next

### M14, item by item

| Item | State |
| --- | --- |
| macOS support | Shipped in `0.38.0` (RFC-028), tested on CI runners. No Apple hardware is available to this project. |
| **Windows support** | **Not started.** No RFC is written. |
| Documentation | The book exists. Its first full audit was done for `0.44.0` (review 753). |
| CI and release automation | In place (RFC-029, `0.37.0`). |
| **The final security review** | **A scope note only** (`rfcs/handoffs/security-review-m14.md`). The review itself has not started. |
| NFR verification, and end-to-end scenario QA | Not yet assessed as a whole. |
| Real AI CLI dogfooding | RFC-069 is satisfied, apart from its D1, which the owner withdrew. |

### Accepted, and planned before 1.0

- **Extensions, with mimlys the first** (RFC-082). Data extensions such as themes, and integrations
  that are separate programs behind a versioned interface. No third-party code runs in
  Tekstide's process.
- **Themes and a theme switcher** (RFC-083). Everything drawn takes its color from the theme,
  including the terminal. Three built-in themes, and a picker.

### M14: Release Readiness, its scope

Purpose:

- Ship a coherent public product, not a collection of milestones.

Scope:

- Windows and macOS support: PTY, file watching, process groups, config paths, clipboard.
- `docs/src` mdBook documentation organized by persona (new users, intermediate, maintainers).
- CI: gates, cross-platform build matrix, release automation.
- Full NFR verification against all performance and resource budgets.
- End-to-end scenario QA across Project Board → terminal → AgentRun → transcript → review → audit.
- Final security review and threat-model update.
- Real AI CLI dogfooding for supported profile flows.

Review gates:

- Cross-platform evidence per platform, not inferred.
- Documentation review against implemented behavior.
- Security and privacy review across every surface.
- Release process review.

## 1.0.0 Minimum Expectations

- Desktop GUI workbench with Project Board, Content Mode, and Terminal / Agent Immersion Mode.
- Project-scoped terminal runtime with a safe rendered terminal surface.
- AgentRun launch, transcript capture, and generated-change review.
- Command approval for adapter-supported workflows.
- Durable audit with producers for every security decision the UI can make.
- Configuration, Git status, notifications, file watching, and multi-document editing.
- Cross-platform support with per-platform evidence.
- Documentation and package metadata aligned with implemented behavior.

## Tracking Rules

- Every milestone starts with an RFC or explicit RFC amendment.
- RFC traceability continues from RFC-014; see [`rfcs/delivery-plan.md`](rfcs/delivery-plan.md) for the ordered RFC queue, scope, and dependencies.
- Every implementation slice gets a review request before closeout.
- Deferred safety/security claims must remain visible in README, changelog, roadmap, or RFCs.
- No milestone is considered complete until tests, manual evidence where needed, and release notes are updated.
- **Release at every milestone.** Three milestones accumulated unreleased before `0.3.0`; the decomposition above exists partly to prevent that recurring.
- The roadmap can change, but changes should be reviewed like product-scope changes.

## History

### Completed milestones

| Milestone | Releases | What it delivered |
| --- | --- | --- |
| M4 | `0.2.0` (2026-07-17) | Runtime feasibility, and the project-scoped terminal and PTY foundation |
| M5, M6, M7 | `0.3.0` (2026-07-28) | AgentRun launch and active-file safety; transcripts and generated-change review models; durable audit. The headless core. |
| M8 | `0.4.0`, `0.4.1` (2026-08-01) | GUI foundation: the substrate decision, the application shell, focus, i18n, the Project Board, mode switching |
| M9 | `0.5.0` (2026-08-08), `0.5.1` (2026-08-10) | The terminal surface, immersion mode, rendered paste protection, trusted-UI evidence |
| M10 | `0.6.0` (2026-08-11) to `0.14.0` (2026-08-26) | The editor and the file explorer (RFC-019); Change Review and the AgentRun report (RFC-020) |
| M11 | `0.10.0` (2026-08-17) to `0.12.0` (2026-08-22); `0.36.0` | Command approval and its dialog (RFC-021, RFC-022), trust granting (RFC-032), every audit family with a producer (RFC-031). Approval became reachable from configuration in `0.36.0` (RFC-060). |
| M12 | `0.13.0` to `0.25.0` (2026-09-24) | Configuration, Git integration, notifications; keybindings, theme, fonts and scrollback as user settings (RFC-054) |
| M13 | `0.29.0` (2026-10-07) to `0.34.0` (2026-10-11) | The file watcher, the multi-document model, crash recovery, a refused close that terminates nothing, a project held by one process |

**Each milestone's detail is in its RFCs** (`rfcs/done/`) and in the changelog entries of its
releases. Until 2026-12-19 this page also carried each milestone's purpose, scope and review gates,
and those are in its history (`git log -p -- ROADMAP.md`).

### Why M8 was split

The previous roadmap carried a single `M8: Desktop GUI Runtime + Terminal Surface` milestone covering substrate selection, terminal rendering, Project Board, editor, explorer, every security dialog, audit producer wiring, accessibility, i18n, and performance verification.

A requirements gap analysis on 2026-07-28 found that is four-to-six milestones of work presented as one. M8-M13 above is that same scope, decomposed so each milestone can release, be reviewed, and fail visibly — rather than accumulating unreleased work, which is the failure mode that produced three unreleased milestones before `0.3.0`.

### Corrections to this page

- **2026-12-19, at the `0.44.0` cut.**
  - The page said command approval was a known 1.0 blocker that *"no user can reach … today"*.
    That stopped being true in `0.36.0`.
  - M10's section said RFC-020 was *"not yet started"*. It shipped by `0.14.0`.
  - M10 and M11 still carried their first version guesses, `0.6.x` and `0.7.x`.
  - The page is now ordered: current state first, history last.
- **2026-09-23.** The version column carried its original `0.8.x`/`0.9.x`/`1.0.0` guesses long after
  the releases went past them, which made the schedule read as further behind than it was. It then
  recorded what shipped.
- **2026-08-01.** Visible focus indicators were correctly recorded as unmet in `0.4.0`, when the
  shell had one focus zone. They were met in `0.4.1` (PR-015-E).
- **2026-07-30.** M8 said user-configurable typography, which needed the configuration system
  (RFC-023, M12). M8 delivered the seam only. Also, the mode-switch measurement (`NFR-PERF-002`)
  moved to `0.4.1`: in `0.4.0` there was nothing to switch to.
