//! RFC-031 PR-031-B: `project_added`'s reachability and restore-vs-add
//! discrimination, proven against `open_cli_project_path_and_record` --
//! the real logic `boot()`'s CLI-argument loop reaches -- rather than
//! against `record_project_added_if_possible` directly, so a real
//! `AddProjectOutcome::Added`/`FocusedExisting` distinction from a real
//! `ApplicationShell` is what gates the record, not an assumption about
//! it.

use std::path::{Path, PathBuf};

use tekstide_core::audit::{AuditEventFamily, AuditQuery};
use tekstide_core::project::ProjectId;
use tekstide_core::shell::ApplicationShell;

use super::{fold_cli_project_open_blocked, open_cli_project_path_and_record, shell};

/// Review 520: `boot()`'s own CLI loop reads real `std::env::args_os()`
/// and cannot be driven from a test -- this is the fold it performs,
/// proven directly rather than only through `open_cli_project_path_and_record`
/// (which proves the *source* of a refusal) and `State::new` (which
/// proves the *storage* of one). Those two tests passed with the loop's
/// own accumulation step deleted; this is the one that cannot.
///
/// **Ablated**: reverted `latest.or(current)` to always returning
/// `current` (as if the loop's assignment were simply deleted) -- the
/// `a_later_refusal_overwrites_an_earlier_one` case below failed by
/// name; reverted.
#[test]
fn a_later_refusal_overwrites_an_earlier_one() {
    let first = Some(shell::ProjectOpenBlockedNotice {
        holder_pid: Some(111),
    });
    let second = Some(shell::ProjectOpenBlockedNotice {
        holder_pid: Some(222),
    });
    assert_eq!(fold_cli_project_open_blocked(first, second), second);
}

#[test]
fn a_clean_open_never_clears_a_refusal_an_earlier_argument_already_recorded() {
    let refused = Some(shell::ProjectOpenBlockedNotice {
        holder_pid: Some(333),
    });
    assert_eq!(fold_cli_project_open_blocked(refused, None), refused);
}

#[test]
fn no_refusal_at_all_stays_none() {
    assert_eq!(fold_cli_project_open_blocked(None, None), None);
}

fn fresh_project_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tekstide-main-test-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    // Review 617/618: same SymlinkAmbiguous class as shell::tests's own
    // fresh_project_dir -- $TMPDIR is reached through a symlink on macOS.
    let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
    crate::shell::scratch_for_this_test(dir)
}

/// audit-store-test-isolation handoff: the same shape
/// `shell::tests`'s own `temp_audit_state_dir` uses, duplicated here
/// rather than made `pub(crate)` across a module boundary for two
/// three-line helpers -- `shell::test_audit_state_dir` (the RAII guard
/// itself) is the piece that actually has to be shared, since it is
/// what `open_real_audit_store` reads.
fn temp_audit_state_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tekstide-main-test-audit-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scratch_for_this_test(dir)
}

fn project_added_record_count(app_shell: &ApplicationShell, project_id: &ProjectId) -> usize {
    let audit_store =
        shell::open_real_audit_store(app_shell).expect("the real audit store must open");
    audit_store
        .query(&AuditQuery {
            project_id: Some(project_id.clone()),
            family: Some(AuditEventFamily::ProjectAdded),
            ..AuditQuery::latest(50)
        })
        .expect("querying the real audit store must succeed")
        .records
        .len()
}

#[test]
fn opening_a_real_new_project_from_the_cli_path_writes_exactly_one_real_project_added_record() {
    let _audit_state_dir =
        shell::test_audit_state_dir(&temp_audit_state_dir("project-added-reachability"));
    let mut app_shell = ApplicationShell::new();
    let project_dir = fresh_project_dir("project-added-reachability");

    let mut audit_health = tekstide_core::audit::AuditHealth::default();
    open_cli_project_path_and_record(&mut app_shell, &project_dir, &mut audit_health)
        .expect("a freshly created directory is a valid project root");
    let project_id = app_shell
        .state()
        .active_project_id()
        .cloned()
        .expect("adding a project must make it active");

    let audit_store =
        shell::open_real_audit_store(&app_shell).expect("the real audit store must open");
    let records: Vec<_> = audit_store
        .query(&AuditQuery {
            project_id: Some(project_id.clone()),
            family: Some(AuditEventFamily::ProjectAdded),
            ..AuditQuery::latest(50)
        })
        .expect("querying the real audit store must succeed")
        .records
        .into_iter()
        .map(|sequenced| sequenced.record)
        .collect();

    assert_eq!(
        records.len(),
        1,
        "exactly one ProjectAdded record must exist for a real, genuinely new project open: \
         {records:?}"
    );
    let record = &records[0];
    assert_eq!(
        record.subject_ref, None,
        "what-the-store-may-hold.md: no path-shaped text belongs in this record"
    );
    assert_eq!(record.outcome, tekstide_core::audit::AuditOutcome::Applied);
    assert_eq!(
        record.action_kind,
        tekstide_core::audit::AuditActionKind::ProjectAdd
    );
}

