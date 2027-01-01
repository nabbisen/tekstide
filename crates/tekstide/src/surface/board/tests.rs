use std::path::{Path, PathBuf};

use tekstide_core::project::ProjectId;
use tekstide_core::project_board::{
    AttentionState, BoardRowKind, BranchDisplay, CountDisplay, ProjectBoardRow,
};

use super::{highlighted_row_lines, row_lines, row_sections, scroll_fraction};
use crate::i18n::{Catalog, LocalePreference};

fn real_locales_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("locales")
}

fn real_catalog() -> Catalog {
    Catalog::resolve(LocalePreference::default())
}

/// A row with every `CountDisplay` field `Unavailable` and a plain,
/// non-malicious name -- the baseline every test below overrides from.
fn baseline_row() -> ProjectBoardRow {
    ProjectBoardRow {
        project_id: ProjectId::new_uuid(),
        display_name: "demo-project".to_string(),
        root_path_hint: "/home/user/demo-project".to_string(),
        secondary_path_hint: None,
        availability_label: None,
        trust_label: "Trusted".to_string(),
        security_mode_label: "Full Access".to_string(),
        restricted_mode: false,
        branch_status: BranchDisplay::Unavailable,
        terminal_count: CountDisplay::Unavailable,
        agent_run_count: CountDisplay::Unavailable,
        approval_count: CountDisplay::Unavailable,
        mimlys_count: None,
        review_count: CountDisplay::Unavailable,
        dirty_file_count: CountDisplay::Unavailable,
        attention: AttentionState::Calm,
        attention_label: AttentionState::Calm.label().to_string(),
        row_kind: BoardRowKind::ActiveSession,
    }
}

/// **`CountDisplay` fidelity, the acceptance criterion RFC-005/RFC-015
/// both name explicitly**: `Unavailable` and `NotImplemented` must never
/// render as `0`, or as anything containing a bare `0` that could be
/// mistaken for a real zero count. Checked against the real rendered
/// strings, not `CountDisplay::label()`'s output (never called here --
/// see the module doc).
#[test]
fn unavailable_and_not_implemented_never_render_as_zero() {
    let catalog = real_catalog();

    let mut unavailable_row = baseline_row();
    unavailable_row.terminal_count = CountDisplay::Unavailable;
    unavailable_row.agent_run_count = CountDisplay::Unavailable;
    unavailable_row.approval_count = CountDisplay::Unavailable;
    unavailable_row.review_count = CountDisplay::Unavailable;
    unavailable_row.dirty_file_count = CountDisplay::Unavailable;

    let mut not_implemented_row = baseline_row();
    not_implemented_row.terminal_count = CountDisplay::NotImplemented;
    not_implemented_row.agent_run_count = CountDisplay::NotImplemented;
    not_implemented_row.approval_count = CountDisplay::NotImplemented;
    not_implemented_row.review_count = CountDisplay::NotImplemented;
    not_implemented_row.dirty_file_count = CountDisplay::NotImplemented;

    for row in [&unavailable_row, &not_implemented_row] {
        for line in row_lines(row, &catalog) {
            assert!(
                !line.contains('0'),
                "a CountDisplay::Unavailable/NotImplemented field must never render with a \
                 bare 0 anywhere in its text: {line:?}"
            );
        }
    }
}

/// The positive case, so the test above is not merely "nothing contains
/// 0 because nothing renders": a genuine `KnownCount(0)` -- a real,
/// known-zero terminal count -- legitimately does render `0`, through
/// real CLDR plural selection (`"0 terminals"`), not a hardcoded string.
#[test]
fn a_genuine_known_zero_count_does_render_as_zero() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.terminal_count = CountDisplay::KnownCount(0);

    let rendered = row_lines(&row, &catalog);
    // Fluent's automatic bidi isolation wraps the interpolated `{$count}`
    // placeable (documented and asserted the same way throughout
    // `i18n::tests`/`shell::tests` since PR-016-D) -- the literal digit
    // is `\u{2068}0\u{2069}`, not a bare `0`.
    assert!(
        rendered
            .iter()
            .any(|line| line.contains("\u{2068}0\u{2069} terminals")),
        "a real KnownCount(0) must render as a real zero, distinguishable from Unavailable/\
         NotImplemented by more than coincidence: {rendered:?}"
    );
}

