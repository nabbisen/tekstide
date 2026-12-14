//! RFC-080 D6 and D7 item 4: the exit routes.
//!
//! Two kinds of test, for a reason of their own:
//!
//! - The sweep over a list of sessions and the registry are tested **in process**. They sweep only
//!   the ids a test hands them (`exit::sweep_sessions`), never the process-wide registry: the
//!   registry also holds the sessions of every other test running in parallel, and sweeping
//!   those would kill their jobs.
//! - `install_exit_containment` changes the whole process (an `atexit` hook, three signal
//!   handlers), so it is tested only in a **subprocess**: the test binary runs itself, with an
//!   environment variable naming the route, and
//!   [`exit_route_child_entry_point`] is the part that runs there. In an ordinary run of the suite
//!   that variable is unset, and the entry point returns at once.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex};

use super::*;

const ROUTE_VARIABLE: &str = "TEKSTIDE_RFC080_EXIT_ROUTE";
const ROOT_VARIABLE: &str = "TEKSTIDE_RFC080_EXIT_ROOT";
/// The entry point's own path, for `--exact`.
const ENTRY_POINT: &str = "runtime::terminal::tests::exit_routes::exit_route_child_entry_point";

fn pid_is_alive(pid: libc::pid_t) -> bool {
    pid > 1 && crate::runtime::terminal::process_is_alive(pid as u32)
}

