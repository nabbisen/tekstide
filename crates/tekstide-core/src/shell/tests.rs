use super::ApplicationShell;
use crate::command::AppCommand;
use crate::project::root::ValidProjectRoot;
use crate::project::{ProjectMode, ProjectOpenSurface, ProjectResourceLimits};
use crate::route::AppRoute;
use crate::security::RestrictedModeFeature;
use std::fs;

#[test]
fn shell_starts_on_project_board_route() {
    let shell = ApplicationShell::new();

    assert_eq!(shell.route(), AppRoute::ProjectBoard);
}

#[test]
fn command_router_changes_top_level_route() {
    let mut shell = ApplicationShell::new();
    shell
        .state_mut()
        .add_project_session(ValidProjectRoot::for_test(
            "Tekstide",
            "/workspace/tekstide",
            "/workspace/tekstide",
        ));

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);
    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);

    shell.dispatch(AppCommand::OpenProjectBoard);
    assert_eq!(shell.route(), AppRoute::ProjectBoard);
}

#[test]
fn direct_workspace_open_without_active_project_stays_on_project_board() {
    let mut shell = ApplicationShell::new();

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);

    assert_eq!(shell.route(), AppRoute::ProjectBoard);
    assert!(shell.render_text().contains("Project Board"));
}

#[test]
fn active_project_workspace_toggles_between_content_and_terminal_modes() {
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .state_mut()
        .add_project_session(ValidProjectRoot::for_test(
            "Tekstide",
            "/workspace/tekstide",
            "/workspace/tekstide",
        ));

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);
    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);
    assert_eq!(
        shell.state().project(&project_id).unwrap().mode(),
        ProjectMode::Content
    );

    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    assert_eq!(
        shell.state().project(&project_id).unwrap().mode(),
        ProjectMode::TerminalImmersion
    );
    assert!(
        shell
            .render_text()
            .contains("Terminal / Agent Immersion Mode")
    );
    assert!(shell.render_text().contains("visible terminal panes: 2"));

    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    assert_eq!(
        shell.state().project(&project_id).unwrap().mode(),
        ProjectMode::Content
    );
}

#[test]
fn active_workspace_visible_panes_are_capped_by_navigation_policy() {
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .state_mut()
        .add_project_session(ValidProjectRoot::for_test(
            "Tekstide",
            "/workspace/tekstide",
            "/workspace/tekstide",
        ));
    shell
        .state_mut()
        .project_mut(&project_id)
        .expect("project should exist")
        .set_resource_limits(ProjectResourceLimits {
            visible_terminal_limit: Some(8),
            terminal_session_limit: None,
            agent_run_limit: None,
            approval_request_limit: None,
            agent_run_approval_limit: None,
            approval_history_limit: None,

            open_document_limit: None,
        });

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);

    assert!(shell.render_text().contains("visible terminal panes: 2"));
}

#[test]
fn opening_content_surface_returns_to_content_mode_without_losing_active_project() {
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .state_mut()
        .add_project_session(ValidProjectRoot::for_test(
            "Tekstide",
            "/workspace/tekstide",
            "/workspace/tekstide",
        ));

    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    shell.dispatch(AppCommand::OpenActiveProjectSurface(
        ProjectOpenSurface::DiffReview,
    ));

    let project = shell.state().project(&project_id).unwrap();
    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);
    assert_eq!(project.mode(), ProjectMode::Content);
    assert_eq!(project.open_surface(), ProjectOpenSurface::DiffReview);
    assert!(shell.render_text().contains("surface: Diff Review"));
}

#[test]
fn workspace_commands_without_active_project_do_not_leave_project_board() {
    let mut shell = ApplicationShell::new();

    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    assert_eq!(shell.route(), AppRoute::ProjectBoard);

    shell.dispatch(AppCommand::OpenActiveProjectSurface(
        ProjectOpenSurface::AgentRunDetail,
    ));
    assert_eq!(shell.route(), AppRoute::ProjectBoard);
}