/// A single non-numeric `CountDisplay` state renders through real
/// catalog selection, not `label()` -- proven by checking the exact
/// wording, which only exists in `en.ftl`, not in `CountDisplay::label()`
/// (whose `"not available"` differs from this key's `"not available"`
/// only by coincidence of wording choice, not by being the same code
/// path -- the two are deliberately kept independent).
#[test]
fn unavailable_terminal_count_uses_the_catalog_not_label() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.terminal_count = CountDisplay::Unavailable;
    let rendered = row_lines(&row, &catalog);
    assert!(
        rendered
            .iter()
            .any(|line| line == "terminals: not available"),
        "expected the catalog's own wording for an unavailable terminal count: {rendered:?}"
    );
}

/// The security-critical case, mirroring response 130's own probe plan:
/// a project whose *name* carries a live bidi override must render with
/// the override escaped to its visible `<U+202E>` marker, never live --
/// exactly RFC-016's Trojan Source threat model, now with a real render
/// call site to defend for the first time (PR-015-D is the first
/// surface to render untrusted text at all).
#[test]
fn an_untrusted_project_name_with_a_bidi_override_is_escaped_not_live() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.display_name = "proj\u{202E}gpj.exe".to_string();

    let rendered = row_lines(&row, &catalog);
    let name_line = rendered.first().expect("name is always the first line");

    assert!(
        !name_line.contains('\u{202E}'),
        "a live bidi override must never survive into the rendered row: {name_line:?}"
    );
    assert!(
        name_line.contains("<U+202E>"),
        "the override must be escaped to its visible marker by text_safety, not silently \
         dropped: {name_line:?}"
    );
}

/// The same property for `root_path_hint` -- a different untrusted
/// field, same requirement, proven separately rather than assumed to
/// follow from the name case.
#[test]
fn an_untrusted_root_path_with_a_bidi_override_is_escaped_not_live() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.root_path_hint = "/home/user/proj\u{202E}gpj.exe".to_string();

    let rendered = row_lines(&row, &catalog);
    let path_line = rendered
        .get(1)
        .expect("root path is always the second line");

    assert!(!path_line.contains('\u{202E}'));
    assert!(path_line.contains("<U+202E>"));
}

/// RFC-030 PR-030-C, review 411 R-c: `BranchDisplay::Known` renders the
/// real branch name, via `project-board-branch-status`'s own `*[other]`
/// fallback arm (the name is never going to equal one of the fixed
/// symbols, so it always falls through to interpolation).
#[test]
fn a_known_branch_renders_its_real_name() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.branch_status = BranchDisplay::Known("main".to_string());

    let rendered = row_lines(&row, &catalog);

    assert!(
        rendered.iter().any(|line| line.contains("main")),
        "the real branch name must appear somewhere in the rendered row: {rendered:?}"
    );
}

/// The same security-critical case as the project name/path above,
/// applied to a branch name: it is read out of the repository being
/// shown, not chosen by this application, so it goes through the same
/// `text_safety` treatment.
#[test]
fn an_untrusted_branch_name_with_a_bidi_override_is_escaped_not_live() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.branch_status = BranchDisplay::Known("feature\u{202E}gpj.exe".to_string());

    let rendered = row_lines(&row, &catalog);
    let branch_line = rendered
        .iter()
        .find(|line| line.contains("branch"))
        .expect("a rendered branch line must exist");

    assert!(
        !branch_line.contains('\u{202E}'),
        "a live bidi override in a branch name must never survive into the rendered row: \
         {branch_line:?}"
    );
    assert!(
        branch_line.contains("<U+202E>"),
        "the override must be escaped to its visible marker, not silently dropped: \
         {branch_line:?}"
    );
}

/// Detached `HEAD` -- a real repository, a real commit, no branch name --
/// renders distinctly from both a known branch and "not available",
/// matching the status bar's own `git_state_fields` treatment of the same
/// case (RFC-030 PR-030-B).
#[test]
fn a_detached_head_renders_distinctly() {
    let catalog = real_catalog();
    let mut detached_row = baseline_row();
    detached_row.branch_status = BranchDisplay::Detached;
    let mut unavailable_row = baseline_row();
    unavailable_row.branch_status = BranchDisplay::Unavailable;

    let detached_rendered = row_lines(&detached_row, &catalog);
    let unavailable_rendered = row_lines(&unavailable_row, &catalog);

    assert_ne!(
        detached_rendered[3], unavailable_rendered[3],
        "detached must not read the same as not available: {detached_rendered:?} vs \
         {unavailable_rendered:?}"
    );
    assert!(
        detached_rendered[3].contains("detached"),
        "{detached_rendered:?}"
    );
}

