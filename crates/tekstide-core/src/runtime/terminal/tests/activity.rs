//! RFC-081 D1, D8 and review 738: is a terminal running something besides its idle shell?
//!
//! Two kinds of test. The **decision** is pure and has its table. The **reading** is tested
//! against real sessions, as D8 requires: an idle shell is idle; a running command, a backgrounded
//! job, a stopped job and a shell replaced by `exec` are not; an unreadable session is not. They run
//! on macOS too, where the reading is new and nothing local can show it.

use std::path::Path;

use super::*;
use crate::runtime::terminal::TerminalActivity::{IdleShell, RunningSomething};
use crate::runtime::terminal::activity::{ActivityReading, decide_terminal_activity};
use crate::runtime::terminal::launch::fail_next_enumerations;

const LEADER: libc::pid_t = 4000;
const OTHER: libc::pid_t = 4001;

fn reading<'a>(
    members: Option<&'a [libc::pid_t]>,
    launched: Option<&'a Path>,
    current: Option<&'a Path>,
) -> ActivityReading<'a> {
    ActivityReading {
        idle_shell_eligible: true,
        leader: LEADER,
        members,
        launched_executable: launched,
        leader_executable: current,
    }
}

/// The decision's table. Ablation: count the leader as a member (`!members.is_empty()` in place
/// of "anyone but the leader"), and the idle row is red.
#[test]
fn the_decision_table_over_every_reading() {
    let sh = Path::new("/bin/sh");
    let sleep = Path::new("/bin/sleep");

    // An idle shell: the leader alone, still the program it launched.
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(sh))),
        IdleShell
    );
    // Someone else in the session: a command, a backgrounded job, a stopped job.
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER, OTHER]), Some(sh), Some(sh))),
        RunningSomething
    );
    // The leader gone and somebody else left: still something.
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[OTHER]), Some(sh), Some(sh))),
        RunningSomething
    );
    // A shell replaced by `exec sleep 300`: one member, and it is the command (review 738).
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(sleep))),
        RunningSomething
    );
    // Either executable unreadable: running something. Never a guess that it is idle.
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), None, Some(sh))),
        RunningSomething
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), None)),
        RunningSomething
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), None, None)),
        RunningSomething
    );
    // The enumeration failed: not an empty session (RFC-080 D4).
    assert_eq!(
        decide_terminal_activity(&reading(None, Some(sh), Some(sh))),
        RunningSomething
    );
    // Nobody in the session at all: nothing is in it to lose.
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[]), Some(sh), Some(sh))),
        IdleShell
    );
    // An adapter (an agent's CLI) is never an idle shell, whatever its session holds.
    let mut adapter = reading(Some(&[LEADER]), Some(sh), Some(sh));
    adapter.idle_shell_eligible = false;
    assert_eq!(decide_terminal_activity(&adapter), RunningSomething);
}

/// Linux names the link of a process whose file was replaced after it started with a
/// `" (deleted)"` suffix, which a package update does while shells are open. The process is the
/// same, so it is idle; two different programs stay different, suffix or not.
#[test]
fn a_replaced_executable_is_the_same_program_and_a_different_one_is_not() {
    let sh = Path::new("/bin/sh");
    let sh_deleted = Path::new("/bin/sh (deleted)");
    let sleep_deleted = Path::new("/bin/sleep (deleted)");
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(sh_deleted))),
        IdleShell
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh_deleted), Some(sh))),
        IdleShell
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(sleep_deleted))),
        RunningSomething
    );
}

/// macOS's `/bin/sh` replaces itself with `/bin/bash` under the same pid, so a terminal launched as
/// `/bin/sh` is read as `/bin/bash` soon after (found by the macOS runner, which read every idle
/// shell as busy). That is the same shell; any other program, and any other launched shell, is not.
#[test]
fn the_macos_sh_stub_and_the_shell_it_selects_are_one_program() {
    let sh = Path::new("/bin/sh");
    let bash = Path::new("/bin/bash");
    let sleep = Path::new("/bin/sleep");
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(bash))),
        IdleShell
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(sh), Some(sleep))),
        RunningSomething,
        "`exec sleep` is still another program"
    );
    assert_eq!(
        decide_terminal_activity(&reading(Some(&[LEADER]), Some(bash), Some(sh))),
        RunningSomething,
        "only the launched `/bin/sh` is allowed to become the selected shell, not the reverse"
    );
    assert_eq!(
        decide_terminal_activity(&reading(
            Some(&[LEADER]),
            Some(Path::new("/bin/zsh")),
            Some(bash)
        )),
        RunningSomething,
        "a shell launched as zsh that became bash was replaced by `exec`"
    );
}

