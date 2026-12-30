---
title: "Open items for the owner"
status: "**Kept by the reviewer. Opened 2026-12-19** on the owner's word: *\"I have not understood the situation yet.\"* Before this file, these items were spread over review responses, work orders and chat summaries, and that itself was a risk."
created: "2026-12-19"
---

# Open items for the owner

**How this file is kept.**
- An item enters with its source.
- It leaves with the decision or the commit that closes it, recorded in *Closed* at the end.
- The reviewer updates it in the same commit as any review that adds or closes an item.
- **One list.** An item named in a review and not here is a defect of this file.

**How it is ordered.** The delivery plan's rule: *a thing the product says that is not true is fixed
before a thing the product does not yet do.*

## 1. Where things stand, 2026-12-19

- **The last release is `0.43.0`** (2026-12-05).
- **Finished on `main` and not yet released,** each reviewed, with its public text written:
  - RFC-080: the cleanup repeats until nothing is left, and every quit runs it;
  - RFC-081: Tekstide asks before quitting, `Cmd+Q` included, and a project close asks only when
    it would lose something;
  - the two security fixes, 741 and 742, and the trust fixes;
  - 743: dialog text scrolls by keyboard;
  - 739: the `nohup` correction;
  - 745: the dependency updates.
- **Two of those are security fixes for released versions.** Every user of `0.43.0` still has both
  defects:
  - **a configured AI CLI could run in a project you had not trusted** (`0.12.0`–`0.43.0`);
  - **Revoke Trust silently did nothing when the audit store could not be opened**
    (`0.10.0`–`0.43.0`).
- **Landed, 2026-12-19:** the advisory check runs on a dependency change, for each release
  candidate, and by hand. It no longer runs on a weekly timer. That is your decision of
  2026-12-19 (`advisory-check-work-order.md`, review 749, done).
- **Nothing else is ordered.** The dev team is idle.

## 2. Waiting for your decision