/// Ordinary, non-malicious names and paths must render with no visible
/// `<U+XXXX>` marker -- `text_safety::quote_untrusted` always wraps an
/// untrusted span in bidi isolate marks unconditionally (a separate,
/// permanent property, already documented in `text_safety`'s own
/// module doc), but *escaping* to a visible marker is conditional on
/// content, not blanket mangling of every project name.
#[test]
fn an_ordinary_project_name_renders_unescaped() {
    let catalog = real_catalog();
    let row = baseline_row();
    let rendered = row_lines(&row, &catalog);
    assert_eq!(rendered[0], "\u{2068}demo-project\u{2069}");
    assert_eq!(rendered[1], "\u{2068}/home/user/demo-project\u{2069}");
    assert!(!rendered[0].contains("<U+"));
    assert!(!rendered[1].contains("<U+"));
}

/// Review 752, item 2: **a Restricted row says what Restricted Mode refuses**, in one sentence, in
/// place of the count and the names of nine automations; **a Trusted row shows nothing there.**
#[test]
fn a_restricted_row_says_what_it_refuses_and_a_trusted_row_says_nothing() {
    let catalog = real_catalog();
    let sentence = "No AI CLI run or mimlys task starts until you grant trust.";

    let mut restricted = baseline_row();
    restricted.restricted_mode = true;
    let lines = row_lines(&restricted, &catalog);
    assert_eq!(
        lines.last().map(String::as_str),
        Some(sentence),
        "{lines:?}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| line.as_str() == sentence)
            .count(),
        1,
        "said once: {lines:?}"
    );

    let trusted = baseline_row();
    assert!(!trusted.restricted_mode, "test precondition");
    let lines = row_lines(&trusted, &catalog);
    assert!(
        !lines.iter().any(|line| line.contains("grant trust")),
        "a Trusted row shows nothing in that place: {lines:?}"
    );
}

/// Review 752, item 2: **no row mentions a blocked automation, and none names anything from the
/// reserved Restricted Mode vocabulary**, whatever the row's kind or trust. **This is what fails if
/// a user-facing list of refusals is rebuilt from `RestrictedModeFeature`** (the other half is
/// `shell::tests::no_production_code_names_the_reserved_restricted_mode_vocabulary`, which fails
/// the moment production code names it at all).
#[test]
fn no_row_mentions_a_blocked_automation_or_any_reserved_feature() {
    let catalog = real_catalog();
    for restricted in [true, false] {
        for kind in [
            BoardRowKind::ActiveSession,
            BoardRowKind::RecentAvailable,
            BoardRowKind::RecentMissing,
        ] {
            let mut row = baseline_row();
            row.restricted_mode = restricted;
            row.row_kind = kind;
            let sections = row_sections(&row, &catalog);
            let everything = plain(
                &[
                    row_lines(&row, &catalog),
                    sections.state.clone(),
                    sections.counts.clone(),
                    sections.refusal.clone().into_iter().collect(),
                ]
                .concat()
                .join(" | "),
            )
            .to_lowercase();
            assert!(!everything.contains("blocked automation"), "{everything}");
            for feature in tekstide_core::security::RestrictedModeFeature::ALL {
                assert!(
                    !everything.contains(&feature.label().to_lowercase()),
                    "a row names a feature Tekstide does not have: {:?} in {everything}",
                    feature.label()
                );
            }
        }
    }
}

/// Attention state renders through the catalog's own wording, using the
/// real `AttentionState` enum -- not `attention_label`'s pre-baked
/// string (which happens to read identically, by design, but is not the
/// code path under test).
#[test]
fn attention_state_renders_through_the_catalog() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.attention = AttentionState::Risk;
    let rendered = row_lines(&row, &catalog);
    assert!(rendered.iter().any(|line| line == "Risk"));
}