/// RFC-038 PR-038-E: no longer asserts `"[Add Project] [Open from
/// path]"` -- those named two actions this harness could never actually
/// perform, the same defect `0.12.1`'s real GUI shipped and RFC-038's
/// own slices fixed there. `ProjectBoardEmptyState::primary_action`/
/// `secondary_action`, the fields that held them, are gone from the
/// published API (`render_project_board`'s own doc comment has the
/// full account).
#[test]
fn first_run_project_board_renders_empty_state() {
    let shell = ApplicationShell::new();

    let rendered = shell.render_text();

    assert!(rendered.contains("Tekstide"));
    assert!(rendered.contains("Project Board"));
    assert!(rendered.contains("No projects yet."));
    assert!(
        !rendered.contains("Add Project") && !rendered.contains("Open from path"),
        "the harness must not name actions it cannot actually perform: {rendered:?}"
    );
}

#[test]
fn populated_project_board_renders_not_implemented_branch_status_without_process_probe() {
    // RFC-030 PR-030-C, R-c: `add_project_session` (unlike
    // `add_project_from_path`) never calls `trigger_git_summary_refresh`,
    // so the session's `ProjectGitSummary` stays at `Default`'s
    // `NotImplemented` -- "not computed yet", distinct from `Unavailable`
    // ("computed; genuinely absent"). `BranchDisplay::NotImplemented`'s
    // own label is what the harness renders here, matching the same
    // distinction already drawn in `project_board::tests`.
    let mut shell = ApplicationShell::new();
    shell
        .state_mut()
        .add_project_session(ValidProjectRoot::for_test(
            "Tekstide",
            "/workspace/tekstide",
            "/workspace/tekstide",
        ));

    let rendered = shell.render_text();

    assert!(rendered.contains("branch/status: not implemented"));
    assert!(rendered.contains("trust: Restricted"));
    assert!(rendered.contains("security: Restricted Mode"));
    // Review 752, item 2: the text summary no longer carries a blocked-automation count, and no
    // part of it names anything from the reserved Restricted Mode vocabulary.
    assert!(!rendered.contains("blocked automation"), "{rendered}");
    let lowered = rendered.to_lowercase();
    for feature in RestrictedModeFeature::ALL {
        assert!(
            !lowered.contains(&feature.label().to_lowercase()),
            "the text summary names a feature Tekstide does not have: {:?} in {rendered}",
            feature.label()
        );
    }
}

#[test]
fn shell_add_project_uses_shared_validation_and_returns_to_project_board() {
    let sandbox = TestSandbox::new("shell-add");
    let project_dir = sandbox.create_dir("project");
    let mut shell = ApplicationShell::new();
    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);

    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    assert_eq!(shell.route(), AppRoute::ProjectBoard);
    assert!(shell.render_text().contains("project"));
    assert!(shell.render_text().contains("trust: Restricted"));
}

#[test]
fn text_document_workflow_is_visible_in_active_content_workspace() {
    let sandbox = TestSandbox::new("shell-content-workflow");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/src/lib.rs", b"original\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    shell
        .open_active_project_text_document("src/lib.rs")
        .expect("text document should open");
    let rendered = shell.render_text();

    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);
    assert!(rendered.contains("surface: Text Editor"));
    assert!(rendered.contains("content status: open"));
    assert!(rendered.contains("active file: src/lib.rs"));
    assert!(rendered.contains("document: clean"));
    assert!(rendered.contains("content panes: 1"));

    shell
        .replace_active_project_text("changed\n")
        .expect("active document should edit");
    let rendered = shell.render_text();
    assert!(rendered.contains("document: dirty"));
    assert!(rendered.contains("unsaved files: 1"));

    shell
        .save_active_project_text_document()
        .expect("active document should save");
    let rendered = shell.render_text();
    assert!(rendered.contains("content status: saved"));
    assert!(rendered.contains("document: clean"));
    assert!(rendered.contains("unsaved files: 0"));
    assert_eq!(
        fs::read_to_string(project_dir.join("src/lib.rs")).unwrap(),
        "changed\n"
    );
}

