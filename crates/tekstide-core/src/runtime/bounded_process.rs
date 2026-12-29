//! The one place a program is run with a deadline, a cap on what it may print, and no
//! descriptor of this process left open in it.
//!
//! **Why this module exists.** `runtime::git` had the bounded runner and the close-on-exec loop;
//! slice A of RFC-082 runs another program (`mimlys`) the same way. Two copies of a loop that
//! exists so that nothing this process holds leaks into a child would be two places to forget
//! it, so what both need lives here and both call it. **Git's behavior did not change**: its
//! tests pass unchanged, and a caller that passes no [`Bounds::reader_grace`] joins the readers
//! exactly as it always did.
//!
//! What a caller still owns: the program, its arguments, its environment and its working
//! directory (each caller builds a [`Command`] and gives it to [`prepare`]); and what a failure
//! means to it.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// What one run may cost.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bounds {
    /// After this the process is killed, and the run is [`RunFailure::TimedOut`].
    pub timeout: Duration,
    /// The most bytes kept of each of standard output and standard error. More is cut off, and
    /// [`BoundedOutput::stdout_overflowed`] says it happened.
    pub max_bytes: usize,
    /// `None`: wait for the pipes to reach their end, as `git` always has. `Some(grace)`: once
    /// the process has exited, wait at most `grace` for that, then take what was written. A
    /// program that starts another one (a daemon) may leave it holding the pipe; this keeps that
    /// from holding the caller past its deadline.
    pub reader_grace: Option<Duration>,
}

/// What a finished run printed.
#[derive(Debug)]
pub(crate) struct BoundedOutput {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    /// More than `max_bytes` was printed; `stdout` holds the first `max_bytes` of it.
    pub stdout_overflowed: bool,
}

/// A run that did not finish with an exit status.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RunFailure {
    /// The process could not be started (not found, not executable, no permission).
    SpawnFailed,
    /// The deadline passed. The process was killed.
    TimedOut,
    /// The process could not be waited on.
    WaitFailed,
}

/// Standard input null (unless the caller replaces it), output piped, and every descriptor
/// this process holds from 3 up marked close-on-exec, so nothing survives into the new program.
///
/// **`fcntl(F_SETFD, FD_CLOEXEC)`, not `close(2)`, and this is a real finding, not a style
/// choice.** `Command::spawn()` (the `pre_exec` path) creates its own internal pipe before `fork`
/// to report an `exec()` failure back to the parent with the real `errno` --
/// `git_not_found_reports_unavailable_not_a_panic` caught this directly: an earlier version of
/// this loop used `close(2)` and started reporting `SpawnFailed` instead of `NotFound`, because
/// closing that pipe's write end early makes the parent see `EOF` -- std's own "`exec` succeeded"
/// signal -- before `exec` has even been attempted. Marking the fd close-on-exec instead gives the
/// identical property for every *other* descriptor without touching what happens on a *failed*
/// `exec`: std's pipe is already `CLOEXEC`, so this loop is a no-op against it either way.
/// `fcntl` is async-signal-safe, so this is legal inside `pre_exec`.
///
/// The upper bound is computed here, in the parent, because `sysconf` is not async-signal-safe
/// and cannot be called in the post-`fork`, pre-`exec` child. stdin, stdout and stderr are
/// already at their final descriptors 0-2 by the time `pre_exec` runs.
pub(crate) fn prepare(command: &mut Command) {
    let close_from_bound = close_range_upper_bound();
    // SAFETY: the closure only calls `fcntl(F_SETFD, ...)` on descriptors `>= 3`, which is
    // async-signal-safe and cannot affect this child's own stdio; an invalid descriptor in the
    // range just fails with `EBADF`, which this loop does not need to check.
    unsafe {
        command.pre_exec(move || {
            for fd in 3..close_from_bound {
                libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            }
            Ok(())
        });
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
}

/// Twin of `runtime::terminal::launch`'s own `close_range_upper_bound`: that one is private to
/// `terminal` and unreachable from here.
fn close_range_upper_bound() -> libc::c_int {
    const FALLBACK: libc::c_int = 4096;
    const CLAMP: libc::c_int = 65536;
    // SAFETY: `sysconf` takes a plain `c_int` name and has no preconditions beyond that.
    let limit = unsafe { libc::sysconf(libc::_SC_OPEN_MAX) };
    if limit <= 0 {
        FALLBACK
    } else {
        libc::c_int::try_from(limit).unwrap_or(CLAMP).min(CLAMP)
    }
}

enum WaitOutcome {
    Exited(ExitStatus),
    TimedOut,
    WaitFailed,
}

/// What a pipe's reader has read so far, shared with the thread that reads it.
#[derive(Default)]
struct Captured {
    bytes: Vec<u8>,
    overflowed: bool,
    at_end: bool,
}

struct Reader {
    captured: Arc<Mutex<Captured>>,
    handle: thread::JoinHandle<()>,
}

fn start_reader(mut pipe: impl Read + Send + 'static, max_bytes: usize) -> Reader {
    let captured = Arc::new(Mutex::new(Captured::default()));
    let shared = Arc::clone(&captured);
    let handle = thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            let read = match pipe.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => read,
            };
            let mut captured = shared.lock().expect("a reader never panics holding it");
            let room = max_bytes.saturating_sub(captured.bytes.len());
            if read > room {
                captured.bytes.extend_from_slice(&chunk[..room]);
                captured.overflowed = true;
                // Dropping the pipe at the end of this thread ends the child's writes (it
                // gets a broken pipe), as `Read::take` always did.
                break;
            }
            captured.bytes.extend_from_slice(&chunk[..read]);
        }
        shared
            .lock()
            .expect("a reader never panics holding it")
            .at_end = true;
    });
    Reader { captured, handle }
}