#[test]
fn reopening_the_same_project_path_focuses_it_instead_of_writing_a_second_record() {
    let _audit_state_dir =
        shell::test_audit_state_dir(&temp_audit_state_dir("project-added-focus-existing"));
    let mut app_shell = ApplicationShell::new();
    let project_dir = fresh_project_dir("project-added-focus-existing");

    let mut audit_health = tekstide_core::audit::AuditHealth::default();
    open_cli_project_path_and_record(&mut app_shell, &project_dir, &mut audit_health)
        .expect("a freshly created directory is a valid project root");
    let project_id = app_shell
        .state()
        .active_project_id()
        .cloned()
        .expect("adding a project must make it active");
    assert_eq!(project_added_record_count(&app_shell, &project_id), 1);

    // Re-opening the exact same path a second time is what
    // `AddProjectOutcome::FocusedExisting` reflects -- nothing new
    // happened, so no second record may appear.
    let mut audit_health = tekstide_core::audit::AuditHealth::default();
    open_cli_project_path_and_record(&mut app_shell, &project_dir, &mut audit_health)
        .expect("re-selecting an already-open project root must still succeed");

    assert_eq!(
        project_added_record_count(&app_shell, &project_id),
        1,
        "re-focusing an already-open project must not write a second ProjectAdded record"
    );
}

#[test]
fn restoring_recent_projects_on_boot_writes_no_project_added_record() {
    let _audit_state_dir =
        shell::test_audit_state_dir(&temp_audit_state_dir("project-added-restore-vs-add"));
    let mut app_shell = ApplicationShell::new();
    let project_dir = fresh_project_dir("project-added-restore-vs-add");

    let mut audit_health = tekstide_core::audit::AuditHealth::default();
    open_cli_project_path_and_record(&mut app_shell, &project_dir, &mut audit_health)
        .expect("a freshly created directory is a valid project root");
    let project_id = app_shell
        .state()
        .active_project_id()
        .cloned()
        .expect("adding a project must make it active");
    assert_eq!(project_added_record_count(&app_shell, &project_id), 1);

    let recent_project_state = app_shell.recent_project_state();

    // A fresh boot, with no CLI arguments, only ever calls
    // `restore_recent_projects` -- never `add_project_from_path` -- so
    // this is the real shape `boot()` reaches when a project is merely
    // remembered, not newly opened.
    let mut restored_app_shell = ApplicationShell::new();
    restored_app_shell.restore_recent_projects(recent_project_state);

    assert_eq!(
        project_added_record_count(&restored_app_shell, &project_id),
        1,
        "restoring recent projects on boot must not write an additional ProjectAdded record; \
         the count must still be exactly the one written by the original real open"
    );
}

