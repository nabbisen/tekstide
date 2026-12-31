//! **RFC-082 slice A: mimlys's questions in Tekstide, seen (Part 1, review 772) and answered
//! (Part 2, review 773).**
//!
//! Tekstide starts a mimlys task (served: the task belongs to mimlys's daemon and outlives
//! Tekstide), follows it, and shows the question it waits on, with the commands that answer it,
//! each with a *Copy* button. **Part 2:** in a trusted project the card's own buttons answer an
//! approval request (*Approve*, *Reject*, *Reject and halt*, with an optional note), and Tekstide
//! records the decision. Plans and questions are not answered from Tekstide.
//!
//! What this module decides, and what it leaves to `tekstide_core::mimlys`:
//! - **core** runs commands, parses mimlys's answers, escapes, and shapes the commands. It blocks;
//!   nothing in it draws.
//! - **here** is the state (in memory only, per open project), the surface, the three dialogs (the
//!   first-use confirmation, the *Start a task…* form, the card), the two-second follow tick, and
//!   the audit row. Every command runs on a thread of its own: **nothing here waits on mimlys.**
//!
//! **Opening the surface runs nothing.** The first time in a session, nothing runs until *Start a
//! task…*; then the first-use confirmation, then the version, the tier and the daemon, each refusal
//! shown and nothing further run.

use super::*;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tekstide_core::audit::{AuditReference, MimlysDecisionKind, MimlysDecisionResult};
use tekstide_core::config::MimlysSettings;
use tekstide_core::domain::AuditOperationId;
use tekstide_core::mimlys::MimlysId;
use tekstide_core::mimlys::card::{CommandPrefix, ShownCommand};
use tekstide_core::mimlys::decision::{Decision, NOTE_MAX, Note, NoteProblem, code_points};
use tekstide_core::mimlys::documents::{TaskView, Waiting, Word};
use tekstide_core::mimlys::program::{ProgramError, ProgramRequest, resolve, utf8_path};
use tekstide_core::mimlys::runner::{Mimlys, Process, process_environment};
use tekstide_core::mimlys::steps::{self, Decided, Failure, FollowStop, Polled, Sent, Start};
use tekstide_core::mimlys::text as mtext;
use tekstide_core::mimlys::version::Version;
use tekstide_core::project::{ProjectId, WorkspaceTrust};

/// The follow tick: one `events` command per followed task, while the project follows any.
pub(super) const FOLLOW_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// The longest goal mimlys takes, in characters.
pub(super) const GOAL_MAX_CHARS: usize = 32_000;
/// What the field holds at most: a little past the limit, so that *too long* can be said.
const GOAL_FIELD_CAP: usize = GOAL_MAX_CHARS + 1_000;
/// A goal in the list is cut to this many drawn characters.
const GOAL_LIST_CHARS: usize = 60;

pub(crate) type Runner = Arc<dyn Mimlys + Send + Sync>;

/// How the program is made: a seam, so a test gives a fake and no test starts a process. The real
/// one resolves `[mimlys] command` and builds the runner with the environment of this process.
pub(crate) type Factory =
    Arc<dyn Fn(&MimlysSettings) -> Result<(Runner, PathBuf), ProgramError> + Send + Sync>;

pub(super) fn real_factory(settings: &MimlysSettings) -> Result<(Runner, PathBuf), ProgramError> {
    let program = resolve(&ProgramRequest::from_settings(settings))?;
    let runner: Runner = Arc::new(Process::new(
        program.clone(),
        settings.config.clone(),
        process_environment(),
    ));
    Ok((runner, program))
}

// ---------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------

/// Why Tekstide no longer follows a task.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Stop {
    /// `completed`, `failed` or `cancelled`.
    Finished,
    /// The configuration changed or removed `[mimlys]`.
    ConfigChanged,
    /// mimlys recorded the task for another folder (its words, untrusted).
    ScopeMismatch(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Follow {
    Active,
    Stopped(Stop),
}

/// One task Tekstide started here, as it last read it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TaskEntry {
    pub(crate) id: MimlysId,
    /// The goal as the user typed it (the task's own, once read).
    pub(crate) goal: String,
    /// `None` until a read succeeded.
    pub(crate) state: Option<Word>,
    pub(crate) waiting: Waiting,
    /// The highest event position seen.
    pub(crate) cursor: u64,
    pub(crate) follow: Follow,
    /// The last command about this task failed, and how.
    pub(crate) last_failure: Option<Failure>,
    /// The request on screen was replaced by a new one while the user could have seen the first.
    pub(crate) asked_again: bool,
    /// One-shot: the open card's focus goes back to its first control, once, when the request was
    /// replaced. (`asked_again` stays, to say so on the card, until the user opens it again.)
    pub(crate) focus_reset: bool,
    /// What the card says about the last decision pressed on it (Part 2).
    pub(crate) decision: Option<DecisionLine>,
}

/// What the card says about a decision: which request it was for, and how it went.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DecisionLine {
    /// The full id of the request the decision was **sent for**.
    pub(crate) approval: MimlysId,
    pub(crate) status: DecisionStatus,
    /// mimlys started a daemon while the decision was sent (the pid of the new one).
    pub(crate) daemon_replaced: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum DecisionStatus {
    /// On a thread: the buttons are off.
    Sending(Decision),
    /// mimlys took it.
    Done(Decision),
    /// mimlys answered `state`: nothing was decided.
    Elsewhere,
    /// The deadline passed, or the answer could not be read: Tekstide does not know.
    Unknown,
    /// Tekstide's record of the decision could not be written, so **nothing was sent**.
    NotRecorded,
    /// Any other line the surface has (the daemon's, mimlys's refusal, no trust): nothing was
    /// decided.
    Said(Notice),
}

impl TaskEntry {
    fn active(&self) -> bool {
        self.follow == Follow::Active
    }

    fn waits(&self) -> bool {
        self.active() && self.waiting.waits()
    }

    fn approval_id(&self) -> Option<&MimlysId> {
        match &self.waiting {
            Waiting::Approval(Some(card)) => Some(&card.approval_id),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ProjectTasks {
    /// Newest first.
    pub(crate) tasks: Vec<TaskEntry>,
    /// The row with the `>`: a task, or (one past the last) the *Start a task…* button.
    pub(crate) highlight: usize,
    pub(crate) notice: Option<Notice>,
}

/// A line the surface says about the last thing that was tried.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Notice {
    Untrusted,
    NotFoundInDirectories {
        command: String,
        searched: String,
    },
    NotFoundAtPath {
        command: String,
    },
    VersionRefused {
        command: String,
        found: String,
    },
    VersionUnreadable {
        command: String,
        output: String,
    },
    DaemonNotRunning,
    DaemonBusy,
    DaemonReplaced {
        pid: u64,
    },
    Refused {
        message: String,
    },
    TimedOut {
        seconds: u64,
    },
    Unreadable {
        command: String,
    },
    /// A path Tekstide would have to change to give it to mimlys (not valid UTF-8).
    PathNotUtf8 {
        path: String,
    },
    /// The task is not followed any more: the configuration changed (Part 2: said on the card, where
    /// a decision was refused for it).
    Unfollowed,
}

/// The session's mimlys state. **In memory only**: closing the project, or quitting, forgets it.
pub(crate) struct Shell {
    /// `[mimlys]` as last seen, to tell when a reload changed it.
    configured: Option<MimlysSettings>,
    /// The first-use confirmation was given this session for the `[mimlys]` in force.
    confirmed: bool,
    /// Read once per session, and again after a reload that changes `[mimlys]`.
    version: Option<Version>,
    /// The resolved program (valid UTF-8, see `program::resolve`), for the commands the card shows.
    program: Option<String>,
    runner: Option<Runner>,
    /// A preflight or a start is on a thread: one at a time.
    busy: bool,
    /// Tasks with a poll on a thread: one command at a time per task.
    polling: HashSet<(ProjectId, MimlysId)>,
    /// **The one decision in flight** (Part 2): its project and task. While it is `Some`, every
    /// decision button is off, whichever card it is on.
    deciding: Option<(ProjectId, MimlysId)>,
    pub(crate) projects: HashMap<ProjectId, ProjectTasks>,
    pub(crate) factory: Factory,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            configured: None,
            confirmed: false,
            version: None,
            program: None,
            runner: None,
            busy: false,
            polling: HashSet::new(),
            deciding: None,
            projects: HashMap::new(),
            factory: Arc::new(real_factory),
        }
    }
}

impl Shell {
    /// Whether any task is followed: the follow tick exists only while this is true.
    pub(crate) fn follows_anything(&self) -> bool {
        self.projects
            .values()
            .any(|project| project.tasks.iter().any(TaskEntry::active))
    }

    pub(crate) fn tasks(&self, project: &ProjectId) -> &[TaskEntry] {
        self.projects
            .get(project)
            .map_or(&[][..], |tasks| tasks.tasks.as_slice())
    }

