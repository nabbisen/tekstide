//! **RFC-082 slice A, Part 1 (review 772): mimlys's questions in Tekstide, seen.**
//!
//! Tekstide starts a mimlys task (served: the task belongs to mimlys's daemon and outlives
//! Tekstide), follows it, and shows the question it waits on **read-only**, with the commands that
//! answer it, each with a *Copy* button. Answering from Tekstide is Part 2.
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

use tekstide_core::config::MimlysSettings;
use tekstide_core::mimlys::MimlysId;
use tekstide_core::mimlys::card::{CommandPrefix, ShownCommand};
use tekstide_core::mimlys::documents::{TaskView, Waiting, Word};
use tekstide_core::mimlys::program::{ProgramError, ProgramRequest, resolve, utf8_path};
use tekstide_core::mimlys::runner::{Mimlys, Process, process_environment};
use tekstide_core::mimlys::steps::{self, Failure, FollowStop, Polled, Start};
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

    /// A project was closed: what was followed for it is forgotten.
    pub(crate) fn forget_project(&mut self, project: &ProjectId) {
        self.projects.remove(project);
        self.polling.retain(|(id, _)| id != project);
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
    /// A followed task's question, read-only, with the commands that answer it. `focus` is a
    /// control: the copy buttons in order, then *Close*.
    Card { task: MimlysId, focus: usize },
}

impl MimlysModal {
    /// A dialog that takes typed text: the modal key map has a text path for it.
    pub(crate) fn takes_text(&self) -> bool {
        matches!(self, MimlysModal::Start { .. })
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
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
        && let MimlysModal::Card { task: shown, focus } = modal.as_mut()
        && shown == task
    {
        *focus = 0;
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
            answer_intro = Some(catalog.get("mimlys-card-answer-in-terminal"));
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
    Some(CardText {
        title,
        body,
        answer_intro,
        commands,
    })
}

/// How many controls the open card has: one copy button per command, then *Close*.
fn card_control_count(state: &State, project: &ProjectId, task: &MimlysId) -> usize {
    card_text(state, project, task).map_or(1, |card| card.commands.len() + 1)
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
    // The user is looking at the request now: what was asked again is asked again from here.
    entry.asked_again = false;
    entry.focus_reset = false;
    let task = entry.id.clone();
    state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Card {
        task,
        focus: 0,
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
        *focus = index;
    }
    copy_command(state, index)
}

pub(super) fn focus_next(state: &mut State) {
    let Some(project) = active_project_id(state) else {
        return;
    };
    let controls = match state.modal.as_ref() {
        Some(ModalContent::Mimlys(modal)) => match modal.as_ref() {
            MimlysModal::Card { task, .. } => Some(card_control_count(state, &project, task)),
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
            MimlysModal::Start { focus, .. } => *focus = focus.next(),
            MimlysModal::Card { focus, .. } => {
                *focus = (*focus + 1) % controls.unwrap_or(1).max(1);
            }
        }
    }
}

pub(super) fn focus_previous(state: &mut State) {
    let Some(project) = active_project_id(state) else {
        return;
    };
    let controls = match state.modal.as_ref() {
        Some(ModalContent::Mimlys(modal)) => match modal.as_ref() {
            MimlysModal::Card { task, .. } => Some(card_control_count(state, &project, task)),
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
            MimlysModal::Start { focus, .. } => *focus = focus.previous(),
            MimlysModal::Card { focus, .. } => {
                let count = controls.unwrap_or(1).max(1);
                *focus = (*focus + count - 1) % count;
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
        MimlysModal::Card { task, focus } => {
            let project = active_project_id(state);
            let count = project
                .as_ref()
                .map_or(1, |project| card_control_count(state, project, &task));
            if focus + 1 >= count {
                // *Close*.
                return Task::none();
            }
            // A copy button: the dialog stays open.
            state.modal = Some(ModalContent::Mimlys(Box::new(MimlysModal::Card {
                task: task.clone(),
                focus,
            })));
            copy_command(state, focus)
        }
    }
}

/// A typed character, or a paste, into the *Start* field.
pub(super) fn push_text(state: &mut State, text: &str) {
    let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut() else {
        return;
    };
    let MimlysModal::Start { goal, focus, .. } = modal.as_mut() else {
        return;
    };
    if *focus != StartFocus::Goal {
        return;
    }
    let remaining = GOAL_FIELD_CAP.saturating_sub(goal.chars().count());
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    // A NUL is refused where it would be typed: mimlys cannot be given one.
    goal.extend(normalised.chars().filter(|c| *c != '\0').take(remaining));
}

pub(super) fn backspace(state: &mut State) {
    if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
        && let MimlysModal::Start { goal, focus, .. } = modal.as_mut()
        && *focus == StartFocus::Goal
    {
        goal.pop();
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
        MimlysModal::Card { task, focus } => card_view(state, task, *focus),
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

fn card_view<'a>(state: &'a State, task: &'a MimlysId, focus: usize) -> Element<'a, Message> {
    let Some(project) = active_project_id(state) else {
        return text(state.catalog.get("mimlys-card-close")).into();
    };
    let Some(card) = card_text(state, &project, task) else {
        return modal_dialog_box_split(
            state,
            vec![button_line(
                state,
                true,
                state.catalog.get("mimlys-card-close"),
                Some(Message::ModalDismiss),
            )],
            1,
        );
    };
    let body_size = state.theme.font_size_body();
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
            focus == index,
            state.catalog.get("mimlys-card-copy"),
            command
                .copy()
                .is_some()
                .then_some(Message::MimlysCopyPressed(index)),
        ));
    }
    lines.push(
        text(state.catalog.get("mimlys-card-hint-read-only"))
            .size(state.theme.font_size_status())
            .into(),
    );
    lines.push(button_line(
        state,
        focus >= card.commands.len(),
        state.catalog.get("mimlys-card-close"),
        Some(Message::ModalDismiss),
    ));
    modal_dialog_box_split(state, lines, 2)
}
