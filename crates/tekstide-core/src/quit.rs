//! RFC-081 D1: does quitting Tekstide lose something, so that it must ask first?
//!
//! **One predicate, read by the quit now and by the project close in slice E** (RFC-066 D4: one
//! source of truth). It is built from [`assess_close`]'s reasons, plus a reading of each terminal
//! (`TerminalRuntime::terminal_activity`), because [`assess_close`] counts every active terminal
//! as a running process, an idle shell included, and a question that appears on nearly every quit
//! is one nobody reads (RFC-039 §1).
//!
//! **A quit is never refused** (D3): this decides only whether to ask, and what to say. The
//! decision is pure, so its table is a unit test.
//!
//! **Every failure to read counts as "running something"** (D1): a terminal that could not be
//! read, a provider whose counts are not known, a process count that the readings do not explain.
//! Each can only add a question, never remove one.

use std::path::PathBuf;

use crate::close::{CloseAssessment, CloseReasonCode, CloseResourceSummary, assess_close};
use crate::project::ProjectId;
use crate::runtime::terminal::TerminalActivity;

/// What is known about one open project at the moment of the close request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectQuitReading {
    pub project_id: ProjectId,
    /// The project's canonical root, which the dialog names it by (RFC-039 §2).
    pub canonical_path: PathBuf,
    /// The counts [`assess_close`] reads.
    pub resources: CloseResourceSummary,
    /// One reading for each active terminal of this project that **no active agent run owns**.
    /// An agent run's own terminal is not here: the run is counted as an agent run, once.
    pub terminals: Vec<TerminalActivity>,
    /// Every active terminal of this project, idle or not, owned by a run or not. All of them
    /// close on a quit, which the dialog says once.
    pub open_terminals: u32,
    /// Agent runs in progress in this project.
    pub active_agent_runs: u32,
}

/// What one project holds that a quit counts, before any terminal is read. The shell reads each of
/// `unowned_terminals` (`TerminalRuntime::terminal_activity`) to make a [`ProjectQuitReading`].
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QuitInventory {
    /// Every active terminal, idle or not, owned by an agent run or not.
    pub open_terminals: u32,
    /// The active terminals no active agent run owns, which are the ones to read.
    pub unowned_terminals: Vec<crate::domain::TerminalId>,
    /// Agent runs in progress.
    pub active_agent_runs: u32,
}

/// What the dialog is asked to say, by kind, across all projects.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QuitQuestion {
    /// Terminals running something besides an idle shell, including any that could not be read.
    pub busy_terminals: u32,
    pub agent_runs: u32,
    pub unsaved_files: u32,
    pub pending_approvals: u32,
    pub review_ready_changes: u32,
    /// Projects whose counts could not be read, so the dialog says it could not check.
    pub projects_not_checked: u32,
    /// Whether any terminal is open at all, idle or not: "All terminals close" is then said.
    pub any_terminal_open: bool,
    /// The projects that have something to say, in the order they were given.
    pub projects: Vec<QuitProject>,
}

/// A project that has something to lose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuitProject {
    pub project_id: ProjectId,
    pub canonical_path: PathBuf,
}

/// The answer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum QuitAssessment {
    /// Nothing in any project would be lost. The window closes at once, after RFC-081 D4.
    NothingWouldBeLost,
    /// Something would be lost, or could not be checked. Ask.
    Ask(QuitQuestion),
}

/// What one project contributes to the question.
#[derive(Default)]
struct ProjectFindings {
    busy_terminals: u32,
    agent_runs: u32,
    unsaved_files: u32,
    pending_approvals: u32,
    review_ready_changes: u32,
    not_checked: bool,
}

impl ProjectFindings {
    fn is_anything(&self) -> bool {
        self.busy_terminals > 0
            || self.agent_runs > 0
            || self.unsaved_files > 0
            || self.pending_approvals > 0
            || self.review_ready_changes > 0
            || self.not_checked
    }
}

/// RFC-081 D1: whether a quit must ask, over every open project. See the module doc.
pub fn assess_quit(projects: &[ProjectQuitReading]) -> QuitAssessment {
    let mut question = QuitQuestion::default();
    for project in projects {
        question.any_terminal_open |= project.open_terminals > 0;
        let findings = findings_for(project);
        if !findings.is_anything() {
            continue;
        }
        question.busy_terminals += findings.busy_terminals;
        question.agent_runs += findings.agent_runs;
        question.unsaved_files += findings.unsaved_files;
        question.pending_approvals += findings.pending_approvals;
        question.review_ready_changes += findings.review_ready_changes;
        question.projects_not_checked += u32::from(findings.not_checked);
        question.projects.push(QuitProject {
            project_id: project.project_id.clone(),
            canonical_path: project.canonical_path.clone(),
        });
    }
    if question.projects.is_empty() {
        QuitAssessment::NothingWouldBeLost
    } else {
        QuitAssessment::Ask(question)
    }
}

fn findings_for(project: &ProjectQuitReading) -> ProjectFindings {
    let resources = &project.resources;
    let mut findings = ProjectFindings {
        busy_terminals: project
            .terminals
            .iter()
            .filter(|activity| **activity == TerminalActivity::RunningSomething)
            .count() as u32,
        agent_runs: project.active_agent_runs,
        ..ProjectFindings::default()
    };

    // `assess_close`'s count of running processes is every active terminal plus every agent run
    // without a terminal. The readings above say which of those are busy. A count that the
    // terminals and runs do not account for is a process nothing has read: it counts as running
    // something, never as nothing.
    let accounted = project
        .open_terminals
        .saturating_add(project.active_agent_runs);
    findings.busy_terminals += resources.running_processes.saturating_sub(accounted);

    match assess_close(resources) {
        CloseAssessment::SafeToClose => {}
        CloseAssessment::UnsupportedOrUnknown { .. } => findings.not_checked = true,
        CloseAssessment::NeedsConfirmation { reasons } => {
            for reason in reasons {
                match reason.code {
                    // Decided by the readings above, not by the count: an idle shell is a running
                    // process to `assess_close` and nothing to lose to a quit.
                    CloseReasonCode::RunningProcess => {}
                    CloseReasonCode::DirtyFile => findings.unsaved_files = resources.dirty_files,
                    CloseReasonCode::PendingApproval => {
                        findings.pending_approvals = resources.pending_approvals;
                    }
                    CloseReasonCode::ReviewReadyChange => {
                        findings.review_ready_changes = resources.review_ready_changes;
                    }
                    CloseReasonCode::ProviderUnavailable
                    | CloseReasonCode::ProviderNotImplemented
                    | CloseReasonCode::ProviderUnknown
                    | CloseReasonCode::ProviderMissing
                    | CloseReasonCode::OtherKnownRisk => findings.not_checked = true,
                }
            }
        }
    }
    findings
}

#[cfg(test)]
mod tests;
