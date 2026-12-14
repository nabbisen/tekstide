//! RFC-080 D6: what runs when the whole process ends, not one pane.
//!
//! A pane that is closed, or dropped, sweeps its own session (`termination.rs`, `launch.rs`). A
//! process that ends some other way never drops its panes, so their sessions would be left to the
//! kernel's hang-up alone, which a job that ignores `SIGHUP` survives. This module is the net
//! under those routes:
//!
//! - **A registry** of the session ids of every live `RunningTerminal`: each one
//!   registers when it launches and deregisters at the end of its own `Drop`.
//! - **[`sweep_all_live_sessions`]**: `SIGHUP`, one shared grace, then D1's sweep over every
//!   session against one shared deadline.
//! - **[`install_exit_containment`]**: opt-in, called once by the application. It wires the sweep
//!   to `atexit` (for `main` returning and `std::process::exit`) and to `SIGTERM`, `SIGINT` and
//!   `SIGHUP`. `tekstide-core` is a published library, so nothing here runs unless the
//!   application asks.
//!
//! What no code can run for: `SIGKILL`, `abort`, `_exit`, power loss. The masters stay open in
//! these routes, because the panes were never dropped; the sweep's `SIGKILL` passes do not depend
//! on them.

use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::domain::TerminalId;

use super::launch::TerminalRuntime;
use super::termination::{
    confirm_session_empty, session_id_may_be_signalled, signal_candidates, sweep_session,
};

/// The shared `SIGHUP` grace of the exit sweep (D6 step 2), as `Drop`'s own.
const EXIT_HANGUP_GRACE: Duration = Duration::from_millis(200);
/// The shared deadline of the exit sweep's `SIGKILL` passes (D6 step 3): **3 s**, not `Drop`'s 1 s.
/// One sweep ends every terminal at once, and the measurement in review 744 round 2 showed that a
/// busy macOS runner needs more than 1 s for ten sessions whose jobs ignore `SIGHUP`: the median
/// sweep took 1.21 s, and 37 and 39 of 100 trials left a session unconfirmed, for jobs that were
/// already ending. A deadline that is reached in the ordinary busy case makes D5's *"Some processes
/// may still be running"* an alarm without a cause. It is reached now only when something refuses
/// to end. `Drop`'s own per-pane deadline serves one pane at a time and is unchanged.
const EXIT_SWEEP_DEADLINE: Duration = Duration::from_secs(3);
/// How long the exit sweep waits for the registry's lock before it gives up (D6).
const REGISTRY_LOCK_BOUND: Duration = Duration::from_millis(100);
const REGISTRY_LOCK_RETRY: Duration = Duration::from_millis(1);
const GRACE_POLL_INTERVAL: Duration = Duration::from_millis(10);

/// The session ids of every live terminal. A plain `Mutex`: the only code that holds it does a
/// push, a removal or a copy, and the exit routes take it with a bound.
static LIVE_SESSIONS: Mutex<Vec<libc::pid_t>> = Mutex::new(Vec::new());

/// A panic elsewhere while holding the lock must not stop the exit sweep from reading the list.
fn live_sessions() -> MutexGuard<'static, Vec<libc::pid_t>> {
    LIVE_SESSIONS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Called by `RunningTerminal`'s constructor.
pub(super) fn register_live_session(session_id: libc::pid_t) {
    live_sessions().push(session_id);
}

/// Called near the end of `RunningTerminal`'s `Drop`, once its own sweep has run. Removes one
/// registration of the id; an id that was never registered is not an error.
pub(super) fn deregister_live_session(session_id: libc::pid_t) {
    let mut sessions = live_sessions();
    if let Some(index) = sessions.iter().position(|id| *id == session_id) {
        sessions.swap_remove(index);
    }
}

/// A copy of the registry, taken with the lock bound: `None` if the lock could not be taken in
/// `bound`. A lock the exit routes cannot take is not a reason to hang the end of the process.
fn snapshot_live_sessions(bound: Duration) -> Option<Vec<libc::pid_t>> {
    let give_up = Instant::now() + bound;
    loop {
        match LIVE_SESSIONS.try_lock() {
            Ok(sessions) => return Some(sessions.clone()),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => {
                return Some(poisoned.into_inner().clone());
            }
            Err(std::sync::TryLockError::WouldBlock) => {}
        }
        if Instant::now() >= give_up {
            return None;
        }
        std::thread::sleep(REGISTRY_LOCK_RETRY);
    }
}