/// RFC-006 Amendment 1's own constraint, checked directly: cursor
/// position participates in no dirty/save/conflict computation, so
/// moving it must never change `ProjectContentStatus` or
/// `TextDocumentState` -- the same rendered fields the workflow test
/// above already asserts on, unchanged here.
#[test]
fn cursor_move_never_changes_project_content_status() {
    let sandbox = TestSandbox::new("shell-cursor-move");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/notes.txt", b"hello\nworld\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("notes.txt")
        .expect("text document should open");
    let rendered_before = shell.render_text();
    assert!(rendered_before.contains("content status: open"));
    assert!(rendered_before.contains("document: clean"));

    shell
        .set_active_project_cursor(crate::content::TextCursor { line: 1, column: 3 })
        .expect("a real active document should accept a cursor move");

    let rendered_after = shell.render_text();
    assert_eq!(
        rendered_before, rendered_after,
        "moving the cursor must not change any rendered content status"
    );
}

/// The `NoActiveDocument` failure path, proven against a real project
/// with no document open -- the same defensive shape every other
/// document-scoped mutator already fails with, not a second convention.
#[test]
fn cursor_move_without_an_active_document_fails_without_a_document() {
    let sandbox = TestSandbox::new("shell-cursor-move-no-document");
    let project_dir = sandbox.create_dir("project");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    let result = shell.set_active_project_cursor(crate::content::TextCursor { line: 0, column: 0 });

    assert_eq!(
        result,
        Err(crate::project::ProjectContentError::NoActiveDocument)
    );
}

/// RFC-057 PR-057-B: the viewport is written through the same chain the cursor
/// is, changes no rendered status, and marks nothing dirty.
#[test]
fn a_viewport_move_reaches_the_document_and_changes_no_status() {
    let sandbox = TestSandbox::new("shell-viewport-move");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/notes.txt", b"one\ntwo\nthree\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("notes.txt")
        .expect("text document should open");
    let rendered_before = shell.render_text();

    shell
        .set_active_project_viewport(crate::content::TextViewport {
            first_visible_line: 2,
            first_visible_column: 0,
        })
        .expect("a real active document should accept a viewport move");

    assert_eq!(
        rendered_before,
        shell.render_text(),
        "scrolling is not an edit"
    );
    assert_eq!(
        shell
            .state()
            .active_project()
            .and_then(|project| project.content_workspace().active_document())
            .map(|document| document.viewport().first_visible_line),
        Some(2),
        "the field that has had no writer since RFC-006 has one"
    );
}

#[test]
fn a_viewport_move_without_an_active_document_fails_without_a_document() {
    let sandbox = TestSandbox::new("shell-viewport-move-no-document");
    let project_dir = sandbox.create_dir("project");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    let result = shell.set_active_project_viewport(crate::content::TextViewport {
        first_visible_line: 1,
        first_visible_column: 0,
    });

    assert_eq!(
        result,
        Err(crate::project::ProjectContentError::NoActiveDocument)
    );
}

