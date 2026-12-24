//! Mechanical checks over `rfcs/`, running in the ordinary test gate.
//!
//! **Why these exist as code rather than as conventions.** Both invariants
//! below were written into `ARCHITECTURE.md` as prose, by the architect,
//! after the architect had already broken them — and then broken again
//! afterwards. `ARCHITECTURE.md` states the lesson itself: *a convention
//! nobody can execute is worse than none*. These are the executable form.
//!
//! - **Status fields.** The RFC-037 five-folder migration swept for
//!   references to files, which break loudly, and never for text that
//!   *asserts a state*, which does not. Thirteen files were left claiming
//!   a state their RFC had long since left; it took the owner, the dev
//!   team, and a generalising sweep to find them all, in three separate
//!   rounds.
//! - **Relative links.** The same migration's follow-up broke a link in
//!   `RFC-036` and the architect's grep could not see it, because the
//!   reference was written `./023-...` — relative within its own folder,
//!   so it never spells the folder name a path sweep searches for. Found
//!   by resolving links, which is mechanical, rather than by guessing
//!   what string a reference contains, which is not.
//!
//! **Why they skip when `rfcs/` is absent.** The published crate does not
//! package `rfcs/`, so a consumer running `cargo test` on `tekstide` from
//! crates.io has no documents to check. Skipping is correct there and is
//! reported, never silent — an invariant that quietly passes because its
//! input is missing is the failure mode these were written against.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root must resolve")
}

fn rfcs_dir() -> Option<PathBuf> {
    let dir = repo_root().join("rfcs");
    dir.is_dir().then_some(dir)
}

fn markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            markdown_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
}

/// `rfcs/{proposed,accepted,done,archive}/NNN-*.md` -> the folder holding it.
fn rfc_folder_by_number(rfcs: &Path) -> HashMap<String, String> {
    let mut located = HashMap::new();
    for folder in ["proposed", "accepted", "done", "archive"] {
        let Ok(entries) = std::fs::read_dir(rfcs.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.len() >= 3 && name[..3].chars().all(|c| c.is_ascii_digit()) {
                located.insert(name[..3].to_owned(), folder.to_owned());
            }
        }
    }
    located
}

fn front_matter_value<'a>(source: &'a str, field: &str) -> Option<&'a str> {
    source.lines().find_map(|line| {
        let rest = line.strip_prefix(field)?.strip_prefix(':')?.trim();
        Some(rest.trim_matches('"'))
    })
}

/// Shared by every check below that reads a status claim, wherever it
/// appears -- a handoff pack's own `source_rfc_status` front-matter
/// field, or an RFC file's own `Status:` line. One predicate, not a
/// second, differently-worded one for each site: `doc-invariants-completion.md`'s
/// own instruction for gap 1, and the reason a fix to what "stale"
/// means only has to happen once.
///
/// **`"not yet published"` added by review 676 round 2.** A `(not yet
/// published)` clause written during a candidate cut, carried unedited
/// into the RFC's own closure at the Status-flip commit, said something
/// false about a `done/` RFC three times running (`076` at `0.39.0`,
/// `073` and `074` at `0.40.0`) with nothing here to catch it --
/// `claims_unfinished` checked for *unaccepted*, not *unpublished*, and
/// the phrase is neither "Proposed" nor "Accepted". Any `done/` RFC
/// whose lead claim still contains this phrase is the same defect
/// recurring, not a legitimate use: by the time an RFC is in `done/`,
/// whatever shipped it has, by definition, published.
fn claims_unfinished(status: &str) -> bool {
    status.contains("Proposed")
        || status.starts_with("Accepted")
        || status.contains("not yet published")
}

/// A status claim written as prose -- an RFC's own `Status:` line, or
/// `delivery-plan.md`'s own queue-row Status cell -- leads with the
/// current state, bolded, then often narrates history afterward
/// (`"**Implemented and closed 2026-08-26.** Proposed and accepted
/// 2026-08-25 …"`). Applying [`claims_unfinished`] to the whole string
/// would flag that history narration for containing the word
/// "Proposed"; reading only the bolded lead claim is what makes every
/// call site the same predicate, not a laxer one wearing the same name.
/// Shared rather than reimplemented per call site, so a second one
/// cannot quietly drift from the first the way the two checks below
/// already share [`claims_unfinished`] itself.
fn lead_claim(status: &str) -> &str {
    status
        .strip_prefix("**")
        .and_then(|after| after.split_once("**"))
        .map_or(status, |(claim, _)| claim)
}

/// The folder is the source of truth for an RFC's state (RFC-000). A
/// handoff pack's `source_rfc_status` is text asserting that same state,
/// so the two cannot be allowed to disagree.
///
/// Deliberately checks only the disagreements that are *decidable* from
/// the folder alone — a pack for an RFC in `done/` must not still claim
/// `Proposed` or `Accepted`. It does not police the exact wording, which
/// legitimately varies ("Implemented with documented limitations").
#[test]
fn every_pack_status_field_agrees_with_its_rfc_folder() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };

    let located = rfc_folder_by_number(&rfcs);
    assert!(
        !located.is_empty(),
        "rfcs/ exists but no numbered RFC was found in any lifecycle folder"
    );

    let mut packs = Vec::new();
    markdown_files(&rfcs.join("handoffs"), &mut packs);

    let mut disagreements = Vec::new();
    for pack in &packs {
        let Ok(source) = std::fs::read_to_string(pack) else {
            continue;
        };
        let Some(status) = front_matter_value(&source, "source_rfc_status") else {
            continue;
        };
        let Some(number) = pack
            .parent()
            .and_then(|dir| dir.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .filter(|name| name.len() >= 3)
            .map(|name| name[..3].to_owned())
        else {
            continue;
        };
        let Some(folder) = located.get(&number) else {
            continue;
        };

        let stale = match folder.as_str() {
            "done" => claims_unfinished(status),
            "accepted" => status.contains("Proposed"),
            _ => false,
        };
        if stale {
            disagreements.push(format!(
                "  {}\n    says {status:?} but RFC-{number} is in rfcs/{folder}/",
                pack.strip_prefix(repo_root()).unwrap_or(pack).display(),
            ));
        }
    }

    assert!(
        disagreements.is_empty(),
        "a status field asserts a state the folder contradicts, and the folder wins \
         (RFC-000):\n{}\nThis is the check that would have caught all thirteen files the \
         RFC-037 migration left behind. A sweep for paths cannot find these -- they do not \
         contain a path.",
        disagreements.join("\n")
    );
}

/// `doc-invariants-completion.md` gap 1: the check above reads a
/// handoff pack's own `source_rfc_status` front-matter field. It never
/// reads the RFC file's own `Status:` line -- prose near the top of the
/// file (`# RFC-NNN: Title`, a blank line, then `Status: **...**...`),
/// not front matter, and the first thing a human reads. Five RFCs sat
/// in `rfcs/done/` with this line still saying `Proposed` or a bare
/// `Accepted` (039, 040 said `Proposed`; 020, 035, 038 said `Accepted`
/// with no closing update) until this slice corrected them in the same
/// commit as this check, per that handoff's own required shape. Same
/// [`claims_unfinished`] predicate as the sibling check above, not a
/// second, differently-worded one -- this one reads a different field
/// of a different file for the same disagreement.
#[test]
fn every_rfc_own_status_line_agrees_with_its_folder() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };

    let mut disagreements = Vec::new();
    for folder in ["accepted", "done"] {
        let Ok(entries) = std::fs::read_dir(rfcs.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.extension().is_some_and(|ext| ext == "md") {
                continue;
            }
            let Ok(source) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(status_line) = source.lines().find(|line| line.starts_with("Status:")) else {
                continue;
            };
            // The RFC's own `Status:` line is prose, not a single short
            // claim the way a handoff pack's `source_rfc_status` field
            // is -- see `lead_claim`'s own doc for why only its bolded
            // lead is read, not the history narration after it.
            let rest = status_line.trim_start_matches("Status:").trim();
            let lead_claim = lead_claim(rest);

            let stale = match folder {
                "done" => claims_unfinished(lead_claim),
                "accepted" => lead_claim.contains("Proposed"),
                _ => false,
            };
            if stale {
                disagreements.push(format!(
                    "  {}\n    says {status_line:?} but sits in rfcs/{folder}/",
                    path.strip_prefix(repo_root()).unwrap_or(&path).display(),
                ));
            }
        }
    }

    assert!(
        disagreements.is_empty(),
        "an RFC's own Status: line asserts a state its folder contradicts, and the folder wins \
         (RFC-000):\n{}\nRFC-037's own argument was that this divergence misleads a reader in \
         the direction of \"this still needs deciding\" -- and this is the line a reader sees \
         first, before the handoff pack the sibling check above reads.",
        disagreements.join("\n")
    );
}

