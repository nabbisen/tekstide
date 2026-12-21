---
title: "0.44.0 scoping"
status: "**Released 2026-12-21 as `0.44.0` - Asking Before Quitting** ([release-0.44.0.md](./release-0.44.0.md)), from `873d7aaa`. Authorised by the owner on 2026-12-19 (D1); D10, D11 and D12 entered after the first freeze."
target_milestone: "M14"
created: "2026-12-19"
---

# Scoping 0.44.0

## The recommendation

**Cut 0.44.0 from what is on `main` now, with the housekeeping the owner asked for, and no new
work.**
- `0.43.0` shipped on 2026-12-05. Since then, 102 commits have landed, and everything they started
  is finished and reviewed.
- **Two security fixes for released versions are waiting for this release:**
  - **a configured AI CLI could run in a Restricted project,** in every version from `0.12.0`
    through `0.43.0` (review 741, on `main` since 2026-12-08);
  - **Revoke Trust did nothing when the audit store could not be opened,** in every version from
    `0.10.0` through `0.43.0` (review 742, on `main` since 2026-12-13).

  Until a release ships them, users of `0.43.0` have both defects. That is the reason to cut now,
  instead of waiting for more work.
- **The scope is frozen at the commit the owner authorises.** Nothing new enters it until the
  release is out. The owner's list stays on the list.

## What it contains

All of it is finished, reviewed, and written up in the `Unreleased` section of the changelog.

| Work | Reviews | User-facing |
|---|---|---|
| **RFC-080:** cleanup that repeats until nothing is left; every quit runs it | the RFC-080 order | Fixed |
| **RFC-081:** asking before quitting, `Cmd+Q` included; a project close asks only when it would lose something | 738, 744, 746–748 | Changed |
| **741:** every agent run needs a trusted project | 741 | **Security** |
| **742:** trust and *Decline Future Capture* survive a restart; Revoke Trust always works | 742 | **Security**, Fixed |
| **743:** a dialog's text can be read to the end by keyboard | 743 | Fixed |
| **739:** `nohup` and `disown` do not keep a job running after a close | 739 | Corrected |
| **745:** `serde_json` and four withdrawn crates updated; state files read only up to a size | 745 | Changed, Dependencies |
| **752:** the board's nine blocked automations become the one real refusal; Change Review's empty sentence; the blocked close names only what blocks | 752 | Corrected, Fixed |

**Version: `0.44.0`.** `tekstide-core` has breaking changes (`ProjectNotTrusted` for exhaustive
matches, and `grant_project_trust`'s signature). Before 1.0, a breaking change takes the minor
version.

**The title, for the owner to choose.** For example: *"0.44.0 - Asking Before Anything Is Lost"*.

**What moves to `done/` with it:** RFC-080 and RFC-081. RFC-069 stays in `accepted/`, as it has
since its D1 was withdrawn.

## The order, once authorised

1. **The scope is frozen** at the authorised commit.
2. **The documentation audit, by the dev team.** It is a review request with nothing changed, read
   against the frozen code. Its form is in [next-release-housekeeping.md](./next-release-housekeeping.md),
   section 3.
3. **My text, in one commit:**
   - the audit's fixes;
   - `ROADMAP.md`, restructured: where we are first, then what is next, then history;
   - **the 0.44.0 section of `CHANGELOG.md` in Keep a Changelog form.** The `Unreleased` entries are
     converted to the six standard headings, and the detail moves to the pages the bullets link to.
     The released sections stay as they are (the owner's decision (a), 2026-12-19).
4. **The release checklist, by the dev team,** as for `0.43.0`:
   - the required gates;
   - the package smoke;
   - a green manual advisories run at the candidate;
   - *The Book Against The Changelog*, on the tidied text;
   - the standing watches;
   - the release artifacts.

   Then a candidate cut and its review.
5. **Publishing and tagging,** as the checklist says. The release record closes RFC-080 and RFC-081.

**Steps 2 and 3 are the cost of the housekeeping.** They add about two review rounds before the
checklist starts. The owner asked for the housekeeping at this cut, and steps 2 and 3 do not change
the product's code, so I recommend doing it here rather than delaying it a release.

## What it does not contain

- **New work.** The owner's list stays there, including:
  - the blocked close question, whose *"Blocked by: 1 running process"* names something that does
    not block a close;
  - the record of an agent run left *running* after a quit;
  - the macOS terminals' `/bin/sh`.
- **The heat question** is not a release item. The dev team runs `tekstide`'s tests at four threads,
  and the last three rounds peaked at 81.0–85.1 °C.

## What the owner decides

1. **Authorise this scope,** at `105a6371` or at the latest commit on the day.
2. **Choose the release's title.**
3. **Housekeeping in this release** (recommended), or in the next one, with 0.44.0 shipped sooner.

## Decided 2026-12-19

- **Scope (1):** authorised, with the corrections of review 752 (U2, U3, U4, U7) added before the
  freeze. **The code is frozen at `4cc7f18e`.** After it, only text enters: the audit's fixes,
  the roadmap, the changelog and the release record. A product defect the audit finds goes to the
  owner, not into this release by default.
- **Housekeeping (3):** in this release.
- **Title (2):** decided 2026-12-21: *"Asking Before Quitting"*. It is the changelog heading, `## 0.44.0 - Asking Before Quitting`; the GitHub release's label stays the version.
- **What does not enter** is unchanged, except that the blocked close question is now fixed (752).

## Decided 2026-12-20: three defects enter (D10)

The documentation audit (review 753) found three product defects in the frozen code: a paste of
non-Latin text blocked, a background project's run never marked ended, and a deleted
configuration weakening without a question. **The owner decided to fix them before `0.44.0`.**
`packaging/aur/` is deleted too.
- **The freeze is lifted for those changes only**
  (`before-0-44-0-three-defects-work-order.md`).
- The new frozen commit is the one that lands them.

## Decided 2026-12-20: three messages enter (D11)

- **Review 754's two rounds landed D10's fixes.** `0681cf76` was the frozen commit.
- **The owner then decided to fix three product messages that say something untrue** (D11,
  `before-0-44-0-three-messages-work-order.md`). The freeze is lifted for those only.
- The commit that lands them becomes the frozen commit.

## Frozen again, 2026-12-20

**D11's fixes landed in `bf39c760` and `92089a49` (review 755).** The code is frozen at `92089a49`. Only
text enters now: the audit's fixes, the changelog and the release record.

## Decided 2026-12-21: the quit dialog's claim (D12)

- **Review 756's candidate is `c4fb1891`.** Its gates are green, and the Book check found ten points.
  Nine of them are corrected in the text, in `2b8f622e`.
- **One of those nine is also a product string** (finding 9). The quit dialog says *"everything started from them ends"*, and a
  process started with `setsid` does not. The owner decided to fix it before the tag (D12). The freeze
  is lifted for that one line of `en.ftl`.
- **Finding 6, the tenth, is a comment in `en.ftl`** that quotes an old dialog. It changes no output, so it is fixed in
  the same commit.
- The commit that lands it becomes the candidate.

## Released, 2026-12-21

`0.44.0` was published from `873d7aaa`, the commit that landed D12. The record is
[release-0.44.0.md](./release-0.44.0.md).