/// What one exit sweep did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ExitSweepReport {
    /// Sessions that were registered when the sweep read the registry.
    pub sessions: usize,
    /// Of those, the sessions not confirmed empty when the sweep ended: two readings in a row
    /// that found nobody. One line on `stderr` named each of them.
    pub unconfirmed: usize,
    /// The registry's lock could not be taken within 100 ms, so nothing was swept. One line on
    /// `stderr` said so.
    pub registry_unavailable: bool,
}

/// What one exit sweep did, and **which sessions** it did not confirm. RFC-081 D5's second case
/// names the projects whose sessions were not confirmed, so a count is not enough there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitSweepDetail {
    pub report: ExitSweepReport,
    /// The ids of the sessions not confirmed empty when the sweep ended (the same ones whose line
    /// went to `stderr`). Empty when the registry's lock could not be taken: nothing was swept
    /// then, which `report.registry_unavailable` says.
    pub unconfirmed_sessions: Vec<libc::pid_t>,
}

impl ExitSweepDetail {
    /// A result made from its parts, for a caller that stands in for the sweep: the application's
    /// own tests, which must never run the real one (it ends every live terminal in the process).
    /// `unconfirmed` is the number of ids given.
    pub fn new(
        sessions: usize,
        unconfirmed_sessions: Vec<libc::pid_t>,
        registry_unavailable: bool,
    ) -> Self {
        Self {
            report: ExitSweepReport {
                sessions,
                unconfirmed: unconfirmed_sessions.len(),
                registry_unavailable,
            },
            unconfirmed_sessions,
        }
    }
}