/// `doc-invariants-completion.md` gap 2: RFC-034, RFC-035 and RFC-036
/// were accepted 2026-08-18 and none appeared in `rfcs/delivery-plan.md`
/// until 2026-08-25, added retroactively when a reviewer noticed while
/// scoping something else -- the third occurrence of this exact gap,
/// not the first. `delivery-plan.md` is the file that answers "what is
/// startable work"; an accepted RFC missing from it is invisible to
/// whoever is looking for one. `proposed/` is deliberately exempt -- an
/// RFC under review has not been scheduled and should not be in the
/// queue yet.
///
/// **Matches on the RFC number in the table's first column and nothing
/// else**, per this slice's own instruction: `delivery-plan.md`'s rows
/// are prose, not a schema, and anything stricter breaks the next time
/// a row is reworded. A pipe-table row whose first cell, trimmed, is
/// not exactly three ASCII digits (a header row, a separator row, or an
/// unrelated table's own first column, e.g. `RFC-021 command approval`)
/// is not a match and is silently skipped, matching every other row
/// that is not this table at all.
///
/// **Only checks RFC-014 and above** -- the document's own header says
/// "Covers: M8 through M14," and RFC-014 is that coverage's own named
/// start ("RFC-014's substrate outcome constrains every GUI RFC after
/// it"). Confirmed empirically before adding the cutoff, not assumed:
/// every RFC 014 and above already has a row; every one of RFC-000
/// through RFC-013 (the pre-GUI, pre-M8 foundation) has none and was
/// never meant to. Checking those thirteen would not catch a real gap
/// -- it would invent one this document never claimed to close.
#[test]
fn every_accepted_or_done_rfc_has_a_delivery_plan_row() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };

    let plan_path = rfcs.join("delivery-plan.md");
    let Ok(plan) = std::fs::read_to_string(&plan_path) else {
        eprintln!("skipped: rfcs/delivery-plan.md is not packaged with the published crate");
        return;
    };

    let scheduled: std::collections::HashSet<String> = plan
        .lines()
        .filter_map(|line| {
            let number = line.trim().strip_prefix('|')?.split('|').next()?.trim();
            (number.len() == 3 && number.chars().all(|c| c.is_ascii_digit()))
                .then(|| number.to_owned())
        })
        .collect();

    // `delivery-plan.md`'s own header: "Covers: M8 through M14
    // (`0.4.x` -> `1.0.0`)". RFC-014 is that coverage's own named start
    // ("RFC-014's substrate outcome constrains every GUI RFC after
    // it") -- confirmed empirically, not assumed: every RFC 014 and
    // above already has a row; every RFC below it (000-013, the
    // pre-GUI, pre-M8 foundation) has none and was never meant to.
    // Flagging those thirteen would not be this check catching a real
    // gap -- it would be this check inventing one the document itself
    // never claimed to close, exactly the "stricter than the document
    // actually is" failure this slice's own instruction warns against.
    const DELIVERY_PLAN_COVERAGE_STARTS_AT_RFC: u32 = 14;

    let mut missing = Vec::new();
    for folder in ["accepted", "done"] {
        let Ok(entries) = std::fs::read_dir(rfcs.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.len() < 3 || !name[..3].chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let number = name[..3].to_owned();
            if number.parse::<u32>().unwrap_or(0) < DELIVERY_PLAN_COVERAGE_STARTS_AT_RFC {
                continue;
            }
            // RFC-037 is a process RFC (the five-folder lifecycle
            // policy itself, `rfcs/000-rfc-lifecycle-policy.md`'s own
            // successor), not "startable work" `delivery-plan.md`
            // tracks -- the document's own prose names it directly
            // ("look in rfcs/accepted/, which holds exactly those
            // (RFC-037, 2026-08-19)") without giving it a queue row,
            // the same narrow, named exception the sibling link-check
            // above gives RFC-000. Not a wildcard: a second, genuinely
            // process-only RFC would need its own explicit line here,
            // not a pattern match on "no row exists."
            if number == "037" {
                continue;
            }
            if !scheduled.contains(&number) {
                missing.push(format!("  RFC-{number} (rfcs/{folder}/{name})"));
            }
        }
    }

    assert!(
        missing.is_empty(),
        "an RFC in accepted/ or done/ has no row in rfcs/delivery-plan.md, so it is invisible \
         to whoever is looking for startable work:\n{}\nThis is the gap RFC-034/035/036 fell \
         into for a week -- found by a reviewer scoping something else, the third occurrence, \
         not the first.",
        missing.join("\n")
    );
}

/// Review 499 at RFC-027: `claims_unfinished` was already applied to an RFC's own `Status:`
/// line and to a handoff pack's `source_rfc_status` field -- **`delivery-plan.md`'s own queue
/// row is a third place the same claim is written, and the only one left unchecked**. Both of
/// the last two releases left this field stale, by different people: RFC-027's own row still
/// read "Accepted" after the RFC closed, and RFC-065's row still read "`0.30.0` candidate, not
/// yet published" after `0.30.0` actually published, found only because *this* RFC's closure
/// made someone look at the same field. Two people, two consecutive releases, one field, and
/// the sibling checks' own machinery already sat right next to the gap.
///
/// Reuses [`lead_claim`] and [`claims_unfinished`] unchanged -- the identical predicate the
/// sibling checks already apply to the RFC's own `Status:` line and the handoff pack's own
/// field, not a fourth, independently-worded one for this third site. Row-matching reuses
/// [`every_accepted_or_done_rfc_has_a_delivery_plan_row`]'s own rule (first cell, trimmed,
/// exactly three ASCII digits; anything else -- a header, a separator, an unrelated table's own
/// first column -- is silently not this table and skipped), so a row this slice does not
/// recognise as the RFC Queue table is never treated as resolved as a non-match.
#[test]
fn every_delivery_plan_row_agrees_with_its_rfc_folder() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };

    let plan_path = rfcs.join("delivery-plan.md");
    let Ok(plan) = std::fs::read_to_string(&plan_path) else {
        eprintln!("skipped: rfcs/delivery-plan.md is not packaged with the published crate");
        return;
    };

    let located = rfc_folder_by_number(&rfcs);

    let mut disagreements = Vec::new();
    for line in plan.lines() {
        let Some(rest) = line.trim().strip_prefix('|') else {
            continue;
        };
        let mut cells = rest.split('|');
        let Some(number) = cells.next().map(str::trim) else {
            continue;
        };
        if number.len() != 3 || !number.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let Some(folder) = located.get(number) else {
            continue;
        };
        // The Status column is the table's last cell (`| RFC | Title | Milestone |
        // Depends on | Headless | Status |`). The row's own trailing `|` (every row
        // here ends with one, closing the Status cell) means `split('|')`'s own last
        // piece is empty, not the status text -- drop it before taking what is now
        // the real last piece. (A first version of this check rejoined every
        // remaining cell with `|` instead, which does not isolate Status at all --
        // it silently read Title's own text as the claim and never matched
        // `claims_unfinished`, so it could not have caught anything. Found by
        // ablating this check itself before trusting it, not by reasoning about it.)
        let mut remaining: Vec<&str> = cells.collect();
        if remaining.last().is_some_and(|cell| cell.trim().is_empty()) {
            remaining.pop();
        }
        let Some(status_cell) = remaining.last().map(|cell| cell.trim()) else {
            continue;
        };
        if status_cell.is_empty() {
            continue;
        }
        let claim = lead_claim(status_cell);

        let stale = match folder.as_str() {
            "done" => claims_unfinished(claim),
            "accepted" => claim.contains("Proposed"),
            _ => false,
        };
        if stale {
            disagreements.push(format!(
                "  RFC-{number} says {claim:?} in rfcs/delivery-plan.md but sits in rfcs/{folder}/"
            ));
        }
    }

    assert!(
        disagreements.is_empty(),
        "delivery-plan.md's own queue row asserts a state the RFC's folder contradicts, and the \
         folder wins (RFC-000):\n{}\nThis is the check that would have caught RFC-027's own row \
         still saying \"Accepted\" after the RFC closed, and RFC-065's own row still saying \
         \"candidate, not yet published\" after 0.30.0 actually published -- the same drift the \
         two sibling checks already catch in the RFC file and the handoff pack, now caught here \
         too.",
        disagreements.join("\n")
    );
}

/// Every link target written in `source`, in order: the text between `](`
/// and the next `)`. A badge's image and its link are both returned.
fn markdown_link_targets(source: &str) -> Vec<&str> {
    let mut targets = Vec::new();
    for (index, _) in source.match_indices("](") {
        let tail = &source[index + 2..];
        if let Some(end) = tail.find(')') {
            targets.push(&tail[..end]);
        }
    }
    targets
}

/// The relative links in `document` that do not resolve, one formatted
/// line each. Shared by every relative-link check in this file, so the
/// rules below are written once.
///
/// A URL (`://`), an absolute path (leading `/`), or a same-document
/// anchor (leading `#`) is not a relative link and is skipped before its
/// anchor is stripped, so `#foo` alone is excluded here rather than by
/// falling out of the extension check. Only `.md` and image targets are
/// checked.
fn broken_relative_links_in(document: &Path) -> Vec<String> {
    let Ok(source) = std::fs::read_to_string(document) else {
        return Vec::new();
    };
    let mut broken = Vec::new();
    for raw_target in markdown_link_targets(&source) {
        if raw_target.contains("://") || raw_target.starts_with('/') || raw_target.starts_with('#')
        {
            continue;
        }
        let target = raw_target.split('#').next().unwrap_or(raw_target);
        let is_checked_target = [".md", ".png", ".jpg", ".svg"]
            .iter()
            .any(|ext| target.ends_with(ext));
        if !is_checked_target {
            continue;
        }
        let resolved = document
            .parent()
            .expect("a document always has a parent")
            .join(target);
        if !resolved.exists() {
            broken.push(format!(
                "  {} -> {target}",
                document
                    .strip_prefix(repo_root())
                    .unwrap_or(document)
                    .display(),
            ));
        }
    }
    broken
}

/// Every relative link inside `rfcs/` -- to another document (`.md`) or
/// to an image (`.png`/`.jpg`/`.svg`) -- resolves to a real file. Matches
/// a bare relative target (`foo.png`) as well as one written with a
/// leading `./` or `../`; a URL (`://`), an absolute path (leading `/`),
/// or a same-document anchor (leading `#`) is not a link into this tree
/// and is excluded before it ever reaches the extension check.
///
/// `RFC-000` is excluded: it teaches the lifecycle using invented
/// example filenames (`./done/010-revoke-tokens.md`) that are not meant
/// to exist. That exclusion is narrow and named, not a wildcard.
#[test]
fn every_relative_link_in_the_rfc_tree_resolves() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };

    let mut documents = Vec::new();
    markdown_files(&rfcs, &mut documents);
    assert!(!documents.is_empty(), "rfcs/ exists but holds no markdown");

    let mut broken = Vec::new();
    for document in &documents {
        if document.file_name().is_some_and(|name| {
            name.to_string_lossy()
                .starts_with("000-rfc-lifecycle-policy")
        }) {
            continue;
        }
        broken.extend(broken_relative_links_in(document));
    }

    assert!(
        broken.is_empty(),
        "broken relative link(s) in the RFC tree:\n{}\nResolving links is mechanical; \
         guessing which string a reference contains is not -- a reference written \
         `./023-...` never spells its own folder, so a grep for `accepted/023` cannot \
         reach it.",
        broken.join("\n")
    );
}

fn book_src_dir() -> Option<PathBuf> {
    let dir = repo_root().join("docs/src");
    dir.is_dir().then_some(dir)
}

/// Every target `SUMMARY.md` links to, as a path relative to `docs/src`.
fn summary_targets(book_src: &Path) -> Vec<String> {
    let Ok(source) = std::fs::read_to_string(book_src.join("SUMMARY.md")) else {
        return Vec::new();
    };
    let mut targets = Vec::new();
    for (index, _) in source.match_indices("](") {
        let tail = &source[index + 2..];
        let Some(end) = tail.find(')') else { continue };
        let raw = &tail[..end];
        if raw.contains("://") || raw.starts_with('/') || raw.starts_with('#') {
            continue;
        }
        let target = raw.split('#').next().unwrap_or(raw);
        if !target.ends_with(".md") {
            continue;
        }
        targets.push(target.trim_start_matches("./").to_owned());
    }
    targets
}