/// The empty-state keys resolve to real text, not the key itself --
/// `Catalog::get`'s "missing key renders as the key" fallback would
/// fail this loudly if any key name were ever mistyped.
/// Deliberately does not check against `ProjectBoardEmptyState`'s own
/// pre-baked English (the module doc: those strings are never read).
#[test]
fn empty_state_keys_resolve_to_real_catalog_text() {
    let catalog = real_catalog();
    for key in [
        "project-board-empty-heading",
        "project-board-empty-open-a-project",
        "project-board-empty-command-example",
        // RFC-038 PR-038-G: the folder browser's own visible control.
        "project-board-browse-button",
    ] {
        let rendered = catalog.get(key);
        assert_ne!(
            rendered, key,
            "empty-state key {key:?} did not resolve to real text -- check the key name against en.ftl"
        );
    }

    // RFC-038 PR-038-B/C: the field's own label (shared with the
    // populated-board `Ctrl+Alt+O` case, so no longer "empty-" prefixed);
    // `project-board-empty-keyboard-heading` removed from this list -- the
    // keyboard list itself moved off this surface entirely into
    // `shell::help_modal_view` (PR-038-C). RFC-028 D9: takes `$primary`
    // now, so it needs `get_with_args`, not the bare loop above.
    {
        let key = "project-board-path-field-label";
        let rendered = catalog.get_with_args(
            key,
            &crate::i18n::CatalogArgs::new().trusted_symbol("primary", "Ctrl"),
        );
        assert_ne!(
            rendered, key,
            "empty-state key {key:?} did not resolve to real text -- check the key name against en.ftl"
        );
    }
}

/// 0.12.1. The empty state rendered "Add Project" and "Open from path"
/// as inert `text()` widgets from the day it landed: no `button`, no
/// `on_press`, and no in-app route to add a project at all. A user who
/// started `tekstide` with no arguments -- which the published Quick
/// Start told them to do -- saw two action names and could activate
/// neither.
///
/// This asserts the keys are *gone from the catalogue*, not merely
/// unused by this module. An unused key would let any future surface
/// render the same lie again, and the advisory unused-key report is not
/// a gate.
#[test]
fn the_two_action_labels_that_named_nothing_are_gone_from_the_catalogue() {
    let catalog_source = std::fs::read_to_string(real_locales_dir().join("en.ftl"))
        .expect("source-locale catalog must be readable");

    for retired in [
        "project-board-empty-primary-action",
        "project-board-empty-secondary-action",
    ] {
        assert!(
            !catalog_source.contains(&format!("\n{retired} =")),
            "{retired} is defined again -- it names an action that does not exist.              There is still no in-app way to add a project (RFC-038); until there is,              the empty state must say how one is actually opened."
        );
    }
}

/// The empty state must still say how a project actually gets opened,
/// independent of the keyboard list's own move off this surface
/// entirely (RFC-038 PR-038-C, RFC-039's second principle).
#[test]
fn the_empty_state_shows_the_actual_open_command() {
    let catalog = real_catalog();
    assert!(
        catalog
            .get("project-board-empty-command-example")
            .contains("tekstide "),
        "the empty state must show the actual command that opens a project"
    );
}

/// The other half of `every_board_state_renders_the_keyboard_list`'s
/// replacement (RFC-038 PR-038-C's task breakdown: "must be replaced,
/// not deleted"). That test's own property -- every arm of `view` shows
/// the keyboard list -- no longer applies: no arm of `view` shows it
/// any more, deliberately (RFC-039's second principle: reference
/// material does not live on a working surface). This is the negative
/// half of the replacement: proves the move was real, not merely
/// unused-but-still-callable. The positive half -- the Help modal,
/// reachable from anywhere, lists every live binding -- lives in
/// `shell::tests` (`opening_help_through_a_real_key_event_shows_every_live_binding`),
/// next to the code that now owns it.
#[test]
fn this_surface_no_longer_references_the_keyboard_list_at_all() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surface/board.rs"),
    )
    .expect("board.rs must be readable");

    assert!(
        !source.contains("keyboard_help_lines") && !source.contains("keyboard_help_view"),
        "board.rs must not render the keyboard list -- it moved to shell::help_modal_view \
         (RFC-038 PR-038-C)"
    );
}

