//! The sequences of commands Tekstide runs, written once and tested against a fake mimlys.
//!
//! Each function runs commands **one at a time, to their end** (they block: the caller runs them
//! on a thread of its own) and turns every outcome into a value; none draws, audits or decides.
//!
//! **Tekstide never starts mimlys's daemon.** A daemon started on demand takes the environment of
//! the command that started it, secrets included, and Tekstide's environment is not the user's
//! shell. So before a writing command [`require_daemon`] reads `daemon status --json` (which only
//! reads), and without a daemon that answers, nothing is sent; after one, [`daemon_changed_under`]
//! reads it again, and a different `pid` means that mimlys started a daemon in between, under
//! `serve = "on_demand"`.

use serde_json::Value;

use super::MimlysId;
use super::decision::{Decision, Note};
use super::documents::{
    self, DaemonState, MimlysError, TaskView, Unreadable, error_document, parse_json,
};
use super::runner::{Completed, Invocation, Mimlys, RunError};
use super::version::{Version, parse_version_output};

/// Why a step did not give its answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Failure {
    /// The program could not be started.
    CannotRun,
    TimedOut {
        seconds: u64,
    },
    Unwaitable,
    /// It printed more than its cap.
    TooLarge,
    /// mimlys answered, and Tekstide could not read the answer.
    Unreadable,
    /// mimlys refused, in its own words (untrusted: escaped when shown).
    Refused(MimlysError),
    /// `mimlys --version` says a version this Tekstide does not work with.
    VersionRefused {
        found: Version,
    },
    /// `mimlys --version` did not say its version in the exact form. `output` is what it printed,
    /// lossily, cut to a line's worth.
    VersionUnreadable {
        output: String,
    },
    DaemonNotRunning,
    /// A daemon holds the store and does not answer: it is starting or ending.
    DaemonBusy,
}

impl From<RunError> for Failure {
    fn from(error: RunError) -> Self {
        match error {
            RunError::CannotRun => Failure::CannotRun,
            RunError::TimedOut { seconds } => Failure::TimedOut { seconds },
            RunError::Unwaitable => Failure::Unwaitable,
            RunError::TooLarge => Failure::TooLarge,
        }
    }
}

impl From<Unreadable> for Failure {
    fn from(_: Unreadable) -> Self {
        Failure::Unreadable
    }
}

/// Run a command whose answer is a JSON document. An error document is [`Failure::Refused`]
/// whatever the exit code; anything else that is not exit 0 and JSON is unreadable.
fn json_answer(mimlys: &dyn Mimlys, invocation: &Invocation) -> Result<Value, Failure> {
    let done: Completed = mimlys.invoke(invocation)?;
    let value = parse_json(&done.stdout)?;
    if let Some(error) = error_document(&value) {
        return Err(Failure::Refused(error));
    }
    if done.exit_code != Some(0) {
        return Err(Failure::Unreadable);
    }
    Ok(value)
}

/// `mimlys --version`: read, checked, and supported.
pub fn read_version(mimlys: &dyn Mimlys) -> Result<Version, Failure> {
    let done = mimlys.invoke(&Invocation::Version)?;
    let unreadable = || Failure::VersionUnreadable {
        output: String::from_utf8_lossy(&done.stdout)
            .chars()
            .take(200)
            .collect(),
    };
    if done.exit_code != Some(0) {
        return Err(unreadable());
    }
    let version = parse_version_output(&done.stdout).ok_or_else(unreadable)?;
    if version.is_supported() {
        Ok(version)
    } else {
        Err(Failure::VersionRefused { found: version })
    }
}

/// `status --json`'s tier, as written (only `"full"` is full).
pub fn read_tier(mimlys: &dyn Mimlys) -> Result<String, Failure> {
    let document = json_answer(mimlys, &Invocation::Status)?;
    Ok(documents::status_tier(&document)?)
}

/// `daemon status --json`. Never starts a daemon.
pub fn read_daemon(mimlys: &dyn Mimlys) -> Result<DaemonState, Failure> {
    let document = json_answer(mimlys, &Invocation::DaemonStatus)?;
    Ok(documents::daemon_state(&document)?)
}

/// The pid of the daemon that answers, or why there is none to send to.
pub fn require_daemon(mimlys: &dyn Mimlys) -> Result<u64, Failure> {
    match read_daemon(mimlys)? {
        DaemonState::Running { pid } => Ok(pid),
        DaemonState::NotRunning => Err(Failure::DaemonNotRunning),
        DaemonState::Busy { .. } => Err(Failure::DaemonBusy),
    }
}