    /// Followed tasks of `project` that wait for the user.
    pub(crate) fn waiting_count(&self, project: &ProjectId) -> u32 {
        let count = self
            .tasks(project)
            .iter()
            .filter(|task| task.waits())
            .count();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    /// The tasks Tekstide follows and that wait for the user, over every open project: what the
    /// quit question's one line counts.
    pub(crate) fn followed_total(&self) -> u32 {
        let count: usize = self
            .projects
            .values()
            .map(|project| project.tasks.iter().filter(|task| task.active()).count())
            .sum();
        u32::try_from(count).unwrap_or(u32::MAX)
    }

    #[cfg(test)]
    pub(crate) fn version(&self) -> Option<Version> {
        self.version
    }

    #[cfg(test)]
    pub(crate) fn has_runner(&self) -> bool {
        self.runner.is_some()
    }

    #[cfg(test)]
    pub(crate) fn program(&self) -> Option<&str> {
        self.program.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn busy(&self) -> bool {
        self.busy
    }

    /// Whether a decision is on a thread.
    pub(crate) fn deciding(&self) -> bool {
        self.deciding.is_some()
    }

    #[cfg(test)]
    pub(crate) fn runner(&self) -> Option<Runner> {
        self.runner.clone()
    }

    /// A project was closed: what was followed for it is forgotten.
    pub(crate) fn forget_project(&mut self, project: &ProjectId) {
        self.projects.remove(project);
        self.polling.retain(|(id, _)| id != project);
        // A decision already on a thread still ends in its closing row; what the card would have
        // said is forgotten with the project.
    }

    #[cfg(test)]
    pub(crate) fn set_factory_for_test(&mut self, factory: Factory) {
        self.factory = factory;
    }
}

// ---------------------------------------------------------------------------------------------
// The dialogs
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ConfirmFocus {
    Run,
    Cancel,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum StartFocus {
    Goal,
    Start,
    Cancel,
}

impl StartFocus {
    fn next(self) -> Self {
        match self {
            Self::Goal => Self::Start,
            Self::Start => Self::Cancel,
            Self::Cancel => Self::Goal,
        }
    }

    fn previous(self) -> Self {
        match self {
            Self::Goal => Self::Cancel,
            Self::Start => Self::Goal,
            Self::Cancel => Self::Start,
        }
    }
}

/// The three dialogs of this surface. One `ModalContent` variant holds them, so that
/// `state.modal` stays the one value modal exclusivity gates on.
#[derive(Clone, Debug)]
pub(crate) enum MimlysModal {
    /// First use this session: names the program and the file that named it.
    Confirm { focus: ConfirmFocus },
    /// *Start a task…*: one goal field.
    Start {
        goal: String,
        focus: StartFocus,
        /// mimlys's `tier` when it is not `full`.
        tier: Option<String>,
    },
    /// A followed task's request, with the commands that answer it, and (Part 2, a trusted project)
    /// a note field and the three decision buttons. `focus` is a control of the card as drawn now.
    Card {
        task: MimlysId,
        focus: CardFocus,
        /// The note being typed (Part 2). Never cut: over the limit, the buttons are off.
        note: String,
    },
}

/// A control of the card. The order they are reached in is [`card_controls`]'s.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CardFocus {
    /// The note field. **Where focus starts**, and where it goes back to when the request is
    /// replaced: never on a decision.
    Note,
    Decide(Decision),
    /// A *Copy* button, by command index.
    Copy(usize),
    /// *Close* (*Cancel* when the card has decisions).
    Close,
}

impl MimlysModal {
    /// A dialog that takes typed text: the modal key map has a text path for it. A card takes text
    /// only while focus is on its note field.
    pub(crate) fn takes_text(&self) -> bool {
        matches!(
            self,
            MimlysModal::Start { .. }
                | MimlysModal::Card {
                    focus: CardFocus::Note,
                    ..
                }
        )
    }
}

// ---------------------------------------------------------------------------------------------
// What a thread returns
// ---------------------------------------------------------------------------------------------

/// What the first-time sequence found (version, tier, daemon).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Checked {
    version: Version,
    tier: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Preflighted {
    project: ProjectId,
    /// The `[mimlys]` this ran with: an answer for settings no longer in force is dropped.
    settings: MimlysSettings,
    program: Result<PathBuf, ProgramError>,
    checked: Result<Checked, Failure>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StartDone {
    project: ProjectId,
    goal: String,
    start: Start,
}

/// The first half of sending a decision: the daemon, read before anything is written or sent.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DaemonChecked {
    project: ProjectId,
    task: MimlysId,
    /// **The full id of the request on screen when the button was pressed.**
    approval: MimlysId,
    decision: Decision,
    note: Option<Note>,
    /// The `[mimlys]` this ran with: a result for settings no longer in force sends nothing.
    settings: MimlysSettings,
    daemon: Result<u64, Failure>,
}

/// The second half: what mimlys said, after the `authorized` row was written.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DecisionDone {
    project: ProjectId,
    task: MimlysId,
    approval: MimlysId,
    decision: Decision,
    /// The `authorized` row's operation and the request it names; `None` for a reject whose row
    /// could not be written (it was sent all the same, and no closing row is attempted).
    operation: Option<(AuditOperationId, AuditReference)>,
    decided: Decided,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PollDone {
    project: ProjectId,
    task: MimlysId,
    result: Result<Polled, Failure>,
}

/// Runs `work` on a thread of its own and resolves to what it returned (`None` if no thread could
/// be made). **The thread is made when the task is first polled**, never when it is built.
fn on_a_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
    wrap: fn(Option<T>) -> Message,
) -> Task<Message> {
    Task::perform(
        async move {
            let (sender, receiver) = iced::futures::channel::oneshot::channel();
            let _ = std::thread::Builder::new()
                .name("tekstide-mimlys".to_owned())
                .spawn(move || {
                    let _ = sender.send(work());
                });
            receiver.await.ok()
        },
        wrap,
    )
}

// ---------------------------------------------------------------------------------------------
// Configuration
// ---------------------------------------------------------------------------------------------

/// `[mimlys]` as the store holds it now.
pub(super) fn settings(state: &State) -> Option<MimlysSettings> {
    state
        .configuration
        .store
        .as_ref()
        .and_then(|store| store.current().mimlys.clone())
}

/// Called wherever the settings in force may have changed (a reload, a confirmed increase), and
/// before every action: **a reload that changes or removes `[mimlys]` stops following every task**
/// and re-arms the first-use confirmation, the version and the program.
pub(super) fn sync_configuration(state: &mut State) {
    let now = settings(state);
    if state.mimlys.configured == now {
        return;
    }
    let first_sight = state.mimlys.configured.is_none() && state.mimlys.projects.is_empty();
    state.mimlys.configured = now;
    state.mimlys.confirmed = false;
    state.mimlys.version = None;
    state.mimlys.program = None;
    state.mimlys.runner = None;
    if first_sight {
        return;
    }
    let mut touched = Vec::new();
    for (project, tasks) in &mut state.mimlys.projects {
        for task in &mut tasks.tasks {
            if task.follow == Follow::Active {
                task.follow = Follow::Stopped(Stop::ConfigChanged);
            }
        }
        touched.push(project.clone());
    }
    state.mimlys.polling.clear();
    for project in touched {
        refresh_counts(state, &project);
    }
}

/// Puts the number of waiting followed tasks where the board reads it: `None` when `[mimlys]` is
/// not set (nothing is followed, nothing is counted).
pub(super) fn refresh_counts(state: &mut State, project_id: &ProjectId) {
    let counted = state
        .mimlys
        .configured
        .is_some()
        .then(|| state.mimlys.waiting_count(project_id));
    if let Some(project) = state.app_shell.state_mut().project_mut(project_id) {
        project.set_mimlys_waiting(counted);
    }
}

// ---------------------------------------------------------------------------------------------
// Opening, and starting
// ---------------------------------------------------------------------------------------------

fn active_project_id(state: &State) -> Option<ProjectId> {
    state
        .app_shell
        .state()
        .active_project()
        .map(|p| p.id().clone())
}

/// Review 776 (F18 Group A): mimlys's *"This project isn't trusted yet"* names a condition, and goes
/// when the project is trusted (`notices::remove_ended` calls this after every message). It reads
/// the test the refusal itself used, [`project_is_trusted`]. mimlys's other notices (the daemon, a
/// program that was not found) are outside Tekstide: they stay, as the events of their attempt.
pub(super) fn remove_ended_untrusted_notices(state: &mut State) {
    let trusted: Vec<ProjectId> = state
        .mimlys
        .projects
        .iter()
        .filter(|(_, tasks)| matches!(tasks.notice, Some(Notice::Untrusted)))
        .map(|(id, _)| id.clone())
        .filter(|id| project_is_trusted(state, id))
        .collect();
    for id in trusted {
        if let Some(tasks) = state.mimlys.projects.get_mut(&id) {
            tasks.notice = None;
        }
    }
}

fn project_is_trusted(state: &State, id: &ProjectId) -> bool {
    state
        .app_shell
        .state()
        .project(id)
        .is_some_and(|project| project.trust_state() == WorkspaceTrust::Trusted)
}

fn canonical_root(state: &State, id: &ProjectId) -> Option<PathBuf> {
    state
        .app_shell
        .state()
        .project(id)
        .map(|project| project.canonical_root_path().clone())
}

fn set_notice(state: &mut State, project: &ProjectId, notice: Option<Notice>) {
    state
        .mimlys
        .projects
        .entry(project.clone())
        .or_default()
        .notice = notice;
}

/// *Start a task…*: **nothing runs before this**. Refuses without trust; asks first the first time
/// in a session; then checks the version, the tier and the daemon.
pub(super) fn begin_start(state: &mut State) -> Task<Message> {
    sync_configuration(state);
    if state.modal.is_some() || state.mimlys.busy {
        return Task::none();
    }
    let Some(project) = active_project_id(state) else {
        return Task::none();
    };
    if settings(state).is_none() {
        return Task::none();
    }
    // Starting needs a trusted project.
    if !project_is_trusted(state, &project) {
        set_notice(state, &project, Some(Notice::Untrusted));
        return Task::none();
    }
    // The root is given to mimlys as text: refused, with nothing run, when that would change it.
    if let Some(root) = canonical_root(state, &project)
        && let Err(not_utf8) = utf8_path(&root)
    {
        set_notice(
            state,
            &project,
            Some(Notice::PathNotUtf8 {
                path: not_utf8.lossy,
            }),
        );
        return Task::none();
    }
    set_notice(state, &project, None);
    if !state.mimlys.confirmed {
        state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Confirm {
            // Defaults to declining, like every dialog that names a program.
            focus: ConfirmFocus::Cancel,
        })));
        return Task::none();
    }
    preflight(state, project)
}

/// Version (once per session), tier, daemon: on a thread; each refusal is shown and nothing
/// further runs.
fn preflight(state: &mut State, project: ProjectId) -> Task<Message> {
    let Some(settings) = settings(state) else {
        return Task::none();
    };
    state.mimlys.busy = true;
    let factory = state.mimlys.factory.clone();
    let known_version = state.mimlys.version;
    on_a_thread(
        move || run_preflight(&factory, &settings, known_version, project),
        Message::MimlysPreflightFinished,
    )
}

/// The work of the first-time sequence, on whatever thread calls it (a test calls it on its own).
pub(crate) fn run_preflight(
    factory: &Factory,
    settings: &MimlysSettings,
    known_version: Option<Version>,
    project: ProjectId,
) -> Preflighted {
    let (runner, program) = match factory(settings) {
        Ok(made) => made,
        Err(error) => {
            return Preflighted {
                project,
                settings: settings.clone(),
                program: Err(error),
                checked: Err(Failure::CannotRun),
            };
        }
    };
    let checked = (|| {
        let version = match known_version {
            Some(version) => version,
            None => steps::read_version(&*runner)?,
        };
        let tier = steps::read_tier(&*runner)?;
        // The daemon is read now so that its refusal comes before a goal is typed; the start
        // reads it again before it sends anything.
        steps::require_daemon(&*runner)?;
        Ok(Checked { version, tier })
    })();
    Preflighted {
        project,
        settings: settings.clone(),
        program: Ok(program),
        checked,
    }
}