#[test]
fn content_workspace_renders_bounded_explorer_scan_without_file_contents() {
    let sandbox = TestSandbox::new("shell-content-explorer");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/src/lib.rs", b"pub fn secret() {}\n");
    sandbox.create_dir("project/target");
    sandbox.create_file_with_contents("project/README.md", b"# private readme\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    shell
        .scan_active_project_explorer_directory("")
        .expect("project root should scan");
    let rendered = shell.render_text();

    assert!(rendered.contains("explorer: ready"));
    assert!(rendered.contains("explorer directory: (project root)"));
    assert!(rendered.contains("README.md [file | available"));
    assert!(rendered.contains("src [directory | available"));
    assert!(rendered.contains("target [directory | collapsed"));
    assert!(rendered.contains("symlink: none"));
    assert!(rendered.contains("content panes: 1"));
    assert!(!rendered.contains("pub fn secret"));
    assert!(!rendered.contains("private readme"));
}

#[test]
fn content_explorer_scan_error_is_visible_without_replacing_active_document() {
    let sandbox = TestSandbox::new("shell-content-explorer-error");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");

    shell
        .scan_active_project_explorer_directory("file.txt")
        .expect_err("file target is not a directory");
    let rendered = shell.render_text();

    assert!(rendered.contains("explorer: error"));
    assert!(rendered.contains("active file: file.txt"));
    assert!(rendered.contains("document: clean"));
    assert!(rendered.contains("explorer message:"));
}

#[test]
fn failed_explorer_scan_clears_previous_scan_result() {
    let sandbox = TestSandbox::new("shell-content-explorer-stale");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    sandbox.create_file_with_contents("project/README.md", b"# readme\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    shell
        .scan_active_project_explorer_directory("")
        .expect("project root should scan");
    assert!(shell.render_text().contains("README.md [file | available"));

    // RFC-052: the explorer is a tree, so "the previous scan" that must not
    // survive a failure is the *root's* -- a listing of a directory that is
    // no longer there must not be shown as current.
    std::fs::remove_dir_all(&project_dir).expect("remove the project directory");
    shell
        .scan_active_project_explorer_directory("")
        .expect_err("a missing project root cannot be scanned");
    let rendered = shell.render_text();

    assert!(rendered.contains("explorer: error"));
    assert!(rendered.contains("explorer message:"));
    assert!(!rendered.contains("README.md [file | available"));
    assert!(!rendered.contains("explorer directory: (project root)"));
}

/// RFC-052: the other half. A failed scan of a *folder inside* the project
/// is that folder's problem -- the root's listing is still true and stays.
#[test]
fn a_failed_scan_of_one_folder_does_not_erase_the_root_listing() {
    let sandbox = TestSandbox::new("shell-content-explorer-subfolder-fails");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    sandbox.create_file_with_contents("project/README.md", b"# readme\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .scan_active_project_explorer_directory("")
        .expect("project root should scan");

    shell
        .scan_active_project_explorer_directory("file.txt")
        .expect_err("file target is not a directory");
    let rendered = shell.render_text();

    assert!(rendered.contains("explorer: error"));
    assert!(rendered.contains("README.md [file | available"));
}

#[test]
fn explorer_scan_from_terminal_mode_forces_content_mode() {
    let sandbox = TestSandbox::new("shell-content-explorer-forces-mode");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added")
        .project_id()
        .clone();

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);
    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    assert_eq!(
        shell.state().project(&project_id).unwrap().mode(),
        ProjectMode::TerminalImmersion
    );

    shell
        .scan_active_project_explorer_directory("")
        .expect("project root should scan");

    let project = shell.state().project(&project_id).unwrap();
    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);
    assert_eq!(project.mode(), ProjectMode::Content);
    assert_eq!(project.open_surface(), ProjectOpenSurface::TextEditor);
    assert!(shell.render_text().contains("explorer: ready"));
}

/// RFC-038 PR-038-F/I (response 303's own required follow-up): the
/// exact negative of the test immediately above -- the scan-only entry
/// point's whole reason for existing is what it does *not* do, and that
/// contract must be tested directly against this method, not only
/// through `tekstide`'s `ensure_explorer_scanned` two layers up. A fresh
/// project starts on `ProjectBoard`/`Content` already
/// (`ApplicationShell::new`/`ProjectSession::new`'s own defaults), so no
/// extra setup is needed to put the shell in the exact state the scan-
/// only method exists to leave undisturbed.
#[test]
fn scan_active_project_explorer_directory_without_navigating_touches_nothing_but_the_scan() {
    let sandbox = TestSandbox::new("shell-scan-only-contract");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added")
        .project_id()
        .clone();
    assert_eq!(
        shell.route(),
        AppRoute::ProjectBoard,
        "test precondition: a freshly added project leaves the board route untouched"
    );
    let project_before = shell.state().project(&project_id).unwrap();
    assert_eq!(
        project_before.mode(),
        ProjectMode::Content,
        "test precondition: a fresh project starts in Content mode"
    );
    let open_surface_before = project_before.open_surface();

    shell
        .scan_active_project_explorer_directory_without_navigating("")
        .expect("project root should scan");

    assert_eq!(
        shell.route(),
        AppRoute::ProjectBoard,
        "the scan-only method must never touch route"
    );
    let project = shell.state().project(&project_id).unwrap();
    assert_eq!(
        project.mode(),
        ProjectMode::Content,
        "the scan-only method must never touch mode"
    );
    assert_eq!(
        project.open_surface(),
        open_surface_before,
        "the scan-only method must never touch open_surface"
    );
    assert!(
        project.content_workspace().explorer_scan().is_some(),
        "the scan itself must still have genuinely happened"
    );
}

/// RFC-067 D8: **inverted from `opening_text_document_from_terminal_mode_forces_content_
/// mode`**, which asserted the exact universal claim D8 exists to forbid -- that opening a
/// text document through *any* path always forces Content mode. `open_active_project_text_
/// document`/`ProjectSession::open_text_document` is shared infrastructure: the explorer's
/// own file activation (`tekstide`'s `handle_explorer_key`), RFC-027's recovery offer, and
/// any future caller all open documents through it. Only the explorer's own call site is
/// the user's deliberate activation, so only it may switch mode -- and it does that with
/// its own explicit, separate call (`open_active_project_content_workspace`), not as a side
/// effect living inside the shared open path.
#[test]
fn opening_a_text_document_through_the_shared_path_does_not_force_content_mode() {
    let sandbox = TestSandbox::new("shell-content-leaves-mode");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    let project_id = shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added")
        .project_id()
        .clone();

    shell.dispatch(AppCommand::OpenActiveProjectWorkspace);
    shell.dispatch(AppCommand::ToggleActiveProjectMode);
    assert_eq!(
        shell.state().project(&project_id).unwrap().mode(),
        ProjectMode::TerminalImmersion
    );

    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");

    let project = shell.state().project(&project_id).unwrap();
    assert_eq!(shell.route(), AppRoute::ActiveProjectWorkspace);
    assert_eq!(
        project.mode(),
        ProjectMode::TerminalImmersion,
        "D8: the shared open path must not move the user out of a terminal they are \
         watching -- only the explorer's own call site, which calls \
         open_active_project_content_workspace explicitly, may do that"
    );
    assert_eq!(
        project.open_surface(),
        ProjectOpenSurface::TextEditor,
        "the open surface still updates -- D8 is about mode, not about what Content mode \
         would show if the user switched to it themselves"
    );
}

#[test]
fn unsupported_text_open_error_is_rendered_without_losing_workspace() {
    let sandbox = TestSandbox::new("shell-content-open-error");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/binary.dat", b"text\0more");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");

    let error = shell
        .open_active_project_text_document("binary.dat")
        .expect_err("binary-looking file should be rejected");
    let rendered = shell.render_text();

    assert!(error.to_string().contains("binary.dat"));
    assert!(rendered.contains("content status: open error"));
    assert!(rendered.contains("active file: none"));
    assert!(rendered.contains("message: file appears to be binary: binary.dat"));
}

