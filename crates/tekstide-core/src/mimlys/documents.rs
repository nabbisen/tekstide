//! mimlys's JSON answers, read as untrusted input.
//!
//! **Every reader here has two outcomes only: the thing, or [`Unreadable`].** A field that is
//! missing, or of the wrong type, makes the whole document unreadable; Tekstide never fills a gap
//! with a guess, and never shows half a card. A field Tekstide does not read is ignored, so a
//! newer mimlys that adds one does not break this. **Strings are kept exactly as mimlys gave
//! them**: escaping happens when they are drawn (`super::text`), never here, so what is stored,
//! compared and (in Part 2) sent back is byte-exact.
//!
//! The documents (work order, *Part 1*; mimlys's `cli.md` at tag `0.16.0`; review 770's Q1-Q12):
//! - `daemon status --json`: `{daemon: {running, pid?, answers?}}`;
//! - `status --json`: `{tier, ...}`;
//! - `run --json`: `{task: {task_id, ...}, ...}`;
//! - `task show --json`: `{task: {task_id, goal, state, wait_kind?, scope: {root}},
//!   pending_approval, pending_question, plan, ...}`;
//! - `events --json`: `[{position, record}]`;
//! - an error: `{error: {kind, message, detail}}`, on standard output, with exit code 1.

use serde_json::Value;

use super::MimlysId;

/// "Tekstide could not read this." The caller says so and shows the command that reads it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Unreadable;

/// Parse bytes that mimlys printed. Not UTF-8, not JSON, or empty: unreadable.
pub fn parse_json(bytes: &[u8]) -> Result<Value, Unreadable> {
    serde_json::from_slice(bytes).map_err(|_| Unreadable)
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a Value, Unreadable> {
    value.get(name).ok_or(Unreadable)
}

fn string_field(value: &Value, name: &str) -> Result<String, Unreadable> {
    field(value, name)?
        .as_str()
        .map(str::to_owned)
        .ok_or(Unreadable)
}

fn id_field(value: &Value, name: &str) -> Result<MimlysId, Unreadable> {
    MimlysId::parse(field(value, name)?.as_str().ok_or(Unreadable)?).ok_or(Unreadable)
}

/// `null` is "none"; anything else must be a string.
fn optional_string_field(value: &Value, name: &str) -> Result<Option<String>, Unreadable> {
    match field(value, name)? {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.clone())),
        _ => Err(Unreadable),
    }
}

// ---------------------------------------------------------------------------------------------
// An error
// ---------------------------------------------------------------------------------------------

/// `{"error": {"kind", "message", "detail"}}`: mimlys refused. `kind` is one of its fixed words
/// (`invalid_request`, `not_found`, `state`, `denied`, `conflict`, `unavailable`, `interrupted`,
/// `internal`) but is kept as written. **`message` is mimlys's, untrusted**: escaped when shown.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MimlysError {
    pub kind: String,
    pub message: String,
}

/// The error document, if that is what `value` is.
pub fn error_document(value: &Value) -> Option<MimlysError> {
    let error = value.get("error")?;
    Some(MimlysError {
        kind: error.get("kind")?.as_str()?.to_owned(),
        message: error.get("message")?.as_str()?.to_owned(),
    })
}

// ---------------------------------------------------------------------------------------------
// The daemon
// ---------------------------------------------------------------------------------------------

/// What `daemon status --json` says. **That command only reads, and never starts a daemon.**
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DaemonState {
    /// `{daemon: {running: false}}`.
    NotRunning,
    /// Running and answering (`answers` absent, or true).
    Running { pid: u64 },
    /// `answers: false`: it holds the store and does not answer; it is starting or ending.
    Busy { pid: u64 },
}