pub(super) fn preflight_finished(state: &mut State, done: Option<Preflighted>) -> Task<Message> {
    state.mimlys.busy = false;
    let Some(done) = done else {
        return Task::none();
    };
    sync_configuration(state);
    let project = done.project.clone();
    if state.app_shell.state().project(&project).is_none() {
        return Task::none();
    }
    // An answer for settings that are no longer in force is dropped whole (no program, no runner,
    // no dialog): the first-use confirmation was given for those settings, not these. A changed
    // `[mimlys]` has re-armed the confirmation; a removed one is said by the surface itself.
    if settings(state).as_ref() != Some(&done.settings) || !state.mimlys.confirmed {
        return Task::none();
    }
    let program = match done.program {
        Ok(program) => program,
        Err(error) => {
            let notice = match error {
                ProgramError::NotFoundInDirectories { command, searched } => {
                    Notice::NotFoundInDirectories {
                        command,
                        searched: searched
                            .iter()
                            .map(|path| path.display().to_string())
                            .collect::<Vec<_>>()
                            .join(", "),
                    }
                }
                ProgramError::NotRunnableAt { path } => Notice::NotFoundAtPath {
                    command: path.display().to_string(),
                },
                ProgramError::NotUtf8 { lossy } => Notice::PathNotUtf8 { path: lossy },
            };
            set_notice(state, &project, Some(notice));
            return Task::none();
        }
    };
    let Ok(program) = utf8_path(&program).map(str::to_owned) else {
        // `resolve` already refused this; kept so that no path is ever converted lossily.
        set_notice(
            state,
            &project,
            Some(Notice::PathNotUtf8 {
                path: program.to_string_lossy().into_owned(),
            }),
        );
        return Task::none();
    };
    state.mimlys.program = Some(program);
    match done.checked {
        Err(failure) => {
            let notice = notice_for(state, &failure);
            set_notice(state, &project, Some(notice));
            Task::none()
        }
        Ok(checked) => {
            state.mimlys.version = Some(checked.version);
            // The runner is rebuilt for the commands that follow; the factory is cheap.
            if let Some(settings) = settings(state)
                && let Ok((runner, _)) = (state.mimlys.factory)(&settings)
            {
                state.mimlys.runner = Some(runner);
            }
            if state.modal.is_none() {
                let tier = (checked.tier != "full").then_some(checked.tier);
                state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Start {
                    goal: String::new(),
                    focus: StartFocus::Goal,
                    tier,
                })));
            }
            Task::none()
        }
    }
}

/// The notice a failure is shown as.
fn notice_for(state: &State, failure: &Failure) -> Notice {
    let prefix = command_prefix(state);
    let program = program_display(state);
    match failure {
        Failure::CannotRun => Notice::NotFoundAtPath { command: program },
        Failure::TimedOut { seconds } => Notice::TimedOut { seconds: *seconds },
        Failure::Unwaitable | Failure::TooLarge | Failure::Unreadable => Notice::Unreadable {
            command: prefix.task_list().text().to_owned(),
        },
        Failure::Refused(error) => Notice::Refused {
            message: error.message.clone(),
        },
        Failure::VersionRefused { found } => Notice::VersionRefused {
            command: program,
            found: found.to_string(),
        },
        Failure::VersionUnreadable { output } => Notice::VersionUnreadable {
            command: program,
            output: output.clone(),
        },
        Failure::DaemonNotRunning => Notice::DaemonNotRunning,
        Failure::DaemonBusy => Notice::DaemonBusy,
    }
}

/// The program as the notices name it: the resolved path once known, else what was configured.
fn program_display(state: &State) -> String {
    match (&state.mimlys.program, state.mimlys.configured.as_ref()) {
        (Some(program), _) => program.clone(),
        (None, Some(settings)) => settings.command.clone(),
        (None, None) => "mimlys".to_owned(),
    }
}

/// The first part of every command the card shows.
pub(super) fn command_prefix(state: &State) -> CommandPrefix {
    let configured = state.mimlys.configured.as_ref();
    let program = state.mimlys.program.clone().unwrap_or_else(|| {
        configured
            .map_or("mimlys", |s| s.command.as_str())
            .to_owned()
    });
    CommandPrefix::new(&program, configured.and_then(|s| s.config.as_deref()))
}

/// The confirmation's *Run it*.
fn confirm_run(state: &mut State) -> Task<Message> {
    state.mimlys.confirmed = true;
    let Some(project) = active_project_id(state) else {
        return Task::none();
    };
    preflight(state, project)
}

/// The goal as mimlys will be given it, or why not.
fn goal_problem(goal: &str) -> Option<GoalProblem> {
    if goal.is_empty() {
        return Some(GoalProblem::Empty);
    }
    if goal.contains('\0') {
        return Some(GoalProblem::Nul);
    }
    if goal.chars().count() > GOAL_MAX_CHARS {
        return Some(GoalProblem::TooLong);
    }
    None
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum GoalProblem {
    Empty,
    Nul,
    TooLong,
}

fn submit_start(state: &mut State, goal: String) -> Task<Message> {
    if goal_problem(&goal).is_some() {
        // Keep the dialog as it is: the line under the field says why.
        return Task::none();
    }
    // What the dialog saw when it opened may no longer hold: check again before anything is sent,
    // and **never close with nothing said**.
    sync_configuration(state);
    let Some(project) = active_project_id(state) else {
        return Task::none();
    };
    if settings(state).is_none() {
        // The surface says `mimlys-not-set-up`.
        return Task::none();
    }
    if !project_is_trusted(state, &project) {
        set_notice(state, &project, Some(Notice::Untrusted));
        return Task::none();
    }
    let Some(runner) = state.mimlys.runner.clone() else {
        // The settings changed under the dialog: the confirmation is asked again.
        return begin_start(state);
    };
    let Some(root) = canonical_root(state, &project) else {
        return Task::none();
    };
    let root = match utf8_path(&root) {
        Ok(root) => root.to_owned(),
        Err(not_utf8) => {
            set_notice(
                state,
                &project,
                Some(Notice::PathNotUtf8 {
                    path: not_utf8.lossy,
                }),
            );
            return Task::none();
        }
    };
    state.mimlys.busy = true;
    let goal_sent = goal.clone();
    on_a_thread(
        move || run_start(&*runner, project, &root, goal_sent),
        Message::MimlysStartFinished,
    )
}

/// The work of a start, on whatever thread calls it.
pub(crate) fn run_start(
    runner: &dyn Mimlys,
    project: ProjectId,
    root: &str,
    goal: String,
) -> StartDone {
    StartDone {
        project,
        start: steps::start_task(runner, root, &goal),
        goal,
    }
}

pub(super) fn start_finished(state: &mut State, done: Option<StartDone>) -> Task<Message> {
    state.mimlys.busy = false;
    let Some(done) = done else {
        return Task::none();
    };
    let StartDone {
        project,
        goal,
        start,
    } = done;
    if state.app_shell.state().project(&project).is_none() {
        return Task::none();
    }
    sync_configuration(state);
    use tekstide_core::audit::MimlysStartResult;
    match start {
        Start::NotSent(failure) => {
            let notice = notice_for(state, &failure);
            set_notice(state, &project, Some(notice));
        }
        Start::Refused(error) => {
            set_notice(
                state,
                &project,
                Some(Notice::Refused {
                    message: error.message,
                }),
            );
            record_start(state, &project, MimlysStartResult::Refused);
        }
        Start::Unknown(failure) => {
            let notice = notice_for(state, &failure);
            set_notice(state, &project, Some(notice));
            record_start(state, &project, MimlysStartResult::OutcomeUnknown);
        }
        Start::Made {
            task,
            follow,
            daemon_replaced,
        } => {
            let mut entry = TaskEntry {
                id: task.clone(),
                goal,
                state: None,
                waiting: Waiting::Nothing,
                cursor: 0,
                follow: Follow::Active,
                last_failure: None,
                asked_again: false,
                focus_reset: false,
                decision: None,
            };
            match follow {
                Ok(following) => apply_view(&mut entry, following.view, following.cursor),
                Err(FollowStop::ScopeMismatch { recorded }) => {
                    entry.follow = Follow::Stopped(Stop::ScopeMismatch(recorded));
                }
                Err(FollowStop::Unreadable(failure)) => entry.last_failure = Some(failure),
            }
            let tasks = state.mimlys.projects.entry(project.clone()).or_default();
            tasks.tasks.insert(0, entry);
            tasks.highlight = 0;
            tasks.notice = daemon_replaced.map(|pid| Notice::DaemonReplaced { pid });
            if let Some(reference) = tekstide_core::audit::AuditReference::new(task.as_str()) {
                record_start(
                    state,
                    &project,
                    MimlysStartResult::Applied { task: reference },
                );
            }
        }
    }
    refresh_counts(state, &project);
    Task::none()
}

/// One `mimlys_task_start` row, written after the command ran (best-effort: a record that cannot
/// be written must not undo a task that exists).
fn record_start(
    state: &mut State,
    project: &ProjectId,
    result: tekstide_core::audit::MimlysStartResult,
) {
    if let Some(mut store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut store, &mut state.audit_health)
            .record_mimlys_task_start(project.clone(), result);
    }
}

// ---------------------------------------------------------------------------------------------
// Following
// ---------------------------------------------------------------------------------------------

/// Takes what `task show` said. **Never builds a card from anything but `task show`.**
fn apply_view(entry: &mut TaskEntry, view: TaskView, cursor: u64) {
    let before = entry.approval_id().cloned();
    entry.cursor = cursor.max(entry.cursor);
    entry.goal = view.goal;
    entry.last_failure = None;
    entry.waiting = view.waiting;
    if view.state.is_terminal() {
        entry.follow = Follow::Stopped(Stop::Finished);
    }
    entry.state = Some(view.state);
    // A new request while one was on screen: the card says so, and focus goes back to the top.
    if let (Some(before), Some(after)) = (before, entry.approval_id())
        && &before != after
    {
        entry.asked_again = true;
        entry.focus_reset = true;
    }
    // A different request is on screen now: what was said about a decision on the one before is
    // not said any more. (*Elsewhere* and *Unknown* are the answer to "what does the task wait for
    // now", and stay until the card is opened again.)
    if let (Some(line), Some(shown)) = (&entry.decision, entry.approval_id())
        && &line.approval != shown
        && matches!(
            line.status,
            DecisionStatus::Done(_) | DecisionStatus::Said(_)
        )
    {
        entry.decision = None;
    }
}

/// The follow tick: one command per followed task whose last command has ended.
pub(super) fn tick(state: &mut State) -> Task<Message> {
    sync_configuration(state);
    let Some(runner) = state.mimlys.runner.clone() else {
        return Task::none();
    };
    let mut due = Vec::new();
    for (project, tasks) in &state.mimlys.projects {
        for task in tasks.tasks.iter().filter(|task| task.active()) {
            let key = (project.clone(), task.id.clone());
            if !state.mimlys.polling.contains(&key) {
                due.push((key, task.cursor));
            }
        }
    }
    let mut spawned = Vec::new();
    for ((project, task), cursor) in due {
        state.mimlys.polling.insert((project.clone(), task.clone()));
        let runner = runner.clone();
        spawned.push(on_a_thread(
            move || run_poll(&*runner, project, task, cursor),
            Message::MimlysPollFinished,
        ));
    }
    Task::batch(spawned)
}

/// The work of one poll, on whatever thread calls it.
pub(crate) fn run_poll(
    runner: &dyn Mimlys,
    project: ProjectId,
    task: MimlysId,
    cursor: u64,
) -> PollDone {
    PollDone {
        result: steps::poll(runner, &task, cursor),
        project,
        task,
    }
}