/// RFC-038 PR-038-G: **the first genuine `iced::widget::button` on
/// *this* surface** -- `board.rs` had none before (only text and the
/// path field). **Correction, not a first for the crate**: `shell.rs`'s
/// `TrustSettings` (Grant/Revoke, capture toggle, purge) and
/// `ApprovalHistory` (`OpenApprovalHistoryEntry`) surfaces already use
/// real `button(...).on_press(...)` controls (`shell.rs:5691` onward) --
/// an earlier claim in this module's own doc comment and in this PR's
/// `qa-evidence.md`/review request that those were `"> Label"`-marker
/// text only was wrong, found and corrected while starting PR-038-D
/// (see `qa-evidence.md`'s own correction note). A source-level check,
/// the same shape `this_surface_no_longer_references_the_keyboard_list_at_all`
/// already uses, since `iced::Element` gives a test no way to
/// introspect whether a rendered tree is a real widget or an inert
/// label -- proves the control is a real `button(...).on_press(...)`,
/// not a repeat of the "named nothing" defect
/// `the_two_action_labels_that_named_nothing_are_gone_from_the_catalogue`
/// exists to prevent.
#[test]
fn the_browse_button_is_a_real_clickable_widget_not_an_inert_label() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surface/board.rs"),
    )
    .expect("board.rs must be readable");

    assert!(
        source.contains("crate::theme::button("),
        "the Browse control must be a real button (`theme::button` wraps `iced::widget::button`), \
         not a marker-prefixed text()"
    );
    assert!(
        source.contains(".on_press(open_browser_message)"),
        "the Browse button must dispatch a real message on click"
    );
}

/// RFC-038 PR-038-D: `highlighted_row_lines` prefixes exactly the name
/// line, exactly one of the two rows, with the keyboard cursor's own
/// marker -- the same "> "/"  " convention already proven elsewhere
/// (`surface::explorer::tests`), tested here at the string level rather
/// than through `iced`'s `Element` tree.
#[test]
fn highlighted_row_lines_marks_only_the_name_line_of_the_highlighted_row() {
    let catalog = real_catalog();
    let row = baseline_row();

    let highlighted = highlighted_row_lines(&row, &catalog, true);
    let not_highlighted = highlighted_row_lines(&row, &catalog, false);
    let unmarked = row_lines(&row, &catalog);

    assert!(
        highlighted[0].starts_with("> "),
        "the highlighted row's name line must carry the marker: {:?}",
        highlighted[0]
    );
    assert!(
        not_highlighted[0].starts_with("  "),
        "a not-highlighted row's name line must carry the blank-space equivalent, not nothing: \
         {:?}",
        not_highlighted[0]
    );
    assert_eq!(
        &highlighted[0][2..],
        unmarked[0],
        "the marker must be a prefix, not a rewrite of the underlying name line"
    );
    assert_eq!(
        &highlighted[1..],
        &unmarked[1..],
        "only the name line carries the marker -- every other line must be untouched"
    );
}

/// The other half of the widget-vs-inert-label proof for the recent-row
/// "Open" control, mirroring `the_browse_button_is_a_real_clickable_widget_not_an_inert_label`'s
/// own source-level shape: a real button, gated on row kind, present
/// regardless of highlight (the highlight is a keyboard cursor, not a
/// precondition for the mouse).
#[test]
fn the_recent_row_open_button_is_real_and_gated_on_row_kind_not_highlight() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surface/board.rs"),
    )
    .expect("board.rs must be readable");

    assert!(
        source.contains("project-board-recent-open-button"),
        "the recent row's Open control must render through the catalog"
    );
    assert!(
        source.contains("row.row_kind != BoardRowKind::ActiveSession"),
        "the Open control must be gated on row kind (absent for ActiveSession rows), not on \
         whether the row happens to be highlighted"
    );
}

