---
title: "0.45.0 scoping"
status: "**Authorised by the owner on 2026-12-30 (D14),** with U12, F15 and U11 fixed before the freeze; titled *Themes and mimlys*. The three fixes are ordered as request 774 (`before-0-45-0-three-fixes-work-order.md`)."
target_milestone: "M14"
created: "2026-12-30"
---

# Scoping 0.45.0

## The recommendation

**Release `main` as `0.45.0`, after three small fixes, through the same process as `0.44.0`.**
- `0.44.0` shipped on 2026-12-21. Since then, 76 commits have landed, and everything they started
  is finished, reviewed, and written up in the `Unreleased` section of the changelog.
- **The reason to release now is F14:** an AI CLI run's terminal could be neither seen nor typed
  into, in every release with AI CLI runs. It is fixed on `main` (review 771). Until a release
  ships it, Tekstide's central feature does not work for its users.
- **A release of that fix alone is no longer possible from `main`** (decided 2026-12-30). It
  ships with everything else in `Unreleased`.

## What it contains

| Work | Reviews | User-facing |
|---|---|---|
| **F14:** an AI CLI run's terminal can be seen and typed into; a hidden terminal can be brought back | 771 | Fixed |
| **The terminal cursor,** and what a program asks the terminal to draw | 757 | Added |
| **RFC-083 T0 to T4:** three built-in themes, the theme picker, `base = "system"`, the terminal's own palette, the scrollbar's color, the readable dark terminal colors (D8) | 758–769 | Added, Changed, Fixed |
| **RFC-082 slice 0 and slice A:** mimlys tasks started, followed, shown and answered from Tekstide; the book page on mimlys in a terminal | 770, 772, 773 | Added |
| **Audit store schema 5,** for mimlys's rows | 772 | Changed |
| **One bounded runner** for Git and mimlys | 772 | Changed |

**Version: `0.45.0`.** `tekstide-core` has breaking changes (the changelog names them, each marked
**breaking**). Before 1.0, a breaking change takes the minor version.

**Schema 5 is the one thing a user cannot undo.** Once `0.45.0` opens a store, an older Tekstide
refuses it. The changelog says so, and the release notes must say it in their first lines.

**mimlys:** Tekstide works with mimlys `0.16.0` up to, not including, `2.0.0`. CI runs `0.16.0` and
`0.17.0` end to end.

**Nothing moves to `done/`.** RFC-082 (slice B is not ordered) and RFC-083 (T5 and T6) stay in
`accepted/`, each recording what this release implemented. RFC-069 stays in `accepted/`, as it has
since its D1 was withdrawn.

## Fixed before the freeze

**These three items say something untrue, or do nothing without saying so,** and two of them are in
released versions. The owner's rule is that a user cannot misunderstand. So I recommend fixing all
three before the scope is frozen: one order, one review.

| Item | Since | What it needs |
|---|---|---|
| **U12:** the Start dialog says a mimlys without its worker has lost *"some of its sandbox"*; it has lost tools, not confinement | unreleased | **Decided:** one string, word for word (the open list) |
| **F15:** in Terminal mode, the pane can say *"This project isn't trusted yet"* while the status bar says *Trusted* | released (the string since `2026-08-16`) | Trace it first, then the fix and a test that grants trust and reads the notice |
| **U11:** approving a command proposal does nothing, without a word, when its record cannot be written; with no audit store, a reject does nothing either | released (since RFC-022, `2026-07-30`) | The dialog says why, as mimlys's card already does in this release; a reject goes ahead without its record, as mimlys's does |

**Why U11 belongs here:** this release brings mimlys's card, which says what happened in exactly
this case and sends a reject anyway. Shipping both would answer the same failure two ways in one
release.

## The order, once authorised

1. **The three fixes,** by the dev team, as one review request. The commit that lands them is the
   frozen commit.
2. **The scope is frozen** at that commit. After it, only text enters: the audit's fixes, the
   changelog and the release record. A product defect found later goes to the owner, not into
   this release by default.
3. **The documentation audit, by the dev team:** a review request with nothing changed, read against
   the frozen code. Its form is in [next-release-housekeeping.md](./next-release-housekeeping.md),
   section 3. **The pages new or rewritten since `0.44.0` come first:** the two mimlys pages,
   *Configuration*'s `[theme]` and `## mimlys`, *Local data and privacy*'s schema 5 and mimlys rows,
   and the keyboard reference's new keys.