/// One real terminal, with `/bin/sh`. Field order is drop order: the runtime ends the session
/// before the directory goes.
struct LiveShell {
    runtime: TerminalRuntime,
    handle: TerminalRuntimeHandle,
    id: TerminalId,
    _root: CleanupOnDrop,
}

fn live_shell(name: &str) -> LiveShell {
    let root = CleanupOnDrop(test_root(name));
    let project = project_session(ProjectId::for_test(1), &root);
    let spec = TerminalLaunchSpec::plain_shell(project.id().clone(), "Shell", &*root, "/bin/sh");
    let mut runtime = TerminalRuntime::new();
    let (terminal, _) = runtime
        .launch_project_shell(&project, spec)
        .expect("plain shell launch should succeed");
    let handle = TerminalRuntimeHandle::new(terminal.id.clone(), project.id().clone());
    wait_for_shell_ready(&mut runtime, &handle);
    LiveShell {
        runtime,
        handle,
        id: terminal.id,
        _root: root,
    }
}

impl LiveShell {
    fn activity(&self) -> crate::runtime::terminal::TerminalActivity {
        self.runtime.terminal_activity(&self.id)
    }

    fn type_in(&mut self, input: &[u8]) {
        self.runtime
            .write_input(&self.handle, input)
            .expect("input should write to the PTY");
    }

    /// What the reading found, in words, for a failure message.
    fn diagnostic(&self) -> String {
        self.runtime.terminal_activity_diagnostic(&self.id)
    }

    /// Polls for `expected`, for a command typed a moment ago has not always started yet. Returns
    /// the last reading, so a failure says what it was.
    fn activity_becomes(
        &self,
        expected: crate::runtime::terminal::TerminalActivity,
    ) -> crate::runtime::terminal::TerminalActivity {
        let started = Instant::now();
        loop {
            let now = self.activity();
            if now == expected || started.elapsed() > Duration::from_secs(5) {
                return now;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// The terminal with only its idle shell. Ablation: count the leader as a member, and this is red.
#[test]
fn a_real_idle_shell_reads_as_idle() {
    let shell = live_shell("activity-idle");
    assert_eq!(shell.activity(), IdleShell, "{}", shell.diagnostic());
}

#[test]
fn a_real_running_command_reads_as_running_something() {
    let mut shell = live_shell("activity-command");
    shell.type_in(b"sleep 304\n");
    assert_eq!(shell.activity_becomes(RunningSomething), RunningSomething);
}

#[test]
fn a_real_backgrounded_job_reads_as_running_something() {
    let mut shell = live_shell("activity-background");
    shell.type_in(b"sleep 305 &\necho BGPID=$!\n");
    let pid = read_until_parsed(&mut shell.runtime, &shell.handle, parse_bgpid)
        .expect("the backgrounded job's pid should be reported");
    assert!(crate::runtime::terminal::process_is_alive(pid));
    assert_eq!(shell.activity(), RunningSomething);
}

#[test]
fn a_real_stopped_job_reads_as_running_something() {
    let mut shell = live_shell("activity-stopped");
    // One command to a line: macOS's `sh` reads `$!;` as a history event (`event not found`).
    shell.type_in(b"sleep 306 &\n");
    shell.type_in(b"kill -STOP $!\n");
    shell.type_in(b"echo BGPID=$!\n");
    let pid = read_until_parsed(&mut shell.runtime, &shell.handle, parse_bgpid)
        .expect("the stopped job's pid should be reported");
    assert!(crate::runtime::terminal::process_is_alive(pid));
    assert_eq!(shell.activity(), RunningSomething);
}

/// Review 738: with `exec sleep 300` the session has one member, the leader, and it is the
/// command. Ablation: drop the executable check, and this is red.
#[test]
fn a_real_shell_replaced_by_exec_reads_as_running_something() {
    let mut shell = live_shell("activity-exec");
    assert_eq!(
        shell.activity(),
        IdleShell,
        "precondition: idle before; {}",
        shell.diagnostic()
    );
    shell.type_in(b"exec sleep 307\n");
    assert_eq!(shell.activity_becomes(RunningSomething), RunningSomething);
}

/// A reading that fails is not an idle shell. The forced reading is RFC-080's own seam.
#[test]
fn a_real_session_whose_reading_fails_reads_as_running_something() {
    let shell = live_shell("activity-unreadable");
    let _forced = fail_next_enumerations(1);
    assert_eq!(shell.activity(), RunningSomething);
}

#[test]
fn a_terminal_the_runtime_does_not_have_reads_as_running_something() {
    let runtime = TerminalRuntime::new();
    assert_eq!(
        runtime.terminal_activity(&TerminalId::new_uuid()),
        RunningSomething
    );
}
