// RFC-015 PR-015-B: `crates/tekstide` becomes a real `iced` application.
// The RFC-016 PR-016-B text harness this module used to be (printing
// `shell.render_text()` and exiting) is gone -- `i18n::Catalog` now has
// its real caller, and `shell`/`theme` hold the layer composition,
// chrome, and theme/i18n seams `implementation-handoff.md` describes.
// `pub`, not `#[allow(dead_code)]` (response 122 Required 3 precedent):
// letting the dead-code lint keep working is more useful than a blanket
// suppression, including for whatever in these modules is genuinely
// unused later.
#[cfg(target_os = "macos")]
mod exit_observer;
pub mod i18n;
pub mod input;
pub mod keyboard_help;
pub mod measurement;
// RFC-081 D7: the quit request a macOS menu item can make. Portable, so it is tested everywhere.
#[cfg(target_os = "macos")]
mod quit_menu;
mod quit_request;
mod shell;
mod surface;
mod theme;

#[cfg(test)]
mod alloc_probe;

use tekstide_core::project::recent::{AppStatePathProvider, RecentProjectStore};
use tekstide_core::shell::ApplicationShell;

fn main() -> iced::Result {
    // Must be the very first statement -- see `measurement`'s module doc
    // on why this is the only honest definition of "process start."
    measurement::mark_process_start();
    install_exit_containment();
    handle_informational_flags();
    iced::application(boot, shell::update, timed_view)
        .title(shell::State::window_title)
        // RFC-081 D1: a close request no longer ends the app by itself. `shell::subscription`
        // listens for it (`window::close_requests()`) and decides whether to ask first.
        .exit_on_close_request(false)
        .subscription(shell::subscription)
        // RFC-076 D1: `application.rs`'s own `scale_factor(impl Fn(&P::State)
        // -> f32)`, the pinned `iced 0.14.0` builder method this whole
        // feature is built on. Never resizes the window itself (nothing
        // in this crate calls a window-resize action for it) -- `iced`
        // scales the logical layout space inside the fixed physical
        // window, which is D1's own required property, by construction.
        .scale_factor(shell::State::interface_scale)
        // RFC-083 T0 slice B: the application's own `iced` theme, built from Tekstide's roles. Without
        // it `iced` chose one from the system's light or dark setting (or `ICED_THEME`), and every
        // widget left on its default drew from that.
        .theme(shell::State::iced_theme)
        .run()
}

/// RFC-080 D6: the routes by which the end of the process sweeps the terminal sessions that
/// are still live -- `atexit`, the termination signals, and on macOS `Cmd+Q`. Opt-in by design:
/// `tekstide-core` is a published library and installs nothing by itself. It comes right after
/// `measurement::mark_process_start()`, which must stay first. A failure is said on `stderr` and
/// never stops the app: the window close still sweeps each pane.
fn install_exit_containment() {
    use std::io::Write;
    if let Err(error) = tekstide_core::runtime::terminal::install_exit_containment() {
        let _ = writeln!(
            std::io::stderr(),
            "tekstide: the exit sweep for terminal sessions could not be fully installed: {error}"
        );
    }
    #[cfg(target_os = "macos")]
    exit_observer::observe_will_terminate();
}

/// Wraps `shell::view` with view-build-cost timing (RFC-015 PR-015-F,
/// discharging R1's typing-latency half without `iced::window::frames()`
/// -- see `measurement`'s module doc; extended to `ModeSwitch` in
/// PR-015-E for C4, the same decomposition). `shell::view` itself takes
/// no timing dependency; this wrapper is the one and only place the
/// timing happens, kept out of `shell.rs` entirely so the reviewed
/// layer-composition/routing code is untouched by either slice.
fn timed_view(state: &shell::State) -> theme::Element<'_, shell::Message> {
    if state.is_measuring_view_cost() {
        let start = std::time::Instant::now();
        let element = shell::view(state);
        measurement::record_view_cost(start.elapsed());
        element
    } else {
        shell::view(state)
    }
}