4. **My text, in one commit:** the audit's fixes; the `0.45.0` section of `CHANGELOG.md` in Keep a
   Changelog form; `ROADMAP.md`'s where we are.
5. **The release checklist, by the dev team,** as for `0.44.0`
   ([release-checklist.md](./release-checklist.md)): the required gates, the package smoke, a green
   manual advisories run at the candidate, *The Book Against The Changelog* on the tidied text, the
   standing watches, and the release artifacts. Then a candidate cut and its review.
6. **Publishing and tagging,** as the checklist says. The release record names what RFC-082 and
   RFC-083 implemented.

## What it does not contain

- **RFC-083 T5** (theme files) **and T6** (meaning never carried by color alone, with U10), and
  **RFC-082 slice B.** Not needed for this release.
- **U10, F11, F12, F16, F17, D3,** as the open list has them. None says something untrue to a user:
  - F12 and F16 are layout faults at a narrow width and a large text size;
  - F17 is defense in depth;
  - U10 belongs to T6.
- **Windows support** (D13): its RFC comes after this release.

## What the owner decides

1. **Authorise this scope,** with the three fixes before the freeze (recommended); or with U12
   only, F15 and U11 after the release.
2. **Choose the release's title.** For example: *"0.45.0 - Themes and mimlys"*.

## Decided 2026-12-30 (D14)

- **Scope (1):** authorised, with all three fixes before the freeze: U12, F15 and U11. They are
  ordered as request 774 (`before-0-45-0-three-fixes-work-order.md`). The commit that lands them is
  the frozen commit.
- **Title (2):** *"Themes and mimlys"*. It is the changelog heading, `## 0.45.0 - Themes and mimlys`;
  the GitHub release's label stays the version.

## Decided 2026-12-31: the freeze waits for the notice inventory (D15)

- **Review 774 landed U12, F15 and U11 in `7b4ef697`.** Checking F15 found a wider fault, F18:
  refusal notices belong to the window, not to a project, and outlive their condition. So F15's own
  sentence can still be drawn beside *Trusted* in another project.
- **The owner chose to read before deciding.** A read-only inventory of every notice is ordered as
  request 775 (`before-0-45-0-notice-inventory-work-order.md`). With it, the owner decides whether
  F18's fix enters before the freeze.
- **Until then the code is not frozen.** If F18 waits, `7b4ef697` is the frozen commit, and the
  changelog says exactly what F15's fix covers and what it does not.

## Decided 2026-12-31: Group A and F20 enter (D16)

- **The notice inventory (review 775)** found eight notices that can say something untrue, by
  project or by time. Two faults are new in `0.45.0`: mimlys's *"isn't trusted yet"*, which no grant
  clears, and 774's clearing for the wrong project. It also found F20, a report field's text saved
  to another run.