/// Response 263's required follow-up: `record_project_added_if_possible` is
/// called from the call site (`open_cli_project_path_and_record`), not
/// from `add_project_from_path` itself -- `AppState` holds no
/// `AuditCoordinator`, so the operation and the record cannot live
/// together the way `grant_project_trust`'s do. That makes auditing a
/// thing a future caller must remember: an interactive "Add Project"
/// flow would compile and work with no record and no error.
///
/// Response 264's correction: the guarded property is "every *call* to
/// `add_project_from_path` writes an audit record," so the unit an
/// allow-list checks must be the call, not the file -- a per-file
/// presence check (as `only_this_module_opens_a_transcript_file_for_reading`
/// correctly uses for *its own*, different property) would let a second,
/// unreviewed call added inside `main.rs` itself pass silently. This test
/// instead asserts the exact call count per file: exactly one in each
/// allow-listed file, zero everywhere else -- so a second call anywhere,
/// an allow-listed file included, fails.
///
/// RFC-038 PR-038-A widened this from one file to two: `shell.rs`'s
/// `attempt_open_project_from_path_field` is the field's own real call
/// site, wiring `record_new_project_added` directly rather than
/// reusing `main.rs`'s `open_cli_project_path_and_record` (whose caller,
/// `boot()`, exits on `Err` -- catastrophic reached from a text field,
/// per `what-a-path-field-must-not-trust.md` §2). Kept a `HashMap` of
/// exact counts, not widened to a presence check, for the same reason
/// response 264 gave: a *third*, unreviewed call added inside either
/// already-allowed file must still fail this test.
///
/// RFC-038 PR-038-G widened `shell.rs`'s own count from one to two:
/// `choose_current_browsed_directory` is the folder browser's real call
/// site, the same "wire the record deliberately" shape
/// `attempt_open_project_from_path_field` already established, not a
/// second, unreviewed one -- both are named explicitly below rather
/// than the file simply reading `2`, so a reviewer checking this list
/// against the source does not have to first find both call sites
/// themselves.
///
/// RFC-038 PR-038-D widened `shell.rs`'s own count from two to three:
/// `reopen_recent_project` is the one-key-reopen feature's own real
/// call site, the same shape again -- named explicitly below with the
/// other two.
fn files_with_one_allowed_call_to_add_project_from_path()
-> std::collections::HashMap<&'static str, usize> {
    // main.rs: boot()'s CLI-argument loop, via open_cli_project_path_and_record.
    // shell.rs: attempt_open_project_from_path_field (the path field),
    //           choose_current_browsed_directory (the folder browser),
    //           and reopen_recent_project (the one-key reopen).
    std::collections::HashMap::from([("main.rs", 1), ("shell.rs", 3)])
}

fn crate_src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("crate src dir must exist") {
        let path = entry.expect("readable dir entry").path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn add_project_from_path_is_called_exactly_once_from_main_rs_and_nowhere_else() {
    let mut files = Vec::new();
    collect_rs_files(&crate_src_dir(), &mut files);
    let allowed = files_with_one_allowed_call_to_add_project_from_path();

    for path in files {
        let relative = path
            .strip_prefix(crate_src_dir())
            .expect("file must be under src/")
            .to_str()
            .expect("path must be valid UTF-8")
            .to_string();

        if relative.contains("/tests/") || relative.ends_with("tests.rs") {
            continue;
        }

        let source = std::fs::read_to_string(&path).expect("scannable file must be readable");
        let call_count = source.matches(".add_project_from_path(").count();
        let expected_call_count = allowed.get(relative.as_str()).copied().unwrap_or(0);

        assert_eq!(
            call_count, expected_call_count,
            "{relative} calls add_project_from_path {call_count} time(s), expected \
             {expected_call_count} -- every call site must wire its own audit record \
             deliberately, either by reusing open_cli_project_path_and_record or by calling \
             record_project_added_if_possible itself, not add a project with no record"
        );
    }
}

/// RFC-030 PR-030-B, review 410 ruling 4 (extended at review 411 R-a): the
/// counts a production call to `trigger_git_summary_refresh` is allowed
/// at -- **not** the same map as
/// [`files_with_one_allowed_call_to_add_project_from_path`]: `shell.rs`
/// has more calls than it does, for every site where a managed process
/// belonging to a project ends, which has nothing to do with opening one.
fn files_with_one_allowed_call_to_trigger_git_summary_refresh()
-> std::collections::HashMap<&'static str, usize> {
    // main.rs: open_cli_project_path_and_record (project-open).
    // shell.rs, six source occurrences:
    //   1-3. the three project-open sites (attempt_open_project_from_path_field,
    //        choose_current_browsed_directory, reopen_recent_project).
    //   4. apply_agent_terminal_outcome_and_record's own one call (an
    //      audited agent run's terminal ends) -- counted once here no
    //      matter how many places call that function, since this scan
    //      counts source occurrences of the trigger, not runtime
    //      invocations.
    //   5. record_terminal_exit's own plain-terminal `else` branch
    //      (review 411 R-a: a plain terminal is a managed process too).
    //   6. the project-close termination loop's own plain-terminal
    //      `else if` branch (R-a again, the same shape).
    std::collections::HashMap::from([("main.rs", 1), ("shell.rs", 6)])
}