/// Every page under `docs/src/` is listed in `SUMMARY.md`.
///
/// **A page mdBook is never told about is invisible in the book and
/// nothing says so.** `mdbook build` succeeds, the file is simply not
/// rendered and not reachable from any navigation -- the same class of
/// silent failure as the status fields above, which is why this is a
/// test rather than a convention. Bought at PR-DOC-B, the slice that
/// starts adding pages: the risk is only real once `docs/src/users/`
/// holds chapters someone can forget to list.
///
/// `SUMMARY.md` is not a page and does not list itself.
#[test]
fn every_page_in_the_book_is_listed_in_its_summary() {
    let Some(book_src) = book_src_dir() else {
        eprintln!("skipped: docs/ is not packaged with the published crate");
        return;
    };

    let mut pages = Vec::new();
    markdown_files(&book_src, &mut pages);
    assert!(!pages.is_empty(), "docs/src/ exists but holds no markdown");

    let targets = summary_targets(&book_src);
    let mut orphaned = Vec::new();
    for page in &pages {
        let relative = page
            .strip_prefix(&book_src)
            .expect("a page is under docs/src")
            .to_string_lossy()
            .replace('\\', "/");
        if relative == "SUMMARY.md" {
            continue;
        }
        if !targets.contains(&relative) {
            orphaned.push(format!("  docs/src/{relative}"));
        }
    }

    assert!(
        orphaned.is_empty(),
        "page(s) under docs/src/ that SUMMARY.md never lists, so they are in the repository \
         but not in the book:\n{}\nmdBook does not report this -- the build succeeds and the \
         page is simply unreachable.",
        orphaned.join("\n")
    );
}

/// The reverse direction: every `SUMMARY.md` entry names a file that
/// exists.
///
/// **Deliberately a separate test from the one above, not a second
/// assertion inside it.** An unlisted page and an entry pointing at
/// nothing are different defects with different fixes -- one is a page
/// nobody can reach, the other a navigation entry that breaks when
/// clicked -- and one test failing for either reason cannot tell a
/// reader which happened. (Response 367's lesson: a test asserting two
/// properties, where ablating either fails the same test, is why they
/// are two.)
#[test]
fn every_summary_entry_names_a_page_that_exists() {
    let Some(book_src) = book_src_dir() else {
        eprintln!("skipped: docs/ is not packaged with the published crate");
        return;
    };

    let targets = summary_targets(&book_src);
    assert!(
        !targets.is_empty(),
        "docs/src/SUMMARY.md lists no pages at all"
    );

    let mut dangling = Vec::new();
    for target in &targets {
        if !book_src.join(target).exists() {
            dangling.push(format!("  SUMMARY.md -> {target}"));
        }
    }

    assert!(
        dangling.is_empty(),
        "SUMMARY.md entr(ies) naming a file that does not exist:\n{}",
        dangling.join("\n")
    );
}

/// The book's published root. `README.md` links here with absolute URLs,
/// because crates.io rewrites a relative link against the crate's own
/// directory, where it does not exist (see `the_readme_has_no_relative_links`).
const BOOK_URL: &str = "https://nabbisen.github.io/tekstide/";

/// PR-DOC-C: the relative-link check, extended to the book's own source and
/// to `CONTRIBUTING.md`. **Link rot in the front door should be a failing
/// test, not a release-gate finding**, and this is the slice that created
/// those links.
#[test]
fn every_relative_link_in_the_book_source_and_contributing_resolves() {
    let Some(book_src) = book_src_dir() else {
        eprintln!("skipped: docs/ is not packaged with the published crate");
        return;
    };
    let mut documents = Vec::new();
    markdown_files(&book_src, &mut documents);
    documents.push(repo_root().join("CONTRIBUTING.md"));

    let broken = documents
        .iter()
        .flat_map(|document| broken_relative_links_in(document))
        .collect::<Vec<_>>();

    assert!(
        broken.is_empty(),
        "broken relative link(s) in the book source or CONTRIBUTING.md:\n{}",
        broken.join("\n")
    );
}

/// Every link target in `source` that a renderer would follow, in three
/// forms: markdown `[text](target)`, HTML `src="…"` / `href="…"` attributes,
/// and reference-style definitions `[label]: target`. Response 392 found the
/// first version caught only the markdown form, and **the HTML form is the one
/// that broke the logo at `0.14.0`**.
fn readme_link_targets(source: &str) -> Vec<String> {
    let mut targets = markdown_link_targets(source)
        .into_iter()
        .map(str::to_owned)
        .collect::<Vec<_>>();

    for attribute in ["src=", "href="] {
        for (index, _) in source.match_indices(attribute) {
            let tail = &source[index + attribute.len()..];
            let Some(quote) = tail.chars().next().filter(|c| *c == '"' || *c == '\'') else {
                continue;
            };
            if let Some(end) = tail[1..].find(quote) {
                targets.push(tail[1..1 + end].to_owned());
            }
        }
    }

    for line in source.lines() {
        let trimmed = line.trim_start();
        if line.len() - trimmed.len() > 3 || !trimmed.starts_with('[') {
            continue;
        }
        let Some(close) = trimmed.find("]:") else {
            continue;
        };
        if let Some(target) = trimmed[close + 2..].split_whitespace().next() {
            targets.push(target.trim_matches(|c| c == '<' || c == '>').to_owned());
        }
    }

    targets
}

/// `README.md` is the `tekstide` crate's crates.io page
/// (`readme = "../../README.md"`). **crates.io rewrites a relative link
/// against the crate's own directory**: a relative `CHANGELOG.md` in `0.18.0`'s
/// README rendered as `…/blob/HEAD/crates/tekstide/CHANGELOG.md`, which does
/// not exist (response 392 fetched it). So a relative link that works on GitHub
/// is broken for every registry reader, which is why every link here is
/// absolute. All three link forms are checked. A same-document anchor (`#…`) is
/// not a path and is allowed.
#[test]
fn the_readme_has_no_relative_links() {
    let Some(_) = book_src_dir() else {
        eprintln!("skipped: the repository layout is not packaged with the published crate");
        return;
    };
    let source = std::fs::read_to_string(repo_root().join("README.md"))
        .expect("README.md exists at the repository root");

    let relative = readme_link_targets(&source)
        .into_iter()
        .filter(|target| !target.contains("://") && !target.starts_with('#'))
        .map(|target| format!("  README.md -> {target}"))
        .collect::<Vec<_>>();

    assert!(
        relative.is_empty(),
        "relative link(s) in README.md:\n{}\ncrates.io rewrites these against the crate's own \
         directory (crates/tekstide/), where they do not exist, so every registry reader gets a \
         broken link. Write them as absolute URLs: the book at {BOOK_URL}, repository files under \
         https://github.com/nabbisen/tekstide/blob/main/.",
        relative.join("\n")
    );
}

/// Every link from `README.md` into the published book names a page that
/// exists in `docs/src/`. Checked **offline**, by mapping
/// `{BOOK_URL}<path>.html` to `docs/src/<path>.md`, so link rot in the front
/// door fails a test without the test needing the network.
#[test]
fn every_book_link_in_the_readme_names_a_page_that_exists() {
    let Some(book_src) = book_src_dir() else {
        eprintln!("skipped: docs/ is not packaged with the published crate");
        return;
    };
    let source = std::fs::read_to_string(repo_root().join("README.md"))
        .expect("README.md exists at the repository root");

    let mut checked = 0;
    let mut dangling = Vec::new();
    for target in markdown_link_targets(&source) {
        let Some(rest) = target.strip_prefix(BOOK_URL) else {
            continue;
        };
        checked += 1;
        let page = rest.split('#').next().unwrap_or(rest);
        let source_page = if page.is_empty() {
            "introduction.md".to_owned()
        } else if let Some(stem) = page.strip_suffix(".html") {
            format!("{stem}.md")
        } else {
            dangling.push(format!("  {target} (not a page URL)"));
            continue;
        };
        if !book_src.join(&source_page).is_file() {
            dangling.push(format!("  {target} -> docs/src/{source_page}"));
        }
    }

    assert!(
        checked > 0,
        "README.md links to the book nowhere, so this check would pass vacuously"
    );
    assert!(
        dangling.is_empty(),
        "README.md link(s) into the book that name no page in docs/src/:\n{}",
        dangling.join("\n")
    );
}

/// **The configuration page lists every rebindable action with the chord it
/// ships with, and nothing else.** RFC-054 D8′ makes the file's spelling the
/// Help modal's, so the page's table is the one place a user learns the action
/// names; a hand-written table would go stale the first time a rule changed.
/// Derived from the same policy the product reads, so it cannot.
#[test]
fn the_configuration_page_lists_every_rebindable_action_with_its_default_chord() {
    let page = repo_root().join("docs/src/users/configuration.md");
    let Ok(source) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: docs/ is not packaged with this crate");
        return;
    };
    let policy = tekstide_core::navigation::KeybindingPolicy::linux_mvp();
    let mut listed = 0;
    for rule in &policy.rules {
        let name = rule.action.config_name();
        let row = source
            .lines()
            .find(|line| line.starts_with("| `") && line.contains(&format!("`{name}`")));
        match rule.status() {
            tekstide_core::navigation::KeybindingStatus::Bound => {
                let row =
                    row.unwrap_or_else(|| panic!("{name} is rebindable but not in the table"));
                let chord = rule.default_binding().expect("a bound rule has a chord");
                assert!(
                    row.contains(&format!("`{chord}`")),
                    "{name}'s row does not carry its default chord {chord}: {row}"
                );
                listed += 1;
            }
            _ => assert!(
                row.is_none(),
                "{name} is not rebindable and must not be in the table of actions to rebind"
            ),
        }
    }
    assert_eq!(listed, 27, "every rebindable action is listed exactly once");
}

/// **RFC-054 PR-054-B.** The configuration page shows every colour role a user
/// can set, every font key, and the two numbers that bound them -- derived from
/// the code's own names and constants, so a role added to `Theme` (or a bound
/// changed) without the page fails here rather than going stale.
#[test]
fn the_configuration_page_names_every_theme_role_font_key_and_bound() {
    let page = repo_root().join("docs/src/users/configuration.md");
    let Ok(source) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: docs/ is not packaged with this crate");
        return;
    };
    // RFC-083 T2, T4: `[theme] base` is the section's first line, naming each of the four choices.
    let example = source
        .split("## Colors and text")
        .nth(1)
        .and_then(|section| section.split("[theme]\n").nth(1))
        .expect("the [theme] example under *Colors and text*");
    let first = example.lines().next().unwrap_or_default().trim_start();
    assert!(
        first.starts_with("base") && first[4..].trim_start().starts_with('='),
        "the page's [theme] example must open with the `base` line: {first:?}"
    );
    for choice in tekstide_core::config::ThemeChoice::ALL {
        assert!(
            first.contains(&format!("\"{}\"", choice.config_name())),
            "the `base` line names `{}`: {first:?}",
            choice.config_name()
        );
    }
    for role in tekstide_core::config::ThemeRole::ALL {
        let name = role.config_name();
        assert!(
            source.lines().any(|line| {
                line.trim_start().starts_with(name)
                    && line.trim_start()[name.len()..]
                        .trim_start()
                        .starts_with('=')
            }),
            "the page's [theme] example has no line for `{name}`"
        );
    }
    for key in ["family", "body_size", "heading_size", "status_size"] {
        assert!(
            source.lines().any(|line| {
                line.trim_start().starts_with(key)
                    && line.trim_start()[key.len()..].trim_start().starts_with('=')
            }),
            "the page's [font] example has no line for `{key}`"
        );
    }
    let minimum = tekstide_core::config::MIN_TEXT_CONTRAST;
    assert!(
        source.contains(&format!("**{minimum}:1**")),
        "the page must state the {minimum}:1 minimum"
    );
    let (low, high) = (
        tekstide_core::config::MIN_FONT_SIZE_PX,
        tekstide_core::config::MAX_FONT_SIZE_PX,
    );
    assert!(
        source.contains(&format!("{low}–{high} pixels")),
        "the page must state the {low}–{high} pixel bound"
    );
}

