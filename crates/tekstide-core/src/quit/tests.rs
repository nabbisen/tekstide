//! RFC-081 D8: the decision of D1, over every reason code and provider state.

use super::*;
use crate::close::CloseResourceProviderState;

fn project(name: &str) -> ProjectQuitReading {
    ProjectQuitReading {
        project_id: ProjectId::new_uuid(),
        canonical_path: PathBuf::from(format!("/work/{name}")),
        resources: CloseResourceSummary::default(),
        terminals: Vec::new(),
        open_terminals: 0,
        active_agent_runs: 0,
    }
}

/// A project with `idle` idle shells and `busy` busy terminals open, the counts `assess_close`
/// reads set the way the project session sets them: every active terminal is a running process.
fn project_with_terminals(name: &str, idle: u32, busy: u32) -> ProjectQuitReading {
    let mut reading = project(name);
    reading.terminals = std::iter::repeat_n(TerminalActivity::IdleShell, idle as usize)
        .chain(std::iter::repeat_n(
            TerminalActivity::RunningSomething,
            busy as usize,
        ))
        .collect();
    reading.open_terminals = idle + busy;
    reading.resources.running_processes = idle + busy;
    reading
}

fn asked(projects: &[ProjectQuitReading]) -> QuitQuestion {
    match assess_quit(projects) {
        QuitAssessment::Ask(question) => question,
        QuitAssessment::NothingWouldBeLost => panic!("this reading must ask"),
    }
}

fn assert_does_not_ask(projects: &[ProjectQuitReading]) {
    assert_eq!(assess_quit(projects), QuitAssessment::NothingWouldBeLost);
}

#[test]
fn no_open_project_asks_nothing() {
    assert_does_not_ask(&[]);
}

#[test]
fn an_open_project_with_nothing_in_it_asks_nothing() {
    assert_does_not_ask(&[project("quiet")]);
}

/// Acceptance-time decision 5: a terminal with only its idle shell does not ask, however many
/// there are. `assess_close` counts each of them as a running process, which is why the readings
/// decide.
#[test]
fn terminals_with_only_their_idle_shells_ask_nothing() {
    assert_does_not_ask(&[project_with_terminals("shells", 3, 0)]);
}

#[test]
fn a_terminal_running_something_asks_and_is_counted() {
    let question = asked(&[project_with_terminals("busy", 2, 1)]);
    assert_eq!(question.busy_terminals, 1);
    assert!(question.any_terminal_open);
    assert_eq!(question.projects.len(), 1);
    assert_eq!(
        question.projects[0].canonical_path,
        PathBuf::from("/work/busy")
    );
}

/// An agent run asks, and is counted once: its own terminal is not also a busy terminal.
#[test]
fn an_agent_run_asks_and_is_counted_once() {
    let mut reading = project("agent");
    reading.active_agent_runs = 1;
    reading.open_terminals = 1;
    reading.resources.running_processes = 1;
    let question = asked(&[reading]);
    assert_eq!(question.agent_runs, 1);
    assert_eq!(question.busy_terminals, 0);
}

#[test]
fn an_agent_run_without_a_terminal_asks() {
    let mut reading = project("agent");
    reading.active_agent_runs = 1;
    reading.resources.running_processes = 1;
    assert_eq!(asked(&[reading]).agent_runs, 1);
}

/// Decision 1: unsaved files alone ask. Ablation: a dirty file does not ask.
#[test]
fn an_unsaved_file_alone_asks() {
    let mut reading = project("dirty");
    reading.resources.dirty_files = 2;
    let question = asked(&[reading]);
    assert_eq!(question.unsaved_files, 2);
    assert_eq!(question.busy_terminals, 0);
}

/// Decision 2: a pending approval is named, and asks. Ablation: `PendingApproval` does not ask.
#[test]
fn a_pending_approval_alone_asks() {
    let mut reading = project("approval");
    reading.resources.pending_approvals = 3;
    assert_eq!(asked(&[reading]).pending_approvals, 3);
}

