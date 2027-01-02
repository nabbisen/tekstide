//! Review 776 (F18 Group A): **what a refusal says is about something, and is true only while that is
//! what is shown.**
//!
//! The three refusal lines the terminal workspace draws (a terminal launch refused, an agent run
//! launch refused, a paste refused) used to be one slot each on `State`, drawn in whichever project
//! was shown and cleared only by the next attempt of the same kind. So a refusal raised in project
//! A was drawn in project B, and a *"This project isn't trusted yet"* line stood beside *Trusted*.
//!
//! The rule, built here:
//! 1. **A notice carries what it is about.** A launch refusal belongs to a project; a paste refusal
//!    to the terminal session it was refused in. Each is a map, so a refusal in A stays A's while it
//!    holds, even after B refuses something too. A notice is drawn only while its subject is the
//!    thing shown ([`Notices::terminal_launch`], [`Notices::agent_run_launch`],
//!    [`Notices::terminal_paste`] are asked for the project, or the terminal, on screen).
//! 2. **A notice that names a condition is removed when the condition stops holding**, by
//!    [`remove_ended`]: the one function that decides it, called from the one place in `update` that
//!    applies it, after every message. It *removes*; it does not hide. When the condition comes back
//!    (trust revoked after a grant, the limit reached again) the old line does not come back with
//!    it: a new attempt makes a new one.
//! 3. **A notice that reports an event** stays until the next attempt of its kind in the same
//!    subject, or until the subject is gone (its project closed, its terminal ended).
//! 4. **The check reads only Tekstide's own state in memory.** An AI CLI that was not found, or a
//!    daemon that is not running, is outside Tekstide: it is an event of the attempt.
//! 5. **One definition of each condition**, the one the refusal itself used:
//!    [`terminal_limit_reached`] and [`run_limit_reached`] are what the launch asks *before* it
//!    refuses (`launch_terminal`, `attempt_prepared_agent_run_launch`) and what [`remove_ended`] asks
//!    *after*; [`project_is_restricted`] is the test `tekstide-core`'s launch validation refuses on
//!    (`is_restricted_mode`).

use std::collections::HashMap;

use tekstide_core::domain::TerminalId;
use tekstide_core::project::{ProjectId, ProjectSession};

use super::{AgentRunLaunchRefusal, State, TerminalLaunchRefusal, TerminalPasteRefusal};

/// The refusal lines of the terminal workspace, each belonging to what it is about.
#[derive(Debug, Default)]
pub(super) struct Notices {
    terminal_launch: HashMap<ProjectId, TerminalLaunchRefusal>,
    agent_run_launch: HashMap<ProjectId, AgentRunLaunchRefusal>,
    terminal_paste: HashMap<TerminalId, TerminalPasteRefusal>,
}

impl Notices {
    pub(super) fn terminal_launch(&self, project: &ProjectId) -> Option<&TerminalLaunchRefusal> {
        self.terminal_launch.get(project)
    }

    pub(super) fn agent_run_launch(&self, project: &ProjectId) -> Option<&AgentRunLaunchRefusal> {
        self.agent_run_launch.get(project)
    }

    pub(super) fn terminal_paste(&self, terminal: &TerminalId) -> Option<&TerminalPasteRefusal> {
        self.terminal_paste.get(terminal)
    }

    pub(super) fn set_terminal_launch(
        &mut self,
        project: ProjectId,
        refusal: TerminalLaunchRefusal,
    ) {
        self.terminal_launch.insert(project, refusal);
    }

    pub(super) fn set_agent_run_launch(
        &mut self,
        project: ProjectId,
        refusal: AgentRunLaunchRefusal,
    ) {
        self.agent_run_launch.insert(project, refusal);
    }

    pub(super) fn set_terminal_paste(
        &mut self,
        terminal: TerminalId,
        refusal: TerminalPasteRefusal,
    ) {
        self.terminal_paste.insert(terminal, refusal);
    }

    /// The start of an attempt of the same kind in the same subject: its last refusal is over.
    pub(super) fn clear_terminal_launch(&mut self, project: &ProjectId) {
        self.terminal_launch.remove(project);
    }

    pub(super) fn clear_agent_run_launch(&mut self, project: &ProjectId) {
        self.agent_run_launch.remove(project);
    }

    pub(super) fn clear_terminal_paste(&mut self, terminal: &TerminalId) {
        self.terminal_paste.remove(terminal);
    }
}

