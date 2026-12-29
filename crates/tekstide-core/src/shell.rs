use crate::app::{AddProjectOutcome, AppState, RemoveProjectError};
use crate::close::CloseAssessment;
use crate::command::AppCommand;
use crate::content::{
    EditOperation, ExternalChangeDecision, SaveDecision, TextCursor, TextViewport,
};
use crate::navigation::{TerminalLayoutClass, TerminalPanePolicy};
use crate::project::recent::RecentProjectState;
use crate::project::root::ProjectRootValidationError;
use crate::project::{
    ProjectContentError, ProjectId, SaveAllOutcome, explorer_node_kind_label,
    explorer_node_state_label, explorer_symlink_status_label, text_document_state_label,
};
use crate::project_board::ProjectBoardViewModel;
use crate::route::AppRoute;

#[derive(Debug, Default)]
pub struct ApplicationShell {
    state: AppState,
    route: AppRoute,
}

impl ApplicationShell {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn route(&self) -> AppRoute {
        self.route
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    pub fn state_mut(&mut self) -> &mut AppState {
        &mut self.state
    }

    /// RFC-039 PR-039-B: switching which project is active is also
    /// "enter that project and work in it" (D1's own workflow 4), so
    /// this mirrors `scan_active_project_explorer_directory`'s own
    /// shape -- the real state change (`AppState::switch_active_project`)
    /// plus the route change that makes it visible, in the one place a
    /// caller reaches either. Returns `false`, and leaves `route`
    /// untouched, when `project_id` does not name a currently-open
    /// project -- the same "nothing to navigate to" precedent every
    /// other route-changing wrapper here already sets.
    pub fn switch_active_project(&mut self, project_id: &ProjectId) -> bool {
        let switched = self.state.switch_active_project(project_id);
        if switched {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        switched
    }

    pub fn restore_recent_projects(&mut self, recent_project_state: RecentProjectState) {
        self.state.restore_recent_projects(recent_project_state);
    }

    pub fn recent_project_state(&self) -> RecentProjectState {
        self.state.recent_project_state()
    }

    pub fn dispatch(&mut self, command: AppCommand) {
        match command {
            AppCommand::OpenProjectBoard => {
                self.route = AppRoute::ProjectBoard;
            }
            AppCommand::OpenActiveProjectWorkspace => {
                if self.state.active_project().is_some() {
                    self.route = AppRoute::ActiveProjectWorkspace;
                }
            }
            AppCommand::ToggleActiveProjectMode => {
                if self.state.toggle_active_project_mode() {
                    self.route = AppRoute::ActiveProjectWorkspace;
                }
            }
            AppCommand::OpenActiveProjectSurface(surface) => {
                if self.state.open_active_project_surface(surface) {
                    self.route = AppRoute::ActiveProjectWorkspace;
                }
            }
            AppCommand::LaunchTerminal => {
                if self.state.open_active_project_terminal_workspace() {
                    self.route = AppRoute::ActiveProjectWorkspace;
                }
            }
            AppCommand::LaunchAgentRun => {
                if self.state.open_active_project_terminal_workspace() {
                    self.route = AppRoute::ActiveProjectWorkspace;
                }
            }
            AppCommand::OpenAuditView => {
                self.route = AppRoute::AuditView;
            }
        }
    }

    pub fn add_project_from_path(
        &mut self,
        selected_path: impl AsRef<std::path::Path>,
    ) -> Result<AddProjectOutcome, ProjectRootValidationError> {
        let outcome = self.state.add_project_from_path(selected_path)?;
        self.route = AppRoute::ProjectBoard;
        Ok(outcome)
    }

    /// RFC-058: the same wrapper shape as [`Self::add_project_from_path`]
    /// (the route always lands on the board, whether a project opened,
    /// was already open, or was refused), over `AppState::
    /// add_project_from_path_protected` rather than the unprotected call.
    pub fn add_project_from_path_protected(
        &mut self,
        selected_path: impl AsRef<std::path::Path>,
        state_root: &std::path::Path,
    ) -> Result<crate::app::ProjectOpenOutcome, ProjectRootValidationError> {
        let outcome = self
            .state
            .add_project_from_path_protected(selected_path, state_root)?;
        self.route = AppRoute::ProjectBoard;
        Ok(outcome)
    }

    pub fn close_project(
        &mut self,
        project_id: &ProjectId,
    ) -> Result<CloseAssessment, RemoveProjectError> {
        let assessment = self.state.close_project(project_id)?;
        self.route = AppRoute::ProjectBoard;
        Ok(assessment)
    }

    pub fn remove_recent_project(
        &mut self,
        project_id: &ProjectId,
    ) -> Result<(), RemoveProjectError> {
        self.state.remove_recent_project(project_id)
    }

    pub fn open_active_project_text_document(
        &mut self,
        selected_relative_path: impl AsRef<std::path::Path>,
    ) -> Result<(), ProjectContentError> {
        let result = self
            .state
            .open_active_project_text_document(selected_relative_path);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-065 PR-065-B: see [`crate::project::ProjectSession::reload_active_document`]'s own
    /// doc. No route change: unlike opening a document, reloading the active one never leaves
    /// the workspace route it was already in.
    pub fn reload_active_project_document(&mut self) -> Result<(), ProjectContentError> {
        self.state.reload_active_project_document()
    }

    /// RFC-065 PR-065-C: see
    /// [`crate::project::ProjectSession::cycle_to_next_open_document`]'s own doc. No route
    /// change: unlike opening a document, cycling within an already-open project never leaves
    /// the workspace route it was already in.
    pub fn cycle_to_next_open_document_in_active_project(&mut self) {
        self.state.cycle_to_next_open_document_in_active_project();
    }

    pub fn scan_active_project_explorer_directory(
        &mut self,
        selected_relative_path: impl Into<std::path::PathBuf>,
    ) -> Result<(), ProjectContentError> {
        let result = self
            .state
            .scan_active_project_explorer_directory(selected_relative_path);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-038 PR-038-F: the scan-only counterpart to
    /// [`Self::scan_active_project_explorer_directory`] -- that method
    /// unconditionally sets `route` to `ActiveProjectWorkspace`, correct
    /// for a user's own explicit navigation, wrong for a caller that
    /// only wants a background re-scan without changing what route the
    /// user is looking at. This one never touches `self.route` at all.
    pub fn scan_active_project_explorer_directory_without_navigating(
        &mut self,
        selected_relative_path: impl Into<std::path::PathBuf>,
    ) -> Result<(), ProjectContentError> {
        self.state
            .scan_active_project_explorer_directory_without_navigating(selected_relative_path)
    }

    pub fn replace_active_project_text(
        &mut self,
        text: impl Into<String>,
    ) -> Result<(), ProjectContentError> {
        let result = self.state.replace_active_project_text(text);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-006 Amendment 1.
    pub fn set_active_project_cursor(
        &mut self,
        cursor: TextCursor,
    ) -> Result<(), ProjectContentError> {
        let result = self.state.set_active_project_cursor(cursor);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-057 PR-057-B.
    pub fn set_active_project_viewport(
        &mut self,
        viewport: TextViewport,
    ) -> Result<(), ProjectContentError> {
        let result = self.state.set_active_project_viewport(viewport);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-057 D3.
    pub fn record_active_project_edit_operation(
        &mut self,
        operation: EditOperation,
    ) -> Result<(), ProjectContentError> {
        let result = self.state.record_active_project_edit_operation(operation);
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    pub fn undo_active_project_document(
        &mut self,
    ) -> Result<Option<EditOperation>, ProjectContentError> {
        let result = self.state.undo_active_project_document();
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    pub fn redo_active_project_document(
        &mut self,
    ) -> Result<Option<EditOperation>, ProjectContentError> {
        let result = self.state.redo_active_project_document();
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    pub fn save_active_project_text_document(
        &mut self,
    ) -> Result<SaveDecision, ProjectContentError> {
        let result = self.state.save_active_project_text_document();
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    /// RFC-065 PR-065-D: see [`crate::project::ProjectSession::save_all_text_documents`]'s own
    /// doc. Same route handling as [`Self::save_active_project_text_document`] above.
    pub fn save_all_active_project_text_documents(&mut self) -> SaveAllOutcome {
        let outcome = self.state.save_all_active_project_text_documents();
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        outcome
    }

    pub fn refresh_active_project_text_document(
        &mut self,
    ) -> Result<ExternalChangeDecision, ProjectContentError> {
        let result = self.state.refresh_active_project_text_document();
        if self.state.active_project().is_some() {
            self.route = AppRoute::ActiveProjectWorkspace;
        }
        result
    }

    pub fn project_board(&self) -> ProjectBoardViewModel {
        ProjectBoardViewModel::from_app_state(&self.state)
    }

    pub fn render_text(&self) -> String {
        match self.route {
            AppRoute::ProjectBoard => render_project_board(&self.project_board()),
            AppRoute::ActiveProjectWorkspace => render_active_project_workspace(&self.state),
            // RFC-059 D7: the real query against the audit store, and the
            // filters/page it was run with, are GUI-crate-only state
            // (`crate audit::AuditStore` needs real I/O to open) -- this
            // headless text render has nothing of `AppState`'s own to
            // show for this route, the same honest-empty shape every
            // other route-level fact here already has when there is
            // nothing to say.
            AppRoute::AuditView => "Audit View\n".to_owned(),
        }
    }
}

fn render_active_project_workspace(state: &AppState) -> String {
    let Some(project) = state.active_project() else {
        return "Active Project Workspace\n\nNo project surface is open yet.\n".to_owned();
    };

    let mut output = String::from("Active Project Workspace\n\n");
    output.push_str(project.display_name());
    output.push_str(" | ");
    output.push_str(project.mode().label());
    output.push_str(" | surface: ");
    output.push_str(project.open_surface().label());
    output.push_str(" | visible terminal panes: ");
    let pane_policy = TerminalPanePolicy::for_layout(TerminalLayoutClass::Wide);
    let requested_panes = requested_visible_panes(project.resource_limits().visible_terminal_limit);
    output.push_str(&pane_policy.visible_pane_count(requested_panes).to_string());
    output.push('\n');

    let content_workspace = project.content_workspace();
    output.push_str("content status: ");
    output.push_str(content_workspace.status().label());
    output.push_str(" | explorer: ");
    output.push_str(content_workspace.explorer_status().label());
    output.push_str(" | selected: ");
    let selected = content_workspace.selected_explorer_path();
    if selected.as_os_str().is_empty() {
        output.push_str("(project root)");
    } else {
        output.push_str(&selected.display().to_string());
    }
    if let Some(document) = content_workspace.active_document() {
        output.push_str(" | active file: ");
        output.push_str(
            &document
                .target()
                .selected_relative_path
                .display()
                .to_string(),
        );
        output.push_str(" | document: ");
        output.push_str(text_document_state_label(document.state()));
        output.push_str(" | unsaved files: ");
        output.push_str(&project.runtime_summary().dirty_files.to_string());
    } else {
        output.push_str(" | active file: none | unsaved files: ");
        output.push_str(&project.runtime_summary().dirty_files.to_string());
    }
    if let Some(message) = content_workspace.status().message() {
        output.push_str(" | message: ");
        output.push_str(message);
    }
    output.push('\n');
    if let Some(message) = content_workspace.explorer_status().message() {
        output.push_str("explorer message: ");
        output.push_str(message);
        output.push('\n');
    }
    if let Some(scan) = content_workspace.explorer_scan() {
        output.push_str("explorer directory: ");
        let directory = &scan.directory.selected_relative_path;
        if directory.as_os_str().is_empty() {
            output.push_str("(project root)");
        } else {
            output.push_str(&directory.display().to_string());
        }
        output.push_str(" | entries: ");
        output.push_str(&scan.nodes.len().to_string());
        output.push_str(" | truncated: ");
        output.push_str(if scan.truncated { "yes" } else { "no" });
        output.push('\n');

        for node in &scan.nodes {
            output.push_str(" - ");
            output.push_str(&node.relative_path.display().to_string());
            output.push_str(" [");
            output.push_str(explorer_node_kind_label(node.kind));
            output.push_str(" | ");
            output.push_str(explorer_node_state_label(&node.state));
            output.push_str(" | symlink: ");
            output.push_str(explorer_symlink_status_label(node.symlink_status));
            output.push_str("]\n");
        }
    }
    output.push_str("content panes: 1\n");
    output
}

fn requested_visible_panes(limit: Option<u32>) -> u8 {
    limit
        .unwrap_or(u32::from(
            TerminalPanePolicy::for_layout(TerminalLayoutClass::Wide).max_visible_panes,
        ))
        .min(u32::from(u8::MAX)) as u8
}

fn render_project_board(view_model: &ProjectBoardViewModel) -> String {
    let mut output = String::from("Tekstide\nProject Board\n\n");

    if let Some(empty_state) = &view_model.empty_state {
        // RFC-038 PR-038-E: no longer renders bracketed action names here
        // -- `ProjectBoardEmptyState::primary_action`/`secondary_action`
        // are gone (this harness was the one production reader the task
        // breakdown's "read by nothing" premise missed; see this slice's
        // own qa-evidence.md finding). This pre-GUI harness has no
        // concept of what actions the real frontend offers, so it says
        // only what it can honestly know: the board is empty.
        output.push_str(&empty_state.heading);
        output.push('\n');
        return output;
    }

    for row in &view_model.rows {
        output.push_str(&row.display_name);
        output.push_str(" | ");
        output.push_str(&row.root_path_hint);
        if let Some(secondary_path_hint) = &row.secondary_path_hint {
            output.push_str(" -> ");
            output.push_str(secondary_path_hint);
        }
        if let Some(availability_label) = &row.availability_label {
            output.push_str(" | ");
            output.push_str(availability_label);
        }
        output.push_str(" | trust: ");
        output.push_str(&row.trust_label);
        output.push_str(" | security: ");
        output.push_str(&row.security_mode_label);
        output.push_str(" | branch/status: ");
        output.push_str(&row.branch_status.label());
        output.push_str(" | terminals: ");
        output.push_str(&row.terminal_count.label());
        output.push_str(" | agents: ");
        output.push_str(&row.agent_run_count.label());
        output.push_str(" | approvals: ");
        output.push_str(&row.approval_count.label());
        output.push_str(" | reviews: ");
        output.push_str(&row.review_count.label());
        output.push_str(" | dirty: ");
        output.push_str(&row.dirty_file_count.label());
        // RFC-082 slice A: only when `[mimlys]` is set.
        if let Some(waiting) = row.mimlys_count {
            output.push_str(" | mimlys waiting: ");
            output.push_str(&waiting.to_string());
        }
        output.push_str(" | attention: ");
        output.push_str(&row.attention_label);
        output.push('\n');
    }

    output
}

#[cfg(test)]
mod tests;