#[test]
fn a_review_ready_change_alone_asks() {
    let mut reading = project("review");
    reading.resources.review_ready_changes = 1;
    assert_eq!(asked(&[reading]).review_ready_changes, 1);
}

/// A provider whose state is not known: with nothing else to name, `assess_close` has no reason
/// and reports `UnsupportedOrUnknown`. A quit asks, and says it could not check, rather than
/// claiming nothing is there.
#[test]
fn a_provider_that_cannot_be_read_asks_that_it_could_not_check() {
    for state in [
        CloseResourceProviderState::Unavailable,
        CloseResourceProviderState::NotImplemented,
        CloseResourceProviderState::Unknown,
    ] {
        let mut reading = project("unread");
        reading.resources.provider_state = state;
        let question = asked(&[reading]);
        assert_eq!(question.projects_not_checked, 1, "{state:?}");
        assert_eq!(question.busy_terminals, 0, "{state:?}");
    }
    let mut missing = project("missing");
    missing.resources = CloseResourceSummary::provider_missing();
    assert_eq!(asked(&[missing]).projects_not_checked, 1);
}

/// The same states with something else to name: both are said, each once.
#[test]
fn a_provider_that_cannot_be_read_beside_another_reason_says_both() {
    for state in [
        CloseResourceProviderState::Unavailable,
        CloseResourceProviderState::NotImplemented,
        CloseResourceProviderState::Unknown,
    ] {
        let mut reading = project("both");
        reading.resources.provider_state = state;
        reading.resources.dirty_files = 1;
        let question = asked(&[reading]);
        assert_eq!(question.projects_not_checked, 1, "{state:?}");
        assert_eq!(question.unsaved_files, 1, "{state:?}");
    }
}

/// D1's last rule: a failure to read only ever adds a question. A process count that the open
/// terminals and agent runs do not account for is a process nothing has read.
#[test]
fn a_running_process_count_that_nothing_accounts_for_counts_as_running_something() {
    let mut reading = project_with_terminals("unexplained", 1, 0);
    reading.resources.running_processes = 3;
    let question = asked(&[reading]);
    assert_eq!(question.busy_terminals, 2);
}

/// Several projects add up by kind; only the projects with something to say are named, in the
/// order given; "all terminals close" is said when any terminal is open, named or not.
#[test]
fn several_projects_add_up_by_kind_and_only_the_ones_with_something_are_named() {
    let mut dirty = project("dirty");
    dirty.resources.dirty_files = 2;
    let mut approvals = project_with_terminals("approvals", 0, 1);
    approvals.resources.pending_approvals = 1;
    let shells_only = project_with_terminals("shells", 2, 0);
    let question = asked(&[dirty, shells_only, approvals]);
    assert_eq!(question.unsaved_files, 2);
    assert_eq!(question.pending_approvals, 1);
    assert_eq!(question.busy_terminals, 1);
    let named: Vec<_> = question
        .projects
        .iter()
        .map(|project| project.canonical_path.clone())
        .collect();
    assert_eq!(
        named,
        vec![
            PathBuf::from("/work/dirty"),
            PathBuf::from("/work/approvals")
        ]
    );
    assert!(question.any_terminal_open);
}

#[test]
fn an_idle_terminal_in_a_quiet_project_still_says_all_terminals_close_when_another_project_asks() {
    let mut dirty = project("dirty");
    dirty.resources.dirty_files = 1;
    let shells_only = project_with_terminals("shells", 1, 0);
    assert!(asked(&[dirty, shells_only]).any_terminal_open);
}

#[test]
fn no_terminal_open_says_nothing_about_terminals() {
    let mut dirty = project("dirty");
    dirty.resources.dirty_files = 1;
    assert!(!asked(&[dirty]).any_terminal_open);
}