/// Byte-identical to the workspace root's own `NOTICE` -- both are
/// published verbatim (crates.io renders the workspace copy; this one
/// ships inside the binary itself).
/// `the_crate_local_notice_and_license_do_not_drift_from_the_workspace_root`
/// in `tests/rfc_docs_invariants.rs` keeps the two from silently
/// disagreeing.
const NOTICE_TEXT: &str = include_str!("../NOTICE");

/// `-h`/`--help`/`-V`/`--version`/`--licenses`, handled before any window
/// opens.
///
/// Until `0.12.1` every argument was treated as a project path, so
/// `tekstide --help` printed `folder does not exist: --help` -- the
/// product's only documented entry point rejecting the universal request
/// for documentation. Nothing else about argument handling changes: an
/// unrecognised `-`-prefixed argument is still passed through as a path,
/// because a real file really can begin with a dash and silently
/// refusing one would trade this defect for a subtler one.
///
/// **`--licenses` prints [`NOTICE_TEXT`] verbatim and exits.** Found
/// missing at the `0.37.0` release step: this release first distributes
/// *binaries* (the one-liner and the GitHub Release asset; an AUR package was
/// planned then and never published, and was dropped on 2026-11-22),
/// and a bare binary has nowhere a reader would see the MIT notice
/// `rusqlite`/`libsqlite3-sys` require travelling with every copy of the
/// software -- `cargo install` already carries it (in the `.crate`),
/// but the one-liner and the bare release asset did not. Embedding it in
/// the binary itself, rather than teaching every distribution channel to
/// remember a second file, means it travels through all of them,
/// including ones this project has not built yet (RFC-028, RFC-071).
///
/// **Deliberately plain `println!`, not `i18n::Catalog`/`text(...)`.**
/// A licence notice must be reproduced verbatim -- translating it would
/// be the one case where RFC-016's own policy (every user-facing string
/// goes through the catalog so it *can* vary by locale) would make the
/// text wrong rather than merely untranslated. This is not a new
/// exemption: `--version`'s own string two lines below, and all of
/// `keyboard_help::usage_text`'s output, already bypass the catalog for
/// the same reason -- CLI/stdout text has never gone through it here, as
/// distinct from anything the GUI renders via `text(...)`, which is what
/// `i18n::enforcement`'s scan actually covers.
fn handle_informational_flags() {
    let flags: Vec<String> = std::env::args().skip(1).collect();
    let wants_help = flags.iter().any(|arg| arg == "-h" || arg == "--help");
    let wants_version = flags.iter().any(|arg| arg == "-V" || arg == "--version");
    let wants_licenses = flags.iter().any(|arg| arg == "--licenses");
    if !wants_help && !wants_version && !wants_licenses {
        return;
    }

    if wants_version {
        println!("tekstide {}", env!("CARGO_PKG_VERSION"));
    }
    if wants_licenses {
        print!("{NOTICE_TEXT}");
    }
    if wants_help {
        let catalog = i18n::Catalog::resolve(i18n::LocalePreference::default());
        let executable = std::env::args()
            .next()
            .unwrap_or_else(|| "tekstide".to_owned());
        print!("{}", keyboard_help::usage_text(&catalog, &executable));
    }
    std::process::exit(0);
}