/// **Review 658: the page's own `[font]` example values drifted from the
/// real defaults silently once already** -- `body_size = 16` was shown
/// on this page while the real default was still `14.0`, caught only
/// because a review happened to check it by hand, not by any test. The
/// test above only checks that each key is *present*, which is why that
/// drift was invisible to the gate. This page is the defaults
/// documentation, not an arbitrary example (unlike `[theme]`'s own
/// colours, which the RFC-054 test above deliberately does not pin to a
/// real default scheme), so its font-size numbers are pinned against
/// `FontSizes::default` directly -- every `key = value` line found,
/// not merely the first, so a page with two example blocks (the
/// quick-start one and the full one) cannot drift in one while the
/// other happens to still be right.
#[test]
fn the_configuration_page_font_size_examples_match_the_real_defaults() {
    let page = repo_root().join("docs/src/users/configuration.md");
    let Ok(source) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: docs/ is not packaged with this crate");
        return;
    };
    let defaults = tekstide_core::config::FontSizes::default();
    for (key, expected) in [
        ("body_size", defaults.body),
        ("heading_size", defaults.heading),
        ("status_size", defaults.status),
    ] {
        let mut found = 0;
        for line in source.lines() {
            let trimmed = line.trim_start();
            let Some(after_key) = trimmed.strip_prefix(key) else {
                continue;
            };
            let Some(after_equals) = after_key.trim_start().strip_prefix('=') else {
                continue;
            };
            let value_text: String = after_equals
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            let value: f32 = value_text.parse().unwrap_or_else(|_| {
                panic!("{key}'s own example line has no readable number: {line}")
            });
            assert_eq!(
                value, expected,
                "the page's `{key}` example shows {value}, but FontSizes::default() is \
                 {expected} -- this page is the defaults documentation, not a free-standing \
                 example: {line}"
            );
            found += 1;
        }
        assert!(
            found > 0,
            "no `{key}` example line found on the page at all"
        );
    }
}

/// **RFC-054 PR-054-C.** The numbers the configuration page states about the
/// scrollback cap, the focus border and the scrim are the code's own constants,
/// formatted -- so changing a cap without the page fails here.
#[test]
fn the_configuration_page_states_the_scrollback_cap_and_the_other_limits() {
    let page = repo_root().join("docs/src/users/configuration.md");
    let Ok(source) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: docs/ is not packaged with this crate");
        return;
    };
    let grouped = |number: usize| {
        let digits = number.to_string();
        let mut out = String::new();
        for (index, digit) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                out.push(',');
            }
            out.push(digit);
        }
        out
    };
    let cap = grouped(tekstide_core::config::MAX_SCROLLBACK_LINES);
    assert!(
        source.contains(&format!("at most {cap}")) && source.contains(&format!("**{cap} lines**")),
        "the page must state the {cap}-line cap"
    );
    assert!(
        source.contains(&format!(
            "The default is {} lines",
            grouped(tekstide_core::config::DEFAULT_SCROLLBACK_LINES)
        )),
        "the page must state the default scrollback"
    );
    let budget_mib = tekstide_core::config::SCROLLBACK_BUDGET_BYTES / (1024 * 1024);
    assert!(
        source.contains(&format!("**{budget_mib} MiB**")),
        "the page must state the {budget_mib} MiB budget"
    );
    assert!(
        source.contains(&format!(
            "held to **{}:1**",
            tekstide_core::config::MIN_FOCUS_CONTRAST
        )),
        "the page must state the focus border's minimum"
    );
    let percent = (tekstide_core::config::MAX_SCRIM_ALPHA * 100.0).round();
    assert!(
        source.contains(&format!("above {percent} % opaque")),
        "the page must state the scrim's opacity cap"
    );
    assert!(
        source
            .lines()
            .any(|line| line.trim_start().starts_with("scrollback_lines") && line.contains('=')),
        "the page's example has no `scrollback_lines` line"
    );
}

/// **RFC-055 PR-055-C.** The configuration page names `explorer.show_ignored` and
/// its default, and the default it states is the code's.
#[test]
fn the_configuration_page_names_the_explorer_setting_and_its_default() {
    let page = repo_root().join("docs/src/users/configuration.md");
    let Ok(source) = std::fs::read_to_string(&page) else {
        eprintln!("skipped: docs/ is not packaged with this crate");
        return;
    };
    let default = tekstide_core::config::ExplorerSettings::default().show_ignored;
    assert!(
        source
            .lines()
            .any(|line| line.trim_start().starts_with("show_ignored")
                && line.contains(&format!("= {default}"))),
        "the page's [explorer] example has no `show_ignored = {default}` line"
    );
    assert!(
        source.contains("`[explorer] show_ignored` is `false` by default") && !default,
        "the page must state the default, and it must be the code's"
    );
    assert!(
        source.contains("core.excludesFile"),
        "the page must name what is not honoured"
    );
}

// --- RFC-055 PR-055-C: a released RFC lives in `done/` ------------------------

/// Every `RFC-NNN` a **released** changelog section names, with the section's
/// heading. A section is released when it carries a `Status: ... released` line;
/// `## Unreleased` and a release candidate are not.
fn rfcs_named_by_released_sections(changelog: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut heading = String::new();
    let mut body = String::new();
    let flush = |heading: &str, body: &str, found: &mut Vec<(String, String)>| {
        // Not `.contains("released on")` -- review 511's own candidate cut wrote
        // `0.31.0`'s and `0.32.0`'s own `Status:` lines as `"released 2026-10-09."`,
        // dropping the "on" every earlier release used, and a substring match that
        // only recognised the older wording would silently stop seeing the two
        // newest releases as released at all.
        let released = body
            .lines()
            .any(|line| line.starts_with("Status:") && line.to_lowercase().contains("released"));
        if !released {
            return;
        }
        let bytes = body.as_bytes();
        let mut index = 0;
        while let Some(at) = body[index..].find("RFC-") {
            let start = index + at + 4;
            let digits: String = body[start..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            if digits.len() == 3 {
                found.push((heading.to_owned(), digits));
            }
            index = start.min(bytes.len());
        }
    };
    for line in changelog.lines() {
        if line.starts_with("## ") {
            flush(&heading, &body, &mut found);
            heading = line.trim_start_matches("## ").to_owned();
            body.clear();
        } else {
            body.push_str(line);
            body.push('\n');
        }
    }
    flush(&heading, &body, &mut found);
    found
}

/// `(id, folder)` for every RFC still in a folder that means "not yet finished".
fn in_flight_rfcs(rfcs: &Path) -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for folder in ["accepted", "proposed"] {
        let Ok(entries) = std::fs::read_dir(rfcs.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some((id, _)) = name.split_once('-')
                && id.len() == 3
                && id.chars().all(|c| c.is_ascii_digit())
            {
                out.push((id.to_owned(), folder));
            }
        }
    }
    out
}

/// The violations: an RFC a released section names that is still in `accepted/` or
/// `proposed/`. Pure, so a test can plant one.
fn released_rfcs_still_in_flight(
    changelog: &str,
    in_flight: &[(String, &'static str)],
) -> Vec<String> {
    let mut violations = Vec::new();
    for (heading, id) in rfcs_named_by_released_sections(changelog) {
        for (in_flight_id, folder) in in_flight {
            if *in_flight_id == id {
                // **Two remedies, because there are two causes** (review 433 Q3).
                // The other cause -- someone adds an RFC to `proposed/` and an old
                // released section that happened to name that number starts
                // failing -- must not be "fixed" by moving an unshipped RFC to
                // `done/`, which would make the record lie: the failure this
                // invariant exists to prevent, caused by the invariant.
                let message = format!(
                    "RFC-{id} is named by the released section `{heading}` but lives in rfcs/{folder}/. \
                     Either (1) it shipped in that release -- then it is finished, so close it: \
                     move it to rfcs/done/ as part of the release; or (2) the section only MENTIONS \
                     it (a plan, a reservation, a number reused by a later RFC) -- then it did not \
                     ship in that release, so reword the section and leave the RFC where it is. \
                     Do not move an RFC that has not shipped to done/ to satisfy this check."
                );
                if !violations.contains(&message) {
                    violations.push(message);
                }
            }
        }
    }
    violations
}

/// **Carried from RFC-053's closeout.** RFC-053 shipped as `0.23.0` and stayed in
/// `accepted/` through `0.24.0` and `0.25.0`, so for three releases the index said
/// work was in flight that had shipped; nothing related a release to a folder.
/// This does. It passes on the repository as it is; the test below plants the
/// violation it exists to catch.
#[test]
fn an_rfc_a_release_names_lives_in_done() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with this crate");
        return;
    };
    let Ok(changelog) = std::fs::read_to_string(repo_root().join("CHANGELOG.md")) else {
        eprintln!("skipped: CHANGELOG.md is not packaged with this crate");
        return;
    };
    assert!(
        rfcs_named_by_released_sections(&changelog).len() > 20,
        "the check must actually read the released sections it guards"
    );
    let violations = released_rfcs_still_in_flight(&changelog, &in_flight_rfcs(&rfcs));
    assert!(violations.is_empty(), "{violations:#?}");
}