/// The terminal limit `tekstide-core` refuses a new terminal on
/// (`ProjectSession::add_terminal_session`): the project's limit, when its **live** terminals
/// (`active_terminal_session_count`) have reached it; an exited one does not count (F21).
/// **The one definition**: the launch asks it before it refuses, and [`remove_ended`] after.
pub(super) fn terminal_limit_reached(project: &ProjectSession) -> Option<u32> {
    let limit = project.resource_limits().terminal_session_limit?;
    (project.active_terminal_session_count() >= limit).then_some(limit)
}

/// The run limit `tekstide-core` refuses a new agent run on: the project's limit, when its active
/// runs (`agent_run_status_is_active`) have reached it. **The one definition.**
pub(super) fn run_limit_reached(project: &ProjectSession) -> Option<u32> {
    let limit = project.resource_limits().agent_run_limit?;
    (project.active_agent_run_count() >= limit).then_some(limit)
}

/// The test an agent run launch refuses a project on (`tekstide_core::agent::launch`:
/// `is_restricted_mode`, for both `WorkspaceDiscoveryBlocked` and `ProjectNotTrusted`).
pub(super) fn project_is_restricted(project: &ProjectSession) -> bool {
    tekstide_core::security::is_restricted_mode(project.trust_state())
}

/// Whether an agent run refusal names a project that is not trusted (the `workspace-blocked` line).
fn names_a_project_that_is_not_trusted(refusal: &AgentRunLaunchRefusal) -> bool {
    matches!(
        refusal,
        AgentRunLaunchRefusal::Validation(
            tekstide_core::agent::AgentRunLaunchValidationError::WorkspaceDiscoveryBlocked { .. }
                | tekstide_core::agent::AgentRunLaunchValidationError::ProjectNotTrusted { .. }
        )
    )
}

/// The terminal shown in the active project's workspace: the one whose pane has the primary slot, in
/// Terminal Mode. A paste refusal is drawn only for this one. **Review 783: and only while the route
/// is the workspace** (the route is part of *drawn*): on the Project Board and the audit view no
/// terminal is shown.
pub(super) fn shown_terminal(state: &State) -> Option<TerminalId> {
    if state.app_shell.route() != tekstide_core::route::AppRoute::ActiveProjectWorkspace {
        return None;
    }
    let project = state.app_shell.state().active_project()?;
    if project.mode() != tekstide_core::project::ProjectMode::TerminalImmersion {
        return None;
    }
    project
        .terminal_sessions()
        .iter()
        .find(|session| session.visible_slot() == tekstide_core::domain::VisibleSlot::Primary)
        .map(|session| session.id.clone())
}

/// **The one function that decides a refusal is over, and the one that applies it** (called after
/// every message by `update`). Removes, never hides:
/// - a refusal whose project has closed;
/// - a *limit* refusal whose limit no longer holds, by [`terminal_limit_reached`] and
///   [`run_limit_reached`];
/// - a *not trusted* refusal whose project is no longer restricted;
/// - a paste refusal whose terminal session has ended or is gone;
/// - mimlys's *"isn't trusted yet"* once its project is trusted.
///
/// Event notices (a launch that failed, a paste that was blocked) stay until their subject is gone
/// or the next attempt replaces them.
pub(super) fn remove_ended(state: &mut State) {
    let shell = &state.app_shell;

    state
        .notices
        .terminal_launch
        .retain(|id, refusal| match shell.state().project(id) {
            None => false,
            Some(project) => match refusal {
                TerminalLaunchRefusal::SessionLimitExceeded { .. } => {
                    terminal_limit_reached(project).is_some()
                }
                _ => true,
            },
        });

    state
        .notices
        .agent_run_launch
        .retain(|id, refusal| match shell.state().project(id) {
            None => false,
            Some(project) => match refusal {
                AgentRunLaunchRefusal::RunLimitExceeded { .. } => {
                    run_limit_reached(project).is_some()
                }
                refusal if names_a_project_that_is_not_trusted(refusal) => {
                    project_is_restricted(project)
                }
                _ => true,
            },
        });

    state.notices.terminal_paste.retain(|id, _| {
        shell.state().projects().iter().any(|project| {
            project.terminal_session(id).is_some_and(|session| {
                tekstide_core::project::terminal_status_is_active(session.status())
            })
        })
    });

    super::mimlys::remove_ended_untrusted_notices(state);
}