/// `Write` to `stderr`, ignoring failure: the process is ending, there is nowhere else to say it,
/// and `eprintln!` would panic if `stderr` were closed.
fn say(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// One session of an exit sweep, with the pids its own readings recalled.
struct SweptSession {
    id: libc::pid_t,
    recalled: Vec<libc::pid_t>,
    confirmed: bool,
}

/// RFC-080 D6: ends every live terminal session, together.
///
/// 1. `SIGHUP` to each session's leader, if the leader is still a member of its session.
/// 2. One shared grace of up to 200 ms, ended early once every session has two empty readings in a
///    row.
/// 3. For each session not yet confirmed, the sweep of RFC-080 D1: `SIGKILL` to every member the
///    session still has, repeated until two readings in a row find nobody or `deadline` passes.
/// 4. One line on `stderr` for each session still not confirmed.
///
/// **What it blocks, and for how long at most:** the calling thread, for up to 100 ms to take the
/// registry's lock (if it cannot, it writes that to `stderr` and returns, having swept nothing),
/// then until `deadline`. The deadline is a bound on the waiting, not on the last pass: a session
/// is always read and signalled once, even if `deadline` has already passed, so the sweep can end
/// a little after it, by about one pass per session (a pass is one reading of the session and a
/// 10 ms pause).
///
/// **Safe to call more than once, and from any thread.** It keeps no state of its own, and
/// registers and deregisters nothing: a second call finds the sessions already empty and confirms
/// each with two readings, about 20 ms. It stays inside each session, as RFC-043 requires: every
/// signal goes to one process that was verified to be a member of that session immediately before.
/// With no live session it returns at once.
///
/// **On macOS, a member that was killed can stay in the process table, exiting, until its
/// terminal's master closes** (`P_WEXIT`, `ps` state `E`), and the sweep counts it as gone, as the
/// project does everywhere (`is_gone_or_going`): it cannot run again. A caller that keeps running
/// after this returns may see such a member in `ps` until the pane is dropped. Every exit route
/// ends the process straight after the sweep, which closes the masters.
///
/// It never panics on a session that cannot be read: such a session is reported as unconfirmed.
pub fn sweep_all_live_sessions(deadline: Instant) -> ExitSweepReport {
    sweep_all_live_sessions_detailed(deadline).report
}

/// [`sweep_all_live_sessions`], reporting **which** sessions it did not confirm as well as how many.
/// The sweep is the same one; only the report is richer. RFC-081 D5.
pub fn sweep_all_live_sessions_detailed(deadline: Instant) -> ExitSweepDetail {
    let Some(ids) = snapshot_live_sessions(REGISTRY_LOCK_BOUND) else {
        say(
            "tekstide: exit containment could not take the list of live terminal sessions within \
             100 ms; no session was swept",
        );
        return ExitSweepDetail {
            report: ExitSweepReport {
                sessions: 0,
                unconfirmed: 0,
                registry_unavailable: true,
            },
            unconfirmed_sessions: Vec::new(),
        };
    };
    sweep_sessions_detailed(ids, deadline)
}

/// [`sweep_all_live_sessions`] with the bound the exit routes use: a 200 ms grace, then a 3 s
/// deadline, so it blocks for about 3.2 s at the most (and reaches that only when a session
/// refuses to end; ten sessions whose jobs ignore `SIGHUP` took 0.5 s on Linux and about 1.2 s on a
/// busy macOS runner), plus the registry lock's 100 ms bound and about one pass per session. It is the one the application's own `Cmd+Q` observer calls.
///
/// Safe to call more than once, from any thread; see [`sweep_all_live_sessions`].
pub fn sweep_all_live_sessions_for_exit() -> ExitSweepReport {
    sweep_all_live_sessions(Instant::now() + EXIT_HANGUP_GRACE + EXIT_SWEEP_DEADLINE)
}

/// [`sweep_all_live_sessions_for_exit`], reporting which sessions it did not confirm. It is the one
/// the application's window close calls (RFC-081 D4 step 2), off the UI thread.
pub fn sweep_all_live_sessions_for_exit_detailed() -> ExitSweepDetail {
    sweep_all_live_sessions_detailed(Instant::now() + EXIT_HANGUP_GRACE + EXIT_SWEEP_DEADLINE)
}

/// The sweep over the sessions it is given. Separate from the registry, so that a test can sweep
/// its own sessions without touching the ones other tests in the same process hold.
#[cfg(test)]
pub(super) fn sweep_sessions(ids: Vec<libc::pid_t>, deadline: Instant) -> ExitSweepReport {
    sweep_sessions_detailed(ids, deadline).report
}

pub(super) fn sweep_sessions_detailed(ids: Vec<libc::pid_t>, deadline: Instant) -> ExitSweepDetail {
    let mut sessions: Vec<SweptSession> = ids
        .into_iter()
        .map(|id| SweptSession {
            id,
            recalled: Vec::new(),
            confirmed: false,
        })
        .collect();
    if sessions.is_empty() {
        return ExitSweepDetail {
            report: ExitSweepReport {
                sessions: 0,
                unconfirmed: 0,
                registry_unavailable: false,
            },
            unconfirmed_sessions: Vec::new(),
        };
    }

    // 1. `SIGHUP` to each leader. Through `signal_candidates`, which re-checks that the pid is
    //    still in the session: at the end of a long run a leader that exited long ago may have had
    //    its pid reused, and a stranger must not get this.
    for session in &sessions {
        if session_id_may_be_signalled(session.id) {
            signal_candidates(session.id, std::iter::once(session.id), libc::SIGHUP);
        }
    }

    // 2. One shared grace, ended early when every session has two empty readings in a row.
    let grace_end = (Instant::now() + EXIT_HANGUP_GRACE).min(deadline);
    while Instant::now() < grace_end {
        for session in sessions.iter_mut().filter(|session| !session.confirmed) {
            session.confirmed = confirm_session_empty(session.id, &mut session.recalled);
        }
        if sessions.iter().all(|session| session.confirmed) {
            break;
        }
        std::thread::sleep(GRACE_POLL_INTERVAL);
    }

    // 3. D1's sweep for each session that is not confirmed, against the one shared deadline.
    for session in sessions.iter_mut().filter(|session| !session.confirmed) {
        session.confirmed = sweep_session(session.id, deadline, &mut session.recalled).confirmed;
    }

    // 4. One line for each session not confirmed.
    let mut unconfirmed_sessions = Vec::new();
    for session in sessions.iter().filter(|session| !session.confirmed) {
        unconfirmed_sessions.push(session.id);
        say(&format!(
            "tekstide: exit containment: terminal session {} was not confirmed empty when the \
             exit sweep ended; processes may remain",
            session.id
        ));
    }
    ExitSweepDetail {
        report: ExitSweepReport {
            sessions: sessions.len(),
            unconfirmed: unconfirmed_sessions.len(),
            registry_unavailable: false,
        },
        unconfirmed_sessions,
    }
}

impl TerminalRuntime {
    /// The id this terminal's session is reported by in an [`ExitSweepDetail`]: its leader's pid.
    /// `None` for a terminal this runtime does not have. RFC-081 D5 maps the ids a sweep did not
    /// confirm back to the projects they belong to with it.
    pub fn live_session_id(&self, terminal_id: &TerminalId) -> Option<libc::pid_t> {
        self.sessions
            .get(terminal_id)
            .map(|running| running.process_group_id)
    }
}

// ---------------------------------------------------------------------------------------------
// The routes: `atexit`, and the signals.
// ---------------------------------------------------------------------------------------------

static INSTALLED: AtomicBool = AtomicBool::new(false);

/// What [`install_exit_containment`] could not do.
#[derive(Debug)]
pub struct ExitContainmentInstallError {
    summary: String,
}

impl std::fmt::Display for ExitContainmentInstallError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.summary)
    }
}

