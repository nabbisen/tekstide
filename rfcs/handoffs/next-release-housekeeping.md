# Housekeeping at the next release cut

**Asked by the owner on 2026-12-16:** at the next release cut, tidy `ROADMAP.md` and `CHANGELOG.md`,
and audit the whole documentation, with the dev team's help. This file plans the work. The release
it belongs to is set in that release's scoping file, which links here.

**The rule for all three:** a reader finds the current state first, and the history after it. Nothing
true is lost. Nothing stale stays.

## 1. `ROADMAP.md` (270 lines) — mine

**Today:**
- It opens with the `0.3.0` headless core, then a milestone table up to M14.
- Its *Corrected* notes are mixed into the plan they correct.
- The ordered schedule lives in `rfcs/delivery-plan.md`, linked from the middle of the page.

**After:**
- **Where we are,** first, in a few lines: the latest release, what the next one is for, and the
  known 1.0 blockers.
- **What comes next:** the remaining milestones and their state. It still links to the delivery
  plan, which stays the one place for the ordered schedule; the roadmap does not copy it.
- **History, last:** the completed milestones, one line each, with their releases. The *Corrected*
  notes move here, dated, so the plan above them reads cleanly.
- **Checked:** every version, date and RFC number on the page, against the changelog and `rfcs/`.

## 2. `CHANGELOG.md` (5,148 lines, 48 versions) — mine, with an owner decision

**The format: [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/).**
- `Unreleased` is at the top, and the newest version comes first.
- Each version has an ISO date.
- Under each version, only the six standard headings: **Added, Changed, Deprecated, Removed, Fixed,
  Security.**
- Each change is one bullet, written for a person using Tekstide.

**What makes it long today:**
- **Each entry is a section of its own** (`### Fixed — …`), with several bullets of explanation,
  measurements and test evidence. That detail is valuable, but it belongs on the documentation page
  or in the RFC the entry links to.
- **A `For tekstide-core users` heading per change.** Under Keep a Changelog, these become bullets
  under the standard headings, marked `tekstide-core:`.

**Proposed, for the first release written this way:**
- **The new release's section is written in the format from the start.** Each bullet says what
  changed and for whom, in one to three lines, and links to the page or RFC for the detail.
  - **Security entries keep their affected versions,** and what an attacker could do. A security
    note must stand on its own.
  - **A statement of what was *not* tested stays in the bullet when the change's claim depends on
    it.** Moving it to a linked page would let the bullet overclaim.
- **The detail removed from an entry must already be on the linked page.** I check each one before
  it is cut.

**Decided by the owner, 2026-12-19: (a). The released sections stay as they are.** Only the next
release's section, and each one after it, is written in the new format. The options considered are
kept below, for the record.

**The options for the 47 released sections:**
- **(a) Leave them as they are** (recommended, and chosen). They are what each release said when it shipped,
  and the `Corrected` notes in later entries refer to them. The file shrinks from now on, but not
  backwards.
- **(b) Condense them to the format too.** It is shorter. But it rewrites a published record, and
  every later correction that quotes an old entry would need checking.
- **(c) Move releases before `0.30.0` to `CHANGELOG-archive.md`, unchanged,** and link it from the
  end of `CHANGELOG.md`. It is shorter, and nothing is rewritten. The book's *Changelog* page would
  then include both files.

## 3. The documentation audit — the dev team checks, I write

**In scope:**
- the book's user pages: `docs/src/users/`, six pages, 1,471 lines;
- `introduction.md`;
- `contributors/security-decisions.md`;
- `README.md`, `CONTRIBUTING.md` and `ARCHITECTURE.md` (471 lines).

The book includes the last three, and the roadmap and changelog, from the repository root.

**The dev team's pass, as a review request with nothing changed.** For each page, every statement
that can be checked against the code: keys, defaults, file paths, string text, version numbers, limits,
counts, and what a dialog says. For each one:
- **True:** where it is true (file and line, or a test). Spot-checks only; there is no need to list
  every sentence.
- **Stale or wrong:** the line, what is true instead, and the evidence.
- **Duplicated:** the same fact on two pages. Name both; I choose the one place it lives.
- **Missing:** behaviour a user meets that no page describes.

**The scope is the code as released,** at the release commit. Only the rules' own local scope
applies: the docs need no build except the `rfc_docs_invariants` test, which already runs in CI.

**Mine, after their pass:**
- **The structure.** Each page has one subject. A fact lives in one place, and other pages link to
  it.