pub(super) fn poll_finished(state: &mut State, done: Option<PollDone>) {
    let Some(done) = done else {
        return;
    };
    state
        .mimlys
        .polling
        .remove(&(done.project.clone(), done.task.clone()));
    let root = canonical_root(state, &done.project);
    let Some(tasks) = state.mimlys.projects.get_mut(&done.project) else {
        return;
    };
    let Some(entry) = tasks.tasks.iter_mut().find(|task| task.id == done.task) else {
        return;
    };
    // A result for a task that is no longer followed changes nothing.
    if !entry.active() {
        return;
    }
    match done.result {
        Err(failure) => entry.last_failure = Some(failure),
        Ok(Polled { cursor, view: None }) => {
            entry.cursor = cursor.max(entry.cursor);
            entry.last_failure = None;
        }
        Ok(Polled {
            cursor,
            view: Some(view),
        }) => {
            // mimlys's record of the folder is checked on every read, not only the first.
            let mismatch = root
                .as_deref()
                .is_some_and(|root| std::path::Path::new(&view.scope_root) != root);
            if mismatch {
                entry.follow = Follow::Stopped(Stop::ScopeMismatch(view.scope_root));
            } else {
                apply_view(entry, view, cursor);
            }
        }
    }
    refresh_asked_again(state, &done.project, &done.task);
    refresh_counts(state, &done.project);
}

/// An open card whose request was replaced: focus goes back to its first control.
fn refresh_asked_again(state: &mut State, project: &ProjectId, task: &MimlysId) {
    let Some(entry) = state
        .mimlys
        .projects
        .get_mut(project)
        .and_then(|tasks| tasks.tasks.iter_mut().find(|entry| &entry.id == task))
    else {
        return;
    };
    if !entry.focus_reset {
        return;
    }
    // Once: the poll that follows must not move focus again.
    entry.focus_reset = false;
    // Back to where focus starts (the note field, when there is one), never to a decision.
    let start = initial_focus(state, project, task);
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
        && let MimlysModal::Card {
            task: shown, focus, ..
        } = modal.as_mut()
        && shown == task
    {
        *focus = start;
    }
}

// ---------------------------------------------------------------------------------------------
// The card
// ---------------------------------------------------------------------------------------------

/// Everything the card says, in order, as lines of text (the part a test reads). Each line is
/// already escaped: nothing in it can draw anything but what it says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct CardText {
    pub(crate) title: String,
    /// Lines of the card before the commands, each a separate row.
    pub(crate) body: Vec<CardLine>,
    /// The commands that answer it, and the line that introduces them.
    pub(crate) answer_intro: Option<String>,
    pub(crate) commands: Vec<ShownCommand>,
    /// Part 2: the card has its note field and the three buttons (a followed request, in a trusted
    /// project, with a runner). Otherwise the commands and *Copy* are the only way to answer.
    pub(crate) decidable: bool,
    /// What was said about the last decision, above the buttons: *sending*, *done*, *elsewhere*,
    /// *unknown*, or why nothing was sent.
    pub(crate) decision_lines: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CardLine {
    /// Ordinary text.
    Text(String),
    /// A heading.
    Heading(String),
}

impl CardLine {
    pub(crate) fn text(&self) -> &str {
        match self {
            CardLine::Text(text) | CardLine::Heading(text) => text,
        }
    }
}

pub(crate) fn card_text(state: &State, project: &ProjectId, task: &MimlysId) -> Option<CardText> {
    let entry = state
        .mimlys
        .tasks(project)
        .iter()
        .find(|entry| &entry.id == task)?;
    let catalog = &state.catalog;
    let prefix = command_prefix(state);
    let task_text = mtext::one_line(task.as_str());
    let goal_line = |catalog: &Catalog, goal: &str| {
        catalog.get_with_args(
            "mimlys-card-goal",
            &CatalogArgs::new().untrusted("goal", &mtext::one_line(goal)),
        )
    };
    let mut body = Vec::new();
    let mut commands = Vec::new();
    let mut answer_intro = None;
    let mut decidable = false;

    // A task Tekstide could not read: say so, with the command that reads it.
    let unreadable = |catalog: &Catalog, prefix: &CommandPrefix, task: &MimlysId| {
        catalog.get_with_args(
            "mimlys-unreadable",
            &CatalogArgs::new()
                .untrusted("command", &mtext::one_line(prefix.task_show(task).text())),
        )
    };

    let title;
    match (&entry.waiting, &entry.last_failure) {
        (_, Some(Failure::TooLarge)) => {
            title = catalog.get("mimlys-card-title");
            body.push(CardLine::Text(
                catalog.get_with_args(
                    "mimlys-card-too-large",
                    &CatalogArgs::new()
                        .untrusted("command", &mtext::one_line(prefix.task_show(task).text())),
                ),
            ));
            commands.push(prefix.task_show(task));
        }
        (Waiting::Approval(Some(card)), _) => {
            title = catalog.get("mimlys-card-title");
            if entry.asked_again {
                body.push(CardLine::Text(catalog.get("mimlys-card-asked-again")));
            }
            body.push(CardLine::Text(catalog.get("mimlys-card-frame")));
            for line in &card.rendered {
                body.push(CardLine::Text(format!(
                    "{}: {}",
                    mtext::one_line(&line.label).as_str(),
                    mtext::one_line(&line.value).as_str()
                )));
            }
            body.push(CardLine::Text(
                catalog.get_with_args(
                    "mimlys-card-ids",
                    &CatalogArgs::new()
                        .untrusted("task", &task_text)
                        .untrusted("approval", &mtext::one_line(card.approval_id.as_str())),
                ),
            ));
            body.push(CardLine::Text(goal_line(catalog, &entry.goal)));
            body.push(CardLine::Heading(
                catalog.get("mimlys-card-arguments-heading"),
            ));
            for argument in &card.arguments {
                let args = CatalogArgs::new()
                    .untrusted("name", &mtext::one_line(&argument.name))
                    .untrusted("value", &mtext::one_line(&argument.value));
                body.push(CardLine::Text(match &argument.resolved {
                    Some(resolved) => catalog.get_with_args(
                        "mimlys-card-argument-resolved",
                        &args.untrusted("resolved", &mtext::one_line(resolved)),
                    ),
                    None => catalog.get_with_args("mimlys-card-argument", &args),
                }));
            }
            body.push(CardLine::Heading(catalog.get("mimlys-card-reason-heading")));
            match &card.model_reason {
                Some(reason) => {
                    for line in mtext::report_lines(reason) {
                        body.push(CardLine::Text(line.as_str().to_owned()));
                    }
                }
                None => body.push(CardLine::Text(catalog.get("mimlys-card-no-reason"))),
            }
            body.push(CardLine::Text(catalog.get("mimlys-card-not-rated")));
            decidable = answerable(state, project, task).is_some();
            answer_intro = Some(catalog.get(if decidable {
                // Part 2: the buttons answer; the terminal is for those who prefer it.
                "mimlys-card-terminal-heading"
            } else if !project_is_trusted(state, project) {
                "mimlys-card-untrusted"
            } else {
                "mimlys-card-answer-in-terminal"
            }));
            commands.push(prefix.approve(task, &card.approval_id));
            commands.push(prefix.reject(task, &card.approval_id));
        }
        (Waiting::Plan(Some(plan)), _) => {
            title = catalog.get("mimlys-plan-title");
            body.push(CardLine::Text(catalog.get("mimlys-card-frame")));
            body.push(CardLine::Text(goal_line(catalog, &entry.goal)));
            for (index, step) in plan.steps.iter().enumerate() {
                body.push(CardLine::Text(format!(
                    "{}. {}",
                    index + 1,
                    mtext::one_line(step).as_str()
                )));
            }
            answer_intro = Some(catalog.get("mimlys-plan-waits"));
            commands.push(prefix.approve_plan(task, plan.version));
            commands.push(prefix.reject_plan(task, plan.version));
        }
        (Waiting::Question(Some(question)), _) => {
            title = catalog.get("mimlys-question-title");
            body.push(CardLine::Text(goal_line(catalog, &entry.goal)));
            body.push(CardLine::Heading(catalog.get("mimlys-question-heading")));
            for line in mtext::report_lines(&question.text) {
                body.push(CardLine::Text(line.as_str().to_owned()));
            }
            answer_intro = Some(catalog.get("mimlys-question-waits"));
            commands.push(prefix.answer(task));
        }
        (waiting, failure) => {
            // Not readable (a missing field, the wrong type, or no request in the document), or a
            // task that waits for nothing, or one whose wait kind is not known.
            title = catalog.get("mimlys-card-title");
            body.push(CardLine::Text(goal_line(catalog, &entry.goal)));
            if matches!(
                waiting,
                Waiting::Approval(None) | Waiting::Plan(None) | Waiting::Question(None)
            ) || failure.is_some()
            {
                body.push(CardLine::Text(unreadable(catalog, &prefix, task)));
                commands.push(prefix.task_show(task));
            }
        }
    }
    let decision_lines = entry
        .decision
        .as_ref()
        .map(|line| decision_lines(state, line))
        .unwrap_or_default();
    Some(CardText {
        title,
        body,
        answer_intro,
        commands,
        decidable,
        decision_lines,
    })
}

/// The request the card of `task` can be answered for **from Tekstide**, or `None`.
///
/// All of these hold: the task is followed; it shows a readable approval request (a card too large
/// to read shows none); the project is trusted; `[mimlys]` is set and a runner exists for it.
/// (Whether a decision may be sent *now* is [`sendable`]'s: nothing else is in flight.)
fn answerable(state: &State, project: &ProjectId, task: &MimlysId) -> Option<MimlysId> {
    let entry = state
        .mimlys
        .tasks(project)
        .iter()
        .find(|entry| &entry.id == task)?;
    if !entry.active()
        || matches!(entry.last_failure, Some(Failure::TooLarge))
        || !project_is_trusted(state, project)
        || settings(state).is_none()
        || state.mimlys.runner.is_none()
    {
        return None;
    }
    entry.approval_id().cloned()
}

/// Whether a decision may be sent for `approval` now: none is in flight, and this request was not
/// answered already (the poll that shows what came next has not arrived).
fn sendable(state: &State, project: &ProjectId, task: &MimlysId, approval: &MimlysId) -> bool {
    if state.mimlys.deciding() {
        return false;
    }
    !state
        .mimlys
        .tasks(project)
        .iter()
        .find(|entry| &entry.id == task)
        .and_then(|entry| entry.decision.as_ref())
        .is_some_and(|line| {
            &line.approval == approval
                && matches!(
                    line.status,
                    DecisionStatus::Sending(_) | DecisionStatus::Done(_)
                )
        })
}

/// The controls of a card, in the order `Tab` reaches them: the *Copy* buttons (in the scrolling
/// body), then, when it has decisions, the note and the three buttons, then *Close*/*Cancel*.
fn card_controls(card: &CardText) -> Vec<CardFocus> {
    let mut controls: Vec<CardFocus> = (0..card.commands.len()).map(CardFocus::Copy).collect();
    if card.decidable {
        controls.push(CardFocus::Note);
        controls.push(CardFocus::Decide(Decision::Approve));
        controls.push(CardFocus::Decide(Decision::Reject));
        controls.push(CardFocus::Decide(Decision::RejectAndHalt));
    }
    controls.push(CardFocus::Close);
    controls
}