/// RFC-030 PR-030-B, review 410 ruling 4: the sibling of
/// [`add_project_from_path_is_called_exactly_once_from_main_rs_and_nowhere_else`],
/// for the same reason and against the same three project-open call sites
/// (plus the one process-termination site, per the allowlist above) -- "a
/// shared helper called from each site" only holds if a *new*
/// project-open site cannot add a project without also wiring the Git
/// trigger and have this pass anyway.
#[test]
fn trigger_git_summary_refresh_is_called_from_every_expected_site() {
    let mut files = Vec::new();
    collect_rs_files(&crate_src_dir(), &mut files);
    let allowed = files_with_one_allowed_call_to_trigger_git_summary_refresh();

    for path in files {
        let relative = path
            .strip_prefix(crate_src_dir())
            .expect("file must be under src/")
            .to_str()
            .expect("path must be valid UTF-8")
            .to_string();

        if relative.contains("/tests/") || relative.ends_with("tests.rs") {
            continue;
        }

        let source = std::fs::read_to_string(&path).expect("scannable file must be readable");
        // A free function, not a method -- no leading `.`, and the
        // definition itself (`(pub(crate) )?fn trigger_git_summary_refresh(`,
        // once, in `shell.rs`) must not count as a call.
        let call_count = source
            .matches("trigger_git_summary_refresh(")
            .count()
            .saturating_sub(source.matches("fn trigger_git_summary_refresh(").count());
        let expected_call_count = allowed.get(relative.as_str()).copied().unwrap_or(0);

        assert_eq!(
            call_count, expected_call_count,
            "{relative} calls trigger_git_summary_refresh {call_count} time(s), expected \
             {expected_call_count} -- every add_project_from_path call site must also trigger \
             a Git evaluation for the newly-opened project, not leave it reading its default \
             (RFC-030 PR-030-B, review 410)"
        );
    }
}

/// `--licenses` exists so the MIT clause `rusqlite`/`libsqlite3-sys` require
/// travelling with every copy of the software reaches a reader of any
/// distribution channel, including the bare GitHub Release binary. This
/// does not re-prove `--licenses` itself prints `NOTICE_TEXT` (that is one
/// line in `handle_informational_flags`, read directly rather than through
/// a subprocess, matching how `--help`/`--version` are proven via their own
/// content-producing functions rather than a spawned binary) -- it proves
/// the embedded text still carries the one sentence that makes it a licence
/// rather than only a copyright line, so a future edit to `NOTICE` that
/// drops it is caught here rather than discovered by someone who needed it.
#[test]
fn the_embedded_notice_still_carries_the_mit_inclusion_clause() {
    assert!(
        super::NOTICE_TEXT
            .contains("The above copyright notice and this permission notice shall be included in"),
        "NOTICE no longer carries the MIT inclusion clause -- `--licenses` would ship a \
         copyright line without the permission notice it is required to accompany"
    );
}

/// RFC-080 D6, review 736: the application calls `install_exit_containment()` first thing in
/// `main`, after `measurement::mark_process_start()`, which must stay first. A source scan, like
/// the other seam scans in `shell/tests.rs`, and as limited: it cannot show the call *runs* (the
/// real `main` starts the GUI, and installing the routes is process-wide, so no test may call it).
/// What it does is keep the one line most likely to be lost in a later refactor from being lost
/// silently, or moved before `mark_process_start()`.
#[test]
fn main_installs_the_exit_routes_right_after_the_process_start_mark() {
    let source = include_str!("main.rs");
    let start = source
        .find("fn main() -> iced::Result {")
        .expect("main exists");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map_or(source.len(), |end| start + end)];
    let mark = body
        .find("measurement::mark_process_start();")
        .expect("main marks the process start");
    let install = body
        .find("install_exit_containment();")
        .expect("main must call install_exit_containment()");
    let flags = body
        .find("handle_informational_flags();")
        .expect("main handles the informational flags");
    assert!(
        mark < install && install < flags,
        "install_exit_containment() belongs right after mark_process_start() (which must stay \
         first) and before anything that can exit the process"
    );
}

/// The other half of the same wiring: what `main`'s `install_exit_containment` installs. The
/// termination signals and `atexit` come from `tekstide-core`; on macOS `Cmd+Q` needs the observer
/// of Apple's `willTerminateNotification` (review 735), and nothing else registers it. The scan is
/// for the line, under its `cfg`, in that function's body.
#[test]
fn the_installer_registers_the_core_routes_and_on_macos_the_will_terminate_observer() {
    let source = include_str!("main.rs");
    let start = source
        .find("\nfn install_exit_containment() {")
        .expect("main.rs has the installer");
    let body = &source[start
        ..source[start..]
            .find("\n}\n")
            .map_or(source.len(), |end| start + end)];
    assert!(
        body.contains("tekstide_core::runtime::terminal::install_exit_containment()"),
        "the installer must call tekstide-core's install_exit_containment()"
    );
    assert!(
        body.contains(
            "#[cfg(target_os = \"macos\")]\n    exit_observer::observe_will_terminate();"
        ),
        "on macOS the installer must register the willTerminateNotification observer, under its cfg"
    );
}