- **The fixes,** written as text, to the owner's rule that a user cannot misunderstand.
- Every *"not tested"* statement is kept, or removed only with the test that now covers it.

## Order

1. The dev team's audit pass (3), as soon as the release's scope is frozen, so it reads the code
   that ships.
2. My text for the audit, the roadmap and the changelog, in one commit, before the release record.
3. The release checklist runs as usual. *The Book Against The Changelog* runs on the tidied text.

## Ordered 2026-12-19, for `0.44.0`

**The dev team: section 3's audit pass, as a review request with nothing changed.** Number it
753.
- **The code is `4cc7f18e`,** frozen for `0.44.0` (`release-0.44.0-scoping.md`).
- **The text is `main` as you find it.** Three pages were corrected on 2026-12-19, so read them
  as they are now: *Getting started*, *Security decisions*, *Working with projects*.
- **Section 3's form applies:** *true* (spot-checks), *stale or wrong*, *duplicated*, *missing*,
  each with its evidence.
- **Two items from the owner's list are already mine.** Don't spend time on them, but report
  anything else you find on the same pages:
  - U5, `ROADMAP.md`'s RFC-060 line;
  - U6, the changelog's quit-cost line.
- **No builds.** Only `rfc_docs_invariants`, and only if you change nothing; you should not need
  it.

**Mine, done in the same commit as this order:**
- **`ROADMAP.md`, restructured:** where we are, then what comes next, then history. Each version,
  date and RFC was checked against the tags, the changelog and `rfcs/`. This also corrects U5, and
  two more stale lines: M10's RFC-020 said *"not yet started"*, and M10 and M11 still carried
  their first version guesses.
- **The `0.44.0` changelog section in Keep a Changelog form.** Before each piece of detail was cut,
  I checked that the page the bullet links to says it. Three details are not on any page, so they
  stay in their bullets: the state-file limits, that a real `Cmd+Q` key press on a Mac is untested,
  and that editing the trust file grants nothing.
- **U6, the quit-cost line.** Its *"12 to 19 ms per terminal to an ordinary quit"* was measured with
  terminals ended one after another. That was before RFC-081 ended them together, and its
  *"43 to 161 ms"* read as a range but was a before and an after. The line now says what holds
  either way: each sweep takes at least 10 ms longer. RFC-080 has the measurements.

**The audit's fixes** come after your request.

## Ordered 2027-01-01, for `0.45.0`

**The dev team: section 3's audit pass, as a review request with nothing changed.** Number it 777:
`.git-exclude/review-request/777-documentation-audit-0-45-0.md`.
- **The code is `336e061d`,** frozen for `0.45.0` (`release-0.45.0-scoping.md`).
- **The text is `main` as you find it.** Section 3's scope: `docs/src/users/` (eight pages now),
  `introduction.md`, `contributors/security-decisions.md`, `README.md`, `CONTRIBUTING.md`,
  `ARCHITECTURE.md`; about 3,100 lines.
- **Section 3's form applies:** *true* (spot-checks), *stale or wrong*, *duplicated*, *missing*, each
  with its evidence.
- **First, the text new or changed since `0.44.0`** (`git diff --stat 0.44.0 336e061d -- docs/src`:
  about 640 lines added):
  - *mimlys tasks* and *mimlys in a Tekstide terminal*, whole: every command, key, string, state and
    outcome line against the code;
  - *Configuration*: `[theme]` (the three bases, `"system"`, the picker's writing, the colors and
    their measured pairs, `scrollbar_handle`) and `## mimlys`;
  - *Local data and privacy*: schema 5 and its no-way-back, the `mimlys` audit family and its rows,
    `system-theme.json`, and the command-approval line written in review 774;
  - *Keyboard reference*: `Ctrl+Alt+E`, the session bar's terminal keys, the mimlys surface and card
    keys;
  - *What works today*: the terminal cursor and what the terminal draws, the themes, mimlys, *Not
    built*, and command approval.
- **Then the rest,** as for `0.44.0`. **Pay attention to what this release's fixes changed:**
  - the terminal limit (now live terminals, 6 a project, AI CLI runs included);
  - the two limit lines;
  - refusal lines kept per project;
  - a report field kept with its run;
  - an approval not sent without its record;
  - the tier line.

  Report any page line that now says otherwise.
- **Already known and on the open list, so not to be reported again:** F23, F24, F25, F26, F18's Group
  B and F19. Report anything else you find on the same pages.
- **The changelog is mine,** written after the audit. Don't audit `## Unreleased`.
- **No builds.** Reading only; `rfc_docs_invariants` only if you change something, and you should not.