/// `focus` if the card has it, else the card's first control.
fn valid_focus(controls: &[CardFocus], focus: CardFocus) -> CardFocus {
    if controls.contains(&focus) {
        focus
    } else {
        controls.first().copied().unwrap_or(CardFocus::Close)
    }
}

/// Where focus starts on a card: **the note field** when it has one, never a decision.
fn initial_focus(state: &State, project: &ProjectId, task: &MimlysId) -> CardFocus {
    match card_text(state, project, task) {
        Some(card) if card.decidable => CardFocus::Note,
        Some(card) => card_controls(&card)[0],
        None => CardFocus::Close,
    }
}

/// The lines about a decision, above the buttons.
fn decision_lines(state: &State, line: &DecisionLine) -> Vec<String> {
    let catalog = &state.catalog;
    let mut lines = vec![match &line.status {
        DecisionStatus::Sending(_) => catalog.get("mimlys-decision-sending"),
        DecisionStatus::Done(decision) => catalog.get_with_args(
            "mimlys-decision-done",
            &CatalogArgs::new().trusted_symbol(
                "decision",
                match decision {
                    Decision::Approve => "approve",
                    Decision::Reject => "reject",
                    Decision::RejectAndHalt => "reject-halt",
                },
            ),
        ),
        DecisionStatus::Elsewhere => catalog.get("mimlys-decision-elsewhere"),
        DecisionStatus::Unknown => catalog.get("mimlys-decision-unknown"),
        DecisionStatus::NotRecorded => catalog.get("mimlys-decision-not-recorded"),
        DecisionStatus::Said(notice) => notice_line(state, notice),
    }];
    if let Some(pid) = line.daemon_replaced {
        lines.push(notice_line(state, &Notice::DaemonReplaced { pid }));
    }
    lines
}

fn open_card(state: &mut State, index: usize) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = active_project_id(state) else {
        return;
    };
    let Some(tasks) = state.mimlys.projects.get_mut(&project) else {
        return;
    };
    tasks.highlight = index;
    let Some(entry) = tasks.tasks.get_mut(index) else {
        return;
    };
    // The user is looking at the request now: what was asked again is asked again from here, and
    // what was said about an earlier decision is not said again (one on a thread still is).
    entry.asked_again = false;
    entry.focus_reset = false;
    if !matches!(
        entry.decision.as_ref().map(|line| &line.status),
        Some(DecisionStatus::Sending(_))
    ) {
        entry.decision = None;
    }
    let task = entry.id.clone();
    let focus = initial_focus(state, &project, &task);
    state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Card {
        task,
        focus,
        note: String::new(),
    })));
}

fn copy_command(state: &State, index: usize) -> Task<Message> {
    let Some(ModalContent::Mimlys(modal)) = state.modal.as_ref() else {
        return Task::none();
    };
    let MimlysModal::Card { task, .. } = modal.as_ref() else {
        return Task::none();
    };
    let Some(project) = active_project_id(state) else {
        return Task::none();
    };
    let Some(card) = card_text(state, &project, task) else {
        return Task::none();
    };
    match card.commands.get(index).and_then(ShownCommand::copy) {
        Some(text) => iced::clipboard::write(text.to_owned()),
        None => Task::none(),
    }
}

// ---------------------------------------------------------------------------------------------
// Answering (Part 2)
// ---------------------------------------------------------------------------------------------

/// Sets what the card says about a decision on `approval`.
fn say_decision(
    state: &mut State,
    project: &ProjectId,
    task: &MimlysId,
    approval: &MimlysId,
    status: DecisionStatus,
    daemon_replaced: Option<u64>,
) {
    if let Some(entry) = state
        .mimlys
        .projects
        .get_mut(project)
        .and_then(|tasks| tasks.tasks.iter_mut().find(|entry| &entry.id == task))
    {
        entry.decision = Some(DecisionLine {
            approval: approval.clone(),
            status,
            daemon_replaced,
        });
    }
}

/// The request the decision buttons of `task`'s card are on **now**, when they may be pressed: the
/// card has them, nothing is in flight, this request was not answered already, and the note is one
/// mimlys takes. The card draws its buttons from this, and nothing else turns them on.
pub(crate) fn decision_enabled(
    state: &State,
    project: &ProjectId,
    task: &MimlysId,
    note: &str,
) -> Option<MimlysId> {
    let approval = answerable(state, project, task)?;
    (sendable(state, project, task, &approval) && note_problem(note).is_none()).then_some(approval)
}

/// What the note field says is wrong with the note, if anything.
pub(crate) fn note_problem(note: &str) -> Option<NoteProblem> {
    Note::optional(note).err()
}

/// A clicked decision button: focus goes to it, and the decision begins with the id it was drawn for.
pub(super) fn decision_pressed(
    state: &mut State,
    decision: Decision,
    approval: MimlysId,
) -> Task<Message> {
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
        && let MimlysModal::Card { focus, .. } = modal.as_mut()
    {
        *focus = CardFocus::Decide(decision);
    }
    begin_decision(state, decision, Some(approval))
}

/// A decision button, pressed (or `Enter` on it). The card stays open.
///
/// **The id sent is the full id of the request on screen now**, read here from the followed task,
/// never one kept from when the card opened. `drawn` is the id a clicked button was drawn for: if
/// the request was replaced since, the click is for a card the user did not read, and nothing is
/// sent.
///
/// The sequence is the order's: read the daemon (a thread; nothing is written or sent unless it
/// answers), write the `authorized` row (**required**: if it cannot be written, nothing is sent),
/// send the decision (a thread), write the closing row.
fn begin_decision(state: &mut State, decision: Decision, drawn: Option<MimlysId>) -> Task<Message> {
    match plan_decision(state, decision, drawn) {
        Some(plan) => on_a_thread(
            move || run_decision_daemon_check(plan),
            Message::MimlysDecisionDaemonChecked,
        ),
        None => Task::none(),
    }
}

/// What the first thread of a decision needs. Built on the interface's thread, after every check.
pub(crate) struct DaemonCheckPlan {
    runner: Runner,
    settings: MimlysSettings,
    project: ProjectId,
    task: MimlysId,
    approval: MimlysId,
    decision: Decision,
    note: Option<Note>,
}

/// Every check of a pressed decision button, then the `Sending` line and the one-in-flight mark:
/// `None` when nothing is to be sent (and the card says why when that is not already plain).
pub(crate) fn plan_decision(
    state: &mut State,
    decision: Decision,
    drawn: Option<MimlysId>,
) -> Option<DaemonCheckPlan> {
    let Some(ModalContent::Mimlys(modal)) = state.modal.as_ref() else {
        return None;
    };
    let MimlysModal::Card { task, note, .. } = modal.as_ref() else {
        return None;
    };
    let (task, note_text) = (task.clone(), note.clone());
    let project = active_project_id(state)?;
    sync_configuration(state);
    // The request on screen now.
    let approval = state
        .mimlys
        .tasks(&project)
        .iter()
        .find(|entry| entry.id == task)
        .and_then(|entry| entry.approval_id().cloned())?;
    if drawn.is_some_and(|drawn| drawn != approval) {
        return None;
    }
    if !project_is_trusted(state, &project) {
        say_decision(
            state,
            &project,
            &task,
            &approval,
            DecisionStatus::Said(Notice::Untrusted),
            None,
        );
        return None;
    }
    let settings = settings(state)?;
    if answerable(state, &project, &task).as_ref() != Some(&approval)
        || !sendable(state, &project, &task, &approval)
    {
        // Not followed any more, no runner, one in flight, or already answered: the buttons are off.
        if let Some(entry) = state.mimlys.tasks(&project).iter().find(|e| e.id == task)
            && !entry.active()
            && matches!(entry.follow, Follow::Stopped(Stop::ConfigChanged))
        {
            say_decision(
                state,
                &project,
                &task,
                &approval,
                DecisionStatus::Said(Notice::Unfollowed),
                None,
            );
        }
        return None;
    }
    // A note over the limit is never cut and never sent: the buttons are off, the line says why.
    let note = Note::optional(&note_text).ok()?;
    let runner = state.mimlys.runner.clone()?;
    state.mimlys.deciding = Some((project.clone(), task.clone()));
    say_decision(
        state,
        &project,
        &task,
        &approval,
        DecisionStatus::Sending(decision),
        None,
    );
    Some(DaemonCheckPlan {
        runner,
        settings,
        project,
        task,
        approval,
        decision,
        note,
    })
}

/// The first half, on whatever thread calls it: the daemon is read, and nothing else.
pub(crate) fn run_decision_daemon_check(plan: DaemonCheckPlan) -> DaemonChecked {
    DaemonChecked {
        daemon: steps::require_daemon(&*plan.runner),
        project: plan.project,
        task: plan.task,
        approval: plan.approval,
        decision: plan.decision,
        note: plan.note,
        settings: plan.settings,
    }
}

fn decision_kind(decision: Decision) -> MimlysDecisionKind {
    match decision {
        Decision::Approve => MimlysDecisionKind::Approve,
        Decision::Reject => MimlysDecisionKind::Reject,
        Decision::RejectAndHalt => MimlysDecisionKind::RejectAndHalt,
    }
}

/// `<task id>:<approval id>`: the full ids, as the audit row's subject.
fn request_reference(task: &MimlysId, approval: &MimlysId) -> Option<AuditReference> {
    AuditReference::new(format!("{task}:{approval}"))
}

pub(super) fn decision_daemon_checked(
    state: &mut State,
    done: Option<DaemonChecked>,
) -> Task<Message> {
    match prepare_decision(state, done) {
        Some(plan) => on_a_thread(move || run_decision(plan), Message::MimlysDecisionFinished),
        None => Task::none(),
    }
}

/// What the second thread of a decision needs: everything the `authorized` row was written for.
pub(crate) struct DecisionPlan {
    runner: Runner,
    daemon: u64,
    project: ProjectId,
    task: MimlysId,
    approval: MimlysId,
    decision: Decision,
    note: Option<Note>,
    operation: Option<(AuditOperationId, AuditReference)>,
}