/// RFC-038's own acceptance criterion, in its own words: "The board's
/// empty state contains no text naming an action that is not
/// activatable. A test asserts this by enumeration, not by inspection."
///
/// Enumerates every `catalog.get("...")` key literal this whole module
/// calls, in source order, and requires the exact list -- the same "a
/// second call site fails this test by name" discipline every
/// enumeration test in this crate already uses, so a new key added
/// anywhere in `board.rs` must be named here explicitly and reasoned
/// about below, not merely counted or left to a future reader to
/// notice by inspecting the rendered output.
///
/// Of the seven: one is **a statement of fact** (`project-board-restricted-refusal`, review 752:
/// what Restricted Mode refuses; it names no control of its own, the way to grant trust being the
/// existing Trust Settings), and one is a word (`project-board-active-marker`);
/// three are plain descriptive prose with no action-shaped
/// claim at all (`project-board-empty-heading`,
/// `project-board-empty-open-a-project`,
/// `project-board-empty-command-example`); and two of the others are real button labels,
/// each proven to sit on a genuine, wired `iced::widget::button` by its
/// own dedicated test rather than re-proven here
/// (`project-board-browse-button` by
/// `the_browse_button_is_a_real_clickable_widget_not_an_inert_label`;
/// `project-board-recent-open-button` by
/// `the_recent_row_open_button_is_real_and_gated_on_row_kind_not_highlight`).
/// This is the exact shape the pre-`0.12.1` defect did not have: two
/// keys (`project-board-empty-primary-action`/`secondary-action`, gone
/// from the catalogue entirely -- `the_two_action_labels_that_named_
/// nothing_are_gone_from_the_catalogue`) named actions with nothing
/// behind them at all.
///
/// **`project-board-path-field-label` moved out of this list, RFC-028
/// D9:** it now renders through `catalog.get_with_args` (its `$primary`
/// names the real paste gesture for this host), so the bare-`catalog.
/// get("` needle below no longer matches it -- it describes a real,
/// keystroke-routed field rather than naming a separate action, same as
/// before, and `empty_state_keys_resolve_to_real_catalog_text` still
/// covers it with the args it now needs.
#[test]
fn every_catalog_key_this_module_renders_is_enumerated_and_none_names_a_dead_action() {
    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/surface/board.rs"),
    )
    .expect("board.rs must be readable");

    let needle = "catalog.get(\"";
    let keys: Vec<&str> = source
        .match_indices(needle)
        .map(|(index, _)| {
            let rest = &source[index + needle.len()..];
            let end = rest
                .find('"')
                .expect("a catalog.get( call must be a plain string literal");
            &rest[..end]
        })
        .collect();

    assert_eq!(
        keys,
        vec![
            "project-board-empty-heading",
            "project-board-empty-open-a-project",
            "project-board-empty-command-example",
            "project-board-browse-button",
            // Review 424, B1: one badge that says a project is not open, in
            // place of five that each say "unknown".
            "project-board-not-open",
            "project-board-recent-open-button",
            // PR-052-C: the open project's card says "Open now" in place of
            // the button it does not need (a card with no button beside cards
            // with one read as broken). A word, not a dead action.
            "project-board-active-marker",
            // Review 752, item 2: one sentence of fact about what Restricted Mode refuses,
            // on a Restricted row. It names no control: granting trust is the existing
            // Trust Settings flow, and the sentence is a statement, not a button.
            "project-board-restricted-refusal",
        ],
        "board.rs's own catalog.get( keys, in source order -- a new one added here must be \
         named explicitly in this test's own doc comment and reasoned about, not merely \
         counted: {keys:?}. Unchanged by the 0.13.0 release gate finding's reorder: that fix \
         moved a `path_field_section(...)` *call* earlier inside `empty_state_view`'s column, \
         which changes render order without moving any `catalog.get(\"` literal in the file --\
         those still appear in this same textual order, inside their own function bodies."
    );
}

// --- RFC-053 PR-053-A: D5, D6, D7 ---------------------------------------

/// Removes the invisible bidi-isolate marks (U+2066..=U+2069) the catalog
/// wraps every interpolated value in, so a test can assert on the words a
/// user reads.
fn plain(text: &str) -> String {
    text.chars()
        .filter(|c| !('\u{2066}'..='\u{2069}').contains(c))
        .collect()
}

/// D6: the board's count of open editor buffers with unsaved edits says
/// *unsaved*, never *dirty* -- *changed* is left to mean what Git reports.
#[test]
fn the_editor_buffer_count_says_unsaved_and_never_dirty() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.dirty_file_count = CountDisplay::KnownCount(1);
    let one = plain(&row_lines(&row, &catalog).join(" | "));
    assert!(one.contains("1 unsaved file"), "{one:?}");
    assert!(!one.contains("dirty"), "{one:?}");

    row.dirty_file_count = CountDisplay::KnownCount(3);
    let many = plain(&row_lines(&row, &catalog).join(" | "));
    assert!(many.contains("3 unsaved files"), "{many:?}");

    for state in [
        CountDisplay::Unavailable,
        CountDisplay::NotImplemented,
        CountDisplay::Unknown,
    ] {
        row.dirty_file_count = state;
        let text = plain(&row_lines(&row, &catalog).join(" | "));
        assert!(text.contains("unsaved files:"), "{text:?}");
        assert!(!text.contains("dirty"), "{text:?}");
    }
}