#[test]
fn failed_open_preserves_existing_dirty_active_document_without_ambiguous_selection() {
    let sandbox = TestSandbox::new("shell-content-failed-open-preserves");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    sandbox.create_file_with_contents("project/binary.dat", b"text\0more");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");
    shell
        .replace_active_project_text("changed\n")
        .expect("text edit should succeed");

    shell
        .open_active_project_text_document("binary.dat")
        .expect_err("binary-looking file should be rejected");
    let rendered = shell.render_text();

    assert!(rendered.contains("content status: open error"));
    assert!(rendered.contains("selected: file.txt"));
    assert!(rendered.contains("active file: file.txt"));
    assert!(rendered.contains("document: dirty"));
    assert!(rendered.contains("unsaved files: 1"));
    assert!(rendered.contains("message: file appears to be binary: binary.dat"));
}

#[test]
fn identical_replacement_does_not_report_edited_clean_document() {
    let sandbox = TestSandbox::new("shell-content-identical-edit");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"same\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");

    shell
        .replace_active_project_text("same\n")
        .expect("identical replacement should succeed");
    let rendered = shell.render_text();

    assert!(rendered.contains("content status: open"));
    assert!(rendered.contains("document: clean"));
    assert!(!rendered.contains("content status: edited | document: clean"));
}