/// The checks again, after the daemon was read, then **the `authorized` row** (required). `None`
/// when nothing is to be sent: the card says why, and no row is written unless it was authorized.
pub(crate) fn prepare_decision(
    state: &mut State,
    done: Option<DaemonChecked>,
) -> Option<DecisionPlan> {
    let Some(done) = done else {
        // No thread could be made: nothing was sent, and nothing was written.
        if let Some((project, task)) = state.mimlys.deciding.take()
            && let Some(entry) = state
                .mimlys
                .projects
                .get_mut(&project)
                .and_then(|tasks| tasks.tasks.iter_mut().find(|entry| entry.id == task))
        {
            entry.decision = None;
        }
        return None;
    };
    let DaemonChecked {
        project,
        task,
        approval,
        decision,
        note,
        settings: ran_with,
        daemon,
    } = done;
    state.mimlys.deciding = None;
    sync_configuration(state);
    let stop = |state: &mut State, status: DecisionStatus| {
        say_decision(state, &project, &task, &approval, status, None);
        None
    };
    state.app_shell.state().project(&project)?;
    // Everything the button was pressed under is checked again: nothing is written or sent for
    // settings no longer in force, a project no longer trusted, or a task no longer followed.
    if settings(state).as_ref() != Some(&ran_with) {
        return stop(state, DecisionStatus::Said(Notice::Unfollowed));
    }
    if !project_is_trusted(state, &project) {
        return stop(state, DecisionStatus::Said(Notice::Untrusted));
    }
    let followed = state
        .mimlys
        .tasks(&project)
        .iter()
        .any(|entry| entry.id == task && entry.active());
    let Some(runner) = state.mimlys.runner.clone().filter(|_| followed) else {
        return stop(state, DecisionStatus::Said(Notice::Unfollowed));
    };
    let daemon = match daemon {
        Ok(pid) => pid,
        // No daemon (or one that does not answer): **send nothing, record nothing**, say so.
        Err(failure) => {
            let notice = notice_for(state, &failure);
            return stop(state, DecisionStatus::Said(notice));
        }
    };
    // The `authorized` row. **An approval is held to it**, as command approval's is
    // (`AuditCoordinator::authorize_command_decision`, `DecideOutcome::AuditBlocked`): if it cannot
    // be written, nothing is sent and the request stays as it was. **A reject is not** (review 773,
    // round 2, item 1), as command approval's reject is not: it is sent, and with no row written no
    // closing row is attempted.
    let approving = decision == Decision::Approve;
    let operation = match request_reference(&task, &approval) {
        None => None,
        Some(request) => {
            let store =
                open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
            match store {
                None => None,
                Some(mut store) => {
                    match tekstide_core::audit::AuditCoordinator::new(
                        &mut store,
                        &mut state.audit_health,
                    )
                    .authorize_mimlys_decision(
                        project.clone(),
                        decision_kind(decision),
                        request.clone(),
                    ) {
                        Ok(operation) => operation.map(|operation| (operation, request)),
                        Err(_) => None,
                    }
                }
            }
        }
    };
    if operation.is_none() && approving {
        return stop(state, DecisionStatus::NotRecorded);
    }
    state.mimlys.deciding = Some((project.clone(), task.clone()));
    Some(DecisionPlan {
        runner,
        daemon,
        project,
        task,
        approval,
        decision,
        note,
        operation,
    })
}

/// The second half, on whatever thread calls it: the decision is sent and what follows is read.
pub(crate) fn run_decision(plan: DecisionPlan) -> DecisionDone {
    DecisionDone {
        decided: steps::send_decision(
            &*plan.runner,
            plan.daemon,
            &plan.task,
            &plan.approval,
            plan.decision,
            plan.note,
        ),
        project: plan.project,
        task: plan.task,
        approval: plan.approval,
        decision: plan.decision,
        operation: plan.operation,
    }
}

pub(super) fn decision_finished(state: &mut State, done: Option<DecisionDone>) {
    state.mimlys.deciding = None;
    let Some(done) = done else {
        // The thread was lost: the `authorized` row stands without a closing one, and the card
        // says Tekstide does not know. (`deciding` told which request; it is gone, so the entry is
        // found by its `Sending` line.)
        for tasks in state.mimlys.projects.values_mut() {
            for entry in &mut tasks.tasks {
                if let Some(line) = &mut entry.decision
                    && matches!(line.status, DecisionStatus::Sending(_))
                {
                    line.status = DecisionStatus::Unknown;
                }
            }
        }
        return;
    };
    let DecisionDone {
        project,
        task,
        approval,
        decision,
        operation,
        decided,
    } = done;
    sync_configuration(state);
    let Decided {
        sent,
        task: task_now,
        daemon_replaced,
    } = decided;
    // What it came to, as the closing row and as the line.
    let (result, status) = match sent {
        Sent::Applied => (
            MimlysDecisionResult::Applied,
            DecisionStatus::Done(decision),
        ),
        Sent::DecidedElsewhere => (
            MimlysDecisionResult::DecidedElsewhere,
            DecisionStatus::Elsewhere,
        ),
        Sent::Refused(error) => (
            MimlysDecisionResult::Refused,
            DecisionStatus::Said(Notice::Refused {
                message: error.message,
            }),
        ),
        Sent::NotRun => (
            MimlysDecisionResult::Refused,
            DecisionStatus::Said(notice_for(state, &Failure::CannotRun)),
        ),
        Sent::Unknown(_) => (
            MimlysDecisionResult::OutcomeUnknown,
            DecisionStatus::Unknown,
        ),
    };
    // The closing row (best-effort: the decision is sent, and a record that cannot be written must
    // not undo it). Written even if the project has been closed meanwhile: the `authorized` row
    // is already in the store.
    if let Some((operation, request)) = operation
        && let Some(mut store) =
            open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut store, &mut state.audit_health)
            .record_mimlys_decision_outcome(
                project.clone(),
                decision_kind(decision),
                request,
                operation,
                result,
            );
    }
    if state.app_shell.state().project(&project).is_none() {
        return;
    }
    // After `blocked` and `unknown`: `task show` was read again, and the card shows what the task
    // waits for now (through the same checks a poll's read goes through).
    if let Some(read) = task_now {
        let root = canonical_root(state, &project);
        if let Some(entry) = state
            .mimlys
            .projects
            .get_mut(&project)
            .and_then(|tasks| tasks.tasks.iter_mut().find(|entry| entry.id == task))
            && entry.active()
        {
            match read {
                Err(failure) => entry.last_failure = Some(failure),
                Ok(view) => {
                    let mismatch = root
                        .as_deref()
                        .and_then(|root| root.to_str())
                        .is_some_and(|root| view.scope_root != root);
                    if mismatch {
                        entry.follow = Follow::Stopped(Stop::ScopeMismatch(view.scope_root));
                    } else {
                        let cursor = entry.cursor;
                        apply_view(entry, view, cursor);
                    }
                }
            }
        }
    }
    say_decision(state, &project, &task, &approval, status, daemon_replaced);
    if let Some(pid) = daemon_replaced {
        set_notice(state, &project, Some(Notice::DaemonReplaced { pid }));
    }
    refresh_asked_again(state, &project, &task);
    refresh_counts(state, &project);
}

// ---------------------------------------------------------------------------------------------
// Keys and messages
// ---------------------------------------------------------------------------------------------

/// A `MainArea` consumer, like every other surface's: it checks the open surface itself.
pub(super) fn handle_key(state: &mut State, key: &input::KeyPress) -> Task<Message> {
    let Some(project) = state.app_shell.state().active_project() else {
        return Task::none();
    };
    if state.modal.is_some()
        || project.mode() != ProjectMode::Content
        || project.open_surface() != ProjectOpenSurface::Mimlys
    {
        return Task::none();
    }
    let project = project.id().clone();
    let rows = state.mimlys.tasks(&project).len();
    let startable = settings(state).is_some();
    // One past the last task: the *Start a task…* button.
    let last = if startable {
        rows
    } else {
        rows.saturating_sub(1)
    };
    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            let tasks = state.mimlys.projects.entry(project).or_default();
            tasks.highlight = (tasks.highlight + 1).min(last);
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            let tasks = state.mimlys.projects.entry(project).or_default();
            tasks.highlight = tasks.highlight.saturating_sub(1);
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            let highlight = state
                .mimlys
                .projects
                .get(&project)
                .map_or(0, |tasks| tasks.highlight.min(last));
            if highlight < rows {
                open_card(state, highlight);
            } else if startable {
                return begin_start(state);
            }
        }
        keyboard::Key::Named(keyboard::key::Named::Escape) => {
            // Back to what was open before.
            state
                .app_shell
                .dispatch(AppCommand::OpenActiveProjectSurface(
                    ProjectOpenSurface::TextEditor,
                ));
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn row_pressed(state: &mut State, index: usize) {
    open_card(state, index);
}

pub(super) fn copy_pressed(state: &mut State, index: usize) -> Task<Message> {
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
        && let MimlysModal::Card { focus, .. } = modal.as_mut()
    {
        *focus = CardFocus::Copy(index);
    }
    copy_command(state, index)
}

pub(super) fn focus_next(state: &mut State) {
    step_focus(state, true);
}

pub(super) fn focus_previous(state: &mut State) {
    step_focus(state, false);
}

fn step_focus(state: &mut State, forward: bool) {
    // A card's controls depend on what is on screen now: read them before the modal is borrowed.
    let card_step = match state.modal.as_ref() {
        Some(ModalContent::Mimlys(modal)) => match modal.as_ref() {
            MimlysModal::Card { task, focus, .. } => {
                let controls = active_project_id(state)
                    .and_then(|project| card_text(state, &project, task))
                    .map(|card| card_controls(&card))
                    .unwrap_or_else(|| vec![CardFocus::Close]);
                let at = controls
                    .iter()
                    .position(|control| *control == valid_focus(&controls, *focus))
                    .unwrap_or(0);
                let next = if forward {
                    (at + 1) % controls.len()
                } else {
                    (at + controls.len() - 1) % controls.len()
                };
                Some(controls[next])
            }
            _ => None,
        },
        _ => return,
    };
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut() {
        match modal.as_mut() {
            MimlysModal::Confirm { focus } => {
                *focus = match focus {
                    ConfirmFocus::Run => ConfirmFocus::Cancel,
                    ConfirmFocus::Cancel => ConfirmFocus::Run,
                }
            }
            MimlysModal::Start { focus, .. } => {
                *focus = if forward {
                    focus.next()
                } else {
                    focus.previous()
                }
            }
            MimlysModal::Card { focus, .. } => {
                if let Some(next) = card_step {
                    *focus = next;
                }
            }
        }
    }
}

/// `Enter` (and a click on a button) in one of the dialogs. The dialog is closed first unless it
/// stays.
pub(super) fn activate(state: &mut State) -> Task<Message> {
    let Some(ModalContent::Mimlys(modal)) = state.modal.take() else {
        return Task::none();
    };
    match *modal {
        MimlysModal::Confirm { focus } => match focus {
            ConfirmFocus::Run => confirm_run(state),
            ConfirmFocus::Cancel => Task::none(),
        },
        MimlysModal::Start { goal, focus, tier } => match focus {
            StartFocus::Cancel => Task::none(),
            StartFocus::Goal | StartFocus::Start => {
                if goal_problem(&goal).is_some() {
                    // Stays open: the line under the field says why.
                    state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Start {
                        goal,
                        focus,
                        tier,
                    })));
                    Task::none()
                } else {
                    submit_start(state, goal)
                }
            }
        },
        MimlysModal::Card { task, focus, note } => {
            let controls = active_project_id(state)
                .and_then(|project| card_text(state, &project, &task))
                .map(|card| card_controls(&card))
                .unwrap_or_else(|| vec![CardFocus::Close]);
            let focus = valid_focus(&controls, focus);
            if focus == CardFocus::Close {
                // *Close*, or *Cancel*: nothing is decided.
                return Task::none();
            }
            // Everything else leaves the card open.
            state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Card {
                task,
                focus,
                note,
            })));
            match focus {
                // `Enter` in the note field decides nothing: a decision is only ever a button.
                CardFocus::Note | CardFocus::Close => Task::none(),
                CardFocus::Copy(index) => copy_command(state, index),
                CardFocus::Decide(decision) => begin_decision(state, decision, None),
            }
        }
    }
}