/// The check fails against a planted violation and passes without it -- and it
/// reads *released* sections only, so an RFC an unreleased section or a release
/// candidate names is not a violation until it ships.
#[test]
fn the_released_rfc_check_catches_a_planted_violation_and_nothing_else() {
    let changelog = "\
## Unreleased

Adds things (RFC-055).

## 0.26.0 - Candidate

Status: release candidate; not yet published or tagged.

RFC-055 is in this one.

## 0.25.0 - The Window

Status: **released on 2026-09-24.** Published.

Re-read against what RFC-054 changed. RFC-061 is reserved.

## 0.24.0 - The Tree

Status: **released on 2026-09-24.** Published.

RFC-052 and RFC-053.
";
    let in_flight = vec![
        ("055".to_owned(), "accepted"),
        ("061".to_owned(), "proposed"),
    ];

    // Nothing planted: the unreleased and candidate sections name RFC-055 and are
    // not violations; RFC-061 (in `proposed/`) is named by a *released* section.
    let found = released_rfcs_still_in_flight(changelog, &in_flight);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("RFC-061") && found[0].contains("0.25.0"));

    // Plant the violation the check exists for: a released section names an RFC
    // that is still in `accepted/`.
    let planted = changelog.replace("what RFC-054 changed", "what RFC-055 changed");
    let found = released_rfcs_still_in_flight(&planted, &in_flight);
    assert!(
        found
            .iter()
            .any(|message| message.contains("RFC-055") && message.contains("rfcs/accepted/")),
        "{found:#?}"
    );
    // Review 433 Q3: the message names BOTH remedies, and forbids the wrong one.
    let message = found
        .iter()
        .find(|message| message.contains("RFC-055"))
        .expect("a message");
    assert!(
        message.contains("(1)") && message.contains("move it to rfcs/done/"),
        "{message}"
    );
    assert!(
        message.contains("(2)") && message.contains("reword the section"),
        "{message}"
    );
    assert!(
        message.contains("Do not move an RFC that has not shipped"),
        "{message}"
    );

    // ...and finishing the RFC (moving it out of the in-flight folders) clears it.
    let done = vec![("061".to_owned(), "proposed")];
    assert!(
        released_rfcs_still_in_flight(&planted, &done)
            .iter()
            .all(|message| !message.contains("RFC-055"))
    );
}

// --- Review 522: the changelog's own "released" claim needs a ground truth
// it cannot write ----------------------------------------------------------
//
// Every check above, and `every_readme_row_agrees_with_the_changelogs_release_state`
// below, takes `rfcs_named_by_released_sections` -- which reads `CHANGELOG.md`'s
// own `Status: ... released` line -- as ground truth for "this version shipped."
// That line is written by the same candidate-cut commit as the other four
// places a publish state is recorded, so a cut that writes "released" too
// early does not fail any of those checks: it *passes* them, and then
// *obliges* `rfcs/README.md`, `rfcs/delivery-plan.md` and the RFC's own two
// files to agree with the same false claim to stay green. Found exactly this
// way at review 522: `0.34.0`'s own candidate cut wrote `CHANGELOG.md:5` as
// `Status: **released 2026-10-11.**` a day before any publish, and
// `rfc_docs_invariants` passed 19/19 throughout, because the one document the
// checks trust is the one that lied.
//
// `rfcs/handoffs/release-<version>.md` is written only by the publish commit
// itself, never earlier -- `0.28.0` through `0.33.0` each got one from that
// version's own publish commit (`794ac77`, `4403813`, `cf12b7a`) and none
// before. A release candidate cutting its own version bump cannot write this
// file for itself without also writing the publish steps (the tag,
// `cargo publish`, `post-publish-check.sh`) the file is evidence of -- which
// is what makes it a ground truth the other five places cannot forge, unlike
// `CHANGELOG.md`'s own `Status:` line.

/// `(heading, body)` of the first `## ` section in `changelog` -- the newest
/// entry, since every release is prepended above the ones before it. **Only
/// the newest entry is checked below, deliberately not the whole file**: the
/// ground truth this check relies on, `release-<version>.md`, was only
/// started at `0.19.0` and adopted inconsistently until `0.28.0` (checked:
/// `0.20.0` has one, `0.21.0` through `0.27.0` do not), so scanning every
/// historical section would fail on releases that correctly shipped before
/// the record-keeping convention existed, not ones with a false claim. The
/// risk this check exists for is only ever live at the moment a new section
/// is written, because this project's own discipline never edits a closed
/// changelog entry afterward -- an old entry that said "released" truthfully
/// at its own publish stays true forever after.
fn newest_changelog_section(changelog: &str) -> Option<(String, String)> {
    let mut lines = changelog.lines();
    let heading = loop {
        let line = lines.next()?;
        if let Some(heading) = line.strip_prefix("## ") {
            break heading.to_owned();
        }
    };
    let mut body = String::new();
    for line in lines {
        if line.starts_with("## ") {
            break;
        }
        body.push_str(line);
        body.push('\n');
    }
    Some((heading, body))
}

/// The violation, if any: the newest `CHANGELOG.md` section's own `Status:`
/// line disagrees with whether `rfcs/handoffs/release-<version>.md` exists --
/// **in either direction** (review 523 Required 1). A first version of this
/// checked only "claims released, no record" and passed 21/21 on a planted
/// `release-0.34.0.md` left beside seven sites still correctly saying
/// "candidate" -- a real version shipped with no document admitting it, and
/// review 522's own sibling check already names this exact failure mode at
/// `0.30.0` (`CHANGELOG.md`'s section *"had never said released at all"*).
/// Pure, so a test can plant either direction; `heading` is expected to start
/// with the version (`"0.34.0 - A Project Held By One Process"`), the same
/// shape every `## ` heading in `CHANGELOG.md` already has.
fn newest_release_status_disagrees_with_the_publish_record(
    changelog: &str,
    handoffs: &Path,
) -> Option<String> {
    let (heading, body) = newest_changelog_section(changelog)?;
    let claims_released = body
        .lines()
        .any(|line| line.starts_with("Status:") && line.to_lowercase().contains("released"));
    let version = heading.split_whitespace().next()?;
    let record = handoffs.join(format!("release-{version}.md"));
    let record_exists = record.is_file();

    if claims_released && !record_exists {
        return Some(format!(
            "CHANGELOG.md's own newest section, `## {heading}`, says released, but {} does not \
             exist -- the publish record a release candidate cannot write for itself. If this \
             version has not actually been published yet, its Status line must say \"candidate, \
             not yet published\", the same wording every other candidate cut uses. \
             THE CHANGELOG IS THE DOCUMENT TO FIX.",
            record.display()
        ));
    }
    if !claims_released && record_exists {
        return Some(format!(
            "{} exists, so {version} has actually been published, but CHANGELOG.md's own newest \
             section, `## {heading}`, still says \"candidate, not yet published.\" Its Status \
             line must say \"released\", the same wording every other published release uses. \
             THE CHANGELOG IS THE DOCUMENT TO FIX.",
            record.display()
        ));
    }
    None
}

/// Deliberately run against the real tree, not a fixture: this is the check
/// that must be shown red against `0.34.0`'s own premature "released" wording
/// before that wording is fixed (review 522's own required order), so a
/// reader can see it was capable of failing rather than trusting that it
/// would have.
#[test]
fn the_newest_release_status_matches_whether_it_was_actually_published() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };
    let Ok(changelog) = std::fs::read_to_string(repo_root().join("CHANGELOG.md")) else {
        eprintln!("skipped: CHANGELOG.md is not packaged with the published crate");
        return;
    };
    let violation =
        newest_release_status_disagrees_with_the_publish_record(&changelog, &rfcs.join("handoffs"));
    assert!(violation.is_none(), "{}", violation.unwrap_or_default());
}

/// Review 523 Required 3: a drop guard, not a trailing call -- a call after
/// the assertions below is skipped by any panic above it, the same
/// fixture-leaks-on-failure shape `runtime::terminal::tests::CleanupOnDrop`
/// already exists to close, in a different crate and test binary than this
/// one, so this gets its own small copy rather than a cross-binary reuse.
struct CleanupOnDrop(PathBuf);