#[test]
fn external_dirty_conflict_is_visible_without_overwriting_disk() {
    let sandbox = TestSandbox::new("shell-content-conflict");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");
    shell
        .replace_active_project_text("tekstide edit\n")
        .expect("active document should edit");
    fs::write(project_dir.join("file.txt"), b"external edit\n").unwrap();

    shell
        .save_active_project_text_document()
        .expect_err("external change should block save");
    let rendered = shell.render_text();

    assert!(rendered.contains("content status: conflict"));
    assert!(rendered.contains("document: conflict"));
    assert!(rendered.contains("unsaved files: 1"));
    assert_eq!(
        fs::read_to_string(project_dir.join("file.txt")).unwrap(),
        "external edit\n"
    );
}

/// **status-mapping-honesty-fixes, Fix 2: `render_text()`'s own output
/// checked**, since it is the pre-GUI harness's own answer and rendered
/// exactly the contradiction the defect produced live: `content status:
/// conflict | document: external changed` on the same line, for a clean
/// document that lost nothing. After the fix, `content status:` must
/// agree with `document:` -- both `external changed` -- for this same
/// scenario. Same shape as `external_dirty_conflict_is_visible_without_overwriting_disk`
/// above, with the one variable under study (a local edit) removed.
#[test]
fn external_clean_change_is_visible_without_a_false_conflict_claim() {
    let sandbox = TestSandbox::new("shell-content-clean-external-change");
    let project_dir = sandbox.create_dir("project");
    sandbox.create_file_with_contents("project/file.txt", b"original\n");
    let mut shell = ApplicationShell::new();
    shell
        .add_project_from_path(&project_dir)
        .expect("valid project should be added");
    shell
        .open_active_project_text_document("file.txt")
        .expect("text document should open");
    // No local edit -- the document stays Clean.
    fs::write(project_dir.join("file.txt"), b"external edit\n").unwrap();

    shell
        .save_active_project_text_document()
        .expect_err("external change should block save");
    let rendered = shell.render_text();

    assert!(
        rendered.contains("content status: external changed"),
        "a clean document must not report the more alarming conflict status: {rendered:?}"
    );
    assert!(rendered.contains("document: external changed"));
    assert!(
        !rendered.contains("content status: conflict"),
        "content status and document state must agree, not contradict each other on the \
         same rendered line: {rendered:?}"
    );
    assert_eq!(
        fs::read_to_string(project_dir.join("file.txt")).unwrap(),
        "external edit\n"
    );
}

struct TestSandbox {
    root: std::path::PathBuf,
}

impl TestSandbox {
    fn new(name: &str) -> Self {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "tekstide-shell-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir(&root).unwrap();
        // Review 617/618: $TMPDIR is reached through a symlink on macOS
        // (/tmp -> /private/tmp, or $TMPDIR itself under /var -> /private/
        // var), and every caller that validates a root under this sandbox
        // with SymlinkPolicy::FailClosed hits SymlinkAmbiguous without
        // this -- the same class watch_test_root() was fixed for.
        let root = std::fs::canonicalize(&root).unwrap_or(root);
        Self { root }
    }

    fn create_dir(&self, name: &str) -> std::path::PathBuf {
        let path = self.root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn create_file_with_contents(&self, name: &str, contents: &[u8]) -> std::path::PathBuf {
        let path = self.root.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, contents).unwrap();
        path
    }
}

impl Drop for TestSandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
