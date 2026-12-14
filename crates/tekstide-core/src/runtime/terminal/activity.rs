//! RFC-081 D1 and review 738: is a terminal running something besides its idle shell?
//!
//! The question a quit asks of each terminal. A terminal that holds only its shell, waiting at its
//! prompt, loses nothing when it closes: no command is cut off, and the shell keeps its own
//! history. Asking about it would put the question on nearly every quit, and RFC-039 §1 says a
//! question that is always there is one nobody reads.
//!
//! **Every failure to read counts as "running something."** A reading that cannot be taken, a
//! program that cannot be resolved, a terminal that is not there: each can only add a question,
//! never remove one.
//!
//! The decision is [`decide_terminal_activity`], pure, so its table is a unit test. The reading
//! that feeds it is [`TerminalRuntime::terminal_activity`], over a real session.

use std::path::Path;

use crate::domain::TerminalId;

use super::launch::{TerminalRuntime, process_executable, processes_in_session};

/// What a terminal holds, as far as a quit is concerned.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalActivity {
    /// Only the shell this terminal launched, still the program it launched, with no other
    /// process in its session. Nothing is lost by closing it.
    IdleShell,
    /// Anything else: a command, a backgrounded or stopped job, a shell that was replaced by
    /// `exec`, an agent's own terminal, or a terminal that could not be read.
    RunningSomething,
}

/// What one reading of a terminal found.
pub(super) struct ActivityReading<'a> {
    /// Whether the terminal was launched as an interactive shell. An adapter never is one.
    pub(super) idle_shell_eligible: bool,
    /// The session's leader, which is the process the terminal launched.
    pub(super) leader: libc::pid_t,
    /// The session's members, or `None` if the enumeration failed. `None` is not an empty list
    /// (RFC-080 D4).
    pub(super) members: Option<&'a [libc::pid_t]>,
    /// The executable the terminal launched, resolved when it started.
    pub(super) launched_executable: Option<&'a Path>,
    /// The executable the leader runs now.
    pub(super) leader_executable: Option<&'a Path>,
}

/// The decision, over one reading. Every `IdleShell` is decided here.
///
/// A session with **no member at all** has nothing in it to lose; a leader that has already
/// exited is an idle terminal, not a busy one. With **only the leader**, it is idle only if the
/// leader still runs the program the terminal launched: `exec sleep 300` leaves one member, the
/// leader, and it is the command (review 738). With **anyone else** in the session, or a reading
/// that failed, it is not.
pub(super) fn decide_terminal_activity(reading: &ActivityReading<'_>) -> TerminalActivity {
    if !reading.idle_shell_eligible {
        return TerminalActivity::RunningSomething;
    }
    let Some(members) = reading.members else {
        return TerminalActivity::RunningSomething;
    };
    if members.iter().any(|pid| *pid != reading.leader) {
        return TerminalActivity::RunningSomething;
    }
    if members.is_empty() {
        return TerminalActivity::IdleShell;
    }
    match (reading.launched_executable, reading.leader_executable) {
        (Some(launched), Some(current)) if same_executable(launched, current) => {
            TerminalActivity::IdleShell
        }
        _ => TerminalActivity::RunningSomething,
    }
}

/// Whether two executable paths name the same program. Linux appends `" (deleted)"` to the link
/// of a process whose file was replaced or removed after it started, which an update of the
/// shell's package does while shells are open: the process is the same, so the suffix is not a
/// difference. Nothing else is normalised: two different paths are two different programs.
fn same_executable(launched: &Path, current: &Path) -> bool {
    let launched = strip_deleted_suffix(launched);
    let current = strip_deleted_suffix(current);
    launched == current || (launched == b"/bin/sh" && is_select_stub_target(current))
}

/// macOS's `/bin/sh` is a stub: it replaces itself, under the same pid, with the shell the system
/// has selected for `sh`, which is `/bin/bash` by default. A terminal launched as `/bin/sh` is
/// read as `/bin/sh` at the moment it starts and as `/bin/bash` a few milliseconds later, and it is
/// the same shell. Without this, every idle terminal on macOS would read as running something and
/// every quit would ask, which is the question nobody reads (RFC-039 §1). Only the program the
/// product launches, `/bin/sh`, gets this: a shell replaced by `exec sleep` is still another
/// program, and so is a shell the user started some other way.
fn is_select_stub_target(current: &[u8]) -> bool {
    [
        &b"/bin/bash"[..],
        b"/bin/dash",
        b"/bin/zsh",
        b"/bin/ksh",
        b"/bin/tcsh",
        b"/bin/csh",
    ]
    .contains(&current)
}

fn strip_deleted_suffix(path: &Path) -> &[u8] {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    bytes.strip_suffix(b" (deleted)").unwrap_or(bytes)
}

impl TerminalRuntime {
    /// RFC-081 D1: what the terminal `terminal_id` holds, read now from its real session. Read-only:
    /// nothing is signalled. A terminal this runtime does not have counts as running something.
    pub fn terminal_activity(&self, terminal_id: &TerminalId) -> TerminalActivity {
        let Some(running) = self.sessions.get(terminal_id) else {
            return TerminalActivity::RunningSomething;
        };
        let leader = running.process_group_id;
        // A fresh recall list: the recall state belongs to a close sequence, not to a reading.
        let mut recalled = Vec::new();
        let members = processes_in_session(leader, &mut recalled);
        let leader_executable = process_executable(leader);
        decide_terminal_activity(&ActivityReading {
            idle_shell_eligible: running.idle_shell_eligible,
            leader,
            members: members.as_deref(),
            launched_executable: running.launched_executable.as_deref(),
            leader_executable: leader_executable.as_deref(),
        })
    }
}

#[cfg(test)]
impl TerminalRuntime {
    /// What the reading found, in words, for a test's failure message: the inputs of
    /// [`decide_terminal_activity`], so that a platform where a real shell does not read as idle
    /// says why instead of only that.
    pub(super) fn terminal_activity_diagnostic(&self, terminal_id: &TerminalId) -> String {
        let Some(running) = self.sessions.get(terminal_id) else {
            return "no such terminal".to_owned();
        };
        let leader = running.process_group_id;
        let mut recalled = Vec::new();
        let members = processes_in_session(leader, &mut recalled);
        format!(
            "eligible={} leader={leader} members={members:?} launched_exe={:?} leader_exe={:?}",
            running.idle_shell_eligible,
            running.launched_executable,
            process_executable(leader),
        )
    }
}