/// `iced::application`'s boot function: called once, with no arguments,
/// so all of this crate's process bootstrapping (recent-project restore,
/// CLI project-path arguments, catalog resolution) has to happen inside
/// it rather than in `main` beforehand -- `iced`'s `BootFn` requires
/// `Fn() -> State`, not `FnOnce`, which rules out constructing state in
/// `main` and moving it in.
fn boot() -> (shell::State, iced::Task<shell::Message>) {
    let mut app_shell = ApplicationShell::new();
    // RFC-047 PR-047-A: threaded through `open_cli_project_path_and_record`
    // and into `State::new` below, rather than started fresh at each --
    // `State` does not exist yet at this point in boot, but a failure
    // recorded here is still real and must not be discarded the moment
    // `State` starts existing to hold it.
    let mut audit_health = tekstide_core::audit::AuditHealth::default();

    // RFC-045 PR-045-B, D1: **before** the CLI project paths below, so
    // D6's configured `agent_run_limit` applies to them -- a project
    // opened from the command line is as much "opened after load" as one
    // opened from the board, and loading afterwards would leave exactly
    // the projects a user named explicitly as the ones the limit missed.
    // Never exits: an unresolvable path, an unreadable file and an
    // invalid file all boot with compiled defaults, and the project
    // board says so (`project_board_configuration_lines`).
    let configuration = shell::load_configuration_at_boot(
        tekstide_core::config::ConfigPathProvider::default_for_host(),
    );

    // RFC-027 PR-027-A, D1/D12: a crash is detected, not guessed. Resolved
    // independently of `store` below rather than sharing one
    // `AppStatePathProvider` -- the established shape this crate already uses
    // (`resolve_audit_state_dir` does the same for the audit store): the
    // resolution is a cheap, stateless env-var read, and `RecentProjectStore::new`
    // below takes its own provider by value. `None` only when the environment
    // itself cannot be resolved, the same condition `store` already degrades on;
    // crash detection is not allowed to fail the boot a missing `HOME` should not
    // be able to crash.
    let instance_marker = match AppStatePathProvider::default_for_host() {
        Ok(path_provider) => {
            match tekstide_core::recovery::start_instance(path_provider.state_dir()) {
                Ok(startup) => {
                    for crash in &startup.detected_crashes {
                        // PR-027-A: detection reported internally only -- there is
                        // no recovery record yet (PR-027-B) for anything to offer.
                        eprintln!(
                            "tekstide: the previous session (pid {}) did not exit cleanly",
                            crash.pid
                        );
                    }
                    Some(startup.marker)
                }
                Err(error) => {
                    eprintln!("tekstide: crash detection unavailable: {error}");
                    None
                }
            }
        }
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };

    let mut store = match AppStatePathProvider::default_for_host() {
        Ok(path_provider) => Some(RecentProjectStore::new(path_provider)),
        Err(error) => {
            eprintln!("{error}");
            None
        }
    };

    // RFC-051 D6′: **the store does the whole sequence** — quarantine, recover,
    // then allow saving — and this function renders what it says. There is no
    // "load, notice it failed, look for a backup, write one" here to get wrong,
    // because §6's ordering is the defect and a call site is where it would
    // regress.
    let mut recent_projects_repair = None;
    if let Some(store) = store.as_mut() {
        let loaded = store.load_or_recover();
        recent_projects_repair = shell::recent_project_list_repair_from(&loaded.outcome);
        app_shell.restore_recent_projects(loaded.state);
    }

    // No window has opened yet at this point, so exiting on an invalid
    // CLI project path preserves the pre-GUI harness's exact behaviour
    // (abort rather than boot with a partially-applied argument list)
    // without needing `iced::Result`/`iced::Error` to express a custom
    // exit code.
    let mut cli_project_open_blocked = None;
    for selected_path in std::env::args_os().skip(1) {
        match open_cli_project_path_and_record(&mut app_shell, selected_path, &mut audit_health) {
            Ok(blocked) => {
                cli_project_open_blocked =
                    fold_cli_project_open_blocked(cli_project_open_blocked, blocked);
            }
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
    }

    // §1: a save the store withholds is not a failure — it is the store
    // refusing to write over a file it could not read or quarantine.
    if let Some(store) = &store
        && let Err(error) = store.save(&app_shell.recent_project_state())
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    let catalog = i18n::Catalog::resolve(i18n::LocalePreference::default());
    // RFC-076 D1/D5: a third, independent `default_for_host()` resolution
    // (`instance_marker`/`store` above each already have their own) --
    // "a cheap, stateless env-var read," the same reasoning `instance_
    // marker`'s own comment gives for not sharing a provider across
    // these three. `None` only when the environment itself cannot be
    // resolved, same as the other two; degrades to
    // `tekstide_core::interface_scale::INTERFACE_SCALE_RESET`, never a
    // boot failure -- the scale control is one keypress away either way.
    let interface_scale = match AppStatePathProvider::default_for_host() {
        Ok(path_provider) => {
            tekstide_core::interface_scale::load_interface_scale(path_provider.state_dir())
        }
        Err(_) => tekstide_core::interface_scale::INTERFACE_SCALE_RESET,
    };
    // RFC-049 D2: the open trigger for a project opened here runs inside
    // `State::new`, not from this function (response 397, U2) -- a call site
    // here would be a line someone can delete with no test noticing, which is
    // how the command-line open came to have no cleanup at all.
    let state = shell::State::new(
        app_shell,
        catalog,
        audit_health,
        configuration,
        instance_marker,
        cli_project_open_blocked,
        interface_scale,
    )
    .with_recent_project_list_repair(recent_projects_repair)
    .with_recent_project_store(store);
    // RFC-083 T4: the window starts dark, and the system's answer, asked for here, is put in force
    // when it comes.
    (state, shell::ask_system_theme())
}

/// Review 520: `boot()`'s own CLI loop is the "last refusal wins" step
/// itself -- not only the thing nothing could test before this slice,
/// but, once `open_cli_project_path_and_record` and `State::new` were
/// each independently proven, **the only remaining line nothing
/// watched**. An ablation one line further out than review 519's own
/// (deleting the fold's own call site in the loop, not the field
/// assignment inside `State::new`) passed every test green. Factored out
/// the same way review 518 factored `project_board_lines` out of
/// `content_area` so a test could assert on what the view actually
/// composes: a later `Some` always wins over an earlier one, and a
/// `None` (an argument that opened cleanly) never clears a refusal an
/// earlier argument already recorded.
fn fold_cli_project_open_blocked(
    current: Option<shell::ProjectOpenBlockedNotice>,
    latest: Option<shell::ProjectOpenBlockedNotice>,
) -> Option<shell::ProjectOpenBlockedNotice> {
    latest.or(current)
}

/// RFC-031 PR-031-B: the real, testable open-a-project-from-the-CLI
/// path -- factored out of `boot()`'s loop body (which reads real
/// `std::env::args_os()` and cannot be driven from a test) the same
/// testability-split shape `attempt_agent_run_launch_with_profile_and_state_root`
/// established in `shell.rs`: the exact logic a real CLI argument
/// reaches, callable directly with a controlled path.
///
/// `Added` means `add_project_session` genuinely created a new
/// `ProjectSession` this run -- reusing a remembered `project_id` from
/// `recent_projects` still counts (a real new session exists that did
/// not a moment ago); `FocusedExisting` means nothing new happened (the
/// canonical root already matched a session already open this run) and
/// must not produce a second record for the same open.
/// `restore_recent_projects` (called before this, in `boot()`) never
/// reaches `add_project_session` at all -- it only populates the
/// passive remembered-projects list -- so "restoring on startup" cannot
/// itself fire this producer; only this CLI-argument path can, in the
/// shipped application today.
/// Returns `Ok(Some(notice))` when this particular argument was refused
/// (RFC-058 D8) rather than opened -- `boot()`'s own loop carries that
/// out to [`shell::State::new`], the same "last one wins" single-notice
/// shape the three GUI open call sites already have, since
/// `project_open_blocked_notice` holds at most one refusal at a time.
fn open_cli_project_path_and_record(
    app_shell: &mut ApplicationShell,
    selected_path: impl AsRef<std::path::Path>,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) -> Result<
    Option<shell::ProjectOpenBlockedNotice>,
    tekstide_core::project::root::ProjectRootValidationError,
> {
    // RFC-058: reuses `shell::open_real_recovery_state_root`, not a fresh
    // `AppStatePathProvider::default_for_host()` call of its own -- corrected at
    // review 521, which found the original independent resolution (matching
    // `instance_marker`'s own shape) was the one production call site this
    // crate's `#[cfg(test)]` state-root isolation had not yet reached: every
    // test calling this function through `tests.rs` was binding a real
    // `AF_UNIX` socket and writing a real lock file under the developer's
    // actual `project-locks/`. `None` degrades to the unprotected path (D5):
    // a CLI argument must open exactly as it always did when the state root
    // itself cannot be resolved, not refuse to boot over it.
    let Some(state_root) = shell::open_real_recovery_state_root() else {
        return match app_shell.add_project_from_path(selected_path)? {
            tekstide_core::app::AddProjectOutcome::Added(project_id) => {
                finish_opening_cli_project(app_shell, project_id, audit_health);
                Ok(None)
            }
            tekstide_core::app::AddProjectOutcome::FocusedExisting(_) => Ok(None),
        };
    };

    let mut blocked_notice = None;
    match app_shell.add_project_from_path_protected(selected_path, &state_root)? {
        tekstide_core::app::ProjectOpenOutcome::Added(project_id) => {
            finish_opening_cli_project(app_shell, project_id, audit_health);
        }
        tekstide_core::app::ProjectOpenOutcome::FocusedExisting(_) => {}
        // RFC-058 D8/D5: refused, not a validation error -- this does
        // not abort the boot the way `Err` below still does. Informational
        // only, the same non-fatal `eprintln!` shape `boot()`'s own crash
        // detection already uses a few lines above this function's call
        // site, never an exit code.
        tekstide_core::app::ProjectOpenOutcome::Blocked { holder_pid, .. } => {
            // RFC-028 review 603: no knock is actually sent from this
            // path (or any real open path) today -- see
            // `project-board-open-blocked`'s own doc comment in
            // `en.ftl` for the full correction. Said nothing this
            // diagnostic could not back up, the same reason that
            // sentence lost its own second half.
            eprintln!("tekstide: this project is already open in another Tekstide window");
            // Review 517 Required 1: the same real diagnostic the three
            // GUI open call sites now give `holder_pid`, not a value kept
            // for a purpose nothing serves.
            shell::log_project_open_blocked(holder_pid);
            // Review 519: `stderr` alone used to be the whole story for a
            // CLI-launched refusal -- a window opened with an empty board
            // and no explanation, invisible to anyone not watching the
            // terminal. Carried out to `boot()` the same way
            // `instance_marker` already is, so `State::new` can set the
            // real board notice a GUI-driven refusal already gets.
            blocked_notice = Some(shell::ProjectOpenBlockedNotice { holder_pid });
        }
    }
    Ok(blocked_notice)
}

/// The `Added` arm [`open_cli_project_path_and_record`]'s two paths (state
/// root resolvable or not) share -- factored out so `trigger_git_summary_refresh`'s
/// own enumeration test (`tests::trigger_git_summary_refresh_is_called_from_every_expected_site`)
/// still sees exactly one textual call site in this file, matching the one
/// real production CLI-argument path it actually is, not two copies of the
/// same sequence that happen never to both run.
fn finish_opening_cli_project(
    app_shell: &mut ApplicationShell,
    project_id: tekstide_core::project::ProjectId,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) {
    // RFC-050 PR-050-B: a project named on the command line gets the
    // transcripts earlier runs left, like every other open path.
    shell::load_earlier_transcripts(app_shell, &project_id);
    // RFC-030 PR-030-B: the Git-evaluation trigger, same as every
    // GUI project-open path (`shell::trigger_git_summary_refresh`).
    shell::trigger_git_summary_refresh(app_shell, &project_id);
    record_project_added_if_possible(app_shell, project_id, audit_health);
}

/// RFC-031 PR-031-B: best-effort, matching every other producer call
/// site in this crate (`record_paste_blocked`'s own) -- a failed audit
/// write must never turn a real, already-successful project add into a
/// boot failure. `shell::open_real_audit_store` is the one existing
/// resolution this crate already has for the real audit store, widened
/// from module-private to `pub(crate)` so `boot()` -- the only
/// production caller of `add_project_from_path` in the shipped
/// application -- can reach it, rather than inventing a second
/// resolution here.
fn record_project_added_if_possible(
    app_shell: &ApplicationShell,
    project_id: tekstide_core::project::ProjectId,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) {
    let mut audit_store = shell::open_audit_store_recording_failure(app_shell, audit_health);
    if let Some(store) = audit_store.as_mut() {
        let _ = tekstide_core::audit::AuditCoordinator::new(store, audit_health)
            .record_project_added(project_id);
    }
}

#[cfg(test)]
mod tests;