impl std::ops::Deref for CleanupOnDrop {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for CleanupOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The check fails against a planted violation and passes without it, in
/// **both directions**, against a real, temporary `release-<version>.md`
/// rather than only inspecting a boolean -- so this proves the file's
/// *presence*, not merely its name, is what the check reads. Also proves the
/// **only the newest section** scoping: an *older* section making the
/// identical false claim is not flagged.
#[test]
fn the_publish_record_check_catches_a_planted_violation_in_either_direction() {
    let dir = CleanupOnDrop(std::env::temp_dir().join(format!(
        "tekstide-rfc-docs-invariants-publish-record-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    )));
    std::fs::create_dir_all(&*dir).expect("a fresh temp directory must be creatable");

    // Direction 1: claims released, no record -- neither version has one yet,
    // so only the newest (0.9.0) is flagged.
    let claims_released = "\
## 0.9.0 - Unpublished

Status: **released 2026-10-11.** RFC-058 shipped here.

## 0.8.0 - Also Claims Released, With No Record, But Is Not The Newest

Status: **released 2026-10-09.** RFC-057 shipped here.
";
    let found = newest_release_status_disagrees_with_the_publish_record(claims_released, &dir);
    let message = found.expect("the newest section's own false \"released\" claim must be caught");
    assert!(message.contains("0.9.0") && message.contains("release-0.9.0.md"));
    assert!(!message.contains("0.8.0"));
    assert!(message.contains("THE CHANGELOG IS THE DOCUMENT TO FIX"));

    // Writing the missing record clears the violation.
    std::fs::write(dir.join("release-0.9.0.md"), "published").expect("must write the fixture");
    assert!(
        newest_release_status_disagrees_with_the_publish_record(claims_released, &dir).is_none()
    );

    // Direction 2 (review 523 Required 1): a real publish record exists, but
    // the newest section still says "candidate" -- the branch that would have
    // stayed silent on a shipped `0.30.0` whose own section "had never said
    // released at all" (review 522's own sibling-check comment).
    let claims_candidate = "\
## 0.10.0 - Published, But The Changelog Was Never Told

Status: **candidate, not yet published.** RFC-059 is in this one.
";
    std::fs::write(dir.join("release-0.10.0.md"), "published").expect("must write the fixture");
    let found = newest_release_status_disagrees_with_the_publish_record(claims_candidate, &dir);
    let message =
        found.expect("a real publish record with no matching \"released\" status must be caught");
    assert!(message.contains("0.10.0") && message.contains("release-0.10.0.md"));
    assert!(message.contains("THE CHANGELOG IS THE DOCUMENT TO FIX"));

    // Fixing the Status line clears the violation.
    let fixed = claims_candidate.replace("candidate, not yet published.", "released 2026-10-11.");
    assert!(newest_release_status_disagrees_with_the_publish_record(&fixed, &dir).is_none());
}

// --- Review 511: rfcs/README.md's rows are a fourth status place --------------
//
// `claims_unfinished` and the three checks above police an RFC's *lifecycle*
// state (Proposed / Accepted / Done) against its folder. A released RFC's own
// *publish* state -- "candidate, not yet published" vs. "released as `X.Y.Z`"
// -- is a second, independent claim, written in up to four places once an RFC
// closes: the RFC's own `Status:` line, the handoff pack's status field, the
// delivery-plan register row, and `rfcs/README.md`'s own Handoffs and
// Implemented rows. Three of those four already agree with each other because
// a release's own closing commit updates them together (see `8adba87`, which
// updated exactly those three for `0.31.0`). Nothing reads the fourth back
// against the changelog, which is the one place that actually knows whether a
// version shipped -- so `rfcs/README.md`'s own two rows for RFC-066 went stale
// for `0.32.0` (caught at review 511) after the identical miss already
// happened once for `0.30.0`. Building the check surfaced a second live
// instance while writing it, not only the one already reported: RFC-027's own
// two rows here still said "candidate, not yet published" for `0.31.0` days
// after `8adba87` released it everywhere else, and `CHANGELOG.md`'s own
// `0.30.0` section had never said "released" at all -- it said "scoped",
// which named a real decision (the requirements-gap disclosure) but never the
// release itself, so reading it quoted `rfcs_named_by_released_sections`
// could not have told the two apart until the wording also said so. Both
// found by running this check against the repository as it stood, not by
// rereading the four places and trusting they agreed.

/// Pipe-table rows under a given `## heading` in `source`, up to the next
/// `## ` heading or EOF -- `(number, full_row_text)` for every row whose first
/// cell, trimmed, is exactly three ASCII digits. The same lenient match
/// `every_delivery_plan_row_agrees_with_its_rfc_folder` already uses: a header
/// row, a separator row, or an amendment row written `011 A2` is not three
/// plain digits and is silently skipped, matching every other row that is not
/// this table at all.
fn readme_rows_under(source: &str, heading: &str) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let mut in_section = false;
    for line in source.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            in_section = name.trim() == heading;
            continue;
        }
        if !in_section {
            continue;
        }
        let Some(rest) = line.trim().strip_prefix('|') else {
            continue;
        };
        let Some(number) = rest.split('|').next().map(str::trim) else {
            continue;
        };
        if number.len() != 3 || !number.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        rows.push((number.to_owned(), line.to_owned()));
    }
    rows
}

/// RFC ids the newest `CHANGELOG.md` section names, but only populated when
/// that section's own "released"/"candidate" claim disagrees with whether
/// `release-<version>.md` actually exists
/// (`newest_release_status_disagrees_with_the_publish_record`). Review 523
/// Required 2: these are the ids `readme_release_state_disagreements` must
/// not blame a disagreeing `rfcs/README.md` row for, because in that state
/// the changelog is the document that is actually wrong, and the row saying
/// something different from it may well be correct.
fn rfc_ids_the_newest_section_cannot_be_trusted_about(
    changelog: &str,
    handoffs: &Path,
) -> HashSet<String> {
    if newest_release_status_disagrees_with_the_publish_record(changelog, handoffs).is_none() {
        return HashSet::new();
    }
    let Some((_, body)) = newest_changelog_section(changelog) else {
        return HashSet::new();
    };
    let mut ids = HashSet::new();
    let mut index = 0;
    while let Some(at) = body[index..].find("RFC-") {
        let start = index + at + 4;
        let digits: String = body[start..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        if digits.len() == 3 {
            ids.insert(digits);
        }
        index = start.min(body.len());
    }
    ids
}

/// The violations: a `rfcs/README.md` row whose publish-state claim disagrees
/// with whether `CHANGELOG.md` has a released section naming that RFC. Pure,
/// so a test can plant one -- review 499's own argument for the sibling check
/// on `delivery-plan.md`'s register row, repeated here because these two rows
/// are markdown table cells in exactly the same shape.
///
/// **`unverified` (review 523 Required 2): "the changelog wins" is only true
/// when something has checked the changelog itself.** Before
/// `newest_release_status_disagrees_with_the_publish_record` existed, nothing
/// had, so a false "released" claim did not fail this check -- it printed
/// remediation advice telling the reader to make two *correct* `rfcs/README.md`
/// rows agree with the lie. Any RFC id in `unverified` gets the corrected
/// message instead: fix the changelog, not this row.
fn readme_release_state_disagreements(
    readme: &str,
    released: &HashSet<String>,
    unverified: &HashSet<String>,
) -> Vec<String> {
    let mut disagreements = Vec::new();
    for heading in ["Handoffs", "Implemented"] {
        for (number, row) in readme_rows_under(readme, heading) {
            let is_released = released.contains(&number);
            let claims_candidate = row.contains("candidate, not yet published");
            let claims_released = row.contains("released as `") || row.contains("released on");
            let mismatched = (is_released && claims_candidate) || (!is_released && claims_released);
            if !mismatched {
                continue;
            }
            if unverified.contains(&number) {
                disagreements.push(format!(
                    "  `## {heading}` row for RFC-{number} disagrees with CHANGELOG.md's own \
                     newest section, but that section's own \"released\"/\"candidate\" claim has \
                     no matching `release-<version>.md` backing it (see \
                     `the_newest_release_status_matches_whether_it_was_actually_published`). THE \
                     CHANGELOG IS THE DOCUMENT TO FIX, not this row."
                ));
            } else if is_released && claims_candidate {
                disagreements.push(format!(
                    "  `## {heading}` row for RFC-{number} still says \"candidate, not yet \
                     published\" but a CHANGELOG.md released section already names it"
                ));
            } else {
                disagreements.push(format!(
                    "  `## {heading}` row for RFC-{number} claims a release no CHANGELOG.md \
                     released section names yet"
                ));
            }
        }
    }
    disagreements
}

/// Review 511: `rfcs/README.md`'s own two rows for RFC-066 said `0.32.0` was
/// still a candidate after `CHANGELOG.md` already reported it released -- the
/// architect's own publish miss, the second time (the first was `0.30.0`,
/// during RFC-027's own planning). This reads the two rows back against the
/// changelog so a third occurrence is a red test, not a reviewer's own memory.
#[test]
fn every_readme_row_agrees_with_the_changelogs_release_state() {
    let Some(rfcs) = rfcs_dir() else {
        eprintln!("skipped: rfcs/ is not packaged with the published crate");
        return;
    };
    let Ok(readme) = std::fs::read_to_string(rfcs.join("README.md")) else {
        eprintln!("skipped: rfcs/README.md is not packaged with the published crate");
        return;
    };
    let Ok(changelog) = std::fs::read_to_string(repo_root().join("CHANGELOG.md")) else {
        eprintln!("skipped: CHANGELOG.md is not packaged with the published crate");
        return;
    };

    let released: HashSet<String> = rfcs_named_by_released_sections(&changelog)
        .into_iter()
        .map(|(_, id)| id)
        .collect();
    assert!(
        released.len() > 15,
        "the check must actually read the released sections it guards"
    );

    let unverified =
        rfc_ids_the_newest_section_cannot_be_trusted_about(&changelog, &rfcs.join("handoffs"));
    let disagreements = readme_release_state_disagreements(&readme, &released, &unverified);
    // Review 524 Required 2, the part the first fix missed: the *header* above
    // the row list is a separate format string from `disagreements` itself, so
    // asserting the old wording was gone from the function's return value left
    // this literal untouched -- the sentence a reader meets first still said
    // "the changelog wins" unconditionally, contradicting the corrected rows
    // printed right under it. "The changelog wins" is only true when nothing
    // in `unverified` is involved; otherwise the changelog is exactly what the
    // rows below are saying needs fixing.
    let header = if unverified.is_empty() {
        "an RFC's publish state in rfcs/README.md disagrees with CHANGELOG.md, and the \
         changelog wins (RFC-000):"
            .to_owned()
    } else {
        let ids = {
            let mut ids: Vec<&str> = unverified.iter().map(String::as_str).collect();
            ids.sort_unstable();
            ids.iter()
                .map(|id| format!("RFC-{id}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "an RFC's publish state in rfcs/README.md disagrees with CHANGELOG.md -- but for \
             {ids}, CHANGELOG.md's own newest section is the one with no publish record backing \
             its claim. THE CHANGELOG IS THE DOCUMENT TO FIX, not these rows:"
        )
    };
    assert!(
        disagreements.is_empty(),
        "{header}\n{}\nThis is the check that would have caught RFC-066's own two rows still \
         saying \"0.32.0 candidate, not yet published\" after 0.32.0 actually released -- caught \
         by hand at review 511, the second occurrence of the identical miss (the first was \
         `0.30.0`, during RFC-027's own planning).",
        disagreements.join("\n")
    );
}

/// The check fails against a planted violation, in both directions, and
/// passes without one.
#[test]
fn the_readme_release_state_check_catches_a_planted_violation_and_nothing_else() {
    let readme = "\
## Handoffs

| RFC | Handoff Pack |
| --- | --- |
| 066 | [A Refused Close](./handoffs/066-refused-close/README.md) — **implemented and closed; \
`0.32.0` candidate, not yet published** |
| 067 | [The Sidebar](./handoffs/067-sidebar-not-a-mode/README.md) — **implemented and closed; \
`0.33.0` candidate, not yet published** |

## Implemented

| RFC | Title | Status |
| --- | --- | --- |
| 066 | [A Refused Close](./done/066-a-refused-close.md) | **Implemented and closed; `0.32.0` \
candidate, not yet published.** |
";
    let released: HashSet<String> = ["066".to_owned()].into_iter().collect();

    // Nothing planted against this `released` set: RFC-067 is not released, and
    // correctly still claims "candidate". RFC-066 is released, but every row
    // above still says "candidate" -- both are already-planted violations, not
    // something this test plants itself, so they are the baseline this test
    // starts from.
    let found = readme_release_state_disagreements(readme, &released, &HashSet::new());
    assert_eq!(found.len(), 2, "{found:#?}");
    assert!(found.iter().all(|message| message.contains("RFC-066")));
    assert!(found.iter().any(|message| message.contains("Handoffs")));
    assert!(found.iter().any(|message| message.contains("Implemented")));

    // Fix both of RFC-066's rows the way the real fix (`ebb3564`) did: say released.
    let fixed = "\
## Handoffs

| RFC | Handoff Pack |
| --- | --- |
| 066 | [A Refused Close](./handoffs/066-refused-close/README.md) — **implemented and closed; \
released as `0.32.0`** |
| 067 | [The Sidebar](./handoffs/067-sidebar-not-a-mode/README.md) — **implemented and closed; \
`0.33.0` candidate, not yet published** |

## Implemented

| RFC | Title | Status |
| --- | --- | --- |
| 066 | [A Refused Close](./done/066-a-refused-close.md) | **Implemented and closed; released as \
`0.32.0`.** |
";
    assert!(readme_release_state_disagreements(fixed, &released, &HashSet::new()).is_empty());

    // The symmetric direction: claiming a release the changelog does not report.
    let premature = "\
## Handoffs

| RFC | Handoff Pack |
| --- | --- |
| 067 | [The Sidebar](./handoffs/067-sidebar-not-a-mode/README.md) — **implemented and closed; \
released as `0.33.0`** |
";
    let found = readme_release_state_disagreements(premature, &released, &HashSet::new());
    assert!(
        found
            .iter()
            .any(|message| message.contains("RFC-067") && message.contains("Handoffs")),
        "{found:#?}"
    );
}

/// Review 523 Required 2, reproduced directly: a changelog section falsely
/// claims "released" with no publish record, and a correct `rfcs/README.md`
/// row still (correctly) says "candidate." Before the fix, this printed "the
/// changelog wins" and told the reader to make the row agree with the lie.
#[test]
fn an_unverified_changelog_claim_tells_the_reader_to_fix_the_changelog_not_the_row() {
    let readme = "\
## Handoffs

| RFC | Handoff Pack |
| --- | --- |
| 058 | [One Process](./handoffs/058-one-process-per-project/README.md) — **implemented and \
closed; `0.34.0` candidate, not yet published** |
";
    let released: HashSet<String> = ["058".to_owned()].into_iter().collect();
    let unverified: HashSet<String> = ["058".to_owned()].into_iter().collect();

    let found = readme_release_state_disagreements(readme, &released, &unverified);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].contains("RFC-058"));
    assert!(found[0].contains("THE CHANGELOG IS THE DOCUMENT TO FIX"));
    assert!(
        !found[0]
            .to_lowercase()
            .contains("still says \"candidate, not yet published\" but"),
        "must not use the old unconditional wording that blames the row: {found:#?}"
    );
}

// --- RFC-056 PR-056-A: the core pin --------------------------------------------

/// The value of `key = "…"` on the first line of `text` that starts with `key`.
fn quoted_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .find(|line| line.trim_start().starts_with(key) && line.contains('='))
        .and_then(|line| line.split('"').nth(1).map(str::to_owned))
}

/// **Every published `tekstide` up to `0.26.0` pinned its core as `version = "0"`** --
/// any `0.x`, which opts out of Cargo's own rule that `0.26` and `0.25` are incompatible --
/// so `cargo install tekstide --version 0.25.0` resolved the newest core and stopped
/// compiling. The workspace now pins the core to **this release's own version**, and this
/// fails if that pin and `[workspace.package] version` ever disagree: bumping the version for
/// a release and forgetting the pin (or the reverse) is a red test, not a broken install.
#[test]
fn the_workspace_pins_tekstide_core_to_its_own_version() {
    let Ok(manifest) = std::fs::read_to_string(repo_root().join("Cargo.toml")) else {
        eprintln!("skipped: the workspace manifest is not packaged with this crate");
        return;
    };
    let package = manifest
        .split("[workspace.package]")
        .nth(1)
        .and_then(|rest| rest.split("\n[").next())
        .expect("a [workspace.package] table");
    let version = quoted_value(package, "version").expect("the workspace version");
    let dependencies = manifest
        .split("[workspace.dependencies]")
        .nth(1)
        .expect("a [workspace.dependencies] table");
    let core_line = dependencies
        .lines()
        .find(|line| line.trim_start().starts_with("tekstide-core"))
        .expect("the tekstide-core workspace dependency");
    let pinned = core_line
        .split("version")
        .nth(1)
        .and_then(|rest| rest.split('"').nth(1))
        .expect("tekstide-core carries a version");
    assert_ne!(
        pinned, "0",
        "`version = \"0\"` means any 0.x: an older tekstide would resolve a newer core"
    );
    assert_eq!(
        pinned, version,
        "the tekstide-core pin must be bumped with every release (workspace version {version})"
    );
    assert!(
        core_line.contains("path"),
        "the pin keeps its path for the workspace build"
    );
}

/// RFC-029 release-step finding, 2026-10-14: a bare prebuilt binary ships
/// without `NOTICE` (the MIT text `rusqlite`/`libsqlite3-sys` require
/// travelling with every copy) unless something carries it along.
/// `main.rs` embeds `crates/tekstide/NOTICE` via `include_str!` so
/// `--licenses` works from any channel; this crate-local copy exists
/// only so that embedding has something to read without reaching above
/// the crate root (which a `cargo install`/crates.io build cannot do).
/// Both it and `LICENSE` are meant to be byte-identical to the
/// workspace root's own copies -- this is what keeps that true rather
/// than assuming a human updates three files together.
#[test]
fn the_crate_local_notice_and_license_do_not_drift_from_the_workspace_root() {
    let Ok(root_notice) = std::fs::read_to_string(repo_root().join("NOTICE")) else {
        eprintln!("skipped: the workspace root is not packaged with this crate");
        return;
    };
    let root_license = std::fs::read_to_string(repo_root().join("LICENSE"))
        .expect("workspace root LICENSE exists alongside NOTICE");

    // Both crate directories carry their own hand-maintained copies --
    // `release-checklist.md`'s own Package Smoke item names both, not only
    // `crates/tekstide/` (the one `main.rs` actually embeds via
    // `include_str!`). Review 556: the first draft of this test checked
    // four of the six files and missed `tekstide-core`'s pair silently.
    let tekstide_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let tekstide_core_dir = tekstide_dir.join("../tekstide-core");
    for (label, crate_dir) in [
        ("crates/tekstide", tekstide_dir.to_path_buf()),
        ("crates/tekstide-core", tekstide_core_dir),
    ] {
        let crate_notice = std::fs::read_to_string(crate_dir.join("NOTICE"))
            .unwrap_or_else(|_| panic!("{label}/NOTICE exists"));
        let crate_license = std::fs::read_to_string(crate_dir.join("LICENSE"))
            .unwrap_or_else(|_| panic!("{label}/LICENSE exists"));

        assert_eq!(
            crate_notice, root_notice,
            "{label}/NOTICE has drifted from the workspace root -- a stale copy ships at that \
             crate's own package root on crates.io, and `tekstide`'s copy is also what the \
             `--licenses` flag embeds"
        );
        assert_eq!(
            crate_license, root_license,
            "{label}/LICENSE has drifted from the workspace root"
        );
    }
}

// --- RFC-028 PR-028-F, review 651: install.sh and release.yml must agree on asset names ---

/// `install.sh`'s own `asset_name="tekstide-..."` assignments -- every
/// release asset the installer can select by name, across every
/// `os`/`arch` branch the script handles. Parsed rather than hand-copied
/// so a future branch (or a renamed asset) is read from the script's own
/// text, not from a list that can silently fall out of sync with it.
fn install_sh_asset_names(source: &str) -> std::collections::BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("asset_name=\"")?;
            let name = rest.split('"').next()?;
            Some(name.to_owned())
        })
        .collect()
}