pub fn daemon_state(document: &Value) -> Result<DaemonState, Unreadable> {
    let daemon = field(document, "daemon")?;
    let running = field(daemon, "running")?.as_bool().ok_or(Unreadable)?;
    if !running {
        return Ok(DaemonState::NotRunning);
    }
    let pid = field(daemon, "pid")?.as_u64().ok_or(Unreadable)?;
    match daemon.get("answers") {
        None => Ok(DaemonState::Running { pid }),
        Some(Value::Bool(true)) => Ok(DaemonState::Running { pid }),
        Some(Value::Bool(false)) => Ok(DaemonState::Busy { pid }),
        Some(_) => Err(Unreadable),
    }
}

// ---------------------------------------------------------------------------------------------
// status
// ---------------------------------------------------------------------------------------------

/// `status --json`'s `tier`: `"full"`, or a lesser one (`"core"` when the worker is missing and
/// every clause is unavailable; review 770 P1b). **Kept as written**: only `"full"` is "full".
pub fn status_tier(document: &Value) -> Result<String, Unreadable> {
    string_field(document, "tier")
}

// ---------------------------------------------------------------------------------------------
// A task
// ---------------------------------------------------------------------------------------------

/// A task's state word, and whether this release knows it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Word {
    pub word: String,
    pub known: bool,
}

const KNOWN_STATES: [&str; 9] = [
    "created",
    "running",
    "waiting_user",
    "paused",
    "halted",
    "recovering",
    "completed",
    "failed",
    "cancelled",
];

impl Word {
    fn state(word: String) -> Self {
        let known = KNOWN_STATES.contains(&word.as_str());
        Self { word, known }
    }

    /// `completed`, `failed` or `cancelled`: nothing more will happen to the task. (`halted` and
    /// `paused` are not: mimlys's own commands can set a task running again.)
    pub fn is_terminal(&self) -> bool {
        matches!(self.word.as_str(), "completed" | "failed" | "cancelled")
    }
}

/// What a task waits for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Waiting {
    /// Not `waiting_user`.
    Nothing,
    /// `wait_kind: approval`. `None`: the request could not be read, or is not pending any more
    /// in the document (events lag the store; the next read has it).
    Approval(Option<ApprovalCard>),
    /// `wait_kind: plan` (Q9: `pending_approval` is null and the document has a `plan`).
    Plan(Option<Plan>),
    /// `wait_kind: question`.
    Question(Option<Question>),
    /// A wait kind this release does not know, as written.
    Unknown(String),
}

impl Waiting {
    /// Anything the task is waiting for the user to answer.
    pub fn waits(&self) -> bool {
        !matches!(self, Waiting::Nothing)
    }
}

/// One argument of the action, in full (`task show`'s `pending_approval.arguments`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Argument {
    pub name: String,
    pub value: String,
    pub resolved: Option<String>,
}

/// One row of mimlys's own rendering of the request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RenderedLine {
    pub label: String,
    pub value: String,
}

/// mimlys's approval request, from `pending_approval`. **Everything is mimlys's text and none of
/// it is trusted:** see the module doc.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovalCard {
    /// **The full id**, which a decision sends back (Part 2).
    pub approval_id: MimlysId,
    pub rendered: Vec<RenderedLine>,
    pub arguments: Vec<Argument>,
    /// The model's own words, untrusted. `None` when it gave none.
    pub model_reason: Option<String>,
}

/// A plan a plan-first task waits for (`plan`, Q9). Tekstide never asks for plan-first.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Plan {
    pub version: u64,
    pub steps: Vec<String>,
}

/// A question the model asked (`pending_question`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Question {
    pub text: String,
}

/// `task show --json`, as much of it as Tekstide reads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TaskView {
    pub task_id: MimlysId,
    pub goal: String,
    pub state: Word,
    pub waiting: Waiting,
    /// `task.scope.root`: what mimlys recorded for the task, canonical (Q12). Compared with the
    /// project's canonical root before anything is answered.
    pub scope_root: String,
}