/// Polls until `pid` is gone, for up to `within`. A killed process is reaped by whoever adopted it,
/// which may take a moment after the signal.
fn is_dead_within(pid: libc::pid_t, within: Duration) -> bool {
    let started = Instant::now();
    loop {
        if !pid_is_alive(pid) {
            return true;
        }
        if started.elapsed() >= within {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Kills a job the test started and the code under test failed to, so that a red run leaves
/// nothing behind. It does nothing for a job that is already gone.
struct KillIfAlive(libc::pid_t);

impl Drop for KillIfAlive {
    fn drop(&mut self) {
        if pid_is_alive(self.0) {
            // SAFETY: a positive pid that a child of this test reported as its own job, seen alive
            // just now.
            unsafe { libc::kill(self.0, libc::SIGKILL) };
        }
    }
}

// ---------------------------------------------------------------------------------------------
// In process: the registry, and the sweep over a list.
// ---------------------------------------------------------------------------------------------

/// D6: "`RunningTerminal` registers its session id when it launches, and deregisters at the end of
/// its own `Drop`."
#[test]
fn a_terminal_registers_at_launch_and_deregisters_when_dropped() {
    let (_root, runtime, _handle, session_id, job) = shell_with_a_hup_immune_job("exit-registry");
    let _cleanup = KillIfAlive(job);
    let registered_while_live = exit::registered_sessions_for_test().contains(&session_id);

    drop(runtime);

    let registered_after_drop = exit::registered_sessions_for_test().contains(&session_id);
    assert!(registered_while_live, "a live terminal must be registered");
    assert!(
        !registered_after_drop,
        "a dropped terminal must no longer be registered"
    );
}

/// The sweep ends a job that ignores `HUP`, in every session it is given, and says nothing
/// unconfirmed. This is what `Cmd+Q`'s observer and the other routes run.
#[test]
fn the_exit_sweep_kills_a_job_that_ignores_hup_in_every_session_it_is_given() {
    let (_root_a, runtime_a, _handle_a, session_a, job_a) =
        shell_with_a_hup_immune_job("exit-sweep-a");
    let (_root_b, runtime_b, _handle_b, session_b, job_b) =
        shell_with_a_hup_immune_job("exit-sweep-b");
    let _cleanup = (KillIfAlive(job_a), KillIfAlive(job_b));

    let report = exit::sweep_sessions(
        vec![session_a, session_b],
        Instant::now() + Duration::from_secs(3),
    );

    let dead = (
        is_dead_within(job_a, Duration::from_secs(2)),
        is_dead_within(job_b, Duration::from_secs(2)),
    );
    // Dropped only now, so that nothing but the exit sweep can have killed the jobs.
    drop((runtime_a, runtime_b));
    assert_eq!(
        dead,
        (true, true),
        "both jobs must be dead after the exit sweep"
    );
    assert_eq!(report.sessions, 2);
    assert_eq!(report.unconfirmed, 0, "{report:?}");
}

/// The shared deadline does not starve a later session: one that has already passed still gives
/// every session its one pass, so none is left with a live job because another used the time.
#[test]
fn the_exit_sweep_gives_every_session_one_pass_even_when_the_deadline_has_passed() {
    let (_root_a, runtime_a, _handle_a, session_a, job_a) =
        shell_with_a_hup_immune_job("exit-pass-a");
    let (_root_b, runtime_b, _handle_b, session_b, job_b) =
        shell_with_a_hup_immune_job("exit-pass-b");
    let _cleanup = (KillIfAlive(job_a), KillIfAlive(job_b));

    let report = exit::sweep_sessions(vec![session_a, session_b], Instant::now());

    let dead = (
        is_dead_within(job_a, Duration::from_secs(2)),
        is_dead_within(job_b, Duration::from_secs(2)),
    );
    drop((runtime_a, runtime_b));
    assert_eq!(dead, (true, true), "each session must get its one pass");
    // The deadline had passed, so the sweep stopped after that pass and did not take the two
    // readings that would confirm: it must say so.
    assert_eq!(report.unconfirmed, 2, "{report:?}");
}

/// RFC-081 D4 and D8: ten terminals whose jobs ignore `HUP` are swept **together**, in one pass
/// with one shared grace and one shared deadline, and every one of them ends. The window close
/// calls it once for all panes (`sweep_all_live_sessions_for_exit_detailed`); the bound is the
/// sweep's own, 200 ms of grace and 3 s, about 3.2 s at the most however many panes resist.
/// **That figure is not asserted as a time**: a wall-clock bound fails on a loaded runner (at the
/// earlier 1 s deadline the macOS one confirmed nine of ten sessions inside 1.2 s), and this
/// repository keeps wall-clock ceilings out of the gate. How long the real sweep takes is measured
/// outside it, in `exit_deadline`. What is asserted is what the bound rests on: the sweep returns by its own deadline, ends
/// every job, and confirms every session. Ablation: skip the sweep step that ends the jobs, and
/// the jobs survive.
#[test]
fn ten_sessions_with_jobs_that_ignore_hup_are_swept_together_and_every_one_ends() {
    let shells: Vec<_> = (0..10)
        .map(|index| shell_with_a_hup_immune_job(&format!("exit-ten-{index}")))
        .collect();
    let ids: Vec<libc::pid_t> = shells.iter().map(|shell| shell.3).collect();
    let _cleanup: Vec<KillIfAlive> = shells.iter().map(|shell| KillIfAlive(shell.4)).collect();
    let jobs: Vec<libc::pid_t> = shells.iter().map(|shell| shell.4).collect();

    let deadline_after = Duration::from_secs(8);
    let started = Instant::now();
    let detail = exit::sweep_sessions_detailed(ids, Instant::now() + deadline_after);
    let took = started.elapsed();

    let all_dead = jobs
        .iter()
        .all(|job| is_dead_within(*job, Duration::from_secs(5)));
    drop(shells);
    assert!(all_dead, "every job must be dead after the sweep");
    assert_eq!(detail.report.sessions, 10);
    assert_eq!(detail.report.unconfirmed, 0, "{detail:?}");
    assert!(
        took < deadline_after,
        "the sweep must return by its own deadline: took {took:?}"
    );
}

/// RFC-081 D5: the detailed sweep says **which** sessions it did not confirm, not only how many,
/// so the window close can name their projects. A deadline that has passed stops each session
/// after its one pass, so both are unconfirmed here, and both are named.
#[test]
fn the_detailed_exit_sweep_names_the_sessions_it_could_not_confirm() {
    let (_root_a, runtime_a, _handle_a, session_a, job_a) =
        shell_with_a_hup_immune_job("exit-detail-a");
    let (_root_b, runtime_b, _handle_b, session_b, job_b) =
        shell_with_a_hup_immune_job("exit-detail-b");
    let _cleanup = (KillIfAlive(job_a), KillIfAlive(job_b));

    let detail = exit::sweep_sessions_detailed(vec![session_a, session_b], Instant::now());

    drop((runtime_a, runtime_b));
    assert_eq!(detail.report.unconfirmed, 2, "{detail:?}");
    let mut named = detail.unconfirmed_sessions.clone();
    named.sort_unstable();
    let mut expected = vec![session_a, session_b];
    expected.sort_unstable();
    assert_eq!(named, expected, "{detail:?}");
}

/// The other half: sessions that were confirmed are not named, so a clean sweep names none.
#[test]
fn the_detailed_exit_sweep_names_nobody_when_every_session_is_confirmed() {
    let (_root, runtime, _handle, session_id, job) = shell_with_a_hup_immune_job("exit-detail-ok");
    let _cleanup = KillIfAlive(job);

    let detail =
        exit::sweep_sessions_detailed(vec![session_id], Instant::now() + Duration::from_secs(3));

    drop(runtime);
    assert_eq!(detail.report.unconfirmed, 0, "{detail:?}");
    assert!(detail.unconfirmed_sessions.is_empty(), "{detail:?}");
}

/// The id a terminal is reported by is the id it registered with the exit sweep, which is how a
/// shell maps an unconfirmed session back to its terminal.
#[test]
fn a_terminals_live_session_id_is_the_one_the_sweep_reports_it_by() {
    let (_root, runtime, handle, session_id, job) = shell_with_a_hup_immune_job("exit-session-id");
    let _cleanup = KillIfAlive(job);

    assert_eq!(
        runtime.live_session_id(&handle.terminal_id),
        Some(session_id)
    );
    assert_eq!(runtime.live_session_id(&TerminalId::new_uuid()), None);
}

/// D6 step 1: the leader is asked with `SIGHUP` first. A shell that exits on it is not killed.
#[test]
fn the_exit_sweep_asks_with_sighup_before_it_kills() {
    // A suite run under `nohup` has `SIGHUP` ignored, and the shell it starts inherits that, so a
    // shell that "ends on SIGHUP" cannot be observed: nothing is wrong, and nothing can be shown.
    if disposition(libc::SIGHUP) == "ignored" {
        eprintln!("skipped: this process inherited SIGHUP as ignored, and so does its shell");
        return;
    }
    let root = CleanupOnDrop(test_root("exit-sighup-first"));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let session_id = runtime
        .sessions
        .get(&terminal.id)
        .expect("just-launched session must be present")
        .process_group_id;

    let report = exit::sweep_sessions(vec![session_id], Instant::now() + Duration::from_secs(3));

    let started = Instant::now();
    let status = loop {
        let session = runtime
            .sessions
            .get_mut(&terminal.id)
            .expect("the session is still present");
        if let Some(status) = session.child.try_wait().expect("try_wait") {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(2) {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let status = status.expect("the shell must have ended");
    assert_eq!(report.unconfirmed, 0, "{report:?}");
    assert_ne!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGKILL),
        "a shell that ends on SIGHUP must not have needed SIGKILL: {status:?}"
    );
}

/// D6: the exit sweep never blocks without bound. With the registry's lock held by someone else,
/// it gives up after about 100 ms, says so, and sweeps nothing.
#[test]
fn the_exit_sweep_gives_up_on_the_registry_lock_after_about_100_ms() {
    let held = exit::registry_lock_for_test();

    let started = Instant::now();
    let report = sweep_all_live_sessions(Instant::now() + Duration::from_secs(30));
    let elapsed = started.elapsed();

    drop(held);
    assert!(report.registry_unavailable, "{report:?}");
    assert_eq!(report.sessions, 0);
    assert!(
        elapsed >= Duration::from_millis(100),
        "it must try for the whole bound before giving up: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(2),
        "it must not wait for the lock, or for the deadline: {elapsed:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// In a subprocess: `install_exit_containment` itself.
// ---------------------------------------------------------------------------------------------

/// What the subprocess does. Not a test of anything in an ordinary run.
#[test]
fn exit_route_child_entry_point() {
    let Ok(route) = std::env::var(ROUTE_VARIABLE) else {
        return;
    };
    let root = PathBuf::from(std::env::var(ROOT_VARIABLE).expect("the parent names the root"));

    // The call under test. The ablation of (a) and (b) removes exactly this line.
    install_exit_containment().expect("exit containment should install");

    if route == "dispositions" {
        for (name, signal) in [
            ("SIGHUP", libc::SIGHUP),
            ("SIGINT", libc::SIGINT),
            ("SIGTERM", libc::SIGTERM),
        ] {
            println!("{name}={}", disposition(signal));
        }
        return;
    }

    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    let job = spawn_hup_immune_job(&mut runtime, &handle, &root, "job");
    println!("JOB {job}");

    match route.as_str() {
        // Neither the runtime nor its panes are dropped: `exit` runs `atexit` hooks only.
        "exit" => std::process::exit(0),
        "sigterm" => {
            println!("READY");
            loop {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        // Says when the first signal has been handled: the handler puts the handled signals back to
        // their default action, so that a second signal ends the process at once. `SIGINT` is
        // reported too, because it is not the signal that was sent.
        "second-signal" => {
            println!("READY");
            let mut reported = false;
            loop {
                if !reported && disposition(libc::SIGTERM) == "default" {
                    println!("RESET INT={}", disposition(libc::SIGINT));
                    reported = true;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        other => panic!("unknown route {other}"),
    }
}

fn disposition(signal: libc::c_int) -> &'static str {
    // SAFETY: a zeroed `sigaction` is a valid out-parameter, and a null new action only queries.
    let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { libc::sigaction(signal, std::ptr::null(), &mut current) },
        0
    );
    match current.sa_sigaction {
        libc::SIG_IGN => "ignored",
        libc::SIG_DFL => "default",
        _ => "handler",
    }
}

/// The subprocess, with what it prints and what it says on `stderr`.
struct ExitChild {
    child: Child,
    lines: Receiver<String>,
    stderr: Arc<Mutex<String>>,
}

impl ExitChild {
    fn spawn(route: &str, root: &Path, sighup_ignored: bool) -> Self {
        let mut command = Command::new(std::env::current_exe().expect("the test binary's path"));
        command
            .args(["--exact", ENTRY_POINT, "--nocapture", "--test-threads=1"])
            .env(ROUTE_VARIABLE, route)
            .env(ROOT_VARIABLE, root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // The dispositions the subprocess starts with are set here, not inherited: a suite run from
        // a background job of a shell inherits `SIGINT` as ignored, and a signal that starts out
        // ignored is, correctly, left alone by the code under test.
        let hup = if sighup_ignored {
            libc::SIG_IGN
        } else {
            libc::SIG_DFL
        };
        // SAFETY: the closure only calls `signal`, which is async-signal-safe.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut command, move || {
                for (signal, handler) in [
                    (libc::SIGHUP, hup),
                    (libc::SIGINT, libc::SIG_DFL),
                    (libc::SIGTERM, libc::SIG_DFL),
                ] {
                    if libc::signal(signal, handler) == libc::SIG_ERR {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        let mut child = command.spawn().expect("the subprocess should start");
        let (sender, lines) = channel();
        let stdout = child.stdout.take().expect("piped stdout");
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    return;
                }
            }
        });
        let stderr_text = Arc::new(Mutex::new(String::new()));
        let stderr = child.stderr.take().expect("piped stderr");
        std::thread::spawn({
            let stderr_text = Arc::clone(&stderr_text);
            move || {
                for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                    let mut text = stderr_text.lock().unwrap_or_else(|e| e.into_inner());
                    text.push_str(&line);
                    text.push('\n');
                }
            }
        });
        Self {
            child,
            lines,
            stderr: stderr_text,
        }
    }

    fn stderr_so_far(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// The text after `prefix` on the first line that contains it.
    fn line_with_prefix(&self, prefix: &str, within: Duration) -> String {
        let started = Instant::now();
        loop {
            let left = within.saturating_sub(started.elapsed());
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    // Not `strip_prefix`: libtest's own `test <name> ... ` header shares the first
                    // line of a `--nocapture` run with whatever the test prints first.
                    if let Some(at) = line.find(prefix) {
                        return line[at + prefix.len()..].to_owned();
                    }
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => panic!(
                    "no line starting {prefix:?} within {within:?}; stderr: {}",
                    self.stderr_so_far()
                ),
            }
        }
    }

    fn job(&self) -> libc::pid_t {
        self.line_with_prefix("JOB ", Duration::from_secs(20))
            .trim()
            .parse()
            .expect("the job's pid")
    }

    fn wait(&mut self, within: Duration) -> ExitStatus {
        let started = Instant::now();
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                return status;
            }
            if started.elapsed() >= within {
                let _ = self.child.kill();
                let _ = self.child.wait();
                panic!(
                    "the subprocess did not end within {within:?}; stderr: {}",
                    self.stderr_so_far()
                );
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for ExitChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// D7 item 4 (a): `std::process::exit` runs the `atexit` hook, and the job that ignores `HUP` is
/// dead when the process has gone.
#[test]
fn process_exit_runs_the_exit_sweep() {
    let root = CleanupOnDrop(test_root("exit-route-exit"));
    let mut child = ExitChild::spawn("exit", &root, false);
    let job = child.job();
    let _cleanup = KillIfAlive(job);

    let status = child.wait(Duration::from_secs(20));

    assert!(
        status.success(),
        "{status:?}; stderr: {}",
        child.stderr_so_far()
    );
    assert!(
        is_dead_within(job, Duration::from_secs(2)),
        "job {job} must be dead once the process has exited; stderr: {}",
        child.stderr_so_far()
    );
}

/// D7 item 4 (b): `SIGTERM` runs the sweep, and the process then ends the way the signal says.
#[test]
fn sigterm_runs_the_exit_sweep_and_then_ends_the_process_by_sigterm() {
    let root = CleanupOnDrop(test_root("exit-route-sigterm"));
    let mut child = ExitChild::spawn("sigterm", &root, false);
    let job = child.job();
    let _cleanup = KillIfAlive(job);
    child.line_with_prefix("READY", Duration::from_secs(20));

    // SAFETY: the pid of this test's own subprocess, which is alive: nothing has waited for it.
    assert_eq!(
        unsafe { libc::kill(child.child.id() as libc::pid_t, libc::SIGTERM) },
        0
    );
    let status = child.wait(Duration::from_secs(20));

    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGTERM),
        "the process must still end by SIGTERM: {status:?}; stderr: {}",
        child.stderr_so_far()
    );
    assert!(
        is_dead_within(job, Duration::from_secs(2)),
        "job {job} must be dead once the process has ended; stderr: {}",
        child.stderr_so_far()
    );
}

/// D6: "A second signal during the sweep ends it at once." After the first signal the handler has
/// put the handled signals back to their default action, so a second one, of any kind, takes it.
/// The cost, which the docs name: a job that ignores `HUP` may then be left running.
#[test]
fn a_second_signal_during_the_sweep_ends_the_process_at_once() {
    let root = CleanupOnDrop(test_root("exit-route-second-signal"));
    let mut child = ExitChild::spawn("second-signal", &root, false);
    let job = child.job();
    let _cleanup = KillIfAlive(job);
    child.line_with_prefix("READY", Duration::from_secs(20));
    let pid = child.child.id() as libc::pid_t;

    // SAFETY: the pid of this test's own subprocess, which is alive: nothing has waited for it.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGTERM) }, 0);
    let other = child.line_with_prefix("RESET INT=", Duration::from_secs(10));
    // The signal the second time is a different one, so that only the handler's own reset of the
    // others can have put it back.
    // SAFETY: as above.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGINT) }, 0);
    let status = child.wait(Duration::from_secs(20));

    assert_eq!(other.trim(), "default", "SIGINT after the first signal");
    assert_eq!(
        std::os::unix::process::ExitStatusExt::signal(&status),
        Some(libc::SIGINT),
        "the second signal must end the process itself, not wait for the sweep: {status:?}; \
         stderr: {}",
        child.stderr_so_far()
    );
}

/// D7 item 4 (c): a signal that was ignored on entry stays ignored, and the others get a handler.
/// Without the second run the first could not tell "left alone" from "never installed anything".
#[test]
fn an_inherited_sighup_ignore_is_left_alone() {
    let root = CleanupOnDrop(test_root("exit-route-dispositions"));
    let dispositions = |sighup_ignored: bool| {
        let mut child = ExitChild::spawn("dispositions", &root, sighup_ignored);
        let hup = child.line_with_prefix("SIGHUP=", Duration::from_secs(20));
        let int = child.line_with_prefix("SIGINT=", Duration::from_secs(20));
        let term = child.line_with_prefix("SIGTERM=", Duration::from_secs(20));
        let status = child.wait(Duration::from_secs(20));
        assert!(
            status.success(),
            "{status:?}; stderr: {}",
            child.stderr_so_far()
        );
        (hup, int, term)
    };

    let ignored = dispositions(true);
    let normal = dispositions(false);

    let as_strings =
        |(hup, int, term): (&str, &str, &str)| (hup.to_owned(), int.to_owned(), term.to_owned());
    assert_eq!(
        ignored,
        as_strings(("ignored", "handler", "handler")),
        "SIGHUP stays ignored; the other two get the handler"
    );
    assert_eq!(
        normal,
        as_strings(("handler", "handler", "handler")),
        "without the inherited ignore all three get the handler"
    );
}