/// `release.yml`'s own `name="tekstide-..."` assignments inside each
/// job's "stage the artifact" step -- every release asset the workflow
/// actually builds and uploads.
fn release_yml_staged_asset_names(source: &str) -> std::collections::BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once("name=\"tekstide-")?;
            let name = rest.split('"').next()?;
            Some(format!("tekstide-{name}"))
        })
        .collect()
}

/// The single choke-point both the real check below and its own
/// planted-violation proof call -- **review 651 round 2**: the first
/// version of this test re-implemented the set-difference comparison
/// inline inside the planted-violation test instead of calling this,
/// so the two could drift and the proof would still pass. Returns
/// (installer-only names, workflow-only names), each empty when the two
/// agree.
fn install_sh_release_yml_asset_name_disagreements(
    installer_names: &std::collections::BTreeSet<String>,
    workflow_names: &std::collections::BTreeSet<String>,
) -> (Vec<String>, Vec<String>) {
    (
        installer_names
            .difference(workflow_names)
            .cloned()
            .collect(),
        workflow_names
            .difference(installer_names)
            .cloned()
            .collect(),
    )
}

/// **Review 651**: nothing related `install.sh`'s asset names to
/// `release.yml`'s before this test -- both are hand-written strings in
/// two separate files, and a name mismatch there is the single failure
/// mode that 404s a real user running the published one-liner. Asserts
/// both directions: every asset the installer can select is one the
/// workflow actually stages, and the reverse (an asset the workflow
/// builds that the installer can never reach is dead weight, not a
/// defect in itself, but still worth knowing about rather than silently
/// carrying).
#[test]
fn every_install_sh_asset_name_is_one_release_yml_actually_stages_and_the_reverse() {
    let Ok(install_sh) = std::fs::read_to_string(repo_root().join("install.sh")) else {
        eprintln!("skipped: install.sh is not packaged with this crate");
        return;
    };
    let Ok(release_yml) =
        std::fs::read_to_string(repo_root().join(".github/workflows/release.yml"))
    else {
        eprintln!("skipped: .github/workflows/release.yml is not packaged with this crate");
        return;
    };

    let installer_names = install_sh_asset_names(&install_sh);
    let workflow_names = release_yml_staged_asset_names(&release_yml);

    assert!(
        !installer_names.is_empty() && !workflow_names.is_empty(),
        "the scan must read real asset names from both files: installer {installer_names:?}, \
         workflow {workflow_names:?}"
    );

    let (installer_only, workflow_only) =
        install_sh_release_yml_asset_name_disagreements(&installer_names, &workflow_names);
    assert!(
        installer_only.is_empty(),
        "install.sh can select {installer_only:?}, which release.yml never stages -- every \
         user who reaches that branch gets a 404"
    );
    assert!(
        workflow_only.is_empty(),
        "release.yml stages {workflow_only:?}, which install.sh can never select -- not a \
         user-facing defect by itself, but an asset nothing in this repository's own installer \
         ever reaches"
    );
}

/// The planted-violation proof the real test above cannot itself carry a
/// baseline of: the two parsing functions and the comparison they feed,
/// exercised against literal text crafted to disagree in each direction
/// in turn, rather than trusting their shape from the real-file test
/// passing alone.
#[test]
fn the_install_sh_release_yml_asset_name_check_catches_a_planted_violation_in_either_direction() {
    let installer_source = "\
    x86_64) asset_name=\"tekstide-x86_64-linux\" ;;
    arm64) asset_name=\"tekstide-aarch64-macos\" ;;
";
    let agreeing_workflow_source = "\
          name=\"tekstide-x86_64-linux\"
          name=\"tekstide-aarch64-macos\"