/// D6, the same fact under its other name: the attention state raised by
/// unsaved buffers said "Dirty" beside the Git "changed" count.
#[test]
fn the_attention_state_raised_by_unsaved_buffers_says_unsaved() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.attention = AttentionState::Dirty;
    let text = plain(&row_lines(&row, &catalog).join(" | "));
    assert!(text.contains("Unsaved edits"), "{text:?}");
    assert!(!text.contains("Dirty"), "{text:?}");
}

/// D5 at the rendering end: a known zero renders as a zero, in words a
/// user reads as "none", not as "unknown".
#[test]
fn a_known_zero_terminal_and_agent_run_count_render_as_zero_not_unknown() {
    let catalog = real_catalog();
    let mut row = baseline_row();
    row.terminal_count = CountDisplay::KnownCount(0);
    row.agent_run_count = CountDisplay::KnownCount(0);
    let text = plain(&row_lines(&row, &catalog).join(" | "));
    assert!(text.contains("0 terminals"), "{text:?}");
    assert!(text.contains("0 agent runs"), "{text:?}");
    assert!(!text.contains("unknown"), "{text:?}");
}

// --- Project Board readability (reported by the owner after PR-052-C's capture) ---

fn restricted_row() -> ProjectBoardRow {
    ProjectBoardRow {
        terminal_count: CountDisplay::KnownCount(2),
        agent_run_count: CountDisplay::KnownCount(1),
        approval_count: CountDisplay::KnownCount(0),
        mimlys_count: None,
        review_count: CountDisplay::KnownCount(0),
        dirty_file_count: CountDisplay::KnownCount(3),
        branch_status: BranchDisplay::Known("main".to_string()),
        restricted_mode: true,
        ..baseline_row()
    }
}

/// **Regrouping a card cannot change what it says.** The card is drawn from
/// [`row_sections`] (who / state / counts) instead of nine equal lines, but
/// every fact in [`row_lines`] must still be there, once, in order.
#[test]
fn a_cards_sections_say_exactly_what_its_lines_say() {
    let catalog = real_catalog();
    for row in [baseline_row(), restricted_row()] {
        let lines = row_lines(&row, &catalog);
        let sections = row_sections(&row, &catalog);

        let mut regrouped = vec![sections.name, sections.path];
        regrouped.extend(sections.state);
        regrouped.extend(sections.counts);
        regrouped.extend(sections.refusal);

        // `state` is trust, branch, attention; the counts sit between branch
        // and attention in `row_lines`. Compare as multisets in card order.
        let mut left = lines.clone();
        let mut right = regrouped;
        left.sort();
        right.sort();
        assert_eq!(left, right, "regrouping changed what the card says");
    }
}

/// A card reads top to bottom: name, path, then state, then counts.
#[test]
fn a_card_reads_who_then_state_then_how_much() {
    let catalog = real_catalog();
    let sections = row_sections(&restricted_row(), &catalog);
    assert_eq!(
        sections.name,
        super::text_safety::quote_untrusted("demo-project").as_str()
    );
    // State badges: trust, branch, attention -- each its own badge.
    let state: Vec<String> = sections.state.iter().map(|fact| plain(fact)).collect();
    assert_eq!(state.len(), 3, "{state:?}");
    assert_eq!(state[0], "Trusted");
    assert_eq!(state[1], "branch: main");
    assert_eq!(state[2], "Calm");
    // Count badges: the five counts.
    let counts: Vec<String> = sections.counts.iter().map(|fact| plain(fact)).collect();
    assert_eq!(counts.len(), 5, "{counts:?}");
    assert!(
        counts.contains(&"2 terminals".to_string())
            && counts.contains(&"3 unsaved files".to_string()),
        "{counts:?}"
    );
    assert_eq!(
        sections.refusal.as_deref(),
        Some("No AI CLI run or mimlys task starts until you grant trust."),
        "a Restricted card carries the one sentence"
    );
}