/// After a writing command: `Some(pid)` when a daemon runs under a different pid than the one the
/// command was sent to. Read failures say nothing (`None`): the command's own result stands.
pub fn daemon_changed_under(mimlys: &dyn Mimlys, pid_before: u64) -> Option<u64> {
    match read_daemon(mimlys) {
        Ok(DaemonState::Running { pid } | DaemonState::Busy { pid }) if pid != pid_before => {
            Some(pid)
        }
        _ => None,
    }
}

/// `task show <task> --json`.
///
/// **The document must be about the task that was asked for.** The card's commands pair the
/// followed id with an approval id taken from the document, and a document about another task
/// would pair them wrongly: it is unreadable.
pub fn read_task(mimlys: &dyn Mimlys, task: &MimlysId) -> Result<TaskView, Failure> {
    let document = json_answer(mimlys, &Invocation::TaskShow(task.clone()))?;
    let view = documents::task_view(&document)?;
    if view.task_id != *task {
        return Err(Failure::Unreadable);
    }
    Ok(view)
}

/// `events <task> --json [--since <cursor>]`: the highest position that is new, if any.
fn read_events(
    mimlys: &dyn Mimlys,
    task: &MimlysId,
    since: Option<u64>,
) -> Result<Option<u64>, Failure> {
    let document = json_answer(
        mimlys,
        &Invocation::Events {
            task: task.clone(),
            since,
        },
    )?;
    Ok(documents::highest_event_position(&document)?)
}

// ---------------------------------------------------------------------------------------------
// Starting a task
// ---------------------------------------------------------------------------------------------

/// What follows a task from here on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Following {
    pub view: TaskView,
    /// The highest event position seen, global across tasks.
    pub cursor: u64,
}

/// Why a task that was made is not followed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FollowStop {
    /// `task.scope.root` is not this project's: Tekstide stops, and never answers it (Q12).
    ScopeMismatch { recorded: String },
    /// The task exists, and its first read failed.
    Unreadable(Failure),
}

/// What a start came to.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Start {
    /// **Nothing was sent**: no daemon, or the program could not start. Nothing is recorded.
    NotSent(Failure),
    /// mimlys answered with a refusal, in its own words: **no task was made**.
    Refused(MimlysError),
    /// The command was sent and its result is not known (the deadline passed, the output could not
    /// be read, or the process could not be waited on): **a task may or may not exist**.
    Unknown(Failure),
    /// A task was made.
    Made {
        task: MimlysId,
        follow: Result<Following, FollowStop>,
        /// A daemon with another pid ran after the command: mimlys started it in between.
        daemon_replaced: Option<u64>,
    },
}

/// Start a task in `root` (the project's **canonical** root) with `goal`, served: the daemon holds
/// it, it outlives Tekstide, and mimlys's own commands answer it.
pub fn start_task(mimlys: &dyn Mimlys, root: &str, goal: &str) -> Start {
    let daemon = match require_daemon(mimlys) {
        Ok(pid) => pid,
        Err(failure) => return Start::NotSent(failure),
    };
    let invocation = Invocation::RunDetached {
        root: root.to_owned(),
        goal: goal.to_owned(),
    };
    let done = match mimlys.invoke(&invocation) {
        Ok(done) => done,
        Err(RunError::CannotRun) => return Start::NotSent(Failure::CannotRun),
        Err(other) => return Start::Unknown(other.into()),
    };
    let document = match parse_json(&done.stdout) {
        Ok(document) => document,
        Err(Unreadable) => return Start::Unknown(Failure::Unreadable),
    };
    if let Some(error) = error_document(&document) {
        return Start::Refused(error);
    }
    if done.exit_code != Some(0) {
        return Start::Unknown(Failure::Unreadable);
    }
    let Ok(task) = documents::run_task_id(&document) else {
        return Start::Unknown(Failure::Unreadable);
    };
    let follow = begin_following(mimlys, &task, root);
    let daemon_replaced = daemon_changed_under(mimlys, daemon);
    Start::Made {
        task,
        follow,
        daemon_replaced,
    }
}

/// The first reads of a task that was just made: its events' cursor, then its state, and whether
/// it is this project's.
///
/// **Events first, then `task show`**, the reverse of the order the work order lists them in: a
/// task that was just started goes from `running` to waiting for approval within moments, and an
/// event that arrived between a `task show` and a cursor taken after it would be behind the cursor
/// and never trigger a read. With the cursor first, anything later is newer than it, and the worst
/// case is one read too many.
pub fn begin_following(
    mimlys: &dyn Mimlys,
    task: &MimlysId,
    root: &str,
) -> Result<Following, FollowStop> {
    let cursor = read_events(mimlys, task, None)
        .map_err(FollowStop::Unreadable)?
        .unwrap_or(0);
    let view = read_task(mimlys, task).map_err(FollowStop::Unreadable)?;
    if view.scope_root != root {
        return Err(FollowStop::ScopeMismatch {
            recorded: view.scope_root,
        });
    }
    Ok(Following { view, cursor })
}