impl Reader {
    /// Wait for the end of the pipe: all of it with no `grace`, at most `grace` with one.
    fn finish(self, grace: Option<Duration>) -> Captured {
        match grace {
            None => {
                let _ = self.handle.join();
            }
            Some(grace) => {
                let until = Instant::now() + grace;
                while !self
                    .captured
                    .lock()
                    .expect("a reader never panics holding it")
                    .at_end
                    && Instant::now() < until
                {
                    thread::sleep(Duration::from_millis(1));
                }
                // A reader still blocked on a pipe something else holds is left to end by
                // itself when that pipe closes; it holds no lock while it waits.
            }
        }
        std::mem::take(
            &mut *self
                .captured
                .lock()
                .expect("a reader never panics holding it"),
        )
    }
}

/// Run a prepared command to its end, or to its deadline.
pub(crate) fn run(
    command: Command,
    bounds: Bounds,
    input: Option<Vec<u8>>,
) -> Result<BoundedOutput, RunFailure> {
    let mut command = command;
    let mut child: Child = command.spawn().map_err(|_| RunFailure::SpawnFailed)?;
    if let Some(input) = input
        && let Some(mut stdin) = child.stdin.take()
    {
        thread::spawn(move || {
            use std::io::Write;
            let _ = stdin.write_all(&input);
            // Dropped here: the child sees end of input.
        });
    }
    let stdout_pipe = child
        .stdout
        .take()
        .expect("stdout is piped by bounded_process::prepare");
    let stderr_pipe = child
        .stderr
        .take()
        .expect("stderr is piped by bounded_process::prepare");
    let stdout_reader = start_reader(stdout_pipe, bounds.max_bytes);
    let stderr_reader = start_reader(stderr_pipe, bounds.max_bytes);

    let deadline = Instant::now() + bounds.timeout;
    let outcome = loop {
        match child.try_wait() {
            Ok(Some(status)) => break WaitOutcome::Exited(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break WaitOutcome::TimedOut;
                }
                // 1 ms, not the 10 ms it was: every git call paid up to the poll interval on
                // top of the process itself, so a query git answers in about a millisecond
                // cost twenty. Measured (RFC-055 PR-055-A): the whole ignore query, gate
                // included, 20 ms at 10 ms and 2.3 ms at 1 ms.
                thread::sleep(Duration::from_millis(1));
            }
            Err(_) => break WaitOutcome::WaitFailed,
        }
    };

    let stdout = stdout_reader.finish(bounds.reader_grace);
    let _stderr = stderr_reader.finish(bounds.reader_grace);

    match outcome {
        WaitOutcome::Exited(status) => Ok(BoundedOutput {
            status,
            stdout: stdout.bytes,
            stdout_overflowed: stdout.overflowed,
        }),
        WaitOutcome::TimedOut => Err(RunFailure::TimedOut),
        WaitOutcome::WaitFailed => Err(RunFailure::WaitFailed),
    }
}

#[cfg(test)]
mod tests;