| # | Decision | My recommendation | Where |
|---|---|---|---|
| D1 | **Decided 2026-12-19:** U2, U3, U4 and U7 corrected before `0.44.0` (`rfcs/handoffs/before-0-44-0-three-corrections-work-order.md`), U5 and U6 in the housekeeping, U10 after. Asked: **The next release:** which of section 3's items, if any, are fixed before it, and then its scope | Decide with this list in front of you. A draft scope exists, written before this list. Treat it as a draft. | `release-0.44.0-scoping.md` |
| D2 | **Heat: is 85 °C also a hard limit during a single test run,** or only a pause point between runs? | Since `tekstide`'s tests moved to four threads, three rounds in a row peaked at 81.0–85.1 °C. Before that, one run reached 93.2 °C, under 2 °C from this CPU's 95 °C maximum. **Again 2026-12-19 (review 752): 93.0 °C and 86.2 °C** on four threads, each run started under 70 °C. | the rules; review 747 |
| D3 | **The keyboard-reach audit of every button.** In `iced` 0.14 a button cannot take keyboard focus by itself, and nobody has checked that every button can be reached by keyboard. | Schedule it as its own scoped audit. Until then, no page may claim every control is keyboard-reachable. | `0.43.0-work-order.md`, *Not in this order* |
| D4 | **The scrollbar contrast gap.** Scrollbars use `iced`'s default colours, which this project neither sets nor measures. Their contrast is unknown. | **Folded into RFC-083's T0** (2026-12-19): the scrollbar gets theme roles, measured like the focus border. It is decided with RFC-083. | `derived-contrast-pairs.md:496-520`; `rfcs/proposed/083-themes-and-a-theme-switcher.md` |
| D5 | **Flathub,** named 2026-11-22 as the replacement for the AUR. Two findings: Flathub rejects broad permissions, which Tekstide needs; and its policy forbids an AI-written manifest, so the manifest would be yours alone to write. | Yours to weigh; nothing is planned until you do. | `flathub-distribution-assessment.md` |
| D6 | **Extensions, and mimlys the first. Decided 2026-12-19: RFC-082 accepted with every recommendation,** checked on acceptance (seven corrections, none reversing a decision). | **Yours, still:** (1) the letter was sent and **answered 2026-12-19**. Slice A is revised to mimlys's own commands (RFC-082, *Revised by the mimlys team's answer*). It waits for D9. (2) You may object to V3, that a mimlys approval never takes over the screen, as a low-risk one does not. | `rfcs/accepted/082-extensions-and-mimlys-the-first.md`; `.git-exclude/upstream/mimlys/send/tekstide-to-mimlys-approving-the-card-that-was-shown-2026-12-19.md` |
| D7 | **The theme switcher. Decided 2026-12-19: RFC-083 accepted with every recommendation,** checked on acceptance (four corrections). | **Ordered:** T0's inventory (`rfcs/handoffs/rfc-083-work-order.md`), reading only. RFC-083's D4 (U8 before the release, or after) waits for D1. | `rfcs/accepted/083-themes-and-a-theme-switcher.md` |
| D8 | **Today's dark theme draws three terminal colors too dim on its own background:** Red 3.11:1, Magenta 3.47:1, Bright Black 3.19:1, against the 4.5:1 that RFC-083 holds every named color to. Its *"dark unchanged"* and its 4.5:1 rule cannot both hold for these three. Found in review 751, computed twice. | **Make the three readable:** same hue, slightly lighter (Red `[0.80,0,0]` to about `[0.89,0.27,0.27]`). The chrome, the seven roles, does not change. The alternative leaves compiler errors in red at 3.11:1. Lands with T0. | **Decided 2026-12-19: readable,** with each color kept at least ΔE 15 from its bright twin, found on checking (`rfcs/accepted/083-themes-and-a-theme-switcher.md`, *Decided 2026-12-19*). Lands with T0. |
| D9 | **Done 2026-12-26: mimlys 0.16.0 shipped `--approval ID`, and its contract is frozen.** RFC-082 slice A is no longer waiting; it is ordered after RFC-083 T4. **Decided 2026-12-19: 0.16.** Asked: **mimlys (as its owner): when the approve-by-id fix ships.** The mimlys team accepted the defect and proposes **0.16, before its contract freezes**, or the first minor release after 1.0 if you decide otherwise. | **0.16.** It closes a defect in their own rule before the freeze. Under their policy it is a minor addition, and Tekstide's slice A waits for it. | `.git-exclude/upstream/mimlys/receive/2026-12-19-approving-the-card-that-was-shown.md` |
| D10 | **Decided 2026-12-20: fixed before `0.44.0`** (`before-0-44-0-three-defects-work-order.md`); `packaging/aur/` deleted. Asked: **Three product defects the documentation audit found (review 753), in the code frozen for `0.44.0`:** (1) a paste of most Japanese, Cyrillic or Greek text is blocked as *control-containing*, since paste protection shipped in `0.5.1`; (2) an AI CLI run that ends while another project is active is never marked ended, and what it changed is never detected; (3) deleting `config.toml` and reloading weakens settings without the question every other weakening gets. Fix them before `0.44.0`, or ship and fix after? | **Fix all three before `0.44.0`.** Each is small and has a clear fix, and (1) and (2) are met in ordinary use. Cost: one more dev round, a day or so. The two security fixes wait that much longer. | `.git-exclude/reviewed/tekstide-review-request-753-documentation-audit-pass-for-0-44-0-response.md` |
| D11 | **Decided 2026-12-20: fixed before `0.44.0`** (`before-0-44-0-three-messages-work-order.md`). Asked: **three product messages that say something untrue,** found preparing the text from review 753: (1) `agent_run_limit` counts runs that have ended, and its refusal says *"close one"*; (2) after a failed reload the board says *"defaults in force"*, though the earlier settings stay; (3) on macOS a too-long socket path advises `XDG_STATE_HOME`, which cannot help there. | Fix before `0.44.0` (taken). | review 754's response, round 2 |
| D12 | **Decided 2026-12-21: fixed before `0.44.0`** (review 756's response). Asked: **the new quit dialog says *"everything started from them ends"*,** untrue for a process started with `setsid`, including by an AI agent, which survives as it does a project close. Found in review 756's Book check. | **Fix it before the tag:** `quit-dialog-everything-ends` becomes *"All terminals close, and the jobs in them end, including backgrounded ones."* The candidate is re-cut, and only the gates a string touches run again. |
| D14 | **Decided 2026-12-30: authorised with all three fixes, titled *Themes and mimlys*;** ordered as request 774 (`before-0-45-0-three-fixes-work-order.md`). Asked: **The `0.45.0` scope** (F14's release, decided 2026-12-30): authorise `main` with three fixes before the freeze, U12, F15 and U11; and choose the title. | **Authorise with all three,** then the documentation audit and the release checklist as for `0.44.0`. F15 and U11 are in released versions, and say something untrue or nothing at all. | `rfcs/handoffs/release-0.45.0-scoping.md` |
| D15 | **Decided 2026-12-31: read first, then decide.** A read-only inventory of every notice is ordered as request 775 (`before-0-45-0-notice-inventory-work-order.md`). With its size known, the owner chooses: F18's fix before the freeze, or first after `0.45.0`. The code is not frozen until then. Asked: **F18 before the `0.45.0` freeze, or after?** Review 774 fixed F15 as ordered, but its cause is wider: refusal notices belong to the window, not to a project, so F15's own sentence can still be drawn in a trusted project, and two limit notices outlive their condition. | **Before the freeze.** It is F15's own symptom by another path, and three of the four notices say something untrue. One rule: a notice belongs to its project and goes when its condition does. About one review round. | F18 below; review 774's response |

## 3. Open items

### 3.1 The product says something untrue, or something a user can misread

| # | What the user meets | Since | Source | Notes |
|---|---|---|---|---|
| U2 | **Done 2026-12-19** (`4cc7f18e`, review 752). **Change Review says *"No AI CLI run has produced changes in this project yet"* after the project is reopened,** even when a run has. | not traced | review 738 | Seen on a real build in RFC-081 slice A. |
| U3 | **Done 2026-12-19** (`4cc7f18e`, review 752). **The *"can't be closed yet"* dialog says *"Blocked by: 1 running process, 1 unsaved file"*.** A running process never blocks a close. | RFC-066 | review 748 | Small. It is in the same code RFC-081 just changed. |
| U4 | **Done 2026-12-19** (`4cc7f18e`, review 752). **It was wider than found:** none of the nine exists in Tekstide; trust gates only an AI CLI run (work order, item 2). **The Project Board's Restricted row lists nine *"blocked automations"*,** and does not say that an AI CLI run is refused there too. It is a user action, not an automation. *Getting started* says it. | 741 | review 745 | Misleading by omission, not false. |
| U5 | **Done 2026-12-19** (the roadmap restructured at the cut). **`ROADMAP.md` still calls RFC-060 a 1.0 blocker that *"no user can reach … today"*.** RFC-060 shipped in `0.36.0`. | 2026-10-12 | found writing this file | The roadmap tidy-up at the next release cut corrects it. |
| U7 | **Done 2026-12-19,** with U4. **A Restricted project's board lists *"workspace plugin loading"* as a blocked automation.** Tekstide has no plugins, so the line blocks a feature that does not exist, and can be read as a sign that plugins exist. *Under RFC-082 a project's own folder never loads an extension, so the line stays untrue until it is reworded.* | RFC-004 | found 2026-12-19 | Small: one entry in `security.rs`'s list. It is a wording decision, the same kind as U3. |
| U8 | **The configuration page says *"You cannot configure the window into something you cannot read"*, and the terminal does not keep that promise.** Its text colours are fixed for a dark background, and it draws on the theme's background. A light `[theme]`, as the page invites, gives terminal text `#D9D9D9` on white, about 1.4:1. | RFC-054 | found 2026-12-19, by reading the code, not run | **Decided 2026-12-19 (option B): the words corrected now, in the release under preparation;** *Configuration*, *What works today*, the README and a `CHANGELOG` *Corrected* entry say the terminal's text and the scrollbars are not covered. The code is fixed by RFC-083's T0. |
| U9 | **The book's *Terminals* section says *"a real session rendering real output"*, and names none of what the terminal does not draw:** no cursor, no cell backgrounds, no reverse video, no bold, dim, underline or hidden, and indexes 16–255 as the default text color. Nothing there is false word for word, but a user cannot tell from it why a program looks wrong. | RFC-017 | review 751 | **Decided and done 2026-12-19:** *What works today*, *Terminals*, lists what the terminal does not draw, each item read in the code first. The fixes are F9, T0 and F10. |
| U10 | **The explorer marks its selected row with `>`, the mark that means "has the keyboard" everywhere else** (tabs, the main area's label, the board's cards), and it keeps it when the explorer does not have the keyboard. In the capture, the only `>` on screen is the explorer's, while the terminal has the keyboard. | RFC-083 T6 | review 751 | Small code, in RFC-083's T6: `>` only where the keyboard is; a selected row that is not focused gets a mark of its own. |
| U6 | **Done 2026-12-19:** the line measured terminals ended one after another, before RFC-081; it now says what holds either way. **One unreleased changelog line may be stale:** a quit's cost, measured before RFC-081 changed how a quit runs. | RFC-081 | reviewer's own text | Mine. It is checked in the documentation audit before the release. |
| U11 | **Fixed 2026-12-31 (review 774, `7b4ef697`), before `0.45.0`.** Was: **Approving a command proposal can do nothing, with no word, when Tekstide cannot write its record.** The decision stays *Pending*, and the dialog says nothing: `decide_approval` in `shell.rs` returns silently on `DecideOutcome::AuditBlocked`. **When the audit store cannot be opened at all, a reject does nothing either.** mimlys's card says it in the same case (`mimlys-decision-not-recorded`, review 773), and it sends a reject regardless. | RFC-022 | review 773, item 2 | **Recommended:** the approval dialog says why, as mimlys's card does, and a reject goes ahead without its record, as a reject of mimlys's does. Small. |
| U12 | **Fixed 2026-12-31 (review 774, `7b4ef697`), before `0.45.0`.** Was: **The Start dialog's tier line says a mimlys without its worker has lost *"some of its sandbox"*.** It has lost tools, not confinement: its file tools never run in the worker, and stay confined to the task's private copy; the worker runs only scripts, WebAssembly and host tools (the mimlys team's answer, 2026-12-30). The string is `mimlys-tier` in `en.ftl`. | RFC-082 slice A (unreleased) | `.git-exclude/upstream/mimlys/receive/2026-12-30-a-run-without-its-worker.md` | **Fixed before the next release,** word for word: `mimlys-tier = mimlys says its tier is { $tier }, not full, so some of its tools are unavailable. mimlys status says why.` The book is already corrected. |
| F15 | **Fixed 2026-12-31 (review 774, `7b4ef697`), before `0.45.0`.** Was: **In Terminal mode, the pane can say *"This project isn't trusted yet — grant trust to start an agent run"* while the status bar says *Trusted*.** Seen in review 772's captures `c01`, `c02`, after trust was granted. Not traced; probably a notice set before the grant and never cleared. | not traced | review 772, item 10 | Small. Ordered after review 773. |
| F18 | **A refusal notice belongs to the window, not to a project, and most outlive what they name.** Found by review 774, confirmed by reading (`terminal_launch_notice_rows`, `shell.rs:12256`, reads `state.*` with no project check). (1) **A *"This project isn't trusted yet"* set in a Restricted project is drawn in any other project's Terminal-mode pane,** trusted or not: F15's symptom by another path. (2) *"Agent run limit reached (N running) — close one"* stays after a run ends, and *"Terminal limit reached (N open)"* after a terminal closes, until the next attempt. (3) A paste refusal is a past event, true where it happened, but shown in another project too. | released | review 774, F15's siblings | **Recommended (D15):** each notice is kept per project and drawn only for its own project; a limit notice goes when a run ends or a terminal closes; F15's grant clears only the granted project's notice. |
| F19 | **Three command-approval outcomes close the dialog without a word** (review 774, reported, not changed). `Undeliverable` (the AI CLI's connection is gone): the request stays *Pending* until the sweep marks it expired, a short silence, then the truth. **`NotFound`: the request stays *Pending* for good,** since the sweep needs the proposal id the same lookup did not find. `AlreadyDecided`: the press did nothing, unsaid. Reachable only through a declared adapter, and rare. | RFC-022 | review 774, U11 | **After `0.45.0`.** None says something untrue on screen, and only `NotFound` has no ending. Its fix: the request is marked ended, and the dialog says the AI CLI can no longer be answered. |

### 3.2 Defects

| # | What happens | Source |
|---|---|---|
| F1 | At 150% text size in a 760×560 window, **the editor's last line is cut off.** | review 744 |
| F2 | **On macOS, every terminal starts `/bin/sh`,** not your login shell. | review 744 |
| F3 | **A project opened during a session is not saved to the recent list** until the next start. | review 742 |
| F4 | **The recent list's write at startup** has a short window in which two running copies of Tekstide can overwrite each other. It is older than 742, which did not widen it. | review 742 |
| F5 | **A trust downgrade made at startup is not written back.** Harmless, because the check runs at every start. | review 742 |
| F6 | **macOS, two copies with different state folders holding one project:** the second removes the first's attention socket. It costs an attention flash, not a lock. | review 730 |
| F7 | **A key-repeat overshoot** in the dialog scrolling, reported once and never reproduced. | review 743 |
| F8 | **The terminal draws no cell backgrounds and ignores reverse video.** Text a program meant to sit on a coloured background sits on the theme's: black on a yellow highlight becomes black on dark. Found by reading, not run. RFC-083's T0 inventory covers it. | RFC-083, V3 |
| F9 | **The terminal draws no cursor.** Seen in review 751's captures: nothing marks where the next character goes. No RFC decided this; it was never built. | review 751. **Decided 2026-12-19: right after the release, before the rest of T0.** `rfcs/handoffs/terminal-cursor-work-order.md`, held until the cut. |
| F10 | **The terminal ignores bold, dim and underline.** Text attributes are read into each cell and never drawn. (Hidden text, reverse video, backgrounds and indexes 16–255 are color, and RFC-083's T0 takes them.) | review 751 |
| F11 | **Under the light theme, some of a program's terminal colors are hard to read or invisible.** White and Bright White text is drawn in the background's own color (the theme's named exemptions), and pairs a program makes for dark terminals, such as bright yellow on red, are dark on dark. Seen in `light-03-terminal.png`. The book says so and points to the dark and high-contrast themes. **Possible remedy, not decided:** a draw-time minimum contrast, as several terminals offer, which lightens or darkens a cell's text when it fails against that cell's own background. It needs care: a program that hides text by drawing it in its background color would have it shown. | review 761 |
| F14 | **Fixed 2026-12-28 (review 771, `3c4a9e59`), in `## Unreleased`.** Was: **An AI CLI run's terminal has never been usable in the window.** Found 2026-12-27 by review 770's spike, and confirmed by reading. The run's terminal stays `Hidden`, only `Primary` takes keys, and nothing brings a hidden terminal back. So no interactive AI CLI can be answered, and a second plain terminal hides the first the same way. It shipped in every release with AI CLI runs; tests drive the run's process directly, so none saw it. | **Ordered first:** `rfcs/handoffs/ai-cli-run-reachable-work-order.md`, review 771, with four smaller findings of the same spike. **Decided 2026-12-30: main is released next,** with everything in `## Unreleased`, through the full release process (scoping, a documentation audit of Unreleased, release-candidate gates). A release of the fix alone was no longer possible from main: schema 5, the themes and mimlys slice A had landed since `0.44.0`. | `.git-exclude/release-evidence/rfc-082-770/shots/p1-12-card-in-terminal.png` |
| F12 | **A dialog's button that does not fit may still take the keyboard.** Found by reading, not run, after snora 0.76.0 fixed the same fault in its own widgets (2026-12-24). A dialog's body scrolls and its footer is laid out first (RFC-053 D2, `PinnedFooter`), so its height is safe. **Its width is not:** the footer's buttons are a `row!` that does not wrap. Tab and Enter move through a dialog's buttons by Tekstide's own focus index (`focus_next`), not by what was drawn. So in a narrow window at a large text size, a button squeezed out of the row could be focused and pressed unseen. **Recommended, after T4:** a headless layout test of every dialog's footer at a narrow width and 150 % text, and footers that wrap. If any button is drawn with no width, it is taken out of the Tab order. | snora 0.76.0 letter; reading `shell.rs` |
| D13 | **The Microsoft Store: ready on GitHub, nothing to publish yet.** The owner created the `microsoft-store` environment on 2026-12-26, after omriss's letter. Read back by the reviewer: a tag-only rule (`tag:[0-9]*.[0-9]*.[0-9]*`), no reviewer, and the five secrets by name. **No workflow names it, so nothing reads them.** **Tekstide does not run on Windows** (ROADMAP: *not started, no RFC*), so there is no package to submit. | **Decided 2026-12-30: Windows support starts with its own RFC,** design only, written by the reviewer (PTY, file watching, process groups, paths, clipboard), with a safe first slice. The Store comes after a Windows build exists. omriss's design carries over then: a read-only `store-check` before anything is published; the Store CLI pinned by hash, not the publisher action; the empty-credential check; *What's new* set by the release; and mutation tests of `release.yml`. | `.git-exclude/upstream/omriss/receive/omriss-to-app-teams-release-pipeline-2026-12-24.md` |
| F13 | **Done 2026-12-26: the owner deleted the environment;** read back, only `github-pages` and `microsoft-store` remain. Was: **the `aur-publish` environment still holds `AUR_SSH_PRIVATE_KEY`, with no protection rule at all.** Found 2026-12-26 while checking D13. The AUR was retired with `0.44.0` and `packaging/aur/` was deleted, but the environment was not (created 2026-10-29). Without a rule, a workflow on any branch that names `aur-publish` can read the key. | **Recommended:** delete the environment, then revoke the key's public half on the AUR account, which only the owner can do. Nothing in the repository uses it. | `gh api repos/nabbisen/tekstide/environments` |
| F16 | **Wrapped text inside a button is cut at a narrow pane's edge.** The text is laid out wider than the button that holds it. Seen in review 772: a mimlys row cut at `· wa` at 100 %, and at 150 % the pane's own *Switch to Terminal* button too (`.git-exclude/release-evidence/rfc-082-772/shots/d02`–`d05`). `Length::Fill` on the button, the text, the cells and the scroll column changed no pixel. Not traced. | review 772, item 9. **Recommended:** a headless layout test that compares a button's text bounds with the button's own, at a narrow width and 150 %, then the cause. Related to F12. |
| F17 | **The audit table's CHECKs for the older families accept a row with no subject, or with no reason, where the family requires one.** A SQLite CHECK passes when its expression is NULL, so `subject_kind = 'recovery_bundle'` lets a NULL through. Tekstide's own writer never makes such a row: `record.rs` validates first, so this is defense in depth only. The `mimlys` family (schema 5) pairs each comparison with `IS NOT NULL`. Tightening the older families means a table rebuild whose copy would fail on any such row a past build wrote, refusing the store whole. | review 772, item 4. **Recommended:** with the next schema change, scan for such rows first and report any, then tighten. |

### 3.3 Not tested, and stated as such in the documentation

A real `Cmd+Q` key press; the Dock's *Quit*; logging out; and the window coming forward on macOS
when the quit question opens. These are limits, stated where users read them, not open work.

### 3.4 Held work, waiting on something else

| # | What | Waiting on |
|---|---|---|
| H1 | **Onboarding findings 3–6:** the limits come before the way in; two different *"start here"* pages; no first five minutes; nothing says Tekstide is useful without an AI CLI. | the Flathub decision (D5), as the documentation change they were held for |
| H2 | **Moving the intermittent-failure method to CI** as a manually started job | a design, not yet written |
| H3 | **`applicationShouldTerminate:`,** so that every macOS route asks before quitting | a `winit` upgrade; rechecked at each one |

## 4. Towards 1.0 (M14)

From `ROADMAP.md`'s M14 and the delivery plan. **This section states what the tree shows. It is
not a plan.**

| M14 item | State |
|---|---|
| macOS support | Shipped in `0.38.0` (RFC-028), tested on CI runners. No Apple hardware is available to this project. |
| **Windows support** | **Not started.** No RFC is written. The roadmap says *"Windows and macOS support"*, and the delivery plan notes that you intend to publish on the Store. |
| Documentation | The book exists. **The full audit is planned for the next release cut** (`next-release-housekeeping.md`). |
| CI and release automation | In place (RFC-029). |
| **The final security review** | **A scope note only** (`security-review-m14.md`, 2026-11-15). The review itself has not started. |
| NFR verification, and end-to-end scenario QA | Not assessed for this file. The current state needs its own check. |
| Real AI CLI dogfooding | RFC-069's D1, the adapter for a real AI CLI, was withdrawn by you. The rest of RFC-069 is satisfied. |

**So 1.0 is not near.** Windows support and the security review are each large, and neither has
started.

## Closed

- **U1, an agent run's saved record says `running` after a quit (review 738). Checked 2026-12-19,
  reading only: it is not what a user reads.** On reload, a record saved as `running` becomes a
  restored run with an unknown ending (`transcript/run_record.rs`, `into_restored_run`; RFC-056 D6).
  The screen says: *"This run was restored from its record. Tekstide does not know when it ended:
  the app closed while it was running, or it was detached."* That is true.
  - **What stays:** the file on disk keeps the word `running`. Since RFC-080 and RFC-081, a quit does
    end the run, so a future change could record that ending. It is not an untrue statement, and
    nothing is planned.
