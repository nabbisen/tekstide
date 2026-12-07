# Tekstide Future Work Themes

This file tracks deferred themes after the `0.1.0` foundation release scope. It is not a substitute for detailed RFCs or issues; it is the durable index that prevents deferred work from disappearing.

## Post-0.1.0 Product Themes

### Terminal / PTY Runtime

Status: implemented by RFC-007/RFC-008/RFC-009/RFC-017/RFC-017 Amendment 1/RFC-018 with documented limitations; remaining items below are launch/close UX polish, not product UI or GUI evidence gaps.

- Linux project-owned PTY shell lifecycle foundation is implemented by RFC-008 with documented limitations.
- Background terminal sessions, mode-switch preservation, visible-slot policy, and project-close assessment are implemented at the core/project layer.
- Terminal output containment, conservative ANSI/VT/OSC policy, paste input policy, and model-level trusted UI/spoofing boundaries are implemented by RFC-009 with documented limitations.
- Add app/UI commands for launching, selecting, and closing terminals.
- Add app-wide close aggregation for running terminals.
- Add terminate/keep confirmation actions and visible terminal consequence text.
- Real clipboard paste is wired to app/UI paste events with a rendered confirmation
  dialog, implemented by RFC-018 with documented limitations (`0.5.1`).
- Safe GUI terminal rendering and trusted-UI evidence are implemented by RFC-017/RFC-018
  with documented limitations (`0.5.0`/`0.5.1`) — the dialog is distinguishable from
  terminal-output imitation by keystroke suppression under a live positive control, not
  by whether it visibly occupies chrome, which is content-dependent and disclosed rather
  than relied on.