// ---------------------------------------------------------------------------------------------
// Following
// ---------------------------------------------------------------------------------------------

/// One poll's answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Polled {
    pub cursor: u64,
    /// `None`: nothing new. `Some`: something changed, and this is `task show` now.
    pub view: Option<TaskView>,
}

/// `events <task> --json --since <cursor>`; an empty answer means nothing changed. Otherwise the
/// cursor moves to the highest position and the task is read again: **the card is always read from
/// `task show`**, never built from events, which lag the store (Q3).
pub fn poll(mimlys: &dyn Mimlys, task: &MimlysId, cursor: u64) -> Result<Polled, Failure> {
    match read_events(mimlys, task, Some(cursor))? {
        None => Ok(Polled { cursor, view: None }),
        Some(position) => Ok(Polled {
            cursor: position.max(cursor),
            view: Some(read_task(mimlys, task)?),
        }),
    }
}

// ---------------------------------------------------------------------------------------------
// Answering (Part 2)
// ---------------------------------------------------------------------------------------------

/// What mimlys said to a decision.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Sent {
    /// It took the decision: exit 0 with a document it could read.
    Applied,
    /// mimlys answered `state`, in either of its forms (review 770, Q4: the request was asked again
    /// under a new id; Q5: someone else decided first): **nothing was decided.**
    DecidedElsewhere,
    /// Any other refusal, in mimlys's words (untrusted: escaped when shown). Nothing was decided.
    Refused(MimlysError),
    /// The program could not be started: **nothing was sent**, and nothing was decided.
    NotRun,
    /// The deadline passed, the output could not be read, or the process could not be waited on:
    /// **Tekstide does not know whether the decision was taken.**
    Unknown(Failure),
}

/// What sending a decision came to, with what the shell needs to show next.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decided {
    pub sent: Sent,
    /// `task show` read again, **only** after [`Sent::DecidedElsewhere`] and [`Sent::Unknown`]: the
    /// card now shows what the task waits for. `None` for every other outcome.
    pub task: Option<Result<TaskView, Failure>>,
    /// A daemon with another pid ran after the command: mimlys started it in between.
    pub daemon_replaced: Option<u64>,
}

/// Send one decision on `approval`, **the full id of the request on screen when the button was
/// pressed**, to the daemon that answered (`daemon`, the pid [`require_daemon`] returned), and read
/// what is needed next. Runs commands one at a time, to their end; the caller runs it on a thread
/// of its own, **after** the `authorized` record is written.
///
/// - exit 0 with a readable document is [`Sent::Applied`];
/// - an error document of kind `state` is [`Sent::DecidedElsewhere`], any other error document
///   [`Sent::Refused`], whatever the exit code;
/// - a deadline, a wait that failed, an output over its cap, or an answer that is not a document
///   mimlys writes is [`Sent::Unknown`]: Tekstide cannot tell whether it was taken.
pub fn send_decision(
    mimlys: &dyn Mimlys,
    daemon: u64,
    task: &MimlysId,
    approval: &MimlysId,
    decision: Decision,
    note: Option<Note>,
) -> Decided {
    let invocation = Invocation::Decide {
        task: task.clone(),
        approval: approval.clone(),
        decision,
        note,
    };
    let sent = match mimlys.invoke(&invocation) {
        Err(RunError::CannotRun) => Sent::NotRun,
        Err(other) => Sent::Unknown(other.into()),
        Ok(done) => match parse_json(&done.stdout) {
            Err(Unreadable) => Sent::Unknown(Failure::Unreadable),
            Ok(document) => match error_document(&document) {
                Some(error) if error.kind == "state" => Sent::DecidedElsewhere,
                Some(error) => Sent::Refused(error),
                None if done.exit_code == Some(0) => Sent::Applied,
                None => Sent::Unknown(Failure::Unreadable),
            },
        },
    };
    let task_now =
        matches!(sent, Sent::DecidedElsewhere | Sent::Unknown(_)).then(|| read_task(mimlys, task));
    let daemon_replaced = match sent {
        // Nothing ran, so no daemon can have been started by it.
        Sent::NotRun => None,
        _ => daemon_changed_under(mimlys, daemon),
    };
    Decided {
        sent,
        task: task_now,
        daemon_replaced,
    }
}

#[cfg(test)]
mod tests;