- **The owner decided:** Group A (the three terminal-pane refusals and mimlys's *"isn't trusted
  yet"*, with the rule) and F20 are fixed before the freeze, as request 776
  (`before-0-45-0-notices-and-report-field-work-order.md`). **The commit that lands them is the
  frozen commit.**
- **Group B** (save-all, recovery refusals, the *"already open"* line, the report notice) **is the
  first order after `0.45.0`.** It is older than this release and not changed by it.

## Decided 2026-12-31: F21 and F22 enter (D17)

- **Review 776 landed F18's Group A and F20 in `1155e009`.** Its round 2 makes a blocked paste
  visible in the terminal the user is looking at.
- **The owner decided that two findings join that round:**
  - **F21:** the terminal limit counts only live terminals. It counted every terminal ever opened in
    the project, 6 by default, and said *"close one"*.
  - **F22:** `zbus` 5.19.1, for `RUSTSEC-2026-0724`, with a green advisories run. `0.44.0` shipped
    5.19.0.
- **The commit that lands round 2 is the frozen commit.**

## Decided 2026-12-31: the two limit lines (D18)

- **Review 776's round 2 landed in `e588529b`:**
  - a blocked paste is seen;
  - the terminal limit counts live terminals (F21);
  - `zbus` 5.19.2 and `zvariant` 5.15.2, with the advisories run green (F22).
- **Both limit refusals said *"close one"*, which nothing does.** The owner decided to rewrite them
  before the freeze, text only, as D12 did. The freeze is lifted for those two strings and one comment
  (review 776's round 3). **The commit that lands them is the frozen commit.**
- **F23 and F24 come after `0.45.0`:** an ended terminal's pane is never dropped, and a run starts past
  the terminal limit.

## Frozen 2027-01-01

**Review 776's round 3 landed the two limit lines in `336e061d`. The code is frozen there.** After it,
only text enters: the audit's fixes, the changelog and the release record. A product defect found
later goes to the owner, not into this release by default. **The documentation audit is ordered as
request 777** (`next-release-housekeeping.md`, *Ordered 2027-01-01*).

## Decided 2027-01-01: undo, and two lines (D19)

- **The documentation audit (review 777) found three product items.** The owner decided to fix them
  before the tag:
  - `Ctrl+Z` in Terminal mode undid the hidden document's last edit (F27);
  - the chord-key error did not name `PageUp` and `PageDown`, which this release added;
  - the board's Restricted line did not name mimlys tasks.
- **The freeze is lifted for those only** (request 778,
  `before-0-45-0-undo-and-two-lines-work-order.md`). The commit that lands them is the frozen commit.
- **F28** (terminal history cannot be scrolled) **and F29** (`Tab` and the global chords never reach a
  terminal) **come after `0.45.0`.** The book says both now.

## Decided 2027-01-01: the editor's keys (D20)

- **Review 778 landed F27 and the two lines in `4d11b7d0`.** Its report found F30: on Trust Settings, a
  typed key also changed the hidden document (`Enter` to grant or revoke trust added a newline to it).
- **The owner decided to fix it before the tag.** The freeze is lifted for that change only (request
  779, `before-0-45-0-editor-keys-work-order.md`). The commit that lands it is the frozen commit.

## Decided 2027-01-01: keys by route (D21)

- **Review 779 landed F30 in `ec182f3d`:** the editor takes keys only where it is drawn. **Its sweep found
  F31:** on the Project Board, a key also reached the active project's hidden surface. `Enter` could
  revoke trust, and typing could record a review decision or classify a run.
- **The owner decided to fix it before the tag.** The freeze is lifted for that change only (request
  780, `before-0-45-0-keys-by-route-work-order.md`). The commit that lands it is the frozen commit.

## Decided 2027-01-01: the sidebar's keys (D22)

- **Review 780 landed F31 in `61304ebc`:** the main area's keys are decided once by route. **Its report
  found F32:** on the Project Board, `Tab` then `Enter` opened the hidden project's file.
- **The owner decided to fix it before the tag,** with two small items:
  - the terminal stream is read for the same fault;
  - the approval-history flake gets its named fix, test only.

  The freeze is lifted for those only (request 781, `before-0-45-0-sidebar-keys-work-order.md`). The
  commit that lands them is the frozen commit.
- **F33** (focus can rest on an undrawn zone) **was moved into the same order** on checking it against
  the owner's philosophy: safe without it, but a user could not tell where focus went. The flake's fix
  now asserts each test's own expectation, not always `true`.

## Decided 2027-01-02: a terminal has the keyboard only while it is drawn (D23)

- **Review 781 landed F32 and F33 in `1715c75b`,** and the flake's named fix. **Its reading of the
  terminal stream found F34:** on the Project Board or the audit view, with the active project left in
  Terminal mode, typing went into that project's hidden shell, and `Enter` ran it.
- **The owner decided to fix it before the tag.** The freeze is lifted for that change only (request
  782, `before-0-45-0-terminal-keys-work-order.md`). The commit that lands it is the frozen commit.

## Decided 2027-01-02: late arrivals (D24)

- **Review 782 landed F34 in `d07884b2`:** a terminal has the keyboard only while it is drawn.
- **Its reading found two late arrivals:**
  - **F35:** the terminal paste policy allowed a paste when no terminal had the keyboard;
  - **F36:** a chord arriving after a dialog opened acted behind it, and a confirmed paste was written
    with no check.
- **The owner decided to fix them before the tag.** The freeze is lifted for those only (request 783,
  `before-0-45-0-late-arrivals-work-order.md`). The commit that lands them is the frozen commit.