impl std::error::Error for ExitContainmentInstallError {}

/// RFC-080 D6: makes the end of the process run [`sweep_all_live_sessions_for_exit`], by the two
/// routes that can run code without the panes being dropped:
///
/// - **`atexit`**, for `main` returning and `std::process::exit`. It is **not** relied on for
///   macOS's `Cmd+Q`; the application observes Apple's `willTerminateNotification` for that.
/// - **`SIGTERM`, `SIGINT` and `SIGHUP`.** The handler does one thing: it writes the signal number
///   to a pipe. A dedicated thread reads the pipe, runs the sweep, then restores the signal's
///   default action and raises it again, so the process still ends the way the signal says. The
///   handler is installed with `SA_RESETHAND`, and, on its first run, also puts the other two
///   signals back to their default action: a second signal during the sweep ends the process at
///   once.
///
/// A signal that was **ignored when this was called stays ignored**: `nohup tekstide` keeps
/// ignoring `SIGHUP`, and that signal then does not run the sweep.
///
/// **Opt-in, once.** The application calls it first thing in `main`. A library never installs a
/// process-wide hook of its own. **A second call returns `Ok` and does nothing: it does not retry**,
/// not even after a first call that failed, so a caller that retries after an error is told `Ok`
/// and nothing more was installed. (Retrying would register `atexit` a second time, and the hook
/// would run twice.) If the signal route could not be set up (the pipe), the `atexit` route may
/// still have been installed, and the error says what failed.
///
/// What it cannot cover: `SIGKILL`, `abort`, `_exit` and power loss run no code at all.
pub fn install_exit_containment() -> Result<(), ExitContainmentInstallError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    // SAFETY: `at_exit` is an `extern "C" fn()` that does not unwind (it catches panics), as
    // `atexit` requires.
    if unsafe { libc::atexit(at_exit) } != 0 {
        return Err(ExitContainmentInstallError {
            summary: "atexit registration failed".to_owned(),
        });
    }
    install_signal_route()
}

extern "C" fn at_exit() {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        sweep_all_live_sessions_for_exit();
    }));
}

/// The signals the route handles, in the order of [`HANDLER_INSTALLED`].
const HANDLED_SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];
/// Which of [`HANDLED_SIGNALS`] this process installed its handler for: not one that was ignored.
static HANDLER_INSTALLED: [AtomicBool; 3] = [
    AtomicBool::new(false),
    AtomicBool::new(false),
    AtomicBool::new(false),
];
/// The write end of the pipe the handler writes to; `-1` before the route is installed.
static SIGNAL_PIPE_WRITE: AtomicI32 = AtomicI32::new(-1);

/// The one thing a handler may safely do: write a byte, and put the signals back. `write`,
/// `signal` and the atomics are async-signal-safe; nothing here allocates or locks.
extern "C" fn on_signal(signal: libc::c_int) {
    let saved_errno = read_errno();
    let byte = signal as u8;
    let pipe = SIGNAL_PIPE_WRITE.load(Ordering::Relaxed);
    if pipe >= 0 {
        // SAFETY: `byte` is a live local, and the length is one. A full or failing pipe is
        // ignored: the write end is non-blocking, and a second signal ends the process anyway.
        unsafe {
            libc::write(pipe, std::ptr::from_ref(&byte).cast(), 1);
        }
    }
    for (index, handled) in HANDLED_SIGNALS.iter().enumerate() {
        if HANDLER_INSTALLED[index].load(Ordering::Relaxed) {
            // SAFETY: `signal` with `SIG_DFL` is async-signal-safe.
            unsafe {
                libc::signal(*handled, libc::SIG_DFL);
            }
        }
    }
    write_errno(saved_errno);
}

#[cfg(target_os = "linux")]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: returns this thread's `errno`.
    unsafe { libc::__errno_location() }
}

#[cfg(target_os = "macos")]
fn errno_location() -> *mut libc::c_int {
    // SAFETY: returns this thread's `errno`.
    unsafe { libc::__error() }
}

fn read_errno() -> libc::c_int {
    // SAFETY: `errno_location` points at this thread's `errno`.
    unsafe { *errno_location() }
}

fn write_errno(value: libc::c_int) {
    // SAFETY: as above.
    unsafe { *errno_location() = value };
}

/// `Some(true)` if the signal is ignored now, `None` if its disposition cannot be read.
fn signal_is_ignored(signal: libc::c_int) -> Option<bool> {
    // SAFETY: a zeroed `sigaction` is a valid out-parameter; a null new action only queries.
    let mut current: libc::sigaction = unsafe { std::mem::zeroed() };
    if unsafe { libc::sigaction(signal, std::ptr::null(), &mut current) } != 0 {
        return None;
    }
    Some(current.sa_sigaction == libc::SIG_IGN)
}