- **A background scrim behind the paste-confirmation dialog — recommended, decided, and
  implemented 2026-08-12 as RFC-018 PR-018-G.** RFC-018 PR-018-E found the dialog's
  original "occludes chrome" evidence angle was content-dependent (an attacker who keeps a
  paste short can keep the dialog entirely inside the terminal's own pane, response 175),
  and named a background dimming/scrim as the fix for that specific weakness: unlike the
  spatial tell, a scrim is **content-independent** — it does not depend on what the
  attacker pastes. RFC-018's own task breakdown said explicitly, twice (PR-018-E's entry
  and PR-018-F's own scope), that **PR-018-F should decide whether to recommend it**.
  **It never did** — `qa-evidence.md`'s PR-018-F section covers every other carried-forward
  item (both audit-observability gaps, the spatial-property limitation, the RFC-022 note)
  but contains no mention of dimming or a scrim at all, found by grep while following this
  handoff after `0.6.0` shipped. Not implemented in RFC-018 (deliberately — response 173
  explicitly told PR-018-E not to add background-dimming or any other visual change while
  it was still gathering evidence, so evidence work would not also change what it
  evidenced) and not decided at closeout either, so the recommendation sat unactioned from
  2026-08-10 until this handoff packaged it into one concrete ask, accepted by the owner
  2026-08-11 (`pr-018-g-background-scrim.md`).

  **Outcome**: yes, built. A full-window dimming layer (`crate::theme::Theme::scrim`,
  `shell.rs`'s `modal_scrim_style`) reusing the existing modal layer every `ModalContent`
  variant already shares — one `.style(...)` call added to the container `opaque` already
  wrapped, not a second widget or a second input-capturing surface.
  `SubscriptionMode::for_modal` plus the `is_none()` guard remain the one mechanism that
  protects the user; the scrim is additive cosmetics, verified not to consume input (no
  `mouse_area`/`on_press` added anywhere) and live-verified not to dismiss the dialog on
  click. Content-independence demonstrated at both ends of the range that broke the
  original spatial claim: a short 2-line paste and a longer 3-line paste both show chrome
  outside the dialog dimmed, regardless of how the dialog's own size changes with pasted
  content. PR-018-E's suppression positive control re-run and still passing. Full evidence,
  screenshots, and an ablation naming the exact test that catches its own removal:
  `qa-evidence.md`'s PR-018-G section. **Still not claimed**: that the scrim makes the
  dialog unspoofable (it raises the cost of a convincing imitation; it does not eliminate
  one) or that the original spatial property is now sound (it was replaced, not repaired —
  RFC-018's own disclosed limitation stands unchanged).
- Add macOS/Windows terminal runtime evidence before claiming cross-platform terminal support.

#### Readiness-driven terminal I/O ("Option B") — RFC-017 Amendment 1, closed 2026-08-15

Recorded 2026-08-04 at RFC-017's closeout; **superseded 2026-08-15 by RFC-017 Amendment 1's own closeout** (`rfcs/handoffs/017-amendment-1-readiness-driven-terminal-io/qa-evidence.md`). The tick, the 10ms sleep, and the truncation-on-the-terminal-pane-path this section originally described are all gone. What follows is what that amendment actually found and what's still open, replacing the analysis below rather than sitting alongside it.

**`NFR-PERF-004` (terminal input latency p95 ≤ 16 ms): structural cause removed, criterion not yet measured.** Not "met" — but **not undischargeable either, and this entry said otherwise for two days.**

**Corrected 2026-08-17.** This paragraph used to say that "met" requires an upper bound on the true end-to-end path "which includes compositor/GPU present cost," and therefore that the criterion "cannot be discharged under the current measurement discipline," leaving the owner an open choice between restating it and accepting it as permanently unverified. **There was never such a choice.** `NFR-PERF-004`'s own text excludes present time — *"Compositor and GPU present time are excluded, consistent with NFR-PERF-002 and NFR-PERF-003"* — made explicit on 2026-08-15 by RFC-017 Amendment 1, and `ARCHITECTURE.md` §Evidence conventions states the same rule project-wide, naming this exact failure: *"`NFR-PERF-004` was measured to pixels and declared unverifiable."* The requirement was corrected; this note was not, and it kept asserting the superseded reading. Found 2026-08-17 while answering an owner question that this stale note had itself prompted — the note created the dilemma it then asked the owner to resolve.

**So what actually remains is a measurement, not a decision.** The criterion is bounded at application state change, which is in-process and measurable without `iced::window::frames()`. Three live GUI attempts were confounded by shared-machine swap pressure and capped at three by review instruction; none were reported as clean numbers. Discharging this needs one run on a machine that is not swapping, under the bounded-output load condition the requirement names — not a new criterion, not new instrumentation, and nothing from the owner.

*(Kept from the earlier note because it is still true and still the reason `frames()` is not the answer: it **forces continuous redraw once subscribed** (RFC-015 §R1), so it replaces redraw-on-demand with redraw-always and changes the mechanism under measurement. If a future need for genuine presentation timing does arise — it does not arise for this criterion — Wayland's presentation-time protocol reports real present timestamps without forcing redraw, at the cost of going below `iced` and being platform-specific. Recorded so "unverifiable" is never written back in as a property of the world rather than of our tooling.)*

A headless, GUI-free benchmark proves the specific old cause is gone (sub-microsecond typical wake-to-`poll()` cost, ~500,000 real wakes/sec sustained, zero backlog). Three live GUI attempts across the amendment's own PR-A1-D were all confounded by the same shared-machine swap pressure PR-017-G's responses 155/156 first diagnosed, and were disclosed rather than reported as clean numbers, capped at three attempts per explicit review instruction.

**Terminal output throughput**: was capped at ~374 KB/s by the sleep; now ~17.4-18 MB/s, matching the flood test script's own standalone production rate — roughly a 47x improvement, and no longer an architectural ceiling independent of what's actually being written.

**`terminal_session_limit`**: raised from `Some(3)` to `Some(6)`, from a real headless N-pane measurement (not carried forward by assumption) — see `ProjectResourceLimits::default`'s own doc comment (`crates/tekstide-core/src/project/metadata.rs`) for the full per-N figures.

**Three new findings from PR-A1-D, none fixed there, all still open:**

1. **`FLOOD_SCRIPT`'s own character changed without anyone choosing it.** Under the old tick it could never exceed one drain per 50ms, so its intensity was irrelevant; it now drives ~250,000-500,000 wakes/sec headlessly — a **saturating** producer, not "bounded background output" as `NFR-PERF-004`'s own text names the test condition. The criterion has never actually been evaluated against a realistic *bounded* background load, on either architecture. Worth deciding, not urgent: whether to add a genuinely rate-limited producer for a future measurement slice, or accept the saturating script as the intentional worst case.

2. **Per-event instrumentation designed under the old tick-throttled assumption can become the bottleneck it's trying to measure**, now that wake rates are two to three orders of magnitude higher. Found directly: PR-A1-D's own `check_echo_visible` called a real `O(grid)` cost (`TerminalPane::rendered_text`) unconditionally on every wake, which was itself enough to starve a headless benchmark down to 2 of 200 samples completing in 25s at ~500,000 wakes/sec. Fixed there (a wall-clock-throttled, gated check), but this project's other per-event instruments were built against the same now-invalid assumption and have not been individually audited for the same risk.

3. **A real, reproducible property of this environment's PTY canonical-mode echo**: sending the same character repeatedly with no `Enter`, past roughly 20 accumulated characters on one unterminated line, the terminal occasionally re-echoes the *entire current line* in one wake (traced directly: a grid occurrence count jumped from 20 to 41 in a single step). Defeats any echo-detection approach based on counting occurrences of a repeated character; does not defeat one based on a fresh, distinctive marker's substring presence (PR-A1-D's fix). Not investigated further (line length? a tty/line-discipline redraw timer? shell-specific?) — the fix sidesteps needing to know, but the underlying mechanism itself is unexplained and could matter for anything else that relies on repeated-character PTY echo for detection.

### AgentRun And AI CLI Execution

Status: partially implemented by RFC-010; GUI launch/review surfaces and command approval remain.

- Executable AI CLI profile launch, AgentRun attachment, lifecycle tracking, active-file safety, and compatibility labels are implemented by RFC-010 with documented limitations.
- Add command approval only where an adapter can actually support it.

### Transcript And Review Workflow

Status: transcript retention is implemented by RFC-011; generated-change review foundations are implemented by RFC-012 with documented limitations.

- Bounded transcript/output capture, retention metadata, opt-out, explicit purge scopes, and metadata-only local-data summaries are implemented by RFC-011 with documented limitations.
- **A launch's retention limits are not retained past the launch, so "a running transcript is bounded by the configured retention" cannot be tested end to end.** Found at RFC-045 PR-045-B (2026-09-12) and reserved by the reviewer at response 377. `AgentRunLaunchPlan` carries `TranscriptRetentionLimits` into the launch and is then consumed; `AgentRun` does not hold them, and the `Transcript` attached afterwards records a fixed `retention_policy` **name** (`"local-bounded-agent-run"`), not the limits. RFC-045 D9's own test therefore reads the plan production builds — real, and one step short of a running transcript. Whoever widens this owns an RFC-011 data-model change (retain the limits on `AgentRun`, or make `Transcript::retention_policy` carry them), not a rider on another RFC's slice. It matters because the claim is one a user will eventually read in a changelog.
- Link generated diffs/artifacts to AgentRuns when detectable; RFC-012 implements conservative metadata-only association foundations.
- Add Git-backed detection only after its safety evidence is reviewed.
- Add rendered review surfaces for transcript and generated changes in the GUI milestone.

### Transcript privacy claim — corrected and shipped in `0.11.1` (was URGENT)

**Resolved 2026-08-18.** The owner confirmed capture is intended; `README.md`, both crate
READMEs and the changelog were corrected, and **`0.11.1` was published specifically to carry
the correction to the crates.io page**, since that page serves the published version's README
and a repository-only fix reaches nobody. `transcript-capture-evidence.md` added the test whose
absence let it ship (request 260). The record below is kept because the reasoning error is the
point.

**What it was: a false privacy claim in two published releases (`0.10.0`, `0.11.0`).**

`README.md` says:

> RFC-011's transcript retention is implemented and tested, but **is not wired into the
> desktop application yet** — running `tekstide` does not retain any transcripts … nothing
> in the desktop crate configures a transcript **writer**, so no transcript is ever written.

**The premise is true and the conclusion does not follow.** The desktop crate does not
configure a writer; `tekstide-core` configures one on its behalf. Four links, each read:

1. `crates/tekstide/src/shell.rs:1878` — `request.with_local_bounded_transcript(state_root)`,
   reached whenever `open_real_agent_run_state_root()` returns `Some`, which it does in
   normal operation (it creates the directory and returns it).
2. `crates/tekstide-core/src/agent/launch.rs:380` — `prepare_transcript_capture` calls
   `set_transcript_writer_config(Some(TranscriptWriterConfig::new(storage_path, …)))`.
3. `crates/tekstide-core/src/runtime/terminal/types.rs:85` — the spec carries it.
4. `crates/tekstide-core/src/runtime/terminal/launch.rs:47` — `BoundedTranscriptWriter::create(config)`,
   unconditional given `Some`, and a failure here **refuses the launch** rather than
   proceeding without capture.

So **pressing `Ctrl+Alt+A` on a trusted project writes that AI session's transcript to disk**
under `$XDG_STATE_HOME/tekstide/`, while the README tells the user it does not. The claim
became false in `0.10.0`, when agent-run launch first became reachable — not in `0.11.0`.

**Why it survived review**: I verified it by grepping `crates/tekstide/src` only, found
nothing, and wrote the conclusion into the release commit as "checked rather than assumed."
It was checked in one crate and asserted about two. Same shape as every reachability error
this project has recorded, committed by the person who wrote the convention.

**No test covers it.** `shell/tests.rs` has no assertion about transcripts on the real launch
path, which is why the suite could not contradict the claim.

**Owner decision required — this is behaviour vs documentation, not a typo:**

- **If capture is intended** (RFC-011's whole design says it is — retention limits, per-run
  opt-out and purge all exist for this), then the code is right and **the README, the
  `0.11.0` changelog entry, and the Local Data section are wrong** and must be corrected,
  with the correction called out in the next release rather than quietly edited.
- **If capture is not intended to be on by default**, that is a code change: the GUI should
  not request `with_local_bounded_transcript` unconditionally, and there is no opt-out
  surface today.

Either way the fix must land with **a test that asserts what actually happens on the real
launch path**, since the absence of one is what let a false claim ship twice.

### `approval_state_root` has an escape hatch the GUI never uses

Found 2026-08-18 by the dev team's ablation in `transcript-capture-evidence` (request 260),
and worth separating from that slice because it is not that slice's defect.

RFC-022 PR-022-C response 216 already found and fixed the real coupling: an approval channel's
socket path must not depend on transcript capture, or RFC-011's per-run transcript opt-out
would silently make a `Managed` launch impossible. The fix was a separate
`AgentRunLaunchRequest::approval_state_root`, with `None` falling back to
`transcript_state_root` **purely as a convenience for the common case**, documented at
`agent/launch.rs:33-49` as explicitly not reintroducing the coupling because a caller can
always set it independently.

**The GUI never sets it.** `grep approval_state_root crates/tekstide/src` returns nothing
outside tests, so production uses the fallback — which means, for a `Managed` profile,
approval-channel binding does depend on transcript capture being configured. The dev team hit
this as `AdapterApproval(StateRootMissing)` when their ablation removed
`with_local_bounded_transcript`.

**Latent, not live**, and the reason matters: `claude_code_linux_default` is `Supervised`, so
no `Managed` profile is reachable in production at all. The coupling can only bite if two
things both change — a `Managed` profile becomes reachable, *and* RFC-011's designed per-run
transcript opt-out gets a GUI route. Both are on the roadmap.

**The shape is one this project keeps finding**: a correct model with an escape hatch, and a
production caller that does not use it. The model is right; the call site inherits the
convenience default. When either of the two conditions above is scheduled, set
`approval_state_root` explicitly at the GUI call site rather than rediscovering response 216's
reasoning from the failure.

### Durable Audit Storage

Status: implemented by RFC-013 with documented limitations; three of twelve v1 event families have a wired producer.

- Durable local SQLite store, schema identity, migration harness, corruption diagnostics, restart-safe recovery, and explicit project/global purge are implemented by RFC-013 with documented limitations.
- Wired producers: trust decisions, managed AgentRun lifecycle, and blocked root/symlink access.
- Remaining work — producers represented in the v1 schema but not yet wired: command approval, terminal paste blocks, restricted-feature blocks, safe-close/destructive decisions, sensitive configuration changes, transcript purge, project added, and plain-terminal lifecycle observation.
- Command approval, safe-close, and configuration-change producers require rendered dialogs and move to M11, not M8 — `0.4.0` delivered the application shell and Project Board only, with no dialog surface yet. Paste blocks and project-added producers are feasible headlessly and remain available for wiring before then.
- Keep audit records local and avoid storing unnecessary file contents or private output.

### Desktop GUI Runtime

Status: substrate decided, application shell, and mode switching implemented by RFC-014/RFC-015 (`0.4.0`/`0.4.1`, RFC-015 now closed); remaining product surfaces deferred.

**snora evaluated against the full repository and declined as a dependency, 2026-08-17 — the ideas taken, and the evaluation found a real defect of ours.** The owner asked whether adopting `snora` (`github.com/nabbisen/snora`, an iced-based framework by the same author) would improve typography and readability.

**First pass was wrong on the central fact and is corrected here.** It judged snora from the 0.33.1 release notes alone and called adoption "a framework dependency for six constants." The actual crate layering is nothing like that: `snora-design` (~1,093 LOC) has **zero dependencies — not even iced**, enforced by the project's own CI gate, and `snora-style` depends on only `iced` + `snora-design`. Adopting typography would never have meant adopting the framework. That correction matters more than the conclusion it did not change.

**What `snora-design` actually contains** is well beyond typography: renderer-independent colour, spacing, radius, focus and variant vocabulary; a six-role text scale with line-heights; **four presets — light, dark, high-contrast light, high-contrast dark**; and an 81-LOC pure-Rust `contrast` module (`relative_luminance`, `contrast_ratio`, `composite_over`) with the palettes WCAG-tested automatically.

**So the real gap it exposes is accessibility, not typography — and it found one in this product.** Measured 2026-08-17 against `Theme::default`'s compiled palette:

| ratio | pair |
| --- | --- |
| 14.62:1 | `foreground` on `background` |
| 13.21:1 | `foreground` on `surface_elevated` |
| 6.38:1 | `accent` on `background` |
| **2.63:1** | **`border_default` on `background`** |
| **2.37:1** | **`border_default` on `surface_elevated`** |

Text contrast is excellent — comfortably past AAA. **`border_default` fails WCAG 2.1 SC 1.4.11 (Non-text Contrast, AA), which requires 3:1 for UI component boundaries.** Focus indication is unaffected (`border_focused` is the accent at 6.38:1, and `NFR-UX-002` already pairs it with a non-colour channel), so this is the *unfocused* pane boundary being hard to see for a low-vision user, not a focus defect. **`theme/tests.rs` could never have caught it**: it asserts channels are "in range" and that heading is the largest font — type checks wearing the costume of quality checks. **Scheduled 2026-08-17** as `handoffs/theme-contrast-verification.md` — the gate first (landing red), then the fix; typography deliberately left out of it, per the owner. **Discharged 2026-08-18.** `theme/contrast.rs`'s three pure functions (validated against known anchors — 21:1 black-on-white, 1:1 identical colours, symmetry — before any claim about the real palette), a real-threshold test observed failing on `border_default` at the exact measured ratios above before the fix landed, then `border_default` raised to `0.45` (3.85:1 on `background`, 3.48:1 on `surface_elevated` — real headroom over the ~3:1 minimum). Does not establish the application is accessible; there is still no screen-reader support, and no light/high-contrast presets.

**Recommendation: still decline the dependency, on better grounds than the first pass gave.**

- **The value on offer is data plus one small pure function**, not code we cannot write — the whole contrast module is 81 LOC and three functions, and the presets are colour values.
- **Release churn is disqualifying for now**: `0.28.1` through `0.33.1` — six minor releases — all landed on 2026-08-15, and under pre-1.0 SemVer (which snora's own versioning policy states) removing a public item is a *minor*, while cargo treats `0.33` and `0.34` as incompatible. Tekstide would inherit that cadence into its own release process.
- **`crate::theme::Theme` is a designated seam, not an accident.** Its own doc names RFC-023 as the configuration source that will supply these values, and its roles carry project-specific reasoning — `scrim`'s translucency is RFC-018 PR-018-G evidence about spoofing, not a generic token. Substituting `snora_design::Tokens` would either reopen shipped RFC-015 work or wrap it in a second vocabulary.
- **`snora-widgets` is firmly out**: header/sidebar/footer/menu/tab overlap surfaces this project already built with untrusted-text escaping, focus routing and i18n wired through them. Re-basing those is re-doing reviewed security work for appearance.
- Checked because it could have reversed the answer: **snora does not help the screen-reader gap.** Its own `semantic-accessibility.md` states "no accessibility tree, no AccessKit," and its checklist puts full screen-reader semantics out of scope "beyond what iced exposes" — our position and our gap exactly.

**What to schedule instead — one small accessibility-and-readability slice, in-house:**

1. **A contrast test over `Theme`**, modelled on snora's (relative luminance → ratio, plus `composite_over` so the translucent `scrim` can be checked against what is behind it). Assert real thresholds — 4.5:1 text, 3:1 non-text — not channel ranges.
2. **Fix `border_default`** to clear 3:1 on both `background` and `surface_elevated`. The test above must fail before the fix and pass after.
3. **Line-height on wrapping chrome prose.** Every `line_height` call we have today is in the terminal grid (`surface/terminal/font_metrics.rs`, deliberately `LineHeight::Relative(1.0)` so cells align) or layout arithmetic derived from it; **no chrome or dialog text sets it at all**, so all wrapping prose renders at iced's default. The workspace-trust dialog is the strongest case — the longest prose we ship, on a surface a user must read to make a security decision.
4. Optionally a `title` role and a stated minimum text size.

**Hard constraint on any of this: the terminal grid must stay at `LineHeight::Relative(1.0)`**, and that should become a tested invariant *before* anything else moves — `font_metrics::rows_for_height` derives terminal geometry from it, and `0.10.0` has only just fixed terminal sizing.

**On snora's accessibility APIs specifically** (asked 2026-08-17; the earlier "does not help our accessibility gap" was true only about screen readers and too broad as written). Three APIs, three different answers:

- **`snora_design::contrast` — genuinely useful, and it already proved itself**: the math in it is what found the `border_default` defect above. 81 LOC, three functions. The piece worth copying deliberately is **`composite_over`**: a translucent colour must be composited over its backdrop *before* its ratio is computed, which is exactly the case our `scrim` (alpha `0.55`) presents and the case a naive contrast test silently gets wrong.
- **`FocusTokens` — no, and snora documents why itself.** iced 0.14's `button::Status` has no `Focused` variant and `container` has no interaction status at all, so snora records its own focus ring as `BLOCKED (iced 0.14)`. **Tekstide is ahead of it here**, because it never delegated focus to iced: it owns `FocusZone`, and `zone_style` draws from its own `focused` boolean using **two channels — colour *and* border width (2.0 vs 1.0)** — which is what satisfies `NFR-UX-002`'s non-colour-only rule. Adopting `FocusTokens` would mean importing an API its own author marks inert. The same holds for **modal focus trapping**, which snora defers ("out of v0.20 scope") and RFC-018 already built here as security machinery with a positive control.
- **`Edge::Start` / `Edge::End` / `LayoutDirection` (their "ABDD" discipline) — the one genuinely novel API, and latent rather than live for us.** It replaces hardcoded Left/Right so layout mirrors correctly under RTL. Tekstide has **no layout-direction concept at all**, and ships `en` + `pl`, both LTR — "ships" is
imprecise for `pl` outside `cargo install`; see the locale-loading entry below. Note this is a *different axis* from the bidi work already done here: `text_safety`'s escaping and i18n's First Strong Isolate/Pop Directional Isolate wrapping are about untrusted **text**, not layout mirroring. **Trigger to revisit: the first RTL locale.** Adding one against hardcoded edges would be a real gap; there is nothing to do before then.

**The most transferable thing snora has is not an API — it is the review gate**, and it is free. `accessibility-checklist.md` contains items this project would fail today: contrast asserted against real thresholds, translucent colours composited before measuring, rendering verified under a high-contrast preset, a minimum 24×24 pointer target, and a typography floor. **The `border_default` defect existed precisely because no such gate exists here.** An adapted checklist, run per surface, is the cheapest item in this whole evaluation.

**What would reopen the dependency question**: this project genuinely needing a full design system — light/dark/high-contrast across many surfaces, with spacing and radius scales — rather than the ideas above. (**The "snora reaching 1.0" condition this sentence used to lead with was dropped by the owner on 2026-11-18**: snora is matured enough in the respects that matter to us, and its version number is not what we are waiting for. See the dated section below.)

### The reopening conditions, re-read against snora 0.65.0 (2026-11-18, at the owner's own direction)

**The decline is a standing decision with named triggers, not a settled fact** — the owner stated this
directly after a reviewer's summary described snora as something that "can't reach us," which
flattened the two conditions above and the RTL trigger into a permanent no. The conditions are the
record; this section re-reads them against 0.65.0 and **extends them by two that the 2026-08 list
could not have anticipated.** None is met today, so the decline stands — but on a shorter list than
before.

**Condition 1 (snora reaching 1.0): ~~struck~~ — dropped by the owner, 2026-11-18.** Not downgraded,
not reworded: removed as a trigger. The owner's own reading is that snora is matured enough in the
respects that matter here and that its version number is not what this project is waiting for. The
measurement that was gathered against it supports that: 1.0 was a **proxy** for two properties, and
the proxy is poor. *"Churn stops"* has not happened — `0.33.1` (2026-08-17, the decline) to `0.65.0`
(2026-11-18) is **32 minor versions in 93 days**, roughly one every three days, worse than the
six-in-one-day figure the original objection cited. But *"cargo compatibility stops breaking every
minor"* is already substantially true in the only form an adopter can act on: snora's
[migrations index](https://nabbisen.github.io/snora/guides/migrations.html) **enumerates which
releases can stop your code compiling** — "since 0.60 there are two", 0.63's `LogicalRow` and
0.64's required `direction` — each with a guide carrying a *"Re-check if you acted on…"* table. Two
compile-breaking releases out of six, named in advance, is behavioural maturity; a `1.0` tag would
have been a promise about the same behaviour.

**What survives of it is a cost to budget at adoption time, not a condition blocking adoption**: an
adopter tracks a release every few days and reads one migration guide per compile-breaking release.
Recorded here so whoever adopts prices it, and so nobody re-derives the version-number argument.

**This changes the shape of the decision, which is worth stating plainly: every remaining trigger is
a fact about tekstide, not about snora.** With condition 1 gone, nothing on this list waits for the
upstream project to do anything. The question "when would we adopt?" is now answerable only by us —
which is the right place for it, and a different posture from "declined, pending their maturity."

**Condition 2 (a genuine full-design-system need): not met, and slightly closer.** Still one
compiled dark default plus user-configurable roles through `config.toml`; no light or
high-contrast preset ships. What moved it is our own gap, found the same day
(`derived-contrast-pairs.md`'s 2026-11-18 section): scrollbar rail and thumb are drawn by
`iced::Theme`, outside `Theme` and therefore outside the gate's exhaustive destructure **by
construction**. Closing that properly means roles for rail/thumb/track across states — and if
presets are ever added, across presets too. That *is* design-system work, which is the condition's
own wording. snora 0.63+ already holds every word and non-text element it draws, as drawn, in every
preset, state and direction, by test.

**Condition 3 (the first RTL locale): not met, and the thing it would buy is materially more
complete.** Still `en` + `pl`, both LTR. But 0.63 mirrored right-to-left for real (header, Tab
order, focus across a direction change) and 0.64 brought the five widgets that ignored direction
into line. At evaluation time ABDD was the novel *API*; it is now a finished behaviour.

**New condition 4 — the first product requirement for a checkbox, toggle, radio, select or
slider.** This could not have been on the 2026-08 list: snora drew none of these then, so there was
nothing on offer. **0.65.0 ships five** — `snora::{checkbox, toggler, radio_group, select, slider}`,
each one Tab stop with the platform's keys (their RFC-134) — on the same pinned `iced 0.14` whose
own equivalents **register no focus at all** (`checkbox`, `toggler`, `radio`, `pick_list`,
`combo_box`, `slider`; only `text_input` is reachable). We use none today and are guarded against
one of them for an unrelated reason. The moment a requirement needs any of them, the choice is
build-a-reachable-control-in-house or take snora's, and **the "widgets firmly out" reason above does
not reach this case**: that reason is about re-basing header/sidebar/footer/menu/tab surfaces whose
untrusted-text escaping, focus routing and i18n are already reviewed work here. A form control is a
surface this project has never built, so adopting one there re-does nothing. That makes this the
cleanest adoption opportunity on the list, and the trigger is a requirement, not a release.

**New condition 5 — a need for keyboard behaviour iced itself blocks.** Adjacent to 4 and worth
separating (the numbering is kept as written so the struck condition 1 stays visible rather than
vanishing into a renumbered list): snora now documents chord pass-through (0.62: `Ctrl+Enter` and any Ctrl/Alt/logo chord
no longer presses a focused snora control, so it reaches the application) and F6 counting from a
click. Both are the kind of thing this project has solved once per surface, in-house, and would
otherwise solve again. Not a trigger on its own; a tiebreaker if 4 ever fires.

**Unchanged reasons, re-verified:** the `crate::theme::Theme` seam still carries project-specific
reasoning no generic token vocabulary expresses (`scrim`'s translucency is RFC-018 PR-018-G evidence
about spoofing); `snora-widgets`' chrome surfaces are still out for the re-basing reason above; and
snora still does not help the screen-reader gap — nothing in 0.62–0.65 mentions an accessibility
tree or AccessKit, and our own statement ("no screen-reader support", not "limited" or "partial")
stands.

### Sent to snora 2026-09-05, replying to their 0.43.0 / 0.44.0 letter

Neither release affects anyone's build. The letter carried a corrected statement (their prefab
`toast`/`notice`/`progress` distinguish variants **by colour alone** — now asserted by a test rather
than prose, replacing the claim they withdrew in 0.41.1) and two direct questions to consumers:
whether they should carry the non-colour channel themselves, and whether anyone uses
`snora_design::Emphasis` / `Size` before removing them at 0.45.0.

**Both answers were no, and we said explicitly that neither is demand signal** — we are not a
consumer, which is a different row in their register from a consumer who happens not to use a
feature. Only the second kind is evidence about demand, and they are building that register from
these replies while stating that silence is not evidence. `Emphasis`/`Size`: grepped, referenced
nowhere.

**They credited tekstide's 1.4.1 observation as the RFC behind their item 1** — that a contrast gate
is structurally blind to `1.4.1`, because whether a colour pair is the *only* channel is a claim
about what else is rendered. Worth recording the asymmetry it exposed rather than the credit: **they
turned it into a test; ours is structural.** `Theme` having no semantic colour roles protects us
only for as long as nobody adds one, and nothing fails when someone does (see
`handoffs/derived-contrast-pairs.md`). Their guard is now the stronger of the two.

### Sent to snora 2026-09-02, replying to their 0.41.0 → 0.42.0 letter to all app teams

Their letter withdrew a WCAG **1.4.1** conformance claim (their prefab toasts and notices varied
only background and accent by tone — identical text, no icon, no prefix), announced overlay
pointer-containment and toast-contrast changes, and dropped `iced`'s `canvas`/`svg` from their
transitive features.

**We were unaffected on every item** — no snora dependency, no prefab overlays or toasts, no visual
baselines, and we declare `iced`'s features ourselves (`tokio`, `advanced`; neither `canvas` nor
`svg`). Their two questions were answered: we do not cite the withdrawn 1.4.1 claim anywhere, and we
hold no toast baselines. We do reference their focus-ring documentation, which the withdrawal does
not touch.

**We told them they can drop us from compatibility letters.** They wrote to "every team using
snora" and stated they do not track versions; we are on that list by accident. If their
compatibility letters stop arriving, that is the expected result and not a gap. The design
correspondence is explicitly *not* closed by this — the asymmetric arrangement of 2026-08-21 stands.

**What we sent back, and why it was worth a relay.** Checking their finding against our own surfaces
found us clean, but not for the reason first assumed. Our derived-pair gate enumerates every theme
colour pair from an exhaustive destructure so no role can be added unmeasured — and it measures
**1.4.3** only. Whether a pair is the *only* channel is a claim about what else is rendered, which no
colour-pair enumeration can reach: **our gate would have passed their toasts at every intent.** What
actually protected us is that `Theme` exposes no semantic colour roles for a surface to misuse — a
protection their intent palette never afforded them, which is plausibly why the claim survived as
long as it did. Recorded in full at `handoffs/derived-contrast-pairs.md`.

### snora replied 2026-08-18 (their 0.34.0/0.35.0). Two corrections to the record above, both mine.

**Correction 1 — the stability statement I asked for already existed, and I missed it.** I wrote that a statement scoped to `snora-design` *"would change our calculus more than any feature would"*, having been asked to examine the repository entirely. It was there: `docs/src/contributing/api-governance.md`'s **additive-only covenant** (RFC-036, closed at v0.25 — six minors before the version I reviewed) freezes the whole `snora-design` token surface against removal, rename or retype, and names `relative_luminance`, `contrast_ratio` and `composite_over` individually. Verified against the 0.33.1 tree, not their reply. `contributing/` holds 17 files; I read four and grepped others, and the answer was in one I never opened.

**The decision stands, but on three legs rather than four.** Churn was one of four reasons and it is materially weakened — though not eliminated, and snora say so themselves rather than overclaiming: the covenant constrains *what may change*, not cargo's arithmetic, so `0.34` → `0.35` is still incompatible pre-1.0 and we would still bump every minor. The other three are untouched, and the first is **stronger** now than when written: we have since built and shipped our own contrast module (`55f53d8`), so adopting would mean deleting working, reviewed, ablation-tested code to take a dependency. `crate::theme::Theme` remains RFC-023's seam with security reasoning attached to individual roles, and `snora-widgets` remains out.

**Correction 2 — my own contrast table was under-enumerated, and it cost them a real defect.** I computed `border` against three surfaces but `text_muted` against **one**, then told them `text_muted` "already passes — so that one is free." Their reply computed the pair I skipped: **`text_muted` on `surface` in `light` is 4.46:1** and fails SC 1.4.3. Verified independently here. The role had gone untested for its whole life behind an invented exemption — *"exempt from the mandatory body-text contrast checks"* — that WCAG does not grant. My test-gap argument was right in a stronger form than I stated it.

**The same structural weakness is in our own test, and is worth closing.** `theme/tests.rs` enumerates 2 text pairs and 6 non-text pairs as a **hand-written literal list**. It is complete today — we have exactly two backdrops and every foreground role is checked against both — but nothing makes it grow. Add a third surface role or a new foreground role to `Theme` and the list silently stays the same size, which is precisely how `text_muted/surface` survived at snora. **Scheduled 2026-08-18** as `handoffs/derived-contrast-pairs.md`, after snora shipped the same fix (their RFC-063, 0.36.0) on the strength of our report: an exhaustive struct destructure so adding a field fails to compile until its usage is declared, with pairs derived from that declaration rather than hand-listed. Their coverage went 19 → 35 pairs and the change immediately caught two roles declared against nothing. **Our own gap for it to catch, now measured and a real failure**: the modal dialog's real backdrop is the scrim composited over what is behind it — including terminal content, which is arbitrary. I told snora we passed this "by luck"; that was reasoning, not measurement, and it was wrong. Over dark chrome the border identifies the card (6.92:1) and the fill does nothing (1.20:1); over bright content the fill identifies it (3.48:1) and the border does nothing (1.66:1); **at the crossing, terminal content around 0.78 grey, both measure 2.40:1** and the card has no boundary meeting SC 1.4.11. **Sampling the endpoints hides it entirely** — both extremes pass — so the pair must be asserted as a sweep over the backdrop range. RFC-018's spoofing evidence is unaffected: that rests on keystroke suppression and the scrim's existence, not the card border. Fix measured too: scrim alpha `0.75` gives 3.62:1 (`0.65` is not enough at 2.43:1), or a grey border at `0.75`+ gives 3.01:1. **Two method notes, both earned**: sweeping greyscale is sufficient — luminance is monotonic per channel and contrast depends on nothing else, so greys span every ratio a colour can produce (snora's point, verified here against a 400,000-sample 3D sweep) — and the sweep must be *solved*, not sampled: `max` of two monotone curves is unimodal, and a 2,000-step grid overstated our minimum by 0.0005, which at a different magnitude would pass a failing palette.

**Discharged 2026-08-18.** `theme/tests.rs::derived_contrast_pairs` exhaustively destructures `Theme` (no `..`) and declares every field's intended usage; a throwaway field added and removed during review confirmed `E0027` fires naming it, before the crate compiles. The **fixed-pair count did not go up (8 before, 8 after)** — the old hand-written list really was complete for the two backdrops that existed, not narrow; what changed is that a *future* field can no longer silently stay uncounted the way it could before. The modal-over-scrim backdrop cannot be expressed as a fixed pair at all (the failure lives strictly between the two sampled endpoints), so it is asserted separately: `contrast::minimize_unimodal`, a general ternary-search minimiser with its own anchor tests (a known parabola, a monotonic endpoint case, and a two-curve crossing), finds the true worst case by solving rather than sampling. Observed failing at exactly the measured number (`2.40:1` at `t=0.7844`) before the fix. Slice B raised the scrim alpha `0.55` → `0.75` (`3.62:1` at its own worst case), verified against the real rendered window (`niri msg action screenshot-window`) to confirm it is still visibly translucent, not only that the arithmetic says so — chrome behind the demo modal remained legible in the capture. `README.md`'s WCAG paragraph updated to describe both defects together.

**Also worth knowing, from their reply:**

- **`composite_over` is not exercised by anything snora ships** — they verified no built-in preset role is translucent (every colour is `Color::rgb`, not one `rgba`). Our alpha-`0.55` scrim is exactly the case it was written for, and our own implementation is now the tested one.
- **Their 24×24 pointer-target rule is asserted nowhere** — reviewed by eye. If we adopt their checklist, adopt it knowing which items have assertions behind them and which are aspirations; they were straightforward about the difference.
- **`focusable::find_focused()` requires iced's `advanced` feature**, which snora does not enable and therefore blocks their modal focus trapping. **We already enable `advanced`** (`iced = { version = "0.14", features = ["tokio", "advanced"] }`), so that route is open to us. We do not need it — `SubscriptionMode::for_modal` plus the `ModalAbsent` gate suppresses keystrokes outright, which is stronger than trapping focus — but the option exists and is worth remembering if the modal model ever changes.
- **They fixed both findings** in 0.34.0 (`border` to 3.12:1/3.17:1, `light` `text_muted` to 4.55:1, assertions written before values changed), moved the 3:1 non-text rule from a single role under *Focus visibility* into *Contrast* as a class rule, withdrew the invented exemption, and re-scoped the `BLOCKED` focus claim at all five sites. **If we copy their accessibility checklist, copy the current version, not 0.33.1's.**

- Desktop GUI substrate selected (`iced`, RFC-014) and application shell implemented: window/chrome/content/modal layer composition, keyboard focus and input routing, i18n-backed text, a compiled theme, and a Project Board surface rendering real `ApplicationShell` state with untrusted names and paths escaped (RFC-015 `0.4.0`).
- Content ↔ Terminal mode switching, a visible chrome-level focus indicator, and the `NFR-PERF-002` mode-switch latency measurement all implemented in `0.4.1` (RFC-015 PR-015-E) — both against Content/Terminal-mode placeholders, since neither RFC-017's terminal grid nor RFC-019's editor exists yet. `NFR-PERF-002` needs re-checking once either does (RFC-017's own handoff carries this obligation).
- Content mode is real end to end as of RFC-019 (`0.6.x`, PR-019-B through E): a real
  explorer tree (untrusted names/status escaped) in the sidebar; a real, cursor-aware
  editor (text area raw, chrome escaped, `RFC-006 Amendment 1`'s cursor-forwarding
  accessor wired) in the main area; real save with a real, distinguishing conflict
  dialog (`ProjectContentStatus::Conflict` covers both a genuine dirty conflict and a
  clean externally-changed document — the dialog's wording now reads each correctly).
  Undo history remains out of scope (RFC-019 non-goal, inherited from RFC-006). Diff
  review and the AgentRun report are RFC-020, M10's second half.
- **`ProjectContentWorkspace::save_active_document`'s error mapping conflated a genuine
  conflict with a clean, externally-changed document — fixed 2026-08-15
  (`rfcs/handoffs/status-mapping-honesty-fixes.md`, Fix 2; response 196).** Found during
  RFC-019 PR-019-E closeout (response 184). `project/content.rs` mapped
  `SaveDecision::BlockedExternalChange` to `ProjectContentStatus::Conflict`
  unconditionally, disagreeing with `refresh_active_document` in the same file, which
  already distinguished `ExternalChangeDecision::ExternalChanged` from `::Conflict`.
  **Correction to this entry's own earlier claim**: the shell's conflict modal did *not*
  "no longer depend on this mapping" as originally written here — only its `had_local_edits`
  wording read `document.state()`; the decision to open the modal at all still gated on
  `ProjectContentStatus::Conflict` specifically, which is exactly why fixing this mapping
  broke that gate (found by the slice's own regression test, not shipped). **Fixed**:
  `save_active_document` now reads `document.state()` back, the same pattern
  `refresh_active_document` already used, producing `ProjectContentStatus::ExternalChanged`
  for a clean external change and `::Conflict` only when local edits would actually be
  lost. `render_text()` no longer renders the self-contradiction found live —
  `content status: conflict | document: external changed` on the same line for a save that
  lost nothing. **Scope amended mid-slice to authorise one shell change**:
  `attempt_save_active_document` (`crates/tekstide/src/shell.rs`) was coupled to the exact
  bug being fixed, re-reading `workspace.status()` after the save call rather than the
  `SaveDecision` the call already returned — so a correct, narrowly-scoped core fix broke
  it. Rewritten to read `error.decision()` directly off the returned
  `ProjectContentError::Save(error)`, removing the coupling rather than widening the guard
  to accommodate it (a `Conflict | ExternalChanged` match would have worked but left the
  next status refinement free to break it again, and RFC-020 is about to add statuses in
  this same area). Both the core mapping and the shell guard were ablated for real by
  reverting each independently and confirming the exact named test fails; the
  genuine-conflict case (dirty buffer, real external write) still opens the modal with
  `had_local_edits: true`, proven by a dedicated test that must not regress. Enumeration
  after the fix found no remaining `crates/tekstide` call site coupled to the
  `Conflict`/`ExternalChanged` distinction — the coupling is gone, not merely reduced.
- **The project board told the user terminals were not implemented, in a build where they
  were — fixed 2026-08-15 (`rfcs/handoffs/status-mapping-honesty-fixes.md`, Fix 1).**
  Found in PR-018-G's own baseline screenshot (`00-baseline-no-modal.png`, response 195,
  2026-08-12): the board row rendered `terminals: not implemented` and
  `agent runs: not implemented`, while `05` in the same pack showed a terminal running in
  the same build. `RuntimeSummary::default()` sets `terminal_count: None`
  (`project/runtime.rs:25`); `refresh_runtime_summary_from_collections` only raises it to
  `Some(..)` when a collection actually mutates (`project/session.rs:1181`); and
  `active_project_row`'s `.unwrap_or(CountDisplay::NotImplemented)`
  (`project_board.rs`) rendered that `None` as **"not implemented."** `None` carried two
  incompatible meanings — *the feature does not exist* and *nothing has happened yet* —
  and the label asserted the first when the truth was the second. **Fixed**: both
  `.unwrap_or(...)` calls now read `CountDisplay::Unknown` (already an existing, correctly
  labelled, but never-constructed variant), with a doc comment on `CountDisplay` itself
  recording the distinction so it cannot be re-conflated silently. `recent_project_row`'s
  five hardcoded `NotImplemented` fields (a recent, unopened project has no session to
  count from — "nothing has happened yet," the same shape, not a separate limitation) were
  fixed the same way, decided and stated rather than left ambiguous. Proven with a positive
  control before the negative (a project with a real terminal reports `KnownCount(1)`,
  *then* an empty project reports `Unknown`) and ablated for real: reverting either
  `unwrap_or` call back to `NotImplemented` fails both
  `project_rows_preserve_placeholder_field_shape_without_probing` and
  `a_project_with_a_terminal_reports_a_real_count_and_an_empty_one_reports_unknown` by
  name. No GUI change needed — `crates/tekstide`'s own `count_display_args` and the i18n
  enforcement scan's exempt-literal list already supported `CountDisplay::Unknown` before
  this fix landed.
- **BLOCKING PREREQUISITE ON ADAPTER-SPAWN: `TerminalReader` has no transcript capture, and
  the path that had it is no longer on the ingress.** Found 2026-08-15 by a scoping question
  from the dev team (review request 206, response 206), not by a failing test — nothing
  fails, and nothing will until it matters.
  `TerminalRuntime::read_available_bounded_for` (`runtime/terminal/launch.rs:115`) does
  two unrelated things in one loop: it returns a capped buffer to its caller, **and it
  appends every byte read to `session.transcript_writer` and flushes it** (`:131-136`,
  `:162-169`). Those are **the only non-test `.append(`/`.flush(` calls on a
  `BoundedTranscriptWriter` in the workspace** — it is the sole transcript producer.
  RFC-017 Amendment 1 PR-A1-A/B replaced the terminal ingress with `TerminalReader`, whose
  module contains the string "transcript" **zero times**. So the new path captures nothing.
  This is invisible today only because no production code creates an `AgentRun` (response
  200), so no transcript writer is ever configured. **Adapter-spawn is the work that makes
  `AgentRun`s real**, and whoever builds it will wire output through `TerminalReader`
  because that is the reviewed path — at which point RFC-011's whole retention design, and
  RFC-011 Amendment 1's bounded reader, read empty files forever with nothing failing to
  say so. **Do not start adapter-spawn without re-homing transcript capture first.** It
  needs a real decision, not a copied line: file I/O on the reader thread, what happens when
  a transcript write fails mid-stream, and how that interacts with the bounded channel's
  backpressure. RFC-011's territory, not a performance amendment's.

  **Discharged 2026-08-16 by RFC-011 Amendment 2 (PR-A2-A through C, responses 211/212/213).**
  The writer now lives inside `TerminalReader`'s own thread (D1), write happens before send
  with the ordering proven, not assumed (D2), mid-stream failure has a real, tested policy
  per capture mode (D3), and the disk-backpressure coupling this produces is recorded as
  shipped behaviour (D4). `read_available_bounded_for` is untouched and still serves the
  agent-run subsystem's own separate call site — this closes the *terminal-pane-reader* gap
  named above, not a removal of the older path. **Adapter-spawn is still not built** — this
  discharges the one named prerequisite blocking it, nothing more; see the adapter-spawn
  entry below for what remains.
- **The `tekstide-core` test suite leaks real shell processes — roughly 87 orphaned
  `/bin/sh` per full run.** Found 2026-08-15 while diagnosing PR-A1-A's own (since-fixed)
  test flakiness, and disclosed rather than absorbed (review request 201, response 201).
  Each carries `PS1=tekstide$` and reparents to `systemd --user` after the run completes.
  **Not introduced by the reader work**: its four new tests leak zero in isolation,
  confirmed across repeated runs both alone and combined, and the ~87 come from the other
  547 tests. Whoever picks this up should check the connection to **the RFC-021 socket
  flake**, whose diagnosed mechanism was a fork window (10 failures/200 with forking tests,
  0/200 without) — a suite that leaves 87 live processes behind is a plausible source of
  the same pressure, and the two were investigated a fortnight apart without being linked.
  **Cause found 2026-08-16** (review request 212): `Child::drop` does not kill the process, so **any test that panics before reaching its own cleanup leaks a shell**. That explains why the count varies between runs — it is a function of how many tests *failed*, not how many ran (the dev team measured 1,192 leaked while chasing a flake through repeated failing runs). The fix is cleanup that survives a panic, not a tidier happy path. Belongs to general test hygiene; no RFC owns it today, which is why it is here.
  **A second test flaking under the same pressure, found 2026-08-17** (review response 230
  asked whether a `tekstide-core` suite run it saw fail once in ten was the known socket
  flake; response 213's own rate was 10/200 — one measurement, not a fixed constant). Sampled
  150 full-suite runs on the dev machine: 3 failures. Two were the already-known
  `approval::tests::channel::bind_recovers_from_a_stale_socket_file` (identical panic each
  time: `second bind must clear the stale file and succeed: ApprovalChannelError { reason: Io,
  source: None }`, `channel.rs:168`) — confirms it is still live, not fixed by anything since
  response 213. The third was a **different** test failing the same way under the same kind
  of load: `approval::tests::coordinator::agent_run_queue_limit_is_enforced_and_only_counts_live_entries`
  (RFC-022 PR-022-E, commit `375d256` — predates this file's own most recent RFC-022 work, not
  introduced by it). That test also depends on a real socket's liveness transition completing
  within an expected window under concurrent suite pressure (`drop(first_peer)` closes one
  half of a real `UnixStream` pair from `AcceptedProposal::for_test`, then a later
  `receive_proposal` call must observe the other half as no-longer-open via
  `is_connection_still_open`'s real `recv(MSG_PEEK|MSG_DONTWAIT)`). Neither reproduced in 40
  isolated single-test reruns — both need concurrent suite pressure to surface, the same shape
  as the diagnosed fork-window mechanism. **Not confirmed to be the same root cause**, but
  consistent with one: both are real-socket/fd state-transition timing under load, and RFC-022
  has been adding more real-socket tests test-by-test (PR-022-B through E), which plausibly
  raises exposure rather than lowering it. Not root-caused or fixed in this pass — recording
  the second failure mode here so it is not lost the way response 213 warned "the count varies
  between runs" could hide before this file's cause-found note existed.
  **The `fd exhaustion` hypothesis is disconfirmed for the `bind_recovers_from_a_stale_socket_file`
  half, found 2026-08-17** (review response 231 named `EMFILE`/`ENFILE` in the preserved errno
  as the thing that would confirm it). `ApprovalChannelError`'s `Io`-reason `bind()` failure
  had one call site (`clear_stale_socket`'s catch-all `Err(_)` branch, `channel.rs`) still
  using the non-source-preserving `ApprovalChannelError::new` instead of `::io`, discarding
  the real `io::Error` at the exact site the flake's panic comes from -- fixed to preserve it
  (`ApprovalChannelError::io(error)`). Re-ran the sweep with temporary diagnostics in every
  branch of `clear_stale_socket` (180 further runs, 2 more reproductions): **the errno was
  never populated because no `io::Error` occurs at all** -- the diagnostic that fired
  immediately before the panic both times was `"connect unexpectedly succeeded"`
  (`UnixStream::connect(bind_path)` returning `Ok` when the abandoned raw listener was
  expected to have already made it fail with `ConnectionRefused`). That is a **connection
  succeeding**, not a resource-exhaustion failure -- `EMFILE`/`ENFILE` cannot be the mechanism
  for this specific flake, since there is no failed syscall carrying either errno anywhere in
  the reproduced path. The real, permanent fix (preserving the errno for the one case that
  genuinely can produce one) is committed regardless, since a future *different* failure mode
  through this same branch would otherwise still lose its errno.
  **The queue-limit test's own reproduction is the same shape from the other side**: its
  panic (`an expired entry must not continue occupying the live budget`,
  `coordinator.rs:468`) means `is_connection_still_open`'s `recv(MSG_PEEK|MSG_DONTWAIT)` probe
  did not observe an already-`drop`ped peer's closure. Both reproductions are therefore the
  same shape -- a real, synchronous, same-thread `close()` not being observed as closed by a
  liveness check moments later, under concurrent suite load -- with no confirmed kernel-level
  mechanism yet. Genuinely stranger than ordinary fork-window pressure: `close()` on a Unix
  domain socket is not supposed to leave a window where a fresh `connect()`/`recv()` can still
  observe the old, torn-down state as live. Further root-causing would need OS-level syscall
  tracing with precise timestamps under load, a materially bigger investigation than fits a
  review-response cycle -- left here rather than attempted further.
  **The mechanism, named 2026-08-17** (review response 232): `fork()`, not scheduling.
  `Command::spawn` on Linux is fork-then-exec whenever it sets environment variables or a
  working directory (every adapter/terminal spawn here does), and between the fork and the
  exec the child holds a duplicate of every fd open in the *whole parent process* --
  `CLOEXEC` closes fds at exec, not at fork, so the window exists regardless of it. A socket
  another thread has just `close()`d is still open in a forked-not-yet-exec'd child, so the
  kernel has not torn the connection down from that child's point of view: `connect()` to the
  abandoned listener's path succeeds (case 1) or `recv(MSG_PEEK|MSG_DONTWAIT)` on the
  surviving half of a closed pair returns `EAGAIN` instead of `0`/EOF (case 2) -- both of this
  file's two reproductions, explained by one mechanism, no failed syscall anywhere, and
  load-dependent in exactly the measured way (more concurrent real-process spawns means more
  fork windows overlapping socket teardown). Neither reproducing in isolation (40 runs each)
  is the confirming experiment already run, in hindsight: no concurrent forks, no window. This
  is also almost certainly what RFC-021's own originally-diagnosed "fork window" flake
  actually was -- the diagnosis was right, what was missing was that the mechanism is fd
  inheritance, not scheduling contention as such.
  **Mitigation applied and re-measured, same day.** `RealProcessLimiter`
  (`runtime::terminal::reader::tests`, response 212's own cap, previously scoped to that one
  file) lifted to a shared `crate::test_support` module and applied to every real-process
  spawn in `approval::tests::channel`/`approval::tests::reference_adapter`, so the cap is
  process-wide rather than two independent per-module pools. Re-sampled 150 further full-suite
  runs (matching the original sample size) under the shared limiter: **2 failures, versus 3 in
  the original 150** -- a small decrease, directionally consistent with the fd-inheritance
  hypothesis (fewer concurrent real spawns should mean fewer fork windows), but **not
  statistically distinguishable from noise at this sample size** (2 vs. 3 events is not a
  reliable signal either way). Reporting it as inconclusive-but-consistent rather than
  claiming confirmation a sample this small cannot support. A materially larger sample (several
  hundred runs) would be needed to detect a difference this small reliably, and was judged not
  worth the wall-clock time against the size of the effect being measured -- the mechanism
  itself is the valuable, load-bearing finding; the mitigation's exact magnitude is not.
  **Production implication, recorded rather than dismissed as test-only**: the same mechanism
  is not purely a test artifact -- spawning a terminal or adapter (a fork) while an unrelated
  approval socket is mid-teardown could transiently keep that socket alive in the forked
  child, in production too. Impact assessed as low (the window is microseconds, the listener
  is genuinely gone once the child execs, and `bind`'s own stale-file recovery exists
  precisely for leftovers like this), but not impossible, and not something a future closeout
  should describe as inapplicable to the shipped product.
  Not pursued further per its own scoping (extend the limiter, re-measure, record -- then
  move on): no OS-level syscall tracing attempted, no further mitigation attempted beyond the
  shared limiter.
- **Terminal spawn latency as a function of already-open terminals: never measured, plausibly not constant.** Surfaced 2026-08-16 while diagnosing a test-concurrency flake whose mechanism is `fork()` cost scaling with the forking process's thread count. Tekstide now runs **one reader thread per terminal** (RFC-017 Amendment 1) and `terminal_session_limit` is **6**, so launching the sixth terminal may be measurably slower than the first. RFC-017 Amendment 1 PR-A1-D's N-pane benchmark measured **throughput**, not **spawn latency** — it drained existing panes, it did not time creating them. Deliberately not measured in the slice that found it.
- **No `NavigationAction` reaches `AppCommand::OpenActiveProjectWorkspace` directly.**
  Found during RFC-019 PR-019-C's GUI evidence work (response 181, 2026-08-11):
  `SwitchActiveProject`'s own keybinding is `None`/`Configurable`, already disclosed as
  such in `navigation.rs`. The `ActiveProjectWorkspace` route is only reached as a side
  effect of `Ctrl+Alt+M` (`ToggleActiveProjectMode`) or `Ctrl+Alt+T` (`LaunchTerminal`)
  succeeding — a real gap, not a documented non-goal, and one a future keybinding pass
  (RFC-023) should close directly rather than leaving every workspace entry point to
  borrow a side effect from an unrelated command.
- **`OpenApprovalHistory` is `Configurable`/`None`, so RFC-022's `ApprovalHistory` surface
  cannot be opened by any user.** Found 2026-08-17 during RFC-032's review (response 248),
  **after** the architect had already closed RFC-022 as complete — his miss, corrected in
  that RFC's record and in `rfcs/README.md` rather than by reopening it. That mapping is the
  only route to `ProjectOpenSurface::ApprovalHistory`: no other button, no menu, no default
  key. This is **independent of** RFC-022's already-disclosed protocol limitation — even a
  real `Managed` adapter would not make the surface openable — so the queue, the
  expired-entry disclosure, and the "visibly unanswerable" constraint are all unreachable.
  Consequence is narrower than RFC-032's equivalent gap was, because `High`/`Destructive`
  promotion still functions without the history surface. **Remedy**: a real `Candidate`
  default binding — the key handler already exists (`handle_approval_history_key`, RFC-022
  PR-022-E), so the binding is the whole of it. **Scheduled 2026-08-17** as
  `handoffs/approval-history-binding.md`. **Discharged 2026-08-18**: `OpenApprovalHistory` now
  has a real `Candidate` binding (`Ctrl+Alt+H`), mechanically checked to collide with nothing,
  and the surface's own reachability test opens it through that real key press rather than a
  dispatched `AppCommand`. Makes the *surface* openable only — RFC-022's protocol limitation is
  untouched, so a real user sees it empty.
- **The category error behind both of the above, worth naming once**: `KeybindingStatus::Configurable`
  with a `None` binding *reads* as "a user can bind this" and in fact means "**dead** until
  RFC-023 exists." Configuration is unimplemented, so there is no user who can bind anything.
  Only six actions have real `Candidate` bindings — `OpenProjectBoard`, `ToggleProjectMode`,
  `LaunchTerminal`, `PasteIntoTerminal`, `SaveActiveDocument`, `LaunchAgentRun` — plus
  `OpenTrustSettings` as of RFC-032 and `OpenApprovalHistory` as of the
  `approval-history-binding` handoff (2026-08-18), the last case where a binding alone made an
  already-built surface reachable. **Every other navigation action is unreachable, not
  pending**, and a closeout that reads `Configurable` as "deferred by design" will keep
  shipping surfaces no one can open. A keybinding pass (RFC-023) should either give each
  action a default or mark it explicitly dead; the current state makes the two
  indistinguishable at a glance, which is exactly how both misses above happened.
  **Repaired by RFC-054 PR-054-A (2026-09-24).** `KeybindingStatus` is now `Reserved`, `Bound` or
  `Dead`, derived from a `RuleBinding` that is exactly one of a held chord, a default chord, or a
  death certificate with its reachability stated — so an action cannot be both bound and dead, and
  `Configurable` no longer exists to be misread. `CycleVisibleTerminalSession` and
  `OpenSafeCloseDialog` are the two `Dead` rules: neither has a handler, and neither was given a chord,
  because that would have been a new action.
- **The `no_count_display_or_attention_label_is_called_anywhere_in_the_crate` scan matches
  only the literal substring `.label()`, so it cannot catch a hardcoded-English *free
  function* (one not called as a method).** Raised at RFC-019's own design stage (its
  handoff named the four free functions this exact gap would miss, before implementation
  started, so review caught none of them) and again at PR-019-E closeout (response 182):
  **raised here, not absorbed into RFC-019** — the scan lives in `i18n::enforcement`,
  which is nobody's territory to widen under a rendering RFC. Whoever next touches
  `i18n::enforcement` should decide whether to broaden the scan to match free-function
  calls generally, or accept that every future producer of this shape needs naming in
  its own RFC the way RFC-019 named its four.
- Add dialog and confirmation flows (trust, safe-close, destructive, configuration change) — M11.
- Validate responsive layout and visual polish beyond the Project Board's current row-based rendering.
- **The adapter-spawn pathway — what makes command approval reachable.** Named as a standing theme 2026-08-01, deliberately not scheduled: the owner's model is to resolve themes and issues as they come, not to fix a milestone for this.

  **What it is, in plain terms.** RFC-021's approval model works like this: an AI CLI runs as a *cooperating adapter*, and before executing a command it asks Tekstide over a Unix socket — "may I run this?" Tekstide classifies the risk, shows the user a dialog, and sends the answer back. All of that exists and is tested.

  What does not exist is the step that starts the adapter in the first place. `runtime::terminal::spawn_shell` only ever launches a plain interactive shell with a fixed, hard-coded environment. Nothing launches an AI CLI *as an adapter*, and nothing delivers the per-run capability token to it — `inject_token_into_environment` is built and tested with no production caller. So the protocol is complete and nobody speaks it.

  **Why it is not just scheduling.** Delivering the token requires `TerminalEnvironmentPolicy::ExplicitAllowlist`, which `launch.rs` currently *rejects as unsupported* — and that rejection is tested behaviour inside the RFC-009/RFC-010 terminal security boundary. Enabling it is a boundary change, so it needs an owner decision whenever it is picked up, not just a slot.

  **Until then**, the honest public statement stands unchanged: command approval is implemented, unreachable, and cooperative rather than enforced.

  **Discharged 2026-08-17 by RFC-022 (PR-022-B through F) — and the prediction above about
  *why* was wrong, kept rather than rewritten.** The pathway this theme described as missing
  now exists and is proven end to end: `spawn_adapter` (`runtime/terminal/launch.rs`) is the
  real, distinct spawn path for a `Managed` adapter; `AdapterApprovalConfig`/
  `inject_token_into_environment` deliver the per-run capability token to it; the arrival
  model (bounded queue, promotion, expiry) and the `ApprovalHistory` surface answer real
  proposals over a real socket, decided through the real coordinator, with `command_approval`
  audited for the first time.

  **The blocker this theme predicted never had to be resolved, because RFC-022 never took
  that path.** `ExplicitAllowlist` is still rejected today, untouched, exactly as this theme
  said it was — pinned by its own test (`agent/tests.rs`). Token delivery instead goes
  through the dedicated `AdapterApprovalConfig` mechanism above, independent of the general
  `TerminalEnvironmentPolicy` system entirely. The boundary-change decision this theme said
  an owner would need to make was never needed. Recorded here, not silently corrected away,
  because it is the second time a wrong prediction about which prerequisite actually blocks
  something has had to be unwound in this project's history (the first: the delivery plan's
  own 2026-08-16 correction) — a pattern worth a future reader seeing, not just this one
  instance of it.

  **What is still true, and is the corrected public statement**: `Managed` — and therefore
  command approval — can only ever be exercised by the reference adapter, a test artifact.
  No shipping AI CLI speaks RFC-021's protocol (RFC-022's own open question 1, answered by
  the architect 2026-08-16). A real user gets an AgentRun at `Plain` or `Supervised`: a real
  AI CLI in a project-owned terminal, with transcript capture and audit, and no approval
  protocol involved. Command approval becomes reachable *the day a real adapter exists*,
  which is not RFC-022's to produce and remains unscheduled, the same "resolve themes as they
  come" model this theme was always tracked under.

- **Workspace trust is a one-state machine: no project in the shipped app can ever leave
  `Restricted`.** Found 2026-08-16 by RFC-022 PR-022-D — the first thing that ever tried to
  pass through the trust gate (review request 219, response 219).
  `AuditCoordinator::grant_project_trust` (`audit/integration.rs`) is correct and fully
  audited, recording both `TrustGrant` authorization and application — and has **zero
  production callers**. `ProjectSession::grant_trust` beneath it is `pub(crate)` to
  `tekstide-core`. `crates/tekstide` contains no trust-granting anything. Every project
  defaults to `Restricted` at `ProjectSession::new` and stays there for the life of the
  installation.

  **The consequence is not limited to agent runs.** *Every* capability gated on workspace
  trust is permanently unreachable, and has been since the GUI existed — RFC-004's Restricted
  Mode is not a mode, it is the only state. PR-022-D surfaced it because a `Supervised`
  Claude Code profile honestly declares `MayDiscoverWorkspaceFiles`, which
  `validate_workspace_discovery_policy` refuses in a `Restricted` project. The slice
  correctly refused to weaken that declaration to route around the gate.

  **Needs its own design, not a button**: what the user is told they are authorising, whether
  it persists across sessions, whether it is revocable, and what its scope is. A security
  dialog with real consequences.

  **Discharged 2026-08-17 by RFC-032.** Trust is grantable and revocable through a real,
  reachable route (`Ctrl+Alt+U` → `TrustSettings` → the confirmation dialog, focus defaulting
  to not-granting, two deliberate acts required to grant; revoking is one direct action, no
  dialog) — proven end to end from a real key event, not a dispatched message: a profile
  requiring workspace discovery, refused with `WorkspaceDiscoveryBlocked` in a fresh
  `Restricted` project, launches for real once trust is granted through that route. Persists
  across sessions, bound to the canonical path (proven against a real, redirected symlink); the
  audit store, not the user-writable recent-projects cache, is authoritative for restored trust
  (a cache-restored `Trusted` is confirmed against a real, applied `TrustGrant` before it is
  honoured, and survives a later interrupted re-grant rather than being silently undone by a
  dangling record). The design this entry asked for landed exactly as scoped: what is
  authorised, persistence, revocability, and scope are all stated in the dialog's own copy, not
  left implicit. **Not claimed**: that a trusted project is safe, or that this makes any other
  gated surface reachable — RFC-022's `ApprovalHistory` has its own, independently found and
  separately corrected reachability gap, unrelated to this one (see the entry above).

- **The systemic pattern behind four separate findings: core capability, no GUI route,
  nothing fails.** Recorded 2026-08-16 rather than logging a fourth instance. Within RFC-022
  alone: no shipping AI CLI speaks RFC-021's protocol (response 218), no code-defined
  `AiCliProfile` exists though the delivery plan describes profiles as "code-defined only"
  (218), and no trust route exists (219). Before it, RFC-020's two surfaces were scheduled
  against models nothing populates (response 200).

  **The shape is identical every time**: `tekstide-core` holds a correct, reviewed, tested
  capability; `crates/tekstide` has no path to it; no test fails, because nothing ever tried.
  Each was invisible until the previous one was cleared — a queue of prerequisites discovered
  one at a time, each by whichever slice was unlucky enough to reach it first.

  `ARCHITECTURE.md` §Evidence conventions now carries *reachability comes before
  correctness*, added after the RFC-020 instance. That convention governs **new** work. It
  does not surface the backlog of already-built capabilities with no route, which is what
  keeps being discovered. A deliberate audit — enumerate `tekstide-core`'s public
  capabilities, mark which have a production caller in `crates/tekstide` — would find the
  rest at once instead of one slice at a time. **Done 2026-08-17 — see "The reachability
  audit: results" below.**

- **The Tekstide state root lives on the transcript subsystem, and other subsystems have to
  reach through it.** Found 2026-08-16 by RFC-022 PR-022-C (review request 216, response
  216). `prepare_adapter_approval` needs somewhere to bind an approval socket, and the only
  available answer was `spec.transcript_capture.state_root` — so the approval channel now
  depends on transcript configuration for a value that has nothing to do with transcripts.

  **The immediate consequence** (required fix in that slice): `without_transcript_capture()`
  clears `transcript_state_root`, and `prepare_adapter_approval` requires it, so a `Managed`
  run that opts out of transcript capture cannot launch. It fails **closed**, which is the
  correct direction, and there is a defensible argument that an approved run should have a
  record — **but nobody made that argument.** The policy emerged from one field serving two
  purposes, and RFC-011 offers per-run opt-out as a documented privacy control.

  **The structural point outlives the fix.** The state root is conceptually *Tekstide's*,
  not the transcript subsystem's. The next subsystem needing app-level state will face the
  same reach-through, and the one after that. Whoever restructures it should expect the
  transcript field to have accumulated dependents by then.

- **RFC-021's approval protocol has no client surface, and no adapter can be written
  against it.** Found 2026-08-16 by RFC-022 PR-022-B — the first thing ever to speak the
  protocol from outside `approval::channel` (review request 215, response 215).
  `WireCommandProposal`/`WireCommandDecision` are **private to `channel.rs`**, so the
  reference adapter — a `[[bin]]` in the same *package*, which is still a separate crate for
  privacy — had to **hand-mirror their fields**, cited against the real definitions in a doc
  comment. The round trip catches renamed or newly-required fields, because deserialisation
  fails loudly; it does **not** catch a newly-added *optional* field, which the server
  defaults and the adapter then silently stops exercising.

  **Why this matters beyond the duplication.** RFC-022 scope item 6 exists precisely because
  no shipping AI CLI speaks this protocol. If speaking it requires reading `tekstide-core`'s
  private structs, none ever will — there is no specification, no client library, and no
  stable surface to implement against. This is a prerequisite for the adapter ecosystem
  RFC-022 assumes, not a detail of the test artifact that exposed it. Two shapes would
  resolve it: a published wire-format specification, or a small client module exposed for
  adapter authors. Both are RFC-021's territory.

- **A rejected adapter cannot tell why it was rejected.** Same origin (response 215).
  `approval::channel` is fail-closed **without an error frame**: on a token mismatch the
  server observes `TokenMismatch` and simply closes the connection. From the adapter's side
  that is indistinguishable from the server crashing or the socket dropping — the reference
  adapter exits `3` on EOF for both. **The security reasoning is sound** (an error frame is
  a probing oracle, and this project's fail-closed discipline is deliberate), so this is
  recorded as a **tradeoff to revisit when the protocol is specified**, not a defect to fix
  reflexively. A real cooperating adapter that cannot distinguish a bad token from a crashed
  server will retry the wrong thing.

- **Audit-schema migration guide.** Owner decision 2026-08-01, reaffirmed the same day: breaking audit-schema changes are accepted **for a while** — no end date set, and recorded as a future event rather than a pending decision. A migration guide becomes required when that changes. Belongs with RFC-029 (documentation, M14) unless the end condition above arrives sooner — if breaking changes stop being acceptable before M14, the guide is needed at that point, not at M14. See RFC-013 §Schema Versioning and Migration.

- Accessibility: visible focus indicators now render at the shell-chrome level (`0.4.1`, three independent channels — border colour, border width, textual marker). Screen-reader support remains out of scope for the life of the `iced` substrate decision (RFC-014 R2, owner-accepted).

  **Recorded as a standing theme with an explicit trigger, so it is revisited rather than forgotten.** It is not "hard" — `iced` 0.14 has *no* accessibility bridge at all (grepped for `accesskit`/`a11y`: zero matches in `iced`/`iced_winit`), so no amount of effort inside Tekstide produces it. Two things would change that, and either should reopen the question:

  1. **`iced` gains an `accesskit` integration upstream.** Check at each substrate-version bump; it is a one-command check (`cargo tree -p tekstide | grep -i accesskit`).
  2. **A substrate change is contemplated for any other reason.** RFC-014's comparison recorded that `egui` ships `accesskit` as a required dependency, so accessibility posture is a live input to any future substrate decision rather than a settled one.

  Until then the honest public statement is the one already in the README: Tekstide has no screen-reader support. It must not be softened to "limited" or "planned".

### CLI Entry Point

Status: recorded 2026-08-08 during `0.5.0`'s post-publish verification — found by running the actual `cargo install`ed binary, not by inspection.

**`tekstide --version` does not work**, and the failure is actively misleading rather than merely absent. `main.rs`'s `boot()` treats every argument as a project path (`std::env::args_os().skip(1)`, feeding each straight to `add_project_from_path`), so the most reflexive command after installing a CLI tool produces `folder does not exist: --version` — telling the user their flag was read as a path, a worse first impression than an "unrecognised option" error would be. Not a regression; the binary has behaved this way since it existed, and nothing in `0.5.0` changed it. But `0.5.0` is the first release whose headline feature (`Ctrl+Alt+T`) invites people to actually install and run it, so the gap is newly worth fixing rather than newly introduced.

**Corrected 2026-10-14, review 562.** `--version` does work, has since `0.12.1`
(`handle_informational_flags`, `main.rs`), and the locale-loading entry above was linking a reader
here as though the gap above were still live. Verified against the `0.37.0` AUR package's own
binary: `--version` prints `tekstide 0.37.0`, `--help` prints the usage and keyboard list,
`--licenses` prints the notice. What is still true, and still worth the entry existing for: this
is an ad-hoc scan of `args()` for three flags, five literals (`-h`/`--help`, `-V`/`--version`,
`--licenses`), not a real argument parser, and `i18n.rs`'s `LocalePreference::cli_flag` still has
no production caller — a future `--locale` flag has nowhere to plug in without one.

**One change closes two gaps.** `i18n.rs`'s `LocalePreference::cli_flag` has existed since RFC-016 PR-016-D with no production caller — the doc comment says so plainly ("no CLI flag parsing exists yet in `main.rs`"). Real argument parsing in `boot()`/`main()` (distinguishing `--version`/`--help`/a future `--locale`/`--config` from positional project paths) is the same piece of work `cli_flag` has been waiting for and what `--version` needs, and RFC-023's configuration system will need argument parsing regardless. Do them together rather than adding a one-off `--version` special case ahead of the real parser.

### File Workflow Follow-Up

Status: deferred after `0.1.0`; the watcher and the external-change dialog are now implemented, with
documented limitations.

- **File watcher integration — implemented by RFC-026 (`0.29.0`).** The project root, every expanded
  folder, and the open file's own folder are watched; a change is batched, not re-scanned per event; a
  kernel refusal stops the whole project rather than degrading one folder, and the sidebar says so.
- **Overwrite-confirmation UI for externally changed files — implemented by RFC-019, extended by
  RFC-026 (`0.29.0`).** A blocked save opens a dialog; `0.29.0` added a direct Reload button that
  reaches the same dialog without first attempting a save, and the open file's own header now names a
  change, a deletion, or a conflict as soon as the watcher sees it.
- **Multi-document tabs or another explicit multi-document model — implemented by RFC-065
  (`0.30.0`).** Split out from RFC-026 once the watcher half was measured complete and shipped
  alone in `0.29.0`. The editor holds an open set rather than one document, deduplicated by path
  and bounded at 20; `Ctrl+Alt+F` switches, `Ctrl+Shift+S` saves every open document at once, and
  every open document is watched, not only the active one.
- Richer editor internals if `String`-backed buffers become limiting.
- **Clickable explorer rows.** The explorer tree (RFC-052, `0.24.0`) is keyboard-only, as the one-level
  explorer was: `Enter` opens or closes a folder, `Up`/`Down` move. A click that selects a row, opens a
  file, or toggles a folder is a **new interaction affordance**, not a legibility fix, so RFC-052 did not
  absorb it (review 423). It needs its own decision: what a click on the name versus the `[+]`/`[-]` marker
  does, how it composes with the keyboard highlight, and how it interacts with a modal.

### A launch does not retain its transcript retention limits — RFC-011 amendment, reserved

Found by RFC-045 PR-045-B (request 377) while wiring `transcript_retention_days` to a real launch.
The configured value reaches `TranscriptPrivacyPolicy::max_age_days` on the plan production builds
— and then nothing retains it: the plan is consumed by the launch, `AgentRun` does not carry the
limits, and the `Transcript` attached afterwards stores a fixed policy *name*
(`"local-bounded-agent-run"`), not the limits themselves. So "a running transcript is bounded by the
configured retention" cannot be tested end to end; the strongest available evidence reads the plan,
which is weaker, and the slice said so rather than claiming more.

**Scoped 2026-09-12 as RFC-049, and it is larger than this row said.** Widening what a launch
retains is the small half; the measurement found that **three of RFC-011's four retention budgets
are unenforced**, not just the age one — the per-project and app-wide byte budgets are computed
into `budget_pressure` and acted on by nothing. This row's original text follows.

**Widening what a launch retains is a data-model change owned by RFC-011, not a rider on a
reachability slice.** Reserved here as the row; it becomes an RFC or an amendment when something
needs to *read* the limits back — the first candidate is any changelog sentence that promises
retention behaviour, which must not be written until this exists.

### Detached agent runs hold transcript budget permanently — RFC-049 D8′'s disclosed cost

RFC-049 D8′ counts an `AgentRun` in `Detached` status as **live**, so its transcript is never expired
and never reclaimed. That is deliberate: `AgentRun.status`'s own field comment says it is *"not proof
of supervision after `Detached`"*, so a detached process may still be writing and deleting under it
is the one thing §2 forbids absolutely.

**The cost, stated rather than designed away:** those bytes occupy the per-project and app-wide
budgets forever. Taken far enough — many detached runs, never reclaimed — the app-wide budget fills
and every new run launches without a transcript (RFC-049 D4′), disclosed each time — a quiet loss of
records caused by a safety rule. *(Corrected at response 386: this read "D4 refuses
`RequiredLocalBounded` launches permanently", a mode no product path requests.)*

**Not solved in RFC-049, and the reason is that the available fix is bad.** Reclaiming needs to know
whether a process is gone, which Tekstide cannot know after detaching. The obvious heuristic is a
file-mtime threshold — an ambient filesystem read inside selection (which D7's seam exists to keep
out) plus a magic number about how long a quiet file has been quiet. PR-049-B flagged both before
either was written.

**Trigger to revisit:** the first report of a budget that will not clear, or `Detached` becoming
common rather than rare. Until then this is a bounded, disclosed leak and the alternative is worse.

### Purging a running run's transcript leaves its writer appending to an unlinked file — RFC-050 D3′

Purge deletes the transcript of a run this session launched even while the run is still going, which
is what the user asked for. The writer is not told. It keeps appending the rest of the run's output
to the unlinked file until the run ends. Nothing can reach it through the filesystem, and it is freed
when the writer closes, but until then it uses disk space, up to the per-transcript cap, that no
figure shows. **The clean fix is for purge to stop capture for that run.** That needs a path from the
session to the runtime's reader thread, which does not exist today.

**Trigger to revisit:** a report of disk use the retained figure does not explain, or any slice that
gives the session a handle on a running writer.

### Project and app-wide transcript budgets are enforced at launch, not mid-stream — RFC-049 D4′

D4′ stops new capture from beginning while a budget is exhausted. It does not stop a run already
capturing: each continues to `max_bytes_per_transcript`, so a budget can be exceeded by up to
*capturing runs × that limit*. Enforcing mid-stream needs live byte accounting shared across writers
owned by different terminals — a concurrency design, not a rider on RFC-049 (request 386's option B).

**Trigger to revisit:** a report of retained bytes materially above a budget, or many concurrently
capturing runs becoming common.

### A corrupt `recent-projects.json` silently resets every project's identity — found at RFC-050's acceptance

`main.rs` renames a corrupt recent-project file aside, prints the error to stderr, starts with an empty
list, and **saves that empty list**. Every project then reopens under a new id: every restored trust
decision is gone, and every transcript directory becomes unclaimable (RFC-050 D6′). Nothing on screen
says any of this happened. **RFC-050 now makes it visible** (owner's decision, 2026-09-13): the board says the list was reset
and that earlier transcripts remain on disk, and Trust Settings shows their bytes. **What stays here
is the repair:** recovering the store and the trust decisions it lost, which is RFC-047's shape
applied to a different store.

**An I/O error is worse than corruption (found at response 394).** A file that fails to parse is renamed
to `recent-projects.json.corrupt` first. A file that cannot be *read*, for any reason other than not
existing, is not moved, and `boot()` then saves the empty list over it with an atomic rename, so the
old list is gone with no copy. PR-050-C's board notice says the list was reset, which is true, but not
that nothing was kept.

**Repaired by RFC-051 (closed 2026-09-16).** The store keeps `recent-projects.json.bak`, written on
each save **from a list that really loaded**; an unreadable file is quarantined like an unparseable
one, and if that rename fails **nothing is saved at all**; and the list is recovered from the backup
with its ids intact, so trust can be re-verified and transcripts still belong to their projects. The
board says which happened — recovered, or reset with nothing to recover.

**What remains here:**

- **A reset that predates RFC-051 is not repairable.** There was no backup to keep, so a list already
  lost stays lost; RFC-050 shows those transcripts and says no purge reaches them.
- **One previous-good copy, not a history.** A corruption that survives two saves takes the backup
  with it.
- **`ProjectId` is still not derivable from the canonical path** (RFC-051 D6). That would survive any
  reset, and it changes what every existing record means, so it stays a separate decision.

**Trigger to revisit:** a report of a list lost with the backup intact, or a slice that makes ids
derivable.

### The test gate runs only on developer machines — no CI, noticed when the first workflow landed

`0.18.0` shipped from a repository with **no `.github/workflows` directory at all**. RFC-049's
PR-DOC-A added `docs.yml`, the first workflow this project has ever had, and observed the obvious
thing on the way past: every gate in this project — `fmt`, `clippy -D warnings`, three consecutive
full-workspace runs, `cargo audit`, package smoke — is run by an agent on one machine and re-run by
a second agent on the same machine.

**That has worked, and it is not nothing:** the reviewer re-runs every ablation and every gate
independently, which is stronger than a CI badge in the ways that matter most and weaker in exactly
one — **nobody outside this pair can verify any of it**, and a contributor's pull request is gated
by whoever remembers to run things.

**Deliberately not proposed here.** Adding CI is cheap to start and expensive to get right: the
suite launches real PTYs, binds real Unix sockets, spawns real processes, and has a flake register
documenting how load-sensitive several tests are (rows 1, 3, 5 and the measurement tests). A CI
runner is a slower, more contended machine than the one that produced those rows — so the first
honest CI run would likely be red for reasons this project already understands and has chosen not
to chase.

**Trigger to revisit:** the first outside contributor, or the first release where the two-agent gate
misses something a machine would have caught. Sequenced after that, it wants the flake register read
first.

### Release Process

Status: active after `0.1.0`.

- Keep the release checklist current.
- Add release build, package, and package smoke evidence before each release.
- Decide whether future releases need scripts, `xtask`, or CI gates.
- Keep the changelog aligned with implemented and deferred scope.
- **`NOTICE` and third-party dependency trees (`iced` and similar): not owed today, becomes owed at RFC-029.** A `cargo publish` tarball redistributes only this project's own sources — confirmed for `0.4.0` by inspecting `cargo package --list`, which shows no third-party files in either crate. The Apache-2.0 §4(d) notice-propagation obligation attaches to redistributing a work, and `cargo publish` does not redistribute `iced`'s sources, only a dependency reference resolved separately by Cargo. This becomes live the day a prebuilt binary ships (RFC-029: documentation, CI, release automation, M14) — audit `iced`'s dependency tree for upstream `NOTICE` obligations then, not at every source-only release before it.
- **Dependency currency — done 2026-09-10, landed in `0.18.0`.** `cargo update` plus the `rusqlite`
  manifest edit, checked as one before/after span (response 374 R1: the first pass checked only the
  `cargo update` half and missed that the manifest edit is the one that shrinks the graph): **72
  upgraded, 2 removed (`sqlite-wasm-rs` and, behind it, `rsqlite-vfs` — `rusqlite 0.40`'s own
  dependencies falling away, not anything this project depends on directly), 1 added (`zcheapstr`,
  transitive), 0 downgraded** — the arama trap named below did not fire, checked via a full lockfile
  name/version diff spanning the whole change rather than assumed. `rusqlite` 0.39.0 → 0.40.2 needed
  zero Rust code changes; what moved is bundled SQLite `3.51.3` → `3.53.2` (`libsqlite3-sys` 0.37.0
  → 0.38.2) under the durable audit store, and RFC-047's own corruption fixtures (487 + 4 + 746,
  three consecutive green runs) are the acceptance suite for that engine change — nothing else in
  this project would have noticed a difference in how SQLite reports a damaged file. The one open
  risk — whether a store written by 3.53 survives a downgrade back to 3.51 — was checked directly,
  through a permanent pair of examples kept for exactly this (`response 374 R2`:
  `crates/tekstide-core/examples/audit_store_cross_version_{write,read}.rs`, since this check
  recurs at every future `rusqlite` minor and a one-time result would have to be rebuilt from
  prose): a store written under 0.40.2/3.53.2 opened and read back cleanly under 0.39.0/3.51.3, and
  the reverse direction also succeeded. `NOTICE` (root and `crates/tekstide-core`) and
  `CHANGELOG.md`'s `0.18.0` entry carry the resolved versions. Handoff:
  `handoffs/dependency-currency-0.18.md`. Original scoping note follows.

  **Measured 2026-09-02, scheduled as one slice after RFC-047 closes.**
  Prompted by the owner asking whether updating to a dependency's latest is easy. Measured with
  `cargo update --dry-run`, not estimated.

  **63 in-semver updates available** (patch/minor across the transitive tree — `uuid` 1.23.4→1.26.0,
  `thiserror` 2.0.19→2.0.20, `zvariant_utils` 3.5.0→4.2.0 internally, and 60 more). These need no
  manifest change; `cargo update` plus the three-run gate is the whole job. Low risk, and the
  release checklist's existing gate is exactly the right instrument.

  **One dependency is held back by a breaking bump: `rusqlite` 0.39.0 → 0.40.2.** It is the only
  `Unchanged ... (available: ...)` line in the whole tree, and it needs a `Cargo.toml` edit plus
  whatever API changes 0.40 brings.

  **Do it after RFC-047, not during — the timing is the decision.** `rusqlite` is the audit store's
  engine, and RFC-047 is at this moment rewriting how that store detects corruption, quarantines an
  unreadable database, and recovers. Bumping the engine underneath an in-flight corruption-recovery
  RFC would mean any behaviour change arrives entangled with our own, and the tests that would tell
  them apart are the ones still being written. Afterwards those same tests become the gate that
  makes the bump cheap to verify — `recover()`/`resume()`, the quarantine-path assertions, and the
  corruption fixtures are a better `rusqlite` acceptance suite than anything we would write for the
  bump itself.

  **A trap this slice can walk into, from arama via snora (2026-09-06).** A `cargo update` that makes
  a lockfile **shrink** can re-resolve a transitive dependency *downward*. arama hit it upgrading
  across snora 0.41→0.42: `gpu-allocator` pulled `windows` to 0.56 while `wgpu-hal` still required
  0.58 — ten compile errors, **Windows only, invisible on Linux.** `cargo update -p gpu-allocator`
  fixes it.

  **We are exposed to the mechanism even though we are Linux-only.** `Cargo.lock` records every
  platform, and ours carries `gpu-allocator 0.27.0` plus 29 `windows*` crates via `iced` → `wgpu`.
  Our own CI compiles none of them, so a downward re-resolution introduced by the 63-update
  `cargo update` above would be **completely silent here and would surface only at M14**, when
  Windows support arrives and nobody is looking at a dependency bump from months earlier. Check the
  lockfile diff for downgrades — not only additions — before accepting that update, and note that
  "the tests passed" cannot speak for a platform we do not build.

  **Re-measured 2026-09-10 against released `0.17.0`, and the shape changed.** `rusqlite` 0.40.2
  needs **zero Rust code changes** — it builds clean and the whole gate passes. The bump is not an
  API migration at all. What it actually carries is **bundled SQLite 3.51.3 → 3.53.2**
  (`libsqlite3-sys` 0.37.0 → 0.38.2): a storage engine two minors newer under a durable audit store,
  which `cargo build` cannot see. The `cargo update` half measured 69 upgraded, 1 added, 0 removed,
  **0 downgraded** — the arama trap did not fire on this update, checked rather than assumed.
  Scoped as `handoffs/dependency-currency-0.18.md`, which carries the one risk still open: whether a
  store written by 3.53 can be read by 3.51 after a user downgrades.

  **`iced` needs nothing.** 0.14 is current; no newer major exists. We declare
  `features = ["tokio", "advanced"]` at the workspace root and use neither `canvas` nor `svg`, so
  the transitive-feature breakage in snora's 0.42.0 letter has no analogue here — and we do not
  depend on snora at all.

- **The reachability audit: results.** Scheduled 2026-08-17 (`rfcs/handoffs/reachability-audit.md`) after RFC-022 found two real shipped defects the moment `open_surface` got its first reader — dormant state is not merely untested, it is actively corrupting, because nothing audits its writers until something finally reads it.

  **Methodology, per the handoff's own instruction, not a grep.** `#[deprecated(note = "reachability-audit")]` on 132 candidate state-changing `pub fn`s across `tekstide-core` (accessors and constructors excluded — "not every `pub fn`, only operations that create, mutate, decide, grant, launch, or persist"), then `cargo build -p tekstide` (library + binary only, test code never compiles, so a test caller can never count). Every deprecation warning names a real call site; markers reverted afterward, `git diff --stat` confirmed empty. **Caught two bugs in this method while running it** (worth recording so a repeat does not relearn them): a leading-whitespace bug in an early name-extraction pass produced false zero-caller results across the board, and a glob-exclusion bug (`*/tests/*` does not match multi-level paths like `audit/tests/integration.rs` — needs `**/tests/**`) inflated a secondary heuristic check with test-file matches before being caught and corrected.

  **28 of 132 reachable** — a genuine production call site in `crates/tekstide/src`, mostly `ApplicationShell`'s and `AppState`'s own facade methods plus RFC-022's approval/terminal plumbing. Not listed individually here; they are the ones already known to work.

  **104 of 132 dormant** — zero call sites in `crates/tekstide/src`. Of those, a secondary (heuristic, not compiler-verified) check found **30 with zero callers anywhere in `tekstide-core` either** — genuinely unreachable at every layer, not merely wrapped behind an already-reachable higher-level function. **30 is a lower bound on true orphans, not a count**: the other 74 are called by *something* else in `tekstide-core`, and a function called only by another dormant function is still dormant — this pass did not trace those 74 call chains to their own root, so some unknown number of them may turn out to be orphaned two (or more) layers deep rather than reachable (most are plausibly legitimate internal layering — e.g. `ProjectSession::launch_agent_run_with_runtime` is dormant-by-direct-call only because `AppState::launch_agent_run_with_runtime`, which *is* reachable, delegates to it — not a gap — but this pass did not confirm that reasoning for all 74). **Not traced further in this pass — a real limit of what one audit sitting can verify, disclosed rather than guessed at.** Read the 30 below as a floor, not the whole answer.

  **The 30 true orphans, with what a user consequently cannot do:**

  | Capability | Module | Consequence |
  |---|---|---|
  | `grant_project_trust` / `revoke_project_trust` | `audit::integration` | **Discharged 2026-08-17 by RFC-032** — see this file's "Workspace trust is a one-state machine" entry above for the full record. Already known (2026-08-16): no project could ever leave `Restricted` mode; both now have real, reachable production callers. |
  | `switch_active_project` | `app` | Already known (RFC-022): no way to switch which project is active in a session. |
  | `add_detected_generated_change_set` | `project::session` | Already known (item 5, re-verified): a generated change is never attached to a project session in production. **Scheduled 2026-08-17** (`handoffs/change-detection-wiring.md`) as the next theme, after `0.10.0` made agent-run launch reachable and left "see what it changed" as the last structural gap. **Scoping it surfaced a defect that would have made the wiring useless**: `scan_filesystem` has *no* ignore model — it walks `.git/`, `target/`, `node_modules/` — while `FileExplorerScanPolicy::linux_mvp` in the same crate already collapses exactly those three. With `max_entries: 4096`, a real project truncates almost immediately, and `detect_filesystem_changes` returns an **empty** `changed_paths` on any non-`Complete` status. Wired as-is it would have reported "no changes" for every real project, forever. **Measured 2026-08-17 on this repository** rather than left as reasoning (the original claim here was asserted without a number): **64,415 entries** walked in full, **1,506** after the three exclusions — ~15× over the cap, to comfortably under it. Slice A (`51b65bd`) closed the divergence with one shared `IGNORED_DIRECTORY_NAMES` constant. **Review response 251 found two follow-ups, both addressed before Slice C**: (1) the shared list was applied by *name* to any entry, not just directories, so a file or symlink named `target`/`.git`/`node_modules` was silently invisible to change detection the same way the real directory is — fixed to match the explorer's directory-only rule. (2) Excluding `.git/` is the right default (62,000 of the 64,415 entries measured above are inside it) but is a **known supervision blind spot**: an agent writing `.git/hooks/pre-commit` or editing `.git/config` will never show up in change review, and the explorer collapses `.git/` too, so there is no second route by which a user would notice. Whether Tekstide should watch a narrow, high-consequence subset of `.git/` (`.git/hooks/`, `.git/config`) is an open question, not scoped here. Slice C's own description must say "changed outside VCS metadata, build output, and package caches," not "what the agent changed" unqualified — this project has overstated reachability twice before in this same shape. **Slice C landed 2026-08-18**: `add_detected_generated_change_set` now has a real production caller. `attempt_agent_run_launch_with_profile` captures a real filesystem baseline at launch; `record_terminal_exit`, extended to look up and transition the owning `AgentRun`'s status (`ProjectSession::apply_agent_terminal_outcome`, `pub(crate)` with zero callers until this slice), runs detection against that baseline once the run's terminal exits and calls `add_detected_generated_change_set` for real. `max_entries` set explicitly to `16,384` per response 252's D4 decision, not inherited from `default()`'s `4,096`. Proven end to end from a real `Managed` launch, a real file write, a real socket-delivered approval decision, and a real process exit polled through the real `TerminalWoke` handler — not a dispatched command. **Makes a real `ChangeSet` buildable in production, still not diff review reachable** — RFC-020's own surface renders nothing. `max_changed_paths` and truncation-as-no-changes (D2) remain Slice D's. **Slice D landed 2026-08-18.** Review response 258 accepted Slice C and raised three items, addressed here: (1) **the launch/capture race, closed rather than shrunk** — the baseline is now captured *before* `launch_agent_run_with_runtime` spawns the process, not merely "as early as possible after," since a filesystem scan is not atomic with respect to a concurrent writer and a file modified mid-scan could have read as unchanged forever; `agent_run_id` is assigned onto the pre-captured baseline the moment it exists, which is what `detected_change_association`'s exact-match Strong-association check needs. (2) **D3's long-session question, unaddressed in the Slice C report, is a real, disclosed limitation, not a fixed one**: an interactive session left running for hours produces no change information until it exits — that is the only completion trigger this wiring has, deliberately, since a mid-run trigger is a real feature (polling cost, what "since when" means) that belongs with RFC-020, not built here. (3) **The captured baseline does not survive the application** — `agent_run_change_baselines` is an in-memory `HashMap` on GUI `State`; if Tekstide exits while a run is live, the baseline is gone and that run's eventual exit produces no `ChangeSet`, silently, from the outside indistinguishable from "the agent changed nothing." Bounded by `agent_run_limit` (not a leak), but a real gap. **D2 itself**: `state.agent_run_change_detection_status: HashMap<AgentRunId, ChangeDetectionStatus>` now records every detection attempt's real status, whether or not a `ChangeSet` results — the reason it exists is that `project.change_sets()` alone cannot tell "this run's changes are unknown, the scan was truncated" apart from "this run genuinely touched nothing," since both produce zero entries. Proven directly: one hand-crafted `Partial` baseline and one genuinely clean real run, in the same test, asserting both produce no `ChangeSet` **and** that their recorded statuses differ — ablated (temporarily removing the recording call) to confirm the test fails without it. No renderer reads this map yet — RFC-020 still does not exist — this is the data being honest before one does. **The open question above — whether to watch a narrow subset of `.git/` — is resolved: RFC-035 PR-035-A (`0.14.0`) decided yes, `.git/hooks/` and `.git/config` specifically, and built it.** `core.hooksPath` redirects are deliberately not followed to their target, recorded as its own, separate deferral rather than folded into this one. |
  | `set_resource_limits` | `project::session` | **New.** No code path, anywhere, can change a project's resource limits after creation — every limit this project has spent real design effort tuning (`approval_request_limit`, `agent_run_approval_limit`, `approval_history_limit`, `terminal_session_limit`, and the rest) is fixed forever at whatever `ProjectResourceLimits::default()` produces. Not user-configurable, not project-specific, not overridable by anything shipped. |
  | `runtime::terminal::launch::resize` | `runtime::terminal::launch` | **Discharged 2026-08-17 (`rfcs/handoffs/terminal-resize.md`, accepted, review request 244).** At the time of this audit, no code anywhere called terminal resize -- `ROWS`/`COLS` were fixed constants shared by the spawned PTY's dimensions and the rendered grid, so every terminal was permanently 24×80 regardless of window size. `resize`/`resize_master` now have real callers on both paths that matter: `shell.rs` subscribes to `iced::window::resize_events()` for live drags, and separately queries the real window size once via `iced::window::open_events()`/`iced::window::size` and re-applies it from both production pane-launch call sites, so a pane launched before the user ever drags the window (the common case) is sized immediately rather than stuck at the default -- the gap the first review pass (request 243) found and the second (request 244) closed. Every trigger computes rows/cols the same way and applies them through the single `TerminalPane::resize` that updates the PTY, the emulator grid, and the pane's own stored size together. See the handoff's own closeout section for the full review-gate evidence and the one disclosed, reading-verified-not-run seam (`WindowOpened` → `window::size` → `WindowResized`). |
  | `runtime::terminal::termination::request_terminate` | `runtime::terminal::termination` | **New.** No code explicitly requests a terminal's termination through this API — whatever *does* end a terminal session goes through process exit or `Drop`, not an explicit terminate request; there may be no way to kill a hung terminal from the GUI. Worth checking against `SafeCloseDialog`'s own termination path specifically, not assumed. |
  | `purge_project_records` / `purge_all_records` | `audit::integration` | **New.** No user can ever purge audit records, at any granularity. RFC-013's own purge machinery has no GUI trigger. |
  | `purge_agent_run_transcripts` / `purge_project_transcripts` | `project::session` | **New.** Same shape, narrower granularity — RFC-011's retention/purge model has no route at the agent-run or project transcript level either. |
  | `resume` / `recover` (audit recovery) | `audit::recovery` | **New.** Interrupted-migration recovery has no GUI trigger — if the audit database is left mid-migration, nothing in the shipped app resumes or offers to resume it. |
  | `set_viewport` | `content::document` | **New.** No GUI scrolling mechanism ever sets a document's viewport — the editor, as shipped, has no scrolling. |
  | `set_git_summary` | `project::session` | **New, and the getter (`git_summary()`) also has zero readers anywhere in `crates/tekstide/src`, tests included** — the `open_surface` shape exactly. A project's git status is never actually populated for display; `ProjectBoardRow.branch_status` is plausibly always its placeholder value, never real git state, matching what `board.rs`'s own tests already hint at ("no process probe") without this audit's confirmation that the data path is entirely absent. |
  | `set_warning_state` | `project::session` | **New, partial.** Only `warning_state.has_risk_warning()` leaks into `runtime_summary` (which *is* reachable, via `project_board.rs`); the rest of `ProjectWarningState` is never read anywhere in `crates/tekstide/src`. |
  | `decide_with_edited_argv` | `approval::coordinator` | **New.** The approval dialog only ever offers Approve-once or Reject — RFC-021's protocol supports an edited-and-approved decision, but nothing in the shipped GUI can produce one. A disclosed scope choice already (the dialog's own `ApprovalDialogButton` has two variants), now confirmed as the reason by the audit rather than assumed. |
  | `accept_proposal` | `approval::channel` | Superseded, not orphaned: production exclusively uses `serve_concurrently`'s own internal accept loop. The single-connection method predates it and is retained for tests. Not a capability gap. |
  | `shutdown` (explicit) | `approval::channel` | Superseded, not orphaned: production relies on `ServeShutdown`'s own `Drop`, never an explicit non-drop shutdown call. Not a capability gap. |
  | `launch_managed_agent_run` / `apply_managed_agent_terminal_outcome` | `audit::integration` | **New.** A second, fully-audited "launch a Managed run" entry point exists alongside the one actually used (`AppState`/`ProjectSession::launch_agent_run_with_runtime`) — parallel APIs, only one wired. Worth understanding why two exist before treating this as simple dead code. |
  | `open_project_text_document` / `save_project_text_document` | `audit::integration` | **New.** Same parallel-API shape as the launch pair above, for document open/save. |
  | `add_agent_run` | `project::session` | **New.** Real launches attach an `AgentRun` via a direct internal push, not this public method — an orphaned, parallel attachment path. |
  | `add_transcript` | `project::session` | **New.** Same parallel-attachment shape as `add_agent_run`. |
  | `record_terminal_transcript_write_summary` | `project::session` | **New.** A neighbor of the (dormant-from-GUI-but-internally-called) `record_transcript_write_summary` — not traced further to confirm whether the neighbor's own reachability differs. |
  | `transition_change_set_review_state` | `project::session` | **New.** No GUI lets a user mark a generated change set reviewed, accepted, or rejected — RFC-012's review workflow has no route. **Narrower since 2026-08-18**: `add_detected_generated_change_set` now has a real production caller (`change-detection-wiring` Slice C) and can populate a real, non-empty list — this gap is specifically the missing *review* route on top of it, not "nothing exists to review" any more. |
  | `add_audit_event` | `project::session` | **New, likely benign.** A generic audit-event attachment path; production goes through `AuditCoordinator`'s own dedicated `record_*` methods instead. Plausibly an unused generic entry point rather than a gap, not confirmed either way. |
  | `add_approval` | `domain::agent` (`AgentRun`) | **New, likely benign.** A domain-level attachment method; approvals plausibly reach `AgentRun` bookkeeping through `ProjectSession`'s own route instead. Not confirmed either way. |
  | `set_runtime_summary` | `project::session` | **Audit candidate-list error, not a finding.** `#[cfg(test)]`-gated — not part of the real production API at all, so "dormant" is meaningless for it. Included here only so the correction is on the record rather than silently dropped. |

  **Not done in this pass, and why**: fixing any of the above (out of scope — "do not fix anything you find," per the handoff); tracing the 74 non-true-orphan dormant functions' own call chains to their root (a second pass's work, not this one's); auditing `crates/tekstide`'s own public surface against `tekstide-core`'s consumption of it (the handoff's own stated scope was one direction only).

  **Priority, per response 240's own re-ordering** (not simply "highest consequence first" — weighted by what a real user can reach today):

  1. **`resize`** — **discharged 2026-08-17**, see the row above. Was small and well-defined
     once the severity was pinned to "permanently 24×80," not a corruption risk; is now a real
     caller at both launch and live-resize, accepted with full review-gate evidence.
  2. **Trust granting** (`grant_project_trust`) — **discharged 2026-08-17 by RFC-032**, see the
     row above. Was the RFC-sized priority ahead of everything else this audit found, and the
     single blocker on the whole agent-run chain; is now a real, reachable production caller
     with full review-gate evidence, proven end to end from a real key event.
  3. **`set_resource_limits`** — fold into RFC-023 (Configuration System) rather than fixing
     standalone, since a real configuration surface is where this setter belongs anyway, and
     confirms RFC-023's own scope is larger than "a file format and a parser": the setter it
     would need to drive has never been wired at all. Any doc comment elsewhere claiming a
     limit is already per-project configurable is currently false and worth a grep when this
     is picked up.

  Purge and audit-recovery are already disclosed elsewhere as absent (known gaps, not
  surprises), so they can wait behind the three above.

- **Change Review's file-row list can collapse to zero visible height at a short window.**
  Found live during RFC-042's own re-verification at a 380px window (response 331/332):
  `assemble_change_review_layout`'s file-row region shares remaining vertical space with the
  content region via `FillPortion`, and when little space is left, the file-row list gets none —
  not scrolled, not clipped, simply absent, so a user cannot tell the change set has any files at
  all. Not a correctness issue (D1's own invariant — content is never shown without the claim
  that qualifies it — still holds) and not required for RFC-042's own acceptance; flagged by the
  reviewer as worth a `min_height` or a one-row floor whenever the next change-review slice is
  scoped.

- **Should the audit store record a user's decision about generated code?** RFC-034's own D0
  amendment: a review decision (`Accepted`/`Rejected`) is session-scoped and unaudited by design
  for `0.15.0` — no thirteenth `AuditEventFamily` was invented for it, since that changes what the
  audit store is *for* (today every family records a security boundary crossed, refused, or
  authorised; none records a preference), and that argument deserves its own RFC rather than
  riding in on a button. Restated here as its own entry, not only inside RFC-034's own Amendment
  text, so whoever next touches change review or the audit schema finds it without having to
  reread that RFC first.

- **The explorer lists `.git` as an ordinary collapsed directory, and RFC-030 makes that read
  oddly now.** Predates RFC-030 (RFC-006's own `IGNORED_DIRECTORY_NAMES` collapse, unrelated to
  Git integration) and is not RFC-030's to fix — noted at review 414 while reviewing REQ-GIT-003's
  live capture (`[DIR] .git (collapsed)` visible in
  `rfcs/handoffs/030-git-integration/evidence/02-explorer-per-file-git-status-badges.png`). Now
  that Tekstide can read a project's own Git state, the explorer also knows this specific
  directory is the repository's own metadata store — the one folder a user is never trying to
  browse into, as opposed to every other collapsed directory (`node_modules`, `target`), which a
  user might genuinely want to expand. Worth a distinct rendering (or simply omitting it) the next
  time the explorer's collapse behaviour is touched; not worth its own RFC.

## Milestone Roadmap

See [`../ROADMAP.md`](../ROADMAP.md) for the milestone schedule, and [`delivery-plan.md`](./delivery-plan.md) for the ordered RFC queue, requirements gap analysis, and developer pick-up workflow.

## Distribution and installation — owner's proposal, 2026-10-08, assessed

**Superseded in part, 2026-11-22: the owner dropped AUR packaging and named Flathub as the
alternative.** The AUR half of this section is history now, and the scope note it produced
(`aur-ci-publishing.md`) is withdrawn. Nothing was ever published to the AUR — both names were
booked with placeholder content and deleted on 2026-11-12 — so no install path a user has ever used
is affected. The replacement is assessed in
[`flathub-distribution-assessment.md`](./handoffs/flathub-distribution-assessment.md), with two findings the
owner must weigh before it is scoped: Flathub's rejection of "overly permissive configurations"
against this product's need for host-spawn and host-filesystem access, and Flathub's own policy that
a manifest may not be AI-generated or AI-assisted — which would make that artefact the owner's to
author alone. The embedded-auto-updater idea's own disposition in this section is unchanged.

Four ideas from the owner: a cross-platform one-liner installer, AUR packaging, an embedded
auto-updater, and a small landing page. **Most of this is already scheduled**: RFC-029
(*Documentation, CI, and Release Automation*, M14, `0.35.0`+) owns CI gates, a build matrix and
release automation, and there is precedent for pulling a slice of it forward — minimal user
documentation was pulled from RFC-029 to M9 at the owner's direction.

**The facts this rests on.** Installation today is `cargo install tekstide`: a Rust toolchain and a
multi-minute compile. `README.md` says *"Linux only. There is no evidence for any other platform."*
RFC-028 (cross-platform) is queued and unstarted. CI is `docs.yml` alone — **this project has no
build CI, no test CI and no release artifacts**; every gate is run by hand, by the dev team and by
the reviewer.

**1. AUR packaging — the cheapest and the best fit, recommended first.** A `PKGBUILD` needs no
release pipeline: it can build from the crates.io tarball or a git tag. Distro packaging is the
idiomatic install for the audience this product actually has. One constraint it imposes, which
decides idea 3: **a packaged binary must never rewrite itself.**

**2. Prebuilt binaries are the real win; the one-liner is the smaller half.** What costs a user
today is the toolchain and the compile, not the length of the command. Binaries attached to a
tagged release, with published checksums, remove that — and need the first build/release CI this
project has had. On `curl | sh`: it executes remote code with the user's privileges, which sits
badly beside a product whose posture is local-first, trust-gated and audited. If it is offered, the
**verified form** — download, check the published checksum, then run — is what the README should
show first. **The cross-platform half is blocked** regardless: there is nothing to install on macOS
or Windows until RFC-028.

**3. An embedded auto-updater — recommended against.** It is the largest attack surface the product
could add: code that fetches and executes new code with the user's privileges. It conflicts with
distro packaging, where a self-rewriting binary breaks package integrity. It conflicts with
`cargo install`, where cargo owns the binary. And it would introduce this product's **first outbound
network dependency**, which `local-data-and-privacy.md` would then have to document — an update
check reveals that someone runs Tekstide, and when. If the convenience is wanted, the far cheaper
form is an update *notification* that only tells the user and leaves the install to their package
manager; still a network call, so opt-in and documented.

**4. A landing page — cheap, useful, and a truth surface.** It belongs under the same discipline as
the book: it must carry the Linux-only statement and the no-screen-reader statement, and must not
imply a platform or a capability that does not exist. Marketing copy drifting from the product is
the same defect class as a stale book page, and this project has spent many reviews on that.

**Decided 2026-10-08 (owner).** All of it waits for **M14**, and nothing is pulled forward.
RFC-029's own scope line now names AUR packaging, the installer script and the landing page, since
a build matrix produces artifacts but names no channel. The cross-platform half of the installer
depends on RFC-028, which is M14 too, so the sequencing already works.

**The auto-updater is replaced by a user-clicked "Check for updates" — the owner's own
counter-proposal, and a better one.** It removes everything the objection was about: no background
traffic, no self-rewriting binary, so no conflict with AUR or `cargo install`, and no path that
executes fetched code. It is still this product's **first outbound network request**, so it is a
product feature with its own decisions, not release tooling, and it does not belong inside RFC-029:

- **Ask crates.io**, where the product is actually published. No endpoint to stand up, no server to
  run, and the authoritative answer.
- **Report, never install.** It names the installed version and the latest one. It must not guess
  how the user installed — telling an AUR user to `cargo install` would be wrong — so it offers a
  link, not a command.
- **A failed check says it failed.** No network, a timeout or a proxy must never render as "you are
  up to date". This project has spent many reviews on exactly that distinction.
- **It never nags.** No startup check, no periodic check, no badge. It happens when the button is
  pressed and not otherwise — which is the whole reason it is defensible.
- **`local-data-and-privacy.md` documents it**: what the request reveals (that someone runs
  Tekstide, when, from which address) and that nothing else is sent.

Scheduled with M14, where it is worth having — a check for updates matters once updating is easy.
**Reserved as RFC-070 on 2026-10-12**, when the owner scoped M14.

**Addendum, 2026-10-12 — the Microsoft Store makes the "never guess how they installed" point
sharper, not softer.** The owner intends to publish on the Store as well as AUR. A Store-installed
application is updated *by the Store*; an AUR one by the package manager; a `cargo install` one by
cargo. So there are now at least three right answers and no way to infer which applies — which is
the argument for a link rather than a command, already made above, now with a concrete third case.
Whether the build can know its own channel at compile time is a decision for RFC-070, not an
assumption to carry into it.

## Confirming a project close with an unsaved file kills its terminals and does not close it

**Fixed by RFC-066, implemented and closed 2026-10-09 (`0.32.0` candidate).** Kept below as the
original finding, not rewritten to match the fix — see `rfcs/done/066-a-refused-close-must-not-
have-already-terminated.md`'s own *Closed* section for what actually shipped: the ordering fixed
(D1), the dialog refuses up front with no confirm button rather than a post-hoc message (D3,
decided on acceptance), and a third face found during planning — the audit store recording a
refused close as `Closed` — fixed too (Amendment 1, D10).

**Found at review 485 by the dev team (the close half) and traced at review 489 by the reviewer (the
terminal half). Live in `0.30.0`. Owed as "I will raise it separately"; this is that.**

The chain, read in the code and not yet reproduced live:

1. A dirty document makes `assess_close` push a `DirtyFile` reason
   (`core/src/close.rs`), so the assessment is not `SafeToClose`.
2. The GUI shows the close modal, and the user confirms.
3. `apply_project_close_confirmation` (`tekstide/src/shell.rs`) runs
   **`terminate_project_live_work` first** — which collects every live terminal session and
   terminates it — and only then calls `close_project`.
4. `close_project` re-assesses, still finds the dirty file, and **returns without closing**.
5. The modal was already dismissed by `Message::ModalActivate`.

**So: the user confirms a close, their running shells are killed, the project stays open, and
nothing says why.** The work destroyed is real and unrecoverable — a terminal session is not a
buffer; there is no record of it to offer back.

The code already names half of this against itself: *"If `close_project` still refused ... the
project stays open ... a known, disclosed limitation ... rather than a forced bypass of the
assessment."* **The disclosed half is the silence. The undisclosed half is that the termination has
already happened by then**, so the choice is not between closing and doing nothing — it is between
closing and destroying the live work without closing.

**Refusing to force the close is right**, and nothing here argues for bypassing the assessment. The
defect is the ordering and the silence: live work must not be terminated until the close is known to
be going ahead, and a refused close must say so.

**Severity: this is the same shape as the defect RFC-065's first slice repaired** — ordinary use,
silent loss, shipping now. It is not RFC-027's, and RFC-058 (`0.32.0`, *A Project Held By One
Process*) is a different subject. Recommended to the owner as its own small RFC, scheduled ahead of
or alongside `0.32.0`.

## RFC-063 (`iced_selector`) has a named motivating case now — review 492

**The gap, stated precisely, because "GUI verification" is too vague to schedule against.**

This project's established pattern is to factor a view's text into a pure function and test that —
*"Factored out of [`view`] ... directly testable without `iced`"*, in `surface/editor.rs` and
everywhere else. It exists because an `iced` view tree cannot be queried, so the function is the
only testable seam.

**Every test written that way proves the text is produced, never that the view places it.** Shown
at review 492, not argued: `recovery_offer_header_includes_the_no_undo_history_notice` asserts the
two header lines the recovery offer renders. I ablated the **view's own push** of the second line,
replacing it with an empty string — **the test still passed.** The dev team's reasoning that
nothing sits between computing and pushing is true today and held by nothing.

So for every line function in this codebase:

- **What is proven:** the catalog resolves, and the function returns the right text.
- **What is not:** that any view places it, or that a later edit cannot silently drop it.
- **What closes it once:** a live capture. **What would hold it:** RFC-063.

The risk document's §3 row 10 (*the offer must say recovered buffers come back without undo
history*) is the first requirement in this project whose proof rests entirely on that gap, which is
what makes it worth naming here rather than leaving as a general unease.

## A user cannot remove a recent project, so the list only grows — found 2026-10-09

`remove_recent_project` exists in `core/src/app.rs` and its own doc says *"Nothing calls this today,
and no control is added for it (RFC-036)."* RFC-036 (*Dormant Capability Closure*, closed
2026-08-28) decided each orphan once, and this one was decided **keep, do not surface**. The
consequence was not visible then and is now: **the recent-projects list can only grow, and nothing
inside the product can prune it.**

Found because the owner's own real list had accumulated **17 dead throwaway projects out of 19**,
every one of them written by an agent launching the real application for a live capture without an
isolated `XDG_STATE_HOME`. Two carried U+202E right-to-left-override names from past untrusted-text
work, which render deceptively wherever the list is drawn.

**The capture half is already fixed** — captures now use a throwaway state directory, and the rule
is recorded. **The product half is not**: a user who opens a folder once still has it in their
Project Board forever, with no way to say otherwise.

**Not scheduled, and the residue is not ours to clean.** The owner ruled on 2026-10-09 that those
entries belong to the agent that created them — *"you must ask dev team, the owner of the lines,
first"* — which is the same principle as the product's own *"a file Tekstide did not write is never
deleted."* Recorded here so RFC-036's decision can be revisited with its cost known, not so anyone
tidies a list behind its author's back.

## An audit write can be rejected by SQLite and silently dropped — found 2026-10-09 (review 503)

**The instance is fixed. The class is not, and it is invisible by construction.**

RFC-066 PR-066-B added a `SafeCloseDecision::Blocked` write, plumbed correctly at the Rust level
with `valid_safe_close` updated to accept it — and it produced **zero** audit records. The
`safe_close_decision` family's own SQL `CHECK` constraint, baked into the table DDL, had no branch
admitting `outcome = 'blocked'`. SQLite rejected the insert, and **`append_observation`'s
best-effort design swallowed the error exactly as it would in production.** The Rust validator
agreeing was necessary and not sufficient.

**Why this is a class.** There are **52 `CHECK` constraints** in `audit/schema.rs` and **no test
anywhere asserts that a given family and outcome actually lands in the store** — checked, not
assumed. Any future producer whose outcome string the DDL does not admit fails the same way: it
passes review, passes the Rust validator, writes nothing, and says nothing. For a product whose
audit store is a documented promise in `local-data-and-privacy.md`, a write that silently does not
happen is the worst shape of failure available.

**It was found only because a checklist demanded a test for this one case** ("nothing pins the
refused case's record today", review 499 planning). Nothing systemic would have caught it.

**The shape of the fix is already in this codebase.** `enumeration_confirms_only_the_closed_list_reads_full_file_content`
(`project/diff/tests.rs`) is the pattern: enumerate the thing, assert the property over all of it.
Here that means every family-and-outcome the Rust side can produce, written to a real store, each
asserted to land. `record.rs` already holds the enumeration — 69 family-to-string arms.

**Not scheduled against a release yet.** Raised to the owner at review 503 as a pre-1.0 item: the
audit store's honesty is a 1.0 promise, and right now nothing checks that it can keep it.

## Two processes creating the audit store for the first time race, and the second loses — found 2026-10-10 (RFC-058 PR-058-B, review 515)

**Closed. Recorded 2026-11-15, by the 2026-11-15 sweep, not by the fix.** Both processes now
succeed, held by `audit::tests::first_creation_race::two_real_processes_racing_to_create_the_store_both_succeed`
— a real two-process test, not a simulation. The finding is kept below as written; it was true
when found.


**A second, separate way the same store can silently fail to open — read beside the finding above,
not folded into it.**

While confirming RFC-058's own D1 ("the audit store already satisfies `REQ-PROJ-009`, do not
duplicate the mechanism"), a test spawning two independent `AuditStore` handles against the same
real sqlite file found that *writers against an established store* really are serialised correctly
— but two processes racing to **create** that store for the first time are not. `AuditStore::
open_internal` reads `storage_path.database_file().exists()` **before either connection opens at
all**; both see `false`, both take the `else` branch, and both call `create_current_schema`, whose
`CREATE_SCHEMA_V3` has no `IF NOT EXISTS` anywhere in it. The second `CREATE TABLE` is correctly
rejected by SQLite — a genuine `AuditStoreError { reason: Io }`, not a busy-timeout matter at all
(a busy timeout makes a connection wait for a lock; it does not make `CREATE TABLE` idempotent, and
by the time either connection would be waiting on anything, the second has already failed).

**Same family as the finding above: a write (here, the store's own creation) can fail and nothing
above it in the stack distinguishes "never happened" from "succeeded elsewhere."** The audit store's
own documented promise in `local-data-and-privacy.md` does not survive this race either.

**Narrower than it sounds, and deliberately not fixed as part of RFC-058.** The audit store is
app-wide, not project-scoped — RFC-058's own `acquire_project_lock` protects one project's
write-sensitive state and could never guard a resource that exists before any project is opened.
A general multi-instance coordination fix is that RFC's own stated non-goal. The shape of a real
fix is ordinary (`CREATE TABLE IF NOT EXISTS`, or a file-level lock held across the `exists()`
check and the create, mirroring RFC-058's own `project_lock` primitive one level up), but it has not
been scheduled.

**Not scheduled against a release yet.** Raised to the owner at review 515 as a pre-1.0 item, read
together with the finding above: both are about the one store this product promises honesty about,
and a reader deciding whether to schedule either should see both.

## Four of the seven release-state claim sites have no check against the changelog — found 2026-10-11 (RFC-058 candidate, review 524)

**Review 522 named seven documents that can claim a version released; review 524's own count found
only three of them are read back against `CHANGELOG.md`'s release state by any test.** Covered:
`CHANGELOG.md`'s own newest section (against `rfcs/handoffs/release-<version>.md`, both directions —
`the_newest_release_status_matches_whether_it_was_actually_published`) and `rfcs/README.md`'s
Handoffs and Implemented rows (against the changelog —
`every_readme_row_agrees_with_the_changelogs_release_state`). **Not covered by any such check:**
`rfcs/delivery-plan.md`'s own register row, both of the closed RFC's own status lines (the top
`Status:` line and its `## Closed` section), and the handoff pack's own frontmatter `status` field.
`delivery-plan.md` is read elsewhere (`every_delivery_plan_row_agrees_with_its_rfc_folder`,
`every_accepted_or_done_rfc_has_a_delivery_plan_row`) but for lifecycle state against the RFC's
folder, never for *release* state against the changelog — a different claim, checked by nothing.

**Why this was found and not fixed here.** `0.34.0`'s own candidate had all seven sites go stale
together (review 522), so a check covering only three would not have caught that specific
incident — `rfcs/README.md`'s two rows were enough on their own. But a future drift that touches
only one of the uncovered four (for instance, a `delivery-plan.md` row edited in isolation while
closing a different RFC) would pass every test that exists today.

**Mitigated by hand in the meantime, not by a test**: `release-checklist.md`'s own
`^(Status:|status:).*[Rr]eleased` sweep (added at review 523, corrected at review 523's own
follow-up) is a manual grep run before every tag, not an automated invariant — it catches the same
class of drift this gap names, but only when someone remembers to run it.

**Not scheduled against a release yet.** Raised at review 524 as a pre-1.0 item, explicitly deferred
rather than folded into `0.34.0`'s own candidate: "a fourth round on a candidate the owner is
waiting on." The shape of a fix is the same pattern `readme_release_state_disagreements` already
establishes for `rfcs/README.md` — read each of the remaining four sites' own publish-state claim
and compare it against `rfcs_named_by_released_sections`/`newest_release_status_disagrees_with_the_publish_record`,
the same two ground truths already built.

**Addendum, found at review 525: "distrusted" is broader than "released," because both ground
truths scrape every `RFC-NNN` a section mentions, not only the one it releases.** The `0.34.0`
entry's own `rfc_ids_the_newest_section_cannot_be_trusted_about` output named *both* RFC-058 (the
release) and RFC-027 (mentioned once, as background for why two windows could write the same
record file) — harmless today, since `rfcs/README.md`'s RFC-027 row was correct throughout, but a
real misdirection waiting on two coincidences: the newest section is in a genuine release/publish
drift window, *and* a different RFC it merely mentions has its own, unrelated stale row in
`rfcs/README.md`. In that case the header would point the reader at the changelog for a row that
really is the problem. `rfcs_named_by_released_sections` has always worked this way (it is not new
at review 524 or 525), so this is not a regression — it is a precision gap the four-site work above
should close at the same time, since both come down to the same underlying question: which RFC a
changelog section *releases*, as against which ones it merely *mentions*. Deciding that once (likely
by reading the version the section's own heading names, from `rfcs/delivery-plan.md`'s own release
column, rather than scanning the body text for every `RFC-` occurrence) serves both gaps.

## A `proposed/` RFC's status claim is unchecked in every register — found 2026-10-11 (RFC-059 scoping)

**`every_delivery_plan_row_agrees_with_its_rfc_folder` has no `"proposed"` arm.** Its match is:

```rust
let stale = match folder.as_str() {
    "done" => claims_unfinished(claim),
    "accepted" => claim.contains("Proposed"),
    _ => false,
};
```

So for an RFC sitting in `rfcs/proposed/`, **nothing is ever stale**. Its register row may claim
*Accepted*, *Implemented and closed*, or a release that never happened, and the check returns
`false` without looking.

**Found by ablation, and the first hypothesis was wrong.** Ablating `rfcs/README.md`'s own row for
RFC-059 to say *"Implemented and closed 2026-10-11"* while the file sat in `proposed/` produced a
full green run — 763 + 22 + 1132, 0 compile errors. The assumption was that `delivery-plan.md`'s
row would be covered where the README's was not; ablating the **plan** row with the identical false
claim was also green. Only then did reading the code show the shared cause. A positive control
confirms the check itself is alive: the same false claim on RFC-058's row, which sits in `done/`,
fails loudly.

**Why it has stayed invisible.** `proposed/` has been empty for most of this project's life — its
own README note says an empty `proposed/` is the correct state — so no row has had the chance to
drift this way. RFC-059 is the first RFC to sit there in some time, which is what exposed it.

**Second half of the same gap: `rfcs/README.md` has no folder check at all.** Its rows are read
against the changelog's *release* state (`every_readme_row_agrees_with_the_changelogs_release_state`)
and never against the folder the RFC file is in, so the README's lifecycle claim is unchecked for
**every** folder, not only `proposed/`.

**Read with the four-site item above.** That one is about release-state claim sites with no check;
this is about lifecycle claim sites with no check. Same shape, same registers, and a fix for either
should decide the other rather than leave a third asymmetry behind.

**Not scheduled against a release.** Raised while scoping RFC-059.

## The audit directory and its own files have no explicit permission mode — found 2026-10-11 (RFC-059 PR-059-A, review 527)

**Pre-existing, not introduced by this slice** — but this slice added a new file to the same
directory with the precedent already in hand and did not follow it. `grep -rn "mode(0o\|
set_permissions\|DirBuilder" crates/tekstide-core/src/audit/` finds nothing in production code: the
audit directory (`fs::create_dir_all(storage_path.audit_dir())`, `store.rs`), the database file
itself, and the new `<audit_dir>/.create.lock` (`lock_creation_section`, `store.rs`, RFC-059) are
all created with whatever the process umask leaves — typically world-readable.

RFC-058's own `project_lock` module sets `0o700` on its directory and `0o600` on the lock file
explicitly, at creation time (not a post-hoc `set_permissions`, which a real bug in that module's
own first draft showed can silently repair a simulated-unreadable directory and mask a genuine
`CannotDecide` case — see `project_lock`'s own doc). The same discipline was available to reuse here
and was not.

**Narrower than it sounds.** The audit store's own records are already non-sensitive by design — no
free-text column, every value an id, an enumerated symbol, or a bounded reference (RFC-059's own
`REQ-SEC-023` argument) — so an unreadable-by-others mode is defense in depth, not a claim this
project currently makes about who can read the database file. The `.create.lock`'s own content (if
any were ever written to it, which `lock_creation_section` does not do) carries nothing either.

**Reviewer addendum, review 528 — the modes, measured rather than inferred, and the case where it
stops being narrow.** On the owner's own machine, `umask 022`:

```
drwx------  ~/.local
drwx------  ~/.local/state
drwxr-xr-x  ~/.local/state/tekstide
drwxr-xr-x  ~/.local/state/tekstide/audit
-rw-r--r--  ~/.local/state/tekstide/audit/audit.sqlite3
```

So the files really are `0644` under `0755` directories, and **the only thing keeping them private
is `~/.local/state` being `0700` — a mode the user's own system set, not one Tekstide chose.** That
matters because `XDG_STATE_HOME` relocation is a supported, documented path: point it at a shared
or world-traversable directory and the audit store becomes world-readable, with nothing in this
product having made a decision about it either way. The "non-sensitive by design" argument above
still holds for the *records*; what leaks is the fact and timing of every trust grant, approval and
refusal, which is metadata about the user rather than about the project.

**Not scheduled against a release.** Raised at review 527 as a pre-1.0 item, deliberately not fixed
in the same slice that found it.

## The audit view's own family and outcome filter lists do not fail to compile when a new variant is added — found 2026-10-11 (RFC-059 PR-059-B)

**Fixed by the same slice, review 530 Required 2 — the reviewer was not willing to leave this
recorded rather than closed.** `family_cycle_index`/`outcome_cycle_index` (`crates/tekstide/src/
shell.rs`) are the real compile-time guard the paragraph below asked for: an exhaustive match (no
wildcard) that fails to compile on a 13th variant, which `cycle_copy` now navigates by directly
instead of a `position()` scan. `all_families_and_outcomes_cover_every_declared_cycle_index_
exactly_once` (`shell/tests.rs`) is the test that then forces `ALL_FAMILIES`/`ALL_OUTCOMES`
themselves to stay in agreement with it. Ablated in a disposable `git worktree`: a planted 13th
family variant fails `family_cycle_index`'s own match to compile, named in the error, with the
main tree never touched.

`crates/tekstide/src/shell.rs`'s `audit_view` module has two compile-time-exhaustive matches
(`family_symbol`, `outcome_symbol` — no wildcard arm, the same discipline `DurableAuditRecordV1::
validate()`'s own `match self.family` already holds this codebase to) and two **separate**,
hand-maintained arrays (`ALL_FAMILIES`, `ALL_OUTCOMES`) that drive the filter buttons' own cycle
order. Adding a thirteenth `AuditEventFamily` forces a new arm in `family_symbol` (a real compile
error) but does **not** force an entry in `ALL_FAMILIES` — the new family is simply unreachable as a
filter until someone notices and extends the array by hand. The identical gap exists for
`AuditOutcome`/`ALL_OUTCOMES`.

**Narrower than it sounds.** A family left out of the cycle list is not hidden from the view: every
record of that family still shows up in the unfiltered list (`filter_family: None`), and still
renders correctly through the same exhaustive `family_symbol` match a row uses. The gap is "cannot
filter down to only this family yet," not "this family's own events are invisible" — the honesty
property PR-059-A exists to protect (every combination lands and comes back from `query`) is
unaffected.

**Not fixed in this slice.** A `const fn` or macro that derives `ALL_FAMILIES` from the same
declaration list `family_symbol`'s match already enumerates would close this properly; doing so for
two four-to-twelve-variant enums felt like more machinery than the gap's own consequence (a filter
button briefly missing an option) justified against this slice's own scope. Worth revisiting if a
13th family or 11th outcome is ever added and this array is not the first thing touched.

## The window sets no Wayland `app_id` — found 2026-10-14, RFC-029's `0.37.0` Run It

`main.rs`'s `iced::application(boot, shell::update, timed_view).title(...).subscription(...)`
builds the window with no `.window(iced::window::Settings { .. })` call at all, so nothing sets
`platform_specific.application_id` (the field Wayland's `xdg_toplevel` surfaces as `app_id`).
Confirmed live during the `0.37.0` release's Run It: `App ID: ""`, window title `Tekstide`.

**Consequence**: no desktop environment or compositor can match the running window to a
`.desktop` entry. Concretely, that means no custom taskbar/dock icon (falls back to a generic
one), no window-manager rule keyed on the app (workspace assignment, floating/tiling exceptions),
and no "pin to taskbar"/"group windows" behaviour a `.desktop`-aware shell would otherwise offer.
Cosmetic, not functional — the application runs identically either way — but it is the kind of
first-impression polish a GUI-first product should not be missing indefinitely.

**True of every release so far, not a regression of `0.37.0`** — Run It is simply the first time
anyone looked at this specific field. Not fixed here: `0.37.0` was already candidate-accepted and
this is new scope, not a correction of anything that release claimed.

**The fix, when someone picks this up**: `iced::window::Settings`'s `platform_specific` field
(`iced::window::settings::PlatformSpecific` on Linux) carries `application_id: String`, set via
`.window(iced::window::Settings { platform_specific: ..., ..Default::default() })` on the
`iced::application(...)` builder in `main.rs`. Confirmed in the locked `iced 0.14.0`: the field
exists at that path, and the plumbing actually reaches Wayland — `iced_winit`'s own conversion
passes it to winit's `with_name` under `#[cfg(feature = "wayland")]`, which is on here (`iced`'s
`default` feature list includes it, and the workspace does not disable defaults). Had that feature
been off, this fix would compile, change nothing, and cost whoever picked it up a day.

**No `.desktop` file exists for either of this product's two distribution channels, and an
`app_id` with nothing matching it is half the fix.** AUR's `PKGBUILD` installs exactly three
things (the binary, `LICENSE`, `NOTICE`) — no `.desktop` entry, no icon. The one-liner installer
is the **harder** case and, since `0.37.0`, the **primary** one: `README.md`'s install section
leads with it and the release record demonstrates it end to end, and `install.sh` installs
exactly one file to `$HOME/.local/bin/tekstide` — its own header says so. A packager's
`install -Dm644` has no equivalent for a user-local install; the installer would need to write a
`~/.local/share/applications/` entry and a `~/.local/share/icons/` path itself, which is more than
a packaging-file line.

**An icon source already exists**: `assets/tekstide-logo.png` (320×320, already used by
`README.md:1`), **but it is 8-bit RGB with no alpha channel** — fine for a README image, wrong for
a desktop icon, which wants transparency and a 16/32/48/128/256 hicolor set. Worth knowing before
writing the `.desktop` file, not after.

## Non-`en` locales silently fail to load outside `cargo install` — found 2026-10-14, review 561

**Closed by RFC-073, shipped in `0.40.0` (2026-11-14). Recorded 2026-11-15, by the sweep.** Every
shipped catalogue is compiled into the binary and the disk path is deleted, not supplemented —
verified on the published artifacts themselves: `Tablica projektu` and `zablokowanych
automatyzacji` are present in both the Linux and macOS release binaries, and no embedded path is
a locales path in either. The finding is kept below as written.


Found while re-running `namcap` during the AUR package's `0.37.0` bump: `makepkg`'s own
packaging-issue check warned `usr/bin/tekstide` "contains reference to `$srcdir`" — a real
runtime dependency, not debug-info leakage (the packaged binary is stripped, and the reference
occurs exactly once, immediately followed by the literal `locales`). The cause: `main.rs`'s
`locales_dir()` is `Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")`, a path baked in at
**build time**. `en` is unaffected — `i18n/catalog.rs` compiles it in with `include_str!`, and
`i18n.rs`'s own `load` returns the compiled-in bundle directly for `SOURCE_LOCALE` without
touching disk — but every other locale goes through `catalog::load_locale_from_disk(locales_dir,
locale)`, so it only resolves if the build directory `locales_dir()` points at still exists on
the machine running the binary.

**Proven, not reasoned — reproduced independently of the finding, not taken on trust.** Built the
AUR package fresh, appended a probe string to the build tree's own `locales/pl.ftl`, and ran the
packaged binary headlessly (`--help` resolves the catalog without opening a window):

```
$ LANG=pl_PL.UTF-8 ./pkg/tekstide/usr/bin/tekstide --help | grep Ctrl+Alt+P
    Ctrl+Alt+P     PROBE-PL-TABLICA
$ mv src src.away   # what a user's machine actually looks like
$ LANG=pl_PL.UTF-8 ./pkg/tekstide/usr/bin/tekstide --help | grep Ctrl+Alt+P
    Ctrl+Alt+P     Project Board
```

The probe is confirmed live while the build directory exists and silently falls back to English
the moment it does not — `resolve_fallback_chain`'s fallback-to-source-bundle behaviour is correct
for a genuinely corrupt locale file, and is the wrong thing to be depending on for every installed
copy of a non-`en` locale.

**This varies by distribution channel, and the channel `README.md` now leads with is the one that
never works:**

| Channel | `locales_dir()` points at | Non-`en` locale |
| --- | --- | --- |
| `cargo install tekstide` | `~/.cargo/registry/src/…/tekstide-0.37.0/locales` — persists after install | works |
| GitHub release binary / the one-liner | CI's own `/home/runner/work/…`, which never exists on a user's machine | silently never loads |
| AUR package | the user's own `makepkg` `srcdir` | works only until they clean their build directory |

**How bad, honestly: not very, today.** `pl.ftl`'s own header says it exists "purely to prove the
pluralization machinery works — not a real translation effort", so no real translation is lost by
this. What is true is narrower than "ships": `pl` exists in the repository and in the published
crate, and whether it resolves at runtime depends entirely on the channel — the table above is the
honest shape, not a count: works under `cargo install`; never from the release binary or the
one-liner, the channel `README.md` now leads with; from an AUR build only until the build
directory is cleaned, which `makepkg -c` or any helper's cache cleanup ends. What would be wrong
*tomorrow* is the first real second locale, which would ship into the exact same hole — silently,
since the fallback never surfaces as an error.

**The fix is not a second file-fetch, the same lesson the `NOTICE` embedding fix already
taught.** Compile every `locales/*.ftl` the way `en` already is (`include_str!`, selected at
runtime by name rather than read from disk) removes the runtime path entirely — which also
removes the `$srcdir` reference `namcap`/`makepkg` flagged, for free.

**One slice with [the queued `--locale`/CLI-parsing item](#cli-entry-point) above, not two**: a
future `--locale pl` flag on a release binary would let a user select a catalog they structurally
cannot have under the current disk-loading design. Not fixed here — scoped, not patched, matching
this slice's own instruction not to fix it in passing.

## `cargo doc` is not in the gate, and 37 warnings already reach docs.rs — found 2026-10-14, review 563

**Corrected 2026-11-12: the 37 warnings are gone, measured rather than assumed.** `cargo doc
--no-deps --workspace` from a clean target directory, with both crates actually documented and not
served from cache, emits **zero** warnings. They were fixed somewhere between 2026-10-14 and
`0.39.0` without this entry being updated — which is the drift this file exists to catch, found
while checking whether RFC-074's own `cargo doc -D warnings` verification step was meetable.

**Corrected again 2026-11-15, and this one is the reviewer's own error.** The sentence here on
2026-11-12 read *"the unaddressed half of this entry stands: `cargo doc` is still not in the gate"*.
**That was false when it was written.** `.github/workflows/ci.yml` has run
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` as a blocking gate step since
`67704ea` (2026-10-14) — the same day this entry was filed, in the same commit that cleared the 37
and 31 warnings. So the entry was closed in full on the day it was opened, and a later reader was
told otherwise for three days. The measurement in the paragraph above was real and checked; the
claim about the gate beside it was asserted from memory and never checked against `ci.yml`, which
is the exact shape this reviewer has required others to avoid. **This entry is fully discharged**:
the warnings are gone and the gate holds them at zero.

Found while checking a doc-comment edit, not sought out. Measured directly, not assumed from the
review that first noticed it:

```
$ cargo doc -p tekstide-core --no-deps 2>&1 | grep -c '^warning'
37
$ cargo doc -p tekstide --no-deps 2>&1 | grep -c '^warning'
31
```

**Corrected, review 573: the first draft said 38 and 32.** `grep -c '^warning'` also matches
cargo's own trailing summary line (`warning: \`tekstide-core\` (lib doc) generated 37 warnings`),
which itself starts with `warning:` — overcounting by exactly one per crate. 37 and 31 are the
real per-site counts.

Most of `tekstide-core`'s are the shape *"public documentation for `add_project_from_path_protected`
links to private item `Self::add_project_session`"* — a doc comment's intra-doc link
(`` [`Self::add_project_session`] ``) pointing at an item rustdoc will not render a page for, since
it is private (here, `pub(crate)`). `tekstide-core` is a published library:
`docs.rs/tekstide-core/0.37.0` renders exactly this rustdoc.

**The link is not dead text — it is a dead link, which is worse, and measured rather than
reasoned about.** Required correction, review 564: the first draft of this entry said the link
renders as unclickable plain text. It does not. `grep -c 'href="struct.AppState.html#method.add_
project_session"' target/doc/tekstide_core/app/struct.AppState.html` returns **1**; `grep -c 'id=
"method.add_project_session"'` on the same page returns **0** — rustdoc emits the anchor `href`
for a private target regardless, but the page the anchor points into never documents that item, so
there is no matching `id` to land on. **A reader of the public API docs clicks what looks like a
normal cross-reference and the page does not move** — no error, no explanation, nothing to
distinguish a broken reference from a page that silently failed to scroll. Confirmed on the
published page too, not only the local build: `docs.rs/tekstide-core/0.37.0/tekstide_core/app/
struct.AppState.html` serves the identical `href` with no matching `id` anywhere on the page.
`tekstide` is `[[bin]]`-only, so its 31 are internal and matter less, but are still real broken
links in a crate this project's own gate otherwise holds to a high standard.

**Nothing in the gate has ever checked this class.** `cargo fmt --check`, `clippy -D warnings`,
`cargo test --doc --workspace` and the invariants all run; `cargo test --doc` executes doctests
and says nothing about whether an intra-doc link resolves. Link-checking is a separate rustdoc
pass (`RUSTDOCFLAGS="-D warnings" cargo doc`), never run.

**Not fixed here, and not added to the gate as-is.** Turning link-resolution warnings into gate
failures with 37 live ones already present would make the very first run red for reasons nobody
just introduced. The adjacent precedent is the quarantine discipline `test-process-leak.md`
already lives by: a known-failing thing is tracked *outside* the blocking gate until it is
actually fixed, not added to the gate pre-broken. **Two-step shape, in order**: clear the existing
warnings in a slice of their own first (re-point each link at a real public item, or drop the ones
that cannot have one), then add the `RUSTDOCFLAGS="-D warnings"` gate step once the count is
genuinely zero, so it cannot silently regrow afterward.

**Closed, 2026-10-14, review 572's own follow-up.** Both steps done. Every warning was read
individually, not pattern-matched: genuine renames got the correct path re-pointed (e.g.
`config::model.rs`'s stale `crate::agent::profile::AiCliProfile` corrected to its real re-exported
location, `crate::agent::AiCliProfile`; `shell.rs`'s `save_all_active_project_documents` corrected
to the real `save_all_active_project_text_documents`); links to genuinely private (`pub(crate)`,
`pub(super)`, or bare-private) items had their brackets stripped to plain backtick text, since no
public target exists for them to reach; and four references (`ExplorerRow`, `visible_rows`,
`sidebar_label`, `tab_active_style`) named functions or types that no longer exist under those
names at all — said so in place rather than guessing a replacement, per this entry's own
instruction not to invent a target. `cargo doc -p tekstide-core --no-deps` and
`cargo doc -p tekstide --no-deps` both confirmed at **0 warnings**, from a clean `target/doc`, not
a cached one. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` added to `ci.yml` as its
own step, and ablated before trusting it: reintroduced one of the original broken links, confirmed
the step fails naming the exact file and line, reverted, confirmed green again.

## Keeping a process running after its project closes: a real detach model — recorded 2026-12-07 (review 739)

Closing a project ends everything its terminals started (RFC-043 D1). Since the owner's decision of
2026-12-07, **the documented way to keep something running is to run it outside Tekstide's
terminals.** `nohup` and `disown` do not leave the session, and `setsid` is a limit, not advice.

**The finally clean end state is a detach model:** the user chooses, in the product, to keep a
process running; Tekstide keeps owning it, shows it, and reattaches to it when the project is
reopened. *What closing a project must not lose* §4a names exactly this as the condition for ever
offering "close but leave it running": something that still owns those processes and can reattach
to them. **Not scheduled.** It is a large feature (ownership across restarts, reattaching a PTY, the
audit trail, what an AI agent may do with it), and it gets its own RFC when the owner scopes it.