";
    let installer_names = install_sh_asset_names(installer_source);
    assert_eq!(
        installer_names,
        ["tekstide-x86_64-linux", "tekstide-aarch64-macos"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    let agreeing_workflow_names = release_yml_staged_asset_names(agreeing_workflow_source);
    let (installer_only, workflow_only) =
        install_sh_release_yml_asset_name_disagreements(&installer_names, &agreeing_workflow_names);
    assert!(
        installer_only.is_empty() && workflow_only.is_empty(),
        "the baseline must agree"
    );

    // Direction 1: the installer can select an asset the workflow never stages.
    let missing_from_workflow_source = "\
          name=\"tekstide-x86_64-linux\"
";
    let missing_from_workflow_names = release_yml_staged_asset_names(missing_from_workflow_source);
    let (installer_only, _) = install_sh_release_yml_asset_name_disagreements(
        &installer_names,
        &missing_from_workflow_names,
    );
    assert_eq!(installer_only, vec!["tekstide-aarch64-macos"]);

    // Direction 2: the workflow stages an asset the installer can never select.
    let extra_in_workflow_source = "\
          name=\"tekstide-x86_64-linux\"
          name=\"tekstide-aarch64-macos\"
          name=\"tekstide-x86_64-windows\"
";
    let extra_in_workflow_names = release_yml_staged_asset_names(extra_in_workflow_source);
    let (_, workflow_only) =
        install_sh_release_yml_asset_name_disagreements(&installer_names, &extra_in_workflow_names);
    assert_eq!(workflow_only, vec!["tekstide-x86_64-windows"]);
}

// --- Review 657: the macOS-conditional ignore count guard, owed since review 652 ---
//
// Review 652's own required finding: CHANGELOG.md's own published macOS-conditional ignore
// count drifted three times (seven -> nine -> seven) because it was re-derived by hand every
// time a slice changed the set, and the drift went uncaught until a reviewer re-counted by
// hand. "Third occurrence is where a guard pays for itself... It would have caught all three."
// Built now because review 657 moved the count a fourth time (lifting
// `the_shell_still_exits_normally_after_the_first_wake_is_observed`'s own ignore), which is
// this guard's own trigger, named in the instruction that asked for it.

/// Every `.rs` file under `dir`, recursively -- the same shape [`markdown_files`] already uses
/// for `.md`.
fn rust_source_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_source_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}

/// The two shapes this project's own macOS-conditional ignore count is built from, counted in
/// `source` (one file's full text): `#[cfg_attr(target_os = "macos", ignore ...)]` on a test
/// that runs everywhere else and is ignored only on macOS, and a bare `#[ignore ...]` on a test
/// whose own `#[cfg(target_os = "macos")]` means it does not exist on any other platform at all
/// (`dev_fd_magic_path_follows_the_fd_not_a_renamed_pathname`'s own shape -- there is no
/// `cfg_attr` to write when the whole item is already macOS-only).
///
/// **Scoped per item by the blank line above it, not by the next `fn` keyword.** An earlier
/// draft of this walked forward from one `fn` line to the next and treated everything in
/// between as "this item's own cluster," which is wrong: that span is the *previous* function's
/// entire body, and several doc comments in this codebase discuss the ignore pattern in prose
/// (backtick-quoted, to explain why a *different* test is or isn't ignored) -- exactly the text
/// that would get wrongly attributed to whatever function happened to follow. rustfmt always
/// separates one item from the one before it with exactly one blank line in this codebase, so
/// walking backward from each `fn` line to the nearest blank line (or the top of the file)
/// reliably isolates only the doc-comment-and-attribute cluster that actually belongs to it.
///
/// **A real attribute is never backtick-quoted; a doc comment's own mention of one always is.**
/// This codebase's own doc comments routinely say things like `` "**`#[cfg_attr(target_os = \
/// \"macos\", ignore)]`, not deleted or weakened.**" `` while explaining a *real* attribute that
/// sits a few lines below in the same cluster -- a plain substring search would count that
/// sentence as a second, spurious match. [`contains_real_attribute`] requires the match not be
/// preceded by a backtick within a short lookback (covers plain `` ` `` and markdown emphasis
/// like `` **` ``), so prose describing the pattern does not count as the pattern.
fn macos_conditional_ignore_count(source: &str) -> usize {
    let lines: Vec<&str> = source.lines().collect();
    let mut count = 0;
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        let is_fn_start = trimmed.starts_with("fn ")
            || trimmed.starts_with("pub fn ")
            || trimmed.starts_with("pub(crate) fn ")
            || trimmed.starts_with("pub(super) fn ")
            || trimmed.starts_with("async fn ");
        if !is_fn_start {
            continue;
        }
        let mut start = index;
        while start > 0 && !lines[start - 1].trim().is_empty() {
            start -= 1;
        }
        let cluster: String = lines[start..index].join("\n");
        let stripped: Vec<char> = cluster.chars().filter(|c| !c.is_whitespace()).collect();
        let is_conditionally_ignored =
            contains_real_attribute(&stripped, "#[cfg_attr(target_os=\"macos\",ignore");
        let is_macos_only_and_ignored =
            contains_real_attribute(&stripped, "#[cfg(target_os=\"macos\")]")
                && contains_real_attribute(&stripped, "#[ignore");
        if is_conditionally_ignored || is_macos_only_and_ignored {
            count += 1;
        }
    }
    count
}

/// `true` when `needle` occurs in `haystack` (both already whitespace-stripped) at least once
/// without a backtick in the four characters immediately before it -- see
/// [`macos_conditional_ignore_count`]'s own doc comment for why that distinguishes a real
/// attribute from a doc comment's backtick-quoted mention of one.
fn contains_real_attribute(haystack: &[char], needle: &str) -> bool {
    let needle: Vec<char> = needle.chars().collect();
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .enumerate()
        .any(|(start, window)| {
            if window != needle.as_slice() {
                return false;
            }
            let lookback_start = start.saturating_sub(4);
            !haystack[lookback_start..start].contains(&'`')
        })
}

/// `"Seven macOS-conditional test ignores"` -> `7`. Spelled-out, not digits -- `CHANGELOG.md`'s
/// own prose style throughout, so this reads the number the way the paragraph actually states
/// it rather than requiring the paragraph to change its own voice for this check's convenience.
fn spelled_out_ignore_count(changelog: &str) -> Option<usize> {
    const WORDS: &[(&str, usize)] = &[
        ("Zero", 0),
        ("One", 1),
        ("Two", 2),
        ("Three", 3),
        ("Four", 4),
        ("Five", 5),
        ("Six", 6),
        ("Seven", 7),
        ("Eight", 8),
        ("Nine", 9),
        ("Ten", 10),
    ];
    for line in changelog.lines() {
        if !line.contains("macOS-conditional test ignore") {
            continue;
        }
        // The paragraph leads with markdown emphasis (`**Seven macOS-conditional...`), so the
        // number word is not the first *character* of the line, only the first *word* -- found
        // empirically: an earlier version of this checked `starts_with` against the untrimmed
        // line, which never matched this real paragraph at all, so the whole guard silently
        // passed without ever comparing a number. Caught by running this check against the real
        // file before trusting it, not by inspection.
        let word_start = line.trim_start().trim_start_matches(['*', '_']);
        for (word, value) in WORDS {
            if word_start.starts_with(word) {
                return Some(*value);
            }
        }
    }
    None
}

/// The violation, if any: the real macOS-conditional ignore count this check derives from
/// source does not match the number `changelog` publishes.
fn macos_ignore_count_disagreement(real_count: usize, changelog: &str) -> Option<String> {
    let published = spelled_out_ignore_count(changelog)?;
    (published != real_count).then(|| {
        format!(
            "CHANGELOG.md's own macOS-conditional ignore paragraph states {published}, but \
             grepping the real `#[cfg_attr(target_os = \"macos\", ignore ...)]` and macOS-only \
             `#[ignore ...]` attributes in crates/tekstide-core/src and crates/tekstide/src \
             finds {real_count}. Re-derive the paragraph's count and its member list from the \
             source, not from memory of the last count -- this is the drift review 652 named \
             three times running."
        )
    })
}

#[test]
fn the_macos_conditional_ignore_count_matches_the_changelogs_own_published_number() {
    let Ok(changelog) = std::fs::read_to_string(repo_root().join("CHANGELOG.md")) else {
        eprintln!("skipped: CHANGELOG.md is not packaged with this crate");
        return;
    };
    let mut files = Vec::new();
    for crate_src in ["crates/tekstide-core/src", "crates/tekstide/src"] {
        let dir = repo_root().join(crate_src);
        if !dir.is_dir() {
            eprintln!("skipped: {crate_src} is not packaged with this crate");
            return;
        }
        rust_source_files(&dir, &mut files);
    }
    let real_count: usize = files
        .iter()
        .map(|path| {
            let source = std::fs::read_to_string(path).expect("source file should be readable");
            macos_conditional_ignore_count(&source)
        })
        .sum();
    assert!(
        real_count > 0,
        "the scan itself found nothing to count, which means the scanner broke, not that the \
         project stopped ignoring anything on macOS"
    );
    // Asserted separately from `macos_ignore_count_disagreement`'s own `?`, not folded into
    // it: an unparseable paragraph must fail loudly, not silently read as "no disagreement" --
    // which is exactly what an earlier draft of `spelled_out_ignore_count` did against the real
    // file (`starts_with` against the untrimmed line, which never matched the real
    // `**Seven ...`-leading paragraph), discovered only by running this test against real
    // content rather than trusting the self-test's synthetic fixture alone.
    assert!(
        spelled_out_ignore_count(&changelog).is_some(),
        "CHANGELOG.md's own macOS-conditional ignore paragraph could not be parsed for a number \
         at all -- its wording changed in a way this check's own word list does not cover, or \
         the paragraph was removed. Either way this is not \"no disagreement\"; fix the parser \
         or the paragraph."
    );
    if let Some(message) = macos_ignore_count_disagreement(real_count, &changelog) {
        panic!("{message}");
    }
}

#[test]
fn the_macos_conditional_ignore_count_check_catches_a_planted_violation_in_either_direction() {
    let source = "\
/// A normal test, not ignored anywhere.
#[test]
fn ordinary_test() {}

/// Ignored on macOS only; runs everywhere else.
#[cfg_attr(
    target_os = \"macos\",
    ignore = \"a reason\"
)]
#[test]
fn conditionally_ignored_test() {}

/// macOS-only, and ignored there too -- no cfg_attr to write since the whole item already
/// only exists on this platform.
#[cfg(target_os = \"macos\")]
#[test]
#[ignore = \"a reason\"]
fn macos_only_ignored_test() {}

/// macOS-only, but NOT ignored -- must not be counted just for mentioning `ignore` in a doc
/// comment discussing a *different* test's own `#[ignore]` by name.
#[cfg(target_os = \"macos\")]
#[test]
fn macos_only_test_whose_doc_comment_mentions_ignore_in_prose() {}
";
    assert_eq!(macos_conditional_ignore_count(source), 2);

    let changelog_agreeing = "## Unreleased\n\nTwo macOS-conditional test ignores, named above.\n";
    assert!(macos_ignore_count_disagreement(2, changelog_agreeing).is_none());

    // Plant the violation the check exists for: the paragraph says a number the source does
    // not back up, in both directions.
    let changelog_too_high = "## Unreleased\n\nThree macOS-conditional test ignores.\n";
    let message = macos_ignore_count_disagreement(2, changelog_too_high)
        .expect("a stated count higher than the real one must be caught");
    assert!(message.contains("states 3") && message.contains("finds 2"));

    let changelog_too_low = "## Unreleased\n\nOne macOS-conditional test ignore.\n";
    let message = macos_ignore_count_disagreement(2, changelog_too_low)
        .expect("a stated count lower than the real one must be caught");
    assert!(message.contains("states 1") && message.contains("finds 2"));
}