fn install_signal_route() -> Result<(), ExitContainmentInstallError> {
    let fail = |what: &str| ExitContainmentInstallError {
        summary: format!("{what}: {}", std::io::Error::last_os_error()),
    };

    let mut ends = [0 as libc::c_int; 2];
    // SAFETY: `ends` has room for the two descriptors `pipe` writes.
    if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
        return Err(fail("creating the signal pipe failed"));
    }
    let [read_end, write_end] = ends;
    // Neither end may leak into the shells the panes start; the write end must never block the
    // handler.
    for (end, nonblocking) in [(read_end, false), (write_end, true)] {
        // SAFETY: both descriptors were just created and are open.
        let ok = unsafe {
            let flags = libc::fcntl(end, libc::F_GETFD);
            let cloexec = libc::fcntl(end, libc::F_SETFD, flags | libc::FD_CLOEXEC) == 0;
            let nonblock = !nonblocking || {
                let status = libc::fcntl(end, libc::F_GETFL);
                libc::fcntl(end, libc::F_SETFL, status | libc::O_NONBLOCK) == 0
            };
            flags >= 0 && cloexec && nonblock
        };
        if !ok {
            let error = fail("configuring the signal pipe failed");
            // SAFETY: closing the two descriptors this function created.
            unsafe {
                libc::close(read_end);
                libc::close(write_end);
            }
            return Err(error);
        }
    }

    // The thread first: a signal that arrives right after installation is read by it.
    if let Err(error) = std::thread::Builder::new()
        .name("tekstide-exit-containment".to_owned())
        .spawn(move || signal_thread(read_end))
    {
        // SAFETY: closing the two descriptors this function created.
        unsafe {
            libc::close(read_end);
            libc::close(write_end);
        }
        return Err(ExitContainmentInstallError {
            summary: format!("starting the signal thread failed: {error}"),
        });
    }
    SIGNAL_PIPE_WRITE.store(write_end, Ordering::SeqCst);

    for (index, signal) in HANDLED_SIGNALS.iter().enumerate() {
        // An inherited `SIG_IGN` stays: `nohup tekstide` must keep ignoring `SIGHUP`.
        match signal_is_ignored(*signal) {
            Some(false) => {}
            Some(true) | None => continue,
        }
        // SAFETY: a zeroed `sigaction` with a handler, an empty mask and `SA_RESETHAND` is valid.
        let installed = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            // Redundant by design, and kept because D6 names it. `on_signal` already puts every
            // handled signal back to its default action, this one included, so removing this flag
            // changes no test: `a_second_signal_during_the_sweep_ends_the_process_at_once` covers
            // the requirement (ablating the handler's reset turns it red, ablating this does not).
            // What the flag adds is the kernel's own reset, made at delivery, before any code of
            // ours has run.
            action.sa_flags = libc::SA_RESETHAND;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(*signal, &action, std::ptr::null_mut()) == 0
        };
        if installed {
            HANDLER_INSTALLED[index].store(true, Ordering::SeqCst);
        } else {
            return Err(fail("installing a signal handler failed"));
        }
    }
    Ok(())
}

/// Reads the pipe, and on a signal: sweeps, then ends the process the way the signal says.
fn signal_thread(read_end: libc::c_int) {
    loop {
        let mut byte = 0u8;
        // SAFETY: `byte` is a live local, and the length is one.
        let read = unsafe { libc::read(read_end, std::ptr::from_mut(&mut byte).cast(), 1) };
        if read == 1 {
            let signal = libc::c_int::from(byte);
            let _ = catch_unwind(AssertUnwindSafe(|| {
                sweep_all_live_sessions_for_exit();
            }));
            reraise(signal);
        } else if read == -1
            && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        {
            continue;
        } else {
            return;
        }
    }
}

/// Restores the signal's default action, unblocks it for this thread and raises it. The default
/// action of the three signals ends the process, so this does not return in practice.
fn reraise(signal: libc::c_int) {
    // SAFETY: `signal` restores the default; the set is a valid local; `raise` sends to this
    // thread, and a default action that ends the process ends all of it.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, signal);
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
        libc::raise(signal);
    }
}

#[cfg(test)]
pub(super) fn registry_lock_for_test() -> MutexGuard<'static, Vec<libc::pid_t>> {
    live_sessions()
}

#[cfg(test)]
pub(super) fn registered_sessions_for_test() -> Vec<libc::pid_t> {
    live_sessions().clone()
}