/// What the note field holds at most: a little past the limit, so that *too long* can be said.
const NOTE_FIELD_CAP: usize = NOTE_MAX + 1_000;

/// A typed character, or a paste, into the *Start* field or a card's note field.
pub(super) fn push_text(state: &mut State, text: &str) {
    let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut() else {
        return;
    };
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    match modal.as_mut() {
        MimlysModal::Start { goal, focus, .. } if *focus == StartFocus::Goal => {
            let remaining = GOAL_FIELD_CAP.saturating_sub(goal.chars().count());
            // A NUL is refused where it would be typed: mimlys cannot be given one.
            goal.extend(normalised.chars().filter(|c| *c != '\0').take(remaining));
        }
        MimlysModal::Card { note, focus, .. } if *focus == CardFocus::Note => {
            // The same rule as the goal. Nothing is cut at 500: the field takes a little more, so
            // that *too long* can be said and the buttons stay off.
            let remaining = NOTE_FIELD_CAP.saturating_sub(note.chars().count());
            note.extend(normalised.chars().filter(|c| *c != '\0').take(remaining));
        }
        _ => {}
    }
}

pub(super) fn backspace(state: &mut State) {
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut() {
        match modal.as_mut() {
            MimlysModal::Start { goal, focus, .. } if *focus == StartFocus::Goal => {
                goal.pop();
            }
            MimlysModal::Card { note, focus, .. } if *focus == CardFocus::Note => {
                note.pop();
            }
            _ => {}
        }
    }
}

pub(super) fn paste_resolved(state: &mut State, content: Option<String>) {
    if let Some(content) = content {
        push_text(state, &content);
    }
}

/// Whether the open modal is a dialog that takes typed text.
pub(super) fn modal_takes_text(state: &State) -> bool {
    matches!(
        state.modal.as_ref(),
        Some(ModalContent::Mimlys(modal)) if modal.takes_text()
    )
}

/// The key map of a modal that takes typed text. The ordinary modal map has no way to type; this
/// one adds it for the *Start* dialog and for nothing else.
pub(super) fn text_modal_key_message(event: keyboard::Event) -> Option<Message> {
    let keyboard::Event::KeyPressed {
        key,
        modifiers,
        text,
        ..
    } = event
    else {
        return None;
    };
    match key {
        keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Message::ModalDismiss),
        // The card's body scrolls with the same keys every scrolling modal has; there is no caret
        // in a field, so they have no other meaning here.
        keyboard::Key::Named(keyboard::key::Named::PageUp) => {
            Some(Message::ModalScroll(ModalScrollKey::PageUp))
        }
        keyboard::Key::Named(keyboard::key::Named::PageDown) => {
            Some(Message::ModalScroll(ModalScrollKey::PageDown))
        }
        keyboard::Key::Named(keyboard::key::Named::Home) => {
            Some(Message::ModalScroll(ModalScrollKey::Home))
        }
        keyboard::Key::Named(keyboard::key::Named::End) => {
            Some(Message::ModalScroll(ModalScrollKey::End))
        }
        keyboard::Key::Named(keyboard::key::Named::Tab) if modifiers.shift() => {
            Some(Message::ModalFocusPrevious)
        }
        keyboard::Key::Named(keyboard::key::Named::Tab) => Some(Message::ModalFocusNext),
        keyboard::Key::Named(keyboard::key::Named::Enter) if modifiers.shift() => {
            Some(Message::MimlysText("\n".to_owned()))
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => Some(Message::ModalActivate),
        keyboard::Key::Named(keyboard::key::Named::Backspace) => Some(Message::MimlysBackspace),
        keyboard::Key::Named(keyboard::key::Named::Space) => {
            Some(Message::MimlysText(" ".to_owned()))
        }
        // The OS paste chord.
        keyboard::Key::Character(ref character)
            if modifiers.command() && character.as_str().eq_ignore_ascii_case("v") =>
        {
            Some(Message::MimlysPaste)
        }
        _ if modifiers.command() || modifiers.alt() => None,
        // What the key produced (the layout, the shift state, an input method), never the key.
        _ => text
            .filter(|typed| typed.chars().all(|c| !c.is_control()))
            .filter(|typed| !typed.is_empty())
            .map(|typed| Message::MimlysText(typed.to_string())),
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------------------------

/// The line the surface says about the last thing tried.
pub(super) fn notice_line(state: &State, notice: &Notice) -> String {
    let catalog = &state.catalog;
    let q = mtext::one_line;
    match notice {
        Notice::Untrusted => catalog.get("mimlys-untrusted"),
        Notice::NotFoundInDirectories { command, searched } => catalog.get_with_args(
            "mimlys-not-found-in-directories",
            &CatalogArgs::new()
                .untrusted("command", &q(command))
                .untrusted("searched", &q(searched)),
        ),
        Notice::NotFoundAtPath { command } => catalog.get_with_args(
            "mimlys-not-found-at-path",
            &CatalogArgs::new().untrusted("command", &q(command)),
        ),
        Notice::VersionRefused { command, found } => catalog.get_with_args(
            "mimlys-version-refused",
            &CatalogArgs::new()
                .untrusted("command", &q(command))
                .untrusted("found", &q(found)),
        ),
        Notice::VersionUnreadable { command, output } => catalog.get_with_args(
            "mimlys-version-unreadable",
            &CatalogArgs::new()
                .untrusted("command", &q(command))
                .untrusted("output", &q(output)),
        ),
        Notice::PathNotUtf8 { path } => catalog.get_with_args(
            "mimlys-path-not-utf8",
            &CatalogArgs::new().untrusted("path", &q(path)),
        ),
        Notice::Unfollowed => catalog.get("mimlys-task-unfollowed-config"),
        Notice::DaemonNotRunning => catalog.get("mimlys-daemon-not-running"),
        Notice::DaemonBusy => catalog.get("mimlys-daemon-busy"),
        Notice::DaemonReplaced { pid } => catalog.get_with_args(
            "mimlys-daemon-replaced",
            &CatalogArgs::new().untrusted("pid", &q(&pid.to_string())),
        ),
        Notice::Refused { message } => catalog.get_with_args(
            "mimlys-refused",
            &CatalogArgs::new().untrusted("message", &q(message)),
        ),
        Notice::TimedOut { seconds } => catalog.get_with_args(
            "mimlys-timed-out",
            &CatalogArgs::new().number("seconds", *seconds),
        ),
        Notice::Unreadable { command } => catalog.get_with_args(
            "mimlys-unreadable",
            &CatalogArgs::new().untrusted("command", &q(command)),
        ),
    }
}

/// What the row says about its state and what it waits for.
fn state_text(catalog: &Catalog, entry: &TaskEntry) -> String {
    match &entry.state {
        Some(word) => catalog.get_with_args(
            "mimlys-task-state",
            &CatalogArgs::new()
                .untrusted("state", &mtext::one_line(&word.word))
                .trusted_symbol("known", if word.known { "yes" } else { "no" }),
        ),
        None => String::new(),
    }
}

fn waits_text(catalog: &Catalog, waiting: &Waiting) -> String {
    let (symbol, word) = match waiting {
        Waiting::Nothing => ("nothing", String::new()),
        Waiting::Approval(_) => ("approval", String::new()),
        Waiting::Plan(_) => ("plan", String::new()),
        Waiting::Question(_) => ("question", String::new()),
        Waiting::Unknown(word) => ("unknown", word.clone()),
    };
    catalog.get_with_args(
        "mimlys-task-waits",
        &CatalogArgs::new()
            .trusted_symbol("waits", symbol)
            .untrusted("word", &mtext::one_line(&word)),
    )
}

/// One task's row: the goal cut with `…`, the state word, what it waits for.
pub(crate) fn row_text(catalog: &Catalog, entry: &TaskEntry, highlighted: bool) -> String {
    let goal = mtext::one_line(&mtext::cut_for_display(&entry.goal, GOAL_LIST_CHARS));
    let mut parts = vec![goal.as_str().to_owned()];
    let state = state_text(catalog, entry);
    if !state.is_empty() {
        parts.push(state);
        parts.push(waits_text(catalog, &entry.waiting));
    }
    // One line each: the goal, the state, what it waits for. A row that ran them together was cut
    // at the pane's edge in the middle of the state word.
    format!("{}{}", focus_marker(highlighted), parts.join("\n"))
}

/// The extra lines under a row: why it is not followed, or what went wrong with it.
pub(crate) fn row_notes(state: &State, project: &ProjectId, entry: &TaskEntry) -> Vec<String> {
    let catalog = &state.catalog;
    let mut notes = Vec::new();
    match &entry.follow {
        Follow::Active => {}
        Follow::Stopped(Stop::Finished) => {}
        Follow::Stopped(Stop::ConfigChanged) => {
            notes.push(catalog.get("mimlys-task-unfollowed-config"));
        }
        Follow::Stopped(Stop::ScopeMismatch(recorded)) => {
            let project_path = state
                .app_shell
                .state()
                .project(project)
                .map(|p| p.canonical_root_path().display().to_string())
                .unwrap_or_default();
            notes.push(
                catalog.get_with_args(
                    "mimlys-scope-mismatch",
                    &CatalogArgs::new()
                        .untrusted("recorded", &mtext::one_line(recorded))
                        .untrusted("project", &mtext::one_line(&project_path)),
                ),
            );
        }
    }
    if let Some(failure) = &entry.last_failure {
        let notice = notice_for(state, failure);
        // A task whose first read failed is told in the card; the row only says it could not read.
        notes.push(notice_line(state, &notice));
    }
    notes
}

/// The surface: the tasks started here, and the way to start one.
pub(super) fn view(state: &State) -> Element<'_, Message> {
    let catalog = &state.catalog;
    let body = state.theme.font_size_body();
    let Some(project) = state.app_shell.state().active_project() else {
        return text(catalog.get("mimlys-empty")).size(body).into();
    };
    let project_id = project.id().clone();
    let mut lines: Vec<Element<'_, Message>> = vec![
        text(catalog.get("mimlys-heading"))
            .size(state.theme.font_size_heading())
            .into(),
    ];
    if settings(state).is_none() {
        lines.push(text(catalog.get("mimlys-not-set-up")).size(body).into());
        return surface_scroll(state, lines);
    }
    let tasks = state.mimlys.tasks(&project_id);
    let highlight = state
        .mimlys
        .projects
        .get(&project_id)
        .map_or(0, |tasks| tasks.highlight)
        .min(tasks.len());
    if let Some(notice) = state
        .mimlys
        .projects
        .get(&project_id)
        .and_then(|tasks| tasks.notice.as_ref())
    {
        lines.push(text(notice_line(state, notice)).size(body).into());
    }
    if tasks.is_empty() {
        lines.push(text(catalog.get("mimlys-empty")).size(body).into());
    }
    for (index, entry) in tasks.iter().enumerate() {
        let mut cell: Vec<Element<'_, Message>> = vec![
            crate::theme::button(
                state.theme,
                text(row_text(catalog, entry, index == highlight)).size(body),
            )
            .on_press(Message::MimlysRowPressed(index))
            .into(),
        ];
        for note in row_notes(state, &project_id, entry) {
            cell.push(text(note).size(state.theme.font_size_status()).into());
        }
        lines.push(column(cell).spacing(4).into());
    }
    lines.push(
        crate::theme::button(
            state.theme,
            text(format!(
                "{}{}",
                focus_marker(highlight == tasks.len()),
                catalog.get("mimlys-start-button")
            ))
            .size(body),
        )
        .on_press(Message::MimlysStartButtonPressed)
        .into(),
    );
    lines.push(
        text(catalog.get("mimlys-tasks-go-on"))
            .size(state.theme.font_size_status())
            .into(),
    );
    lines.push(
        text(catalog.get("mimlys-tasks-listed"))
            .size(state.theme.font_size_status())
            .into(),
    );
    surface_scroll(state, lines)
}