/// **A badge is a word in a pill, never a replacement for one (D4).** Only a
/// project that needs a second look gets the heavier border, and it still says
/// what it needs in words.
#[test]
fn only_a_project_needing_attention_stands_out_and_it_says_why_in_words() {
    use tekstide_core::project_board::AttentionState;
    assert!(!super::attention_stands_out(AttentionState::Calm));
    for attention in [
        AttentionState::Risk,
        AttentionState::ApprovalNeeded,
        AttentionState::Review,
        AttentionState::Failed,
        AttentionState::Running,
        AttentionState::Dirty,
    ] {
        assert!(super::attention_stands_out(attention), "{attention:?}");
        let mut row = baseline_row();
        row.attention = attention;
        let sections = row_sections(&row, &real_catalog());
        let word = plain(sections.state.last().unwrap());
        assert_ne!(
            word, "Calm",
            "{attention:?} must say what it is, not only look different"
        );
    }
}

/// The open project's card carries no button, and the catalog has a word for
/// that -- so it is not the one card that looks broken.
#[test]
fn the_open_projects_card_says_open_now_instead_of_being_silent() {
    let catalog = real_catalog();
    assert_eq!(catalog.get("project-board-active-marker"), "Open now");
    assert_ne!(
        catalog.get("project-board-active-marker"),
        catalog.get("project-board-recent-open-button"),
        "the marker is not the button's label"
    );
}

/// The card list scrolls to the highlighted card: the fraction of the way
/// down the list, and nothing to scroll for a single card.
#[test]
fn the_scroll_follows_the_highlighted_card_as_a_fraction_of_the_list() {
    assert_eq!(scroll_fraction(0, 15), Some(0.0));
    assert_eq!(scroll_fraction(14, 15), Some(1.0));
    assert!((scroll_fraction(7, 15).unwrap() - 0.5).abs() < 1e-6);
    assert_eq!(scroll_fraction(3, 1), None);
    assert_eq!(scroll_fraction(99, 15), Some(1.0), "clamped");
}

fn recent_row() -> ProjectBoardRow {
    ProjectBoardRow {
        row_kind: BoardRowKind::RecentAvailable,
        restricted_mode: true,
        ..baseline_row()
    }
}

/// **B1: a project that is not open says so once.** It has no session to
/// count, so five "unknown" badges carried no fact and were the loudest thing on
/// the card. The counts, the branch it cannot read and the attention word are
/// left out, and one badge says why.
#[test]
fn a_project_that_is_not_open_says_so_once_instead_of_five_unknown_badges() {
    let catalog = real_catalog();
    let sections = row_sections(&recent_row(), &catalog);
    let counts: Vec<String> = sections.counts.iter().map(|fact| plain(fact)).collect();
    assert_eq!(
        counts[0], "Not open: counts appear once it is opened",
        "{counts:?}"
    );
    let everything = format!("{:?} {:?}", sections.state, counts);
    for noise in ["unknown", "not available", "Calm"] {
        assert!(
            !everything.contains(noise),
            "{noise:?} still on a not-open card: {everything}"
        );
    }
    // What Restricted Mode refuses is a fact and stays, outside the counts.
    assert!(sections.refusal.is_some());
    // Only the trust badge is left in the state group.
    assert_eq!(sections.state.len(), 1);
}

/// A not-open card keeps any count it *does* know, and still says it is not
/// open, since the others are missing.
#[test]
fn a_not_open_card_keeps_the_counts_it_knows() {
    let mut row = recent_row();
    row.terminal_count = CountDisplay::KnownCount(2);
    row.branch_status = BranchDisplay::Known("main".to_string());
    let sections = row_sections(&row, &real_catalog());
    let counts: Vec<String> = sections.counts.iter().map(|fact| plain(fact)).collect();
    assert!(counts.contains(&"2 terminals".to_string()), "{counts:?}");
    assert!(counts[0].starts_with("Not open"), "{counts:?}");
    assert!(
        sections
            .state
            .iter()
            .any(|fact| plain(fact) == "branch: main")
    );
}

/// **Every Restricted card carries the one sentence, highlighted or not** (review 752, item 2).
/// It is short and says the one thing Restricted Mode refuses; the nine-name list that was
/// repeated on every card, and was why it was shown only on the highlighted one (review 424,
/// B2), is gone.
#[test]
fn every_restricted_card_carries_the_sentence_and_a_trusted_one_does_not() {
    let catalog = real_catalog();
    for row in [recent_row(), restricted_row()] {
        let sections = row_sections(&row, &catalog);
        assert_eq!(
            sections.refusal.as_deref(),
            Some("No AI CLI run or mimlys task starts until you grant trust.")
        );
    }
    assert!(row_sections(&baseline_row(), &catalog).refusal.is_none());
}