pub fn task_view(document: &Value) -> Result<TaskView, Unreadable> {
    let task = field(document, "task")?;
    let task_id = id_field(task, "task_id")?;
    let goal = string_field(task, "goal")?;
    let state = Word::state(string_field(task, "state")?);
    let scope_root = string_field(field(task, "scope")?, "root")?;

    let waiting = if state.word == "waiting_user" {
        match string_field(task, "wait_kind")?.as_str() {
            "approval" => Waiting::Approval(pending_approval(document)?),
            "plan" => Waiting::Plan(plan(document)?),
            "question" => Waiting::Question(question(document)?),
            other => Waiting::Unknown(other.to_owned()),
        }
    } else {
        Waiting::Nothing
    };
    Ok(TaskView {
        task_id,
        goal,
        state,
        waiting,
        scope_root,
    })
}

/// `Ok(None)`: there is none (null, or not `pending`). `Err`: there is one and it cannot be read.
fn pending_approval(document: &Value) -> Result<Option<ApprovalCard>, Unreadable> {
    let request = match field(document, "pending_approval")? {
        Value::Null => return Ok(None),
        request @ Value::Object(_) => request,
        _ => return Err(Unreadable),
    };
    if string_field(request, "status")? != "pending" {
        return Ok(None);
    }
    let approval_id = id_field(request, "approval_id")?;
    let mut rendered = Vec::new();
    let lines = field(field(request, "rendered")?, "lines")?
        .as_array()
        .ok_or(Unreadable)?;
    for line in lines {
        rendered.push(RenderedLine {
            label: string_field(line, "label")?,
            value: string_field(line, "value")?,
        });
    }
    let mut arguments = Vec::new();
    for argument in field(request, "arguments")?.as_array().ok_or(Unreadable)? {
        arguments.push(Argument {
            name: string_field(argument, "name")?,
            value: string_field(argument, "value")?,
            resolved: match argument.get("resolved") {
                None | Some(Value::Null) => None,
                Some(Value::String(text)) => Some(text.clone()),
                Some(_) => return Err(Unreadable),
            },
        });
    }
    let model_reason = optional_string_field(request, "model_reason")?;
    Ok(Some(ApprovalCard {
        approval_id,
        rendered,
        arguments,
        model_reason,
    }))
}

fn plan(document: &Value) -> Result<Option<Plan>, Unreadable> {
    let plan = match field(document, "plan")? {
        Value::Null => return Ok(None),
        plan @ Value::Object(_) => plan,
        _ => return Err(Unreadable),
    };
    let version = field(plan, "version")?.as_u64().ok_or(Unreadable)?;
    let mut steps = Vec::new();
    for step in field(plan, "steps")?.as_array().ok_or(Unreadable)? {
        steps.push(step.as_str().ok_or(Unreadable)?.to_owned());
    }
    Ok(Some(Plan { version, steps }))
}

fn question(document: &Value) -> Result<Option<Question>, Unreadable> {
    let question = match field(document, "pending_question")? {
        Value::Null => return Ok(None),
        question @ Value::Object(_) => question,
        _ => return Err(Unreadable),
    };
    Ok(Some(Question {
        text: string_field(question, "text")?,
    }))
}

// ---------------------------------------------------------------------------------------------
// run
// ---------------------------------------------------------------------------------------------

/// `run --json`'s `task.task_id`, shape-checked. (`run` prints the task document, not the card:
/// Q1. The card is read from `task show`.)
pub fn run_task_id(document: &Value) -> Result<MimlysId, Unreadable> {
    id_field(field(document, "task")?, "task_id")
}

// ---------------------------------------------------------------------------------------------
// events
// ---------------------------------------------------------------------------------------------

/// `events --json`: `[{position, record}]`. The highest `position`, or `None` for `[]` (and `[]`
/// is what a poll with nothing new answers: exit 0). Positions are global across tasks.
pub fn highest_event_position(document: &Value) -> Result<Option<u64>, Unreadable> {
    let events = document.as_array().ok_or(Unreadable)?;
    let mut highest = None;
    for event in events {
        let position = field(event, "position")?.as_u64().ok_or(Unreadable)?;
        highest = Some(highest.map_or(position, |h: u64| h.max(position)));
    }
    Ok(highest)
}

#[cfg(test)]
mod tests;