fn surface_scroll<'a>(state: &'a State, lines: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    scrollable(column(lines).spacing(12))
        .style(crate::theme::scrollable_style(state.theme))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn button_line<'a>(
    state: &'a State,
    focused: bool,
    label: String,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let button = crate::theme::button(
        state.theme,
        text(format!("{}{label}", focus_marker(focused))).size(state.theme.font_size_body()),
    );
    match on_press {
        Some(message) => button.on_press(message).into(),
        None => button.into(),
    }
}

/// The first-use confirmation's body: the program, and the file that named it.
pub(crate) fn confirm_body(state: &State) -> String {
    let catalog = &state.catalog;
    let Some(settings) = settings(state) else {
        return String::new();
    };
    let source = state
        .configuration
        .config_file()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let args = CatalogArgs::new().untrusted("path", &mtext::one_line(&source));
    let args = match ProgramRequest::from_settings(&settings) {
        ProgramRequest::Absolute(path) => {
            args.untrusted("executable", &mtext::one_line(&path.display().to_string()))
        }
        ProgramRequest::Lookup { command, searched } => {
            let searched = searched
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            args.composed(
                "executable",
                &catalog.get_text_with_args(
                    "configured-profile-dialog-executable-lookup",
                    &CatalogArgs::new()
                        .untrusted("command", &mtext::one_line(&command))
                        .untrusted("searched", &mtext::one_line(&searched)),
                ),
            )
        }
    };
    catalog.get_with_args("mimlys-confirm-body", &args)
}

pub(super) fn modal_view<'a>(state: &'a State, modal: &'a MimlysModal) -> Element<'a, Message> {
    match modal {
        MimlysModal::Confirm { focus } => confirm_view(state, *focus),
        MimlysModal::Start { goal, focus, tier } => {
            start_view(state, goal, *focus, tier.as_deref())
        }
        MimlysModal::Card { task, focus, note } => card_view(state, task, *focus, note),
    }
}

fn confirm_view(state: &State, focus: ConfirmFocus) -> Element<'_, Message> {
    let catalog = &state.catalog;
    let lines: Vec<Element<'_, Message>> = vec![
        text(catalog.get("mimlys-confirm-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(confirm_body(state))
            .size(state.theme.font_size_body())
            .into(),
        button_line(
            state,
            focus == ConfirmFocus::Run,
            catalog.get("mimlys-confirm-run"),
            Some(Message::MimlysConfirmRunPressed),
        ),
        button_line(
            state,
            focus == ConfirmFocus::Cancel,
            catalog.get("mimlys-confirm-cancel"),
            Some(Message::ModalDismiss),
        ),
    ];
    modal_dialog_box_split(state, lines, 2)
}

/// What the goal field shows: every control character as a visible marker, the typed text as it
/// is, and a mark where the next character goes.
pub(crate) fn goal_field_lines(goal: &str) -> Vec<String> {
    let mut lines: Vec<String> = mtext::report_lines(goal)
        .iter()
        .map(|line| line.as_str().to_owned())
        .collect();
    if goal.ends_with('\n') || lines.is_empty() {
        lines.push(String::new());
    }
    if let Some(last) = lines.last_mut() {
        last.push('_');
    }
    lines
}

fn start_view<'a>(
    state: &'a State,
    goal: &'a str,
    focus: StartFocus,
    tier: Option<&'a str>,
) -> Element<'a, Message> {
    let catalog = &state.catalog;
    let body_size = state.theme.font_size_body();
    let project_name = state
        .app_shell
        .state()
        .active_project()
        .map(|project| project.display_name().to_owned())
        .unwrap_or_default();
    let mut lines: Vec<Element<'_, Message>> = vec![
        text(catalog.get("mimlys-start-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(catalog.get_with_args(
            "mimlys-start-body",
            &CatalogArgs::new().untrusted("project", &mtext::one_line(&project_name)),
        ))
        .size(body_size)
        .into(),
    ];
    if let Some(tier) = tier {
        lines.push(
            text(catalog.get_with_args(
                "mimlys-tier",
                &CatalogArgs::new().untrusted("tier", &mtext::one_line(tier)),
            ))
            .size(body_size)
            .into(),
        );
    }
    lines.push(
        text(format!(
            "{}{}",
            focus_marker(focus == StartFocus::Goal),
            catalog.get("mimlys-start-goal-label")
        ))
        .size(body_size)
        .into(),
    );
    lines.push(
        text(goal_field_lines(goal).join("\n"))
            .size(body_size)
            .into(),
    );
    if goal_problem(goal) == Some(GoalProblem::TooLong) {
        lines.push(
            text(catalog.get("mimlys-start-goal-too-long"))
                .size(body_size)
                .into(),
        );
    }
    lines.push(
        text(catalog.get("mimlys-start-hint"))
            .size(state.theme.font_size_status())
            .into(),
    );
    let startable = goal_problem(goal).is_none();
    lines.push(button_line(
        state,
        focus == StartFocus::Start,
        catalog.get("mimlys-start-start"),
        startable.then_some(Message::MimlysStartSubmitPressed),
    ));
    lines.push(button_line(
        state,
        focus == StartFocus::Cancel,
        catalog.get("mimlys-start-cancel"),
        Some(Message::ModalDismiss),
    ));
    modal_dialog_box_split(state, lines, 2)
}

fn card_view<'a>(
    state: &'a State,
    task: &'a MimlysId,
    focus: CardFocus,
    note: &'a str,
) -> Element<'a, Message> {
    let catalog = &state.catalog;
    let close_only = |state: &'a State| {
        modal_dialog_box_split(
            state,
            vec![button_line(
                state,
                true,
                state.catalog.get("mimlys-card-close"),
                Some(Message::ModalDismiss),
            )],
            1,
        )
    };
    let Some(project) = active_project_id(state) else {
        return close_only(state);
    };
    let Some(card) = card_text(state, &project, task) else {
        return close_only(state);
    };
    let controls = card_controls(&card);
    let focus = valid_focus(&controls, focus);
    let body_size = state.theme.font_size_body();
    let status_size = state.theme.font_size_status();

    // The body scrolls: the card as mimlys wrote it, then the commands for a terminal of one's own.
    let mut lines: Vec<Element<'_, Message>> = vec![
        text(card.title.clone())
            .size(state.theme.font_size_heading())
            .into(),
    ];
    for line in &card.body {
        let size = match line {
            CardLine::Heading(_) => state.theme.font_size_heading(),
            CardLine::Text(_) => body_size,
        };
        lines.push(text(line.text().to_owned()).size(size).into());
    }
    if let Some(intro) = &card.answer_intro {
        lines.push(text(intro.clone()).size(body_size).into());
    }
    for (index, command) in card.commands.iter().enumerate() {
        lines.push(
            text(mtext::one_line(command.text()).as_str().to_owned())
                .size(body_size)
                .into(),
        );
        lines.push(button_line(
            state,
            focus == CardFocus::Copy(index),
            catalog.get("mimlys-card-copy"),
            command
                .copy()
                .is_some()
                .then_some(Message::MimlysCopyPressed(index)),
        ));
    }

    // The footer is pinned: the note, what was said about the last decision, the three buttons, the
    // hint and *Cancel*/*Close* stay in view however far the body is scrolled.
    let mut footer: Vec<Element<'_, Message>> = Vec::new();
    if card.decidable {
        let problem = note_problem(note);
        footer.push(
            text(format!(
                "{}{}",
                focus_marker(focus == CardFocus::Note),
                catalog.get("mimlys-card-note-label")
            ))
            .size(body_size)
            .into(),
        );
        let mut field = goal_field_lines(note);
        if focus != CardFocus::Note
            && let Some(last) = field.last_mut()
        {
            // No caret where the next character does not go.
            last.pop();
        }
        footer.push(text(field.join("\n")).size(body_size).into());
        footer.push(
            text(catalog.get_with_args(
                "mimlys-card-note-count",
                &CatalogArgs::new().number("count", code_points(note) as u64),
            ))
            .size(status_size)
            .into(),
        );
        if problem == Some(NoteProblem::TooLong) {
            footer.push(
                text(catalog.get("mimlys-card-note-too-long"))
                    .size(body_size)
                    .into(),
            );
        }
    }
    for line in &card.decision_lines {
        footer.push(text(line.clone()).size(body_size).into());
    }
    if card.decidable {
        let approval = decision_enabled(state, &project, task, note);
        for (decision, label) in [
            (Decision::Approve, "mimlys-card-approve"),
            (Decision::Reject, "mimlys-card-reject"),
            (Decision::RejectAndHalt, "mimlys-card-reject-halt"),
        ] {
            footer.push(button_line(
                state,
                focus == CardFocus::Decide(decision),
                catalog.get(label),
                // The id the button is drawn for travels with the click.
                approval
                    .clone()
                    .map(|approval| Message::MimlysDecisionPressed(decision, approval)),
            ));
        }
    }
    footer.push(
        text(catalog.get(if card.decidable {
            "mimlys-card-hint"
        } else {
            "mimlys-card-hint-read-only"
        }))
        .size(status_size)
        .into(),
    );
    footer.push(button_line(
        state,
        focus == CardFocus::Close,
        catalog.get(if card.decidable {
            "mimlys-card-cancel"
        } else {
            "mimlys-card-close"
        }),
        Some(Message::ModalDismiss),
    ));
    let footer_len = footer.len();
    lines.extend(footer);
    modal_dialog_box_split(state, lines, footer_len)
}
