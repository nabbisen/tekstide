use crate::agent::AgentRunLaunchPlan;
use crate::agent::AgentRunTranscriptCaptureError;
use crate::agent::AgentTerminalLaunchIntent;
use crate::approval::{
    ApprovalChannelEndpoint, ApprovalChannelErrorReason, ApprovalChannelPathError,
    ApprovalChannelPathRequest, ApprovalChannelPathResolver, validate_token,
};
use crate::runtime::terminal::{
    AdapterApprovalConfig, TerminalEnvironmentPolicy, TerminalLaunchError, TerminalLaunchSpec,
    TerminalRuntime, TerminalRuntimeEvent, TerminationOutcome, terminal_kind_from_compatibility,
};
use crate::transcript::{
    TranscriptLocalDataSummary, TranscriptRetentionLimits, agent_run_may_still_be_writing,
    clear_stale_expired_mark, is_transcript_expired, mark_transcript_expired_if_due,
    most_recent_activity_seconds, product_run_directory_of, remove_run_record_files,
    run_record_bytes, scan_project_transcripts,
};
use std::fs;
use std::path::{Path, PathBuf};

use crate::close::{CloseResourceProviderState, CloseResourceSummary};
use crate::content::{
    EditOperation, ExternalChangeDecision, RecoveredBufferInit, SaveDecision, TextCursor,
    TextDocumentOpenPolicy, TextViewport,
};
use crate::domain::{
    AgentCompatibilityLevel, AgentRun, AgentRunId, AgentRunStatus, AgentRunTransitionError,
    ApprovalDecision, ApprovalId, ApprovalRequest, AuditEvent, ChangeAssociationConfidence,
    ChangeDetectionStatus, ChangeSet, ChangeSetId, DomainTimestamp, OwnershipError,
    ProjectGitSummary, ProjectId, ProjectProviderState, ProjectRootLocation, ReviewState,
    TerminalId, TerminalSession, TerminalStatus, TerminalTransitionError, Transcript,
    TranscriptAbsence, TranscriptId, TranscriptOrigin, VisibleSlot,
};

use super::{ProjectRuntimeSummary, WorkspaceTrust};
use crate::change_detection::{
    ChangedPathValidationError, DetectedChanges, GeneratedChangeDetector, ReviewBaseline,
};
use crate::metadata::{
    ProjectFileState, ProjectMode, ProjectOpenSurface, ProjectResourceLimits, ProjectWarningState,
};
use crate::root::{FileExplorerScanPolicy, ProjectRootHandle, ValidProjectRoot};
use crate::workspace::{
    ProjectActiveFileLaunchAssessment, ProjectContentError, ProjectContentWorkspace, SaveAllOutcome,
};

/// What one project holds that a quit counts, before any terminal is read (RFC-081 D1). Defined
/// here, with the project that produces it, so that the quit predicate (`quit`) depends on the
/// project and the project does not depend on the quit: a cycle between the two is a regression
/// the capability graph gate refuses. The shell reads each of `unowned_terminals`
/// (`TerminalRuntime::terminal_activity`) to make a `quit::ProjectQuitReading`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct QuitInventory {
    /// Every active terminal, idle or not, owned by an agent run or not.
    pub open_terminals: u32,
    /// The active terminals no active agent run owns, which are the ones to read.
    pub unowned_terminals: Vec<TerminalId>,
    /// Agent runs in progress.
    pub active_agent_runs: u32,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectSession {
    id: ProjectId,
    /// RFC-077 D7.1 (review 699's required fix): held whole, not
    /// decomposed into loose `display_name`/`root_path`/
    /// `canonical_root_path` fields -- the validated value now travels
    /// intact from `ProjectRootValidator` through `app` into this
    /// struct, never re-claimed from parts a caller could have
    /// fabricated. `display_name`/`root_path`/`canonical_root_path`
    /// below delegate to it, unchanged in name and return type, so no
    /// external caller sees this.
    valid_root: ValidProjectRoot,
    trust_state: WorkspaceTrust,
    created_at: DomainTimestamp,
    last_opened_at: DomainTimestamp,
    last_activity_at: DomainTimestamp,
    open_surface: ProjectOpenSurface,
    mode: ProjectMode,
    resource_limits: ProjectResourceLimits,
    content_workspace: ProjectContentWorkspace,
    file_state: ProjectFileState,
    git_summary: ProjectGitSummary,
    /// RFC-030 PR-030-B: true from the moment a background Git evaluation
    /// is triggered (project open, or a managed process belonging to this
    /// project ending) until `set_git_summary` lands its result. Its only
    /// job is stopping a second trigger from starting a second evaluation
    /// while one is already running -- `git_summary` itself is left
    /// exactly as it was (D1' §6: never show stale state as current is
    /// about not claiming a *new* answer, not about clearing the old one
    /// while a fresher one is pending).
    git_summary_refresh_in_flight: bool,
    warning_state: ProjectWarningState,
    runtime_summary: ProjectRuntimeSummary,
    terminal_sessions: Vec<TerminalSession>,
    agent_runs: Vec<AgentRun>,
    approval_requests: Vec<ApprovalRequest>,
    transcripts: Vec<Transcript>,
    change_sets: Vec<ChangeSet>,
    audit_events: Vec<AuditEvent>,
    /// RFC-022 PR-022-D: the selected-run concept the review gate asks
    /// for, since `ProjectOpenSurface::AgentRunDetail` carries no id of
    /// its own. An explicit field, not derived at render time the way
    /// `active_terminal_focus` derives "which terminal" from
    /// `VisibleSlot::Primary` -- there is no slot system for agent runs,
    /// and RFC-022 explicitly does not build one (multiple concurrent
    /// runs are a non-goal "unless it falls out for free"). Set to the
    /// just-launched run on every successful `attach_agent_launch_plan`;
    /// nothing else mutates it yet -- a user explicitly selecting a
    /// *different*, already-running run is the future detail view's
    /// concern (RFC-020's report surface), not this slice's.
    selected_agent_run: Option<AgentRunId>,
    /// RFC-022 PR-022-E ("the arrival model"): which of `approval_requests`
    /// are known to have expired (their adapter's connection closed
    /// before a decision was made) -- tracked separately from
    /// `ApprovalRequest.decision`, which stays `Pending` for an expired
    /// request by design (nobody decided; recording anything else would
    /// be false, and `ApprovalCoordinator`'s own domain model is
    /// unchanged by this RFC). `pending_approvals` excludes ids in this
    /// set, per the gate's own requirement that expired proposals stop
    /// counting toward `AttentionState::ApprovalNeeded`. Set via
    /// `mark_approval_expired`; nothing removes an id from it (an
    /// expired request does not un-expire).
    expired_approval_ids: std::collections::HashSet<ApprovalId>,
    /// RFC-033 PR-033-B: the per-run transcript-capture opt-out, a
    /// project-scoped preference the same way `trust_state` is --
    /// persists across a restart for the same reasoning
    /// (`restore_transcript_capture_declined`'s own doc comment). `false`
    /// (capture stays on) by default: RFC-033 does not revisit RFC-011's
    /// capture-on default, only gives a user a way to decline it.
    transcript_capture_declined: bool,
    /// RFC-056 D6: runs restored from their records. Kept apart from
    /// `agent_runs` on purpose -- see `session/run_records.rs`.
    restored_agent_runs: Vec<AgentRun>,
    /// Where each restored run's record was found.
    restored_run_directories: std::collections::HashMap<AgentRunId, PathBuf>,
    /// RFC-056 D9: the record last written, or last read, for each run, so a
    /// pass writes only what changed.
    run_records_written: std::collections::HashMap<AgentRunId, crate::transcript::RunRecord>,
    /// RFC-056 D7: what this session set aside, for the board to name.
    run_records_set_aside: RunRecordsSetAside,
    /// RFC-056, review 438: where a launched run's record still is after
    /// retention removed its transcript. The tombstone's own path is empty,
    /// so this is how a later annotation and a later purge find the record.
    record_directories_after_expiry: std::collections::HashMap<AgentRunId, PathBuf>,
}

mod run_records;
pub use run_records::{
    RunAnnotationError, RunRecordPersistSummary, RunRecordWrite, RunRecordsSetAside,
};

/// RFC-077 Stage 8, D5 move 2: `agent::AgentRunLaunchProject`'s own
/// provider, placed here rather than in `agent` because `project`
/// already has an edge to `agent` (this file's own `use crate::agent::
/// ...` above) -- the same placement rule Stage 5's `impl
/// CommandAuditRecorder for AuditCoordinator` established.
impl crate::agent::AgentRunLaunchProject for ProjectSession {
    fn id(&self) -> &ProjectId {
        self.id()
    }

    fn trust_state(&self) -> WorkspaceTrust {
        self.trust_state()
    }

    fn canonical_root_path(&self) -> &Path {
        self.canonical_root_path()
    }
}

/// RFC-077 Stage 9, D5 move 2: `runtime::terminal::TerminalLaunchProject`'s
/// own provider, placed here for the same reason the trait above is --
/// `project` already has an edge to `runtime` (this file's own `use
/// crate::runtime::terminal::...` elsewhere), so the impl adds no new
/// edge.
impl crate::runtime::terminal::TerminalLaunchProject for ProjectSession {
    fn id(&self) -> &ProjectId {
        self.id()
    }

    fn canonical_root_path(&self) -> &Path {
        self.canonical_root_path()
    }
}

impl ProjectSession {
    /// RFC-077 D7.1 (review 699's required fix): takes the already-minted
    /// `ValidProjectRoot` whole, not three loose values rebuilt into one
    /// -- the validated value travels intact from
    /// `ProjectRootValidator` through `app` into this struct now, rather
    /// than being decomposed and re-claimed.
    pub fn new(id: ProjectId, valid_root: ValidProjectRoot) -> Self {
        let opened_at = DomainTimestamp::now_utc();
        Self {
            id,
            valid_root,
            trust_state: WorkspaceTrust::Restricted,
            created_at: opened_at.clone(),
            last_opened_at: opened_at.clone(),
            last_activity_at: opened_at,
            open_surface: ProjectOpenSurface::ProjectDashboard,
            mode: ProjectMode::Content,
            resource_limits: ProjectResourceLimits::default(),
            content_workspace: ProjectContentWorkspace::default(),
            file_state: ProjectFileState::default(),
            git_summary: ProjectGitSummary::default(),
            git_summary_refresh_in_flight: false,
            warning_state: ProjectWarningState::default(),
            runtime_summary: ProjectRuntimeSummary::default(),
            terminal_sessions: Vec::new(),
            agent_runs: Vec::new(),
            approval_requests: Vec::new(),
            transcripts: Vec::new(),
            change_sets: Vec::new(),
            audit_events: Vec::new(),
            selected_agent_run: None,
            expired_approval_ids: std::collections::HashSet::new(),
            transcript_capture_declined: false,
            restored_agent_runs: Vec::new(),
            restored_run_directories: std::collections::HashMap::new(),
            run_records_written: std::collections::HashMap::new(),
            run_records_set_aside: RunRecordsSetAside::default(),
            record_directories_after_expiry: std::collections::HashMap::new(),
        }
    }

    pub fn id(&self) -> &ProjectId {
        &self.id
    }

    pub fn display_name(&self) -> &str {
        self.valid_root.display_name()
    }

    pub fn root_path(&self) -> &PathBuf {
        self.valid_root.selected_path()
    }

    pub fn canonical_root_path(&self) -> &PathBuf {
        self.valid_root.canonical_path()
    }

    /// RFC-077 D7.1: `change_detection` no longer names `ProjectSession`
    /// directly (the back-edge the gate's `project` capability-submodule
    /// bound is blocked on) -- this is the one place that assembles the
    /// two values it reads (`id`, `canonical_root_path`) into the
    /// `domain` vocabulary type it now takes instead, since `project` is
    /// the module with an edge to both already.
    pub fn root_location(&self) -> ProjectRootLocation {
        ProjectRootLocation {
            id: self.id.clone(),
            canonical_root_path: self.canonical_root_path().clone(),
        }
    }

    /// RFC-077 D7.1: replaces `ProjectRootHandle::from_project_session(&self)`
    /// -- `root` no longer names `ProjectSession` at all, so this method
    /// lives here instead. Review 699's required fix: hands over the
    /// `ValidProjectRoot` this struct already holds whole, rather than
    /// rebuilding one from parts (the bypass the first version of this
    /// change left open). Every caller that used to write
    /// `ProjectRootHandle::from_project_session(&project)` now writes
    /// `project.root_handle()`.
    pub fn root_handle(&self) -> ProjectRootHandle {
        ProjectRootHandle::new(self.id.clone(), self.valid_root.clone())
    }

    pub fn trust_state(&self) -> WorkspaceTrust {
        self.trust_state
    }

    /// RFC-033 PR-033-B: `true` means this project's future agent runs
    /// should not have their terminal output captured to a transcript
    /// file. Declining is per-run scope, not retroactive -- it says
    /// nothing about transcripts that already exist (`what-purge-must-remove.md`'s
    /// own required distinction: declining future capture and deleting
    /// past transcripts are two separate acts).
    pub fn transcript_capture_declined(&self) -> bool {
        self.transcript_capture_declined
    }

    pub fn created_at(&self) -> &DomainTimestamp {
        &self.created_at
    }

    pub fn last_opened_at(&self) -> &DomainTimestamp {
        &self.last_opened_at
    }

    pub fn last_activity_at(&self) -> &DomainTimestamp {
        &self.last_activity_at
    }

    pub fn open_surface(&self) -> ProjectOpenSurface {
        self.open_surface
    }

    pub fn mode(&self) -> ProjectMode {
        self.mode
    }

    pub fn resource_limits(&self) -> ProjectResourceLimits {
        self.resource_limits
    }

    pub fn content_workspace(&self) -> &ProjectContentWorkspace {
        &self.content_workspace
    }

    /// RFC-026 D1 and D7: the directories this project should be watching, every one
    /// admitted by the access policy, and the refusals the policy gave for the rest.
    pub fn watched_directories(
        &self,
    ) -> (
        std::collections::BTreeSet<crate::watch::WatchedDirectory>,
        Vec<(PathBuf, crate::watch::WatchAdmissionError)>,
    ) {
        let root = self.root_handle();
        let (expanded, open_document_directories) = self.content_workspace.watch_inputs();
        crate::watch::desired_directories(&root, &expanded, &open_document_directories)
    }

    pub fn file_state(&self) -> &ProjectFileState {
        &self.file_state
    }

    pub fn git_summary(&self) -> &ProjectGitSummary {
        &self.git_summary
    }

    pub fn git_summary_refresh_in_flight(&self) -> bool {
        self.git_summary_refresh_in_flight
    }

    pub fn warning_state(&self) -> &ProjectWarningState {
        &self.warning_state
    }

    pub fn runtime_summary(&self) -> &ProjectRuntimeSummary {
        &self.runtime_summary
    }

    pub fn close_resource_summary(&self) -> &CloseResourceSummary {
        &self.runtime_summary.close_resources
    }

    pub fn terminal_sessions(&self) -> &[TerminalSession] {
        &self.terminal_sessions
    }

    pub fn terminal_session(&self, terminal_id: &TerminalId) -> Option<&TerminalSession> {
        self.terminal_sessions
            .iter()
            .find(|terminal| terminal.id == *terminal_id)
    }

    pub fn visible_terminal_sessions(&self) -> impl Iterator<Item = &TerminalSession> {
        self.terminal_sessions
            .iter()
            .filter(|terminal| terminal.visible_slot() != VisibleSlot::Hidden)
    }

    pub fn agent_runs(&self) -> &[AgentRun] {
        &self.agent_runs
    }

    /// RFC-022 PR-022-D: the selected-run concept -- see the field's own
    /// doc comment on why this is a stored, explicit id rather than
    /// derived at call time.
    pub fn selected_agent_run(&self) -> Option<&AgentRunId> {
        self.selected_agent_run.as_ref()
    }

    /// Every approval request this project has ever received, up to
    /// `approval_history_limit` (see [`Self::add_approval_request`]'s
    /// own doc comment for the retention/eviction policy). **Not
    /// guaranteed complete** once eviction has happened -- response 225:
    /// a surface rendering this must say it is showing the most recent
    /// `approval_history_limit` entries, not imply the list is the
    /// project's whole approval history. A caller distinguishing "still
    /// answerable" from "expired" or "decided" reads
    /// `decision`/[`Self::expired_approval_ids`] alongside this.
    pub fn approval_requests(&self) -> &[ApprovalRequest] {
        &self.approval_requests
    }

    pub fn transcripts(&self) -> &[Transcript] {
        &self.transcripts
    }

    pub fn transcript_local_data_summary(
        &self,
        app_retained_bytes: u64,
        limits: TranscriptRetentionLimits,
    ) -> TranscriptLocalDataSummary {
        let project_retained_bytes = self
            .transcripts
            .iter()
            .filter(|transcript| transcript.has_retained_bytes())
            .map(|transcript| transcript.byte_count)
            .sum();

        TranscriptLocalDataSummary::new(
            project_retained_bytes,
            app_retained_bytes,
            self.transcripts.len() as u64,
            limits,
        )
    }

    /// RFC-033 PR-033-C: real bytes on disk, read directly via
    /// `fs::metadata` on each non-tombstone transcript's own real
    /// `storage_path` -- the same real-filesystem source of truth
    /// `Self::purge_transcript_at`'s own `remove_transcript_file` call
    /// already uses at delete time.
    ///
    /// **Deliberately not [`Self::transcript_local_data_summary`]'s own
    /// `byte_count`-based sum.** That field is only ever updated by
    /// `record_transcript_write_summary`, which has no production
    /// caller today (confirmed by grepping the whole workspace before
    /// writing this) -- `rfcs/accepted/036-dormant-capability-closure.md`
    /// already names `record_terminal_transcript_write_summary` as its
    /// own, separate, undecided question, not RFC-033's to resolve.
    /// Trusting `byte_count` for a surface a user reads before deciding
    /// whether to purge would report **0 bytes for every real,
    /// non-empty transcript** -- exactly the "tells a user something
    /// false about their own data" failure `what-purge-must-remove.md`
    /// warns against, just for visibility instead of the purge action
    /// itself. `transcript_local_data_summary` itself is left
    /// unchanged: its existing tests construct transcripts with a
    /// tracked `byte_count` and no real backing file, so switching its
    /// own internals to a filesystem read would break that pure,
    /// I/O-free contract for whatever future caller wants the *tracked*
    /// number once RFC-036 decides whether to wire the recorder that
    /// keeps it current.
    ///
    /// Response 278: `filter_map(fs::metadata(..).ok())` treats an
    /// **unreadable** file the same as an **absent** one -- both
    /// contribute `0`. For a missing file that is correct; for an
    /// unreadable one it *understates* retained bytes, the same
    /// direction of error this method exists to correct against
    /// (telling a user less of their data exists than does). Benign
    /// today: rare (a file in the user's own state directory they
    /// cannot stat), and where this feeds the purge confirmation
    /// specifically, purge deletes regardless and is the safe direction
    /// anyway -- the understatement risk is confined to the informational
    /// visibility line, not to whether purge itself acts correctly.
    pub fn real_retained_transcript_bytes(&self) -> u64 {
        self.transcripts
            .iter()
            .filter(|transcript| !transcript.is_tombstone())
            .filter_map(|transcript| fs::metadata(&transcript.storage_path).ok())
            .map(|metadata| metadata.len())
            .sum()
    }

    /// RFC-050 PR-050-B: add a record for every transcript an earlier run left
    /// in `<state_root>/transcripts/<project_id>/`, so purge, the figures and
    /// retention act on what exists rather than on what this process
    /// launched.
    ///
    /// **A file this session already has a record for is not loaded again**,
    /// compared by path: a run launched since the project opened, or a load
    /// that already ran. The loader never deletes, and never reads anything
    /// the scan did not accept (`transcript::loading`).
    ///
    /// Age: a found file's mtime is its `last_write_at`, read here and never
    /// inside retention selection (RFC-049 D7). `created_at` is the epoch, no
    /// later than the true creation time. **If the filesystem gives no mtime,
    /// `created_at` names no instant as well**, so the transcript has no
    /// computable age and is never expired (RFC-049 §1) rather than reading as
    /// fifty-six years old.
    pub fn load_transcripts_from_disk(&mut self, state_root: &Path) -> TranscriptLoadSummary {
        let scan = scan_project_transcripts(state_root, &self.id);
        let mut summary = TranscriptLoadSummary {
            loaded: 0,
            already_known: 0,
            skipped_entries: scan.skipped_entries,
            skipped_bytes: scan.skipped_bytes,
            run_records_restored: 0,
            run_records_set_aside_unreadable: 0,
            run_records_set_aside_unknown_version: 0,
            run_records_left_in_place: 0,
        };
        for found in scan.found {
            if self
                .transcripts
                .iter()
                .any(|transcript| transcript.storage_path == found.path)
            {
                summary.already_known += 1;
                continue;
            }
            let (created_at, last_write_at) = match found.modified_unix_seconds {
                Some(seconds) => (
                    DomainTimestamp::from_unix_seconds(0),
                    Some(DomainTimestamp::from_unix_seconds(seconds)),
                ),
                None => (
                    DomainTimestamp::from_utc_string("0000-01-01T00:00:00Z")
                        .expect("a shape-valid timestamp that names no representable instant"),
                    None,
                ),
            };
            self.transcripts.push(Transcript::found_on_disk(
                self.id.clone(),
                found.path,
                created_at,
                last_write_at,
                found.writer_held_lock,
            ));
            summary.loaded += 1;
        }
        self.restore_runs_from_records(&scan.record_directories, &mut summary);
        if summary.loaded > 0 || summary.run_records_restored > 0 {
            self.refresh_runtime_summary_from_collections();
        }
        summary
    }

    /// What purge would remove: transcripts that still have a record and are
    /// not tombstones, excluding found files still being written. **The purge
    /// dialog counts this**, so it never promises to delete what purge will
    /// skip (response 388), and never counts a tombstone as a transcript (§4).
    pub fn purgeable_transcript_count(&self) -> u64 {
        self.transcripts
            .iter()
            .filter(|transcript| transcript_is_purgeable(transcript))
            .count() as u64
    }

    /// The real on-disk bytes of [`Self::purgeable_transcript_count`]'s set,
    /// read the way [`Self::real_retained_transcript_bytes`] reads them.
    pub fn purgeable_transcript_bytes(&self) -> u64 {
        self.transcripts
            .iter()
            .filter(|transcript| transcript_is_purgeable(transcript))
            .map(|transcript| {
                let transcript_bytes = fs::metadata(&transcript.storage_path)
                    .map(|metadata| metadata.len())
                    .unwrap_or(0);
                // RFC-056 D2: the record goes with the transcript, so the
                // dialog counts it and never promises less than it removes.
                let record_bytes = product_run_directory_of(&transcript.storage_path)
                    .map(|directory| run_record_bytes(&directory))
                    .unwrap_or(0);
                transcript_bytes + record_bytes
            })
            .sum()
    }

    /// RFC-056 D2, review 438: **runs** a purge would remove data of — the
    /// purgeable transcripts, plus runs whose transcript retention already
    /// removed and whose record survived. The purge dialog counts this, and
    /// `bytes` with it: what will go, records included, never less.
    pub fn purgeable_run_data(&self) -> (u64, u64) {
        let survivors = self.records_without_a_live_transcript();
        let bytes: u64 = survivors
            .iter()
            .map(|(_, directory)| run_record_bytes(directory))
            .sum();
        (
            self.purgeable_transcript_count() + survivors.len() as u64,
            self.purgeable_transcript_bytes() + bytes,
        )
    }

    /// RFC-050 D3′: purgeable transcripts whose run, launched by this session,
    /// is still in progress. Purge deletes them when asked, and the run keeps
    /// running; the purge dialog says so. A found transcript has no run here
    /// and is never counted.
    pub fn purgeable_transcripts_of_running_runs_count(&self) -> u64 {
        self.transcripts
            .iter()
            .filter(|transcript| transcript_is_purgeable(transcript))
            .filter(|transcript| {
                transcript
                    .agent_run_id()
                    .and_then(|agent_run_id| self.agent_run(agent_run_id).ok())
                    .is_some_and(|run| agent_run_may_still_be_writing(run.status))
            })
            .count() as u64
    }

    /// Found transcripts whose lock was held when the project opened. The
    /// purge dialog names them; purge leaves them in place.
    pub fn transcripts_still_being_written_count(&self) -> u64 {
        self.transcripts
            .iter()
            .filter(|transcript| {
                matches!(
                    transcript.origin,
                    TranscriptOrigin::FoundOnDisk {
                        writer_held_lock_at_load: true
                    }
                )
            })
            .count() as u64
    }

    pub fn change_sets(&self) -> &[ChangeSet] {
        &self.change_sets
    }

    pub fn audit_events(&self) -> &[AuditEvent] {
        &self.audit_events
    }

    pub(crate) fn grant_trust(&mut self, summary: impl Into<String>) -> &AuditEvent {
        self.trust_state = WorkspaceTrust::Trusted;
        self.audit_events
            .push(AuditEvent::trust_granted(self.id.clone(), summary));
        self.record_activity();
        self.audit_events
            .last()
            .expect("trust audit event should be present after push")
    }

    pub(crate) fn revoke_trust(&mut self, summary: impl Into<String>) -> &AuditEvent {
        self.trust_state = WorkspaceTrust::Revoked;
        self.audit_events
            .push(AuditEvent::trust_revoked(self.id.clone(), summary));
        self.record_activity();
        self.audit_events
            .last()
            .expect("trust audit event should be present after push")
    }

    /// RFC-032: reconstructs a *previous* session's trust decision on
    /// reopen -- not a new decision, so unlike `grant_trust`/`revoke_trust`
    /// this pushes no `AuditEvent` and does not touch `record_activity`.
    /// The original grant already has its own `TrustGrant` authorization
    /// record in the durable audit store from when it actually happened;
    /// synthesizing a second "trust granted" event here would misrepresent
    /// this moment as a new decision the user did not make. The one and
    /// only caller (`AppState::add_project_session`) is responsible for
    /// the canonical-path match this restoration is conditioned on --
    /// this method itself does not check it, and trusts its caller.
    pub(crate) fn restore_trust_state(&mut self, trust_state: WorkspaceTrust) {
        self.trust_state = trust_state;
    }

    /// RFC-033 PR-033-B: `pub`, not `pub(crate)`, unlike `grant_trust`/
    /// `revoke_trust` -- those are gated behind `AuditCoordinator`
    /// because they must be, so their own crate-private visibility
    /// forces every real caller through the audit-writing wrapper. This
    /// toggle has no audit producer at all (the task breakdown names
    /// none for it, only for `transcript_purge`, PR-033-D), so it is a
    /// plain, direct mutation the GUI crate calls itself -- the same
    /// visibility `set_open_surface`/`toggle_mode` already use for
    /// comparable no-audit project settings. No confirmation dialog, no
    /// `AuditEvent`: the task breakdown is explicit that declining is
    /// the safe direction and gating it with the same friction
    /// `grant_trust`'s dialog uses "gets the asymmetry backwards."
    /// `AuditEventClass`'s own `ConfigChanged`/`TranscriptPurged`
    /// variants exist but are never constructed anywhere in this crate
    /// (confirmed before writing this) -- `ProjectSession.audit_events`
    /// predates RFC-013's durable store and has no reader left; adding
    /// to it here would be extending dead code, not auditing an action.
    pub fn set_transcript_capture_declined(&mut self, declined: bool) {
        self.transcript_capture_declined = declined;
    }

    /// The restore-on-reopen half of [`Self::set_transcript_capture_declined`],
    /// the same shape [`Self::restore_trust_state`] already establishes:
    /// reconstructing a *previous* preference on reopen is not a new
    /// decision, so this exists as its own method rather than reusing
    /// the setter, even though the bodies are identical today -- a
    /// future setter that gains side effects (an audit call, for
    /// instance) must not silently gain them here too.
    pub(crate) fn restore_transcript_capture_declined(&mut self, declined: bool) {
        self.transcript_capture_declined = declined;
    }

    /// RFC-032 PR-032-C, response 245: the audit-store-authoritative
    /// half of `Self::restore_trust_state` -- the recent-projects
    /// cache is ordinary user-writable state, so a `Trusted` restored
    /// from it must still be confirmed against a real, applied
    /// `TrustGrant` in the durable audit store before it means anything
    /// security-relevant. Demotes back to `Restricted` when that
    /// confirmation fails. Pushes no `AuditEvent`, the same reasoning as
    /// `restore_trust_state`: this is not a new decision, it is refusing
    /// to honour one the durable record does not confirm was ever made.
    ///
    /// `pub`, not `pub(crate)`: the caller (`crates/tekstide`'s
    /// `verify_restored_trust`) lives outside this crate. Deliberately
    /// not folded into `AppState::add_project_session` itself --
    /// `add_project_session` stays synchronous and I/O-free (it is
    /// exercised by dozens of tests against synthetic, non-existent
    /// paths that a real `AuditStore::open` would fail against), and the
    /// verification instead happens once, at the one real boundary that
    /// already opens the audit store for every other trust-related
    /// operation.
    pub fn deny_unverified_trust(&mut self) {
        self.trust_state = WorkspaceTrust::Restricted;
    }

    /// Terminal launch UX handoff: `terminal_session_limit` is enforced
    /// **here**, not by any caller -- a limit enforced at the call site
    /// is a limit the next caller forgets. Checked after the existing
    /// ownership/duplicate checks (those are structural invariants;
    /// the limit is a policy choice, checked last so a caller can always
    /// tell "this session doesn't belong here" apart from "this session
    /// would belong here, but there's no room").
    pub fn add_terminal_session(
        &mut self,
        terminal: TerminalSession,
    ) -> Result<(), ProjectTerminalError> {
        self.ensure_project_member(&terminal.project_id)
            .map_err(ProjectTerminalError::Ownership)?;
        if self
            .terminal_sessions
            .iter()
            .any(|existing| existing.id == terminal.id)
        {
            return Err(ProjectTerminalError::Ownership(
                OwnershipError::DuplicateAttachment,
            ));
        }
        if let Some(limit) = self.resource_limits.terminal_session_limit
            && self.active_terminal_session_count() >= limit
        {
            return Err(ProjectTerminalError::SessionLimitExceeded { limit });
        }
        self.terminal_sessions.push(terminal);
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn transition_terminal_status(
        &mut self,
        terminal_id: &TerminalId,
        status: TerminalStatus,
    ) -> Result<(), ProjectTerminalError> {
        let terminal = self.terminal_session_mut(terminal_id)?;
        terminal.transition_to(status)?;
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn mark_terminal_exited(
        &mut self,
        terminal_id: &TerminalId,
        exit_status: Option<i32>,
    ) -> Result<(), ProjectTerminalError> {
        let terminal = self.terminal_session_mut(terminal_id)?;
        terminal.transition_to(TerminalStatus::Exited)?;
        terminal.exit_status = exit_status;
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn assign_terminal_visible_slot(
        &mut self,
        terminal_id: &TerminalId,
        visible_slot: VisibleSlot,
    ) -> Result<(), ProjectTerminalError> {
        self.ensure_terminal_exists(terminal_id)?;

        if visible_slot != VisibleSlot::Hidden {
            for terminal in &mut self.terminal_sessions {
                if terminal.id != *terminal_id && terminal.visible_slot() == visible_slot {
                    terminal.assign_visible_slot(VisibleSlot::Hidden);
                }
            }
        }

        let terminal = self.terminal_session_mut(terminal_id)?;
        terminal.assign_visible_slot(visible_slot);
        self.record_activity();
        Ok(())
    }

    /// RFC-036 PR-036-B: not `pub` in production any more -- the real
    /// production launch path is [`Self::attach_agent_launch_plan`],
    /// which does everything this does plus ownership checks on the
    /// terminal/launch-spec and the `agent_run_limit` enforcement this
    /// never had. `#[cfg(test)]` because a dozen tests across
    /// `change_detection`, `collections`, and `transcripts` use this as
    /// cheap fixture setup ("a project with one agent run attached") for
    /// tests that are not about launch mechanics at all --
    /// `attach_agent_launch_plan`'s own heavier `AgentRunLaunchPlan` +
    /// `TerminalSession` ceremony would couple every one of those
    /// unrelated tests to launch internals for no reason relevant to what
    /// they check, a materially larger rewrite than this triage slice's
    /// own scope.
    #[cfg(test)]
    pub fn add_agent_run(&mut self, run: AgentRun) -> Result<(), OwnershipError> {
        self.ensure_project_member(&run.project_id)?;
        if self.agent_runs.iter().any(|existing| existing.id == run.id) {
            return Err(OwnershipError::DuplicateAttachment);
        }
        self.agent_runs.push(run);
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn attach_agent_launch_plan(
        &mut self,
        plan: AgentRunLaunchPlan,
        mut terminal: TerminalSession,
    ) -> Result<AgentRunId, ProjectAgentLaunchError> {
        self.ensure_project_member(plan.spec().project_id())?;
        self.ensure_project_member(plan.terminal_launch_intent().project_id())?;
        self.ensure_project_member(&plan.agent_run().project_id)?;
        self.ensure_project_member(&terminal.project_id)?;

        if self
            .terminal_sessions
            .iter()
            .any(|existing| existing.id == terminal.id)
        {
            return Err(ProjectAgentLaunchError::Ownership(
                OwnershipError::DuplicateAttachment,
            ));
        }
        if self
            .agent_runs
            .iter()
            .any(|existing| existing.id == plan.agent_run().id)
        {
            return Err(ProjectAgentLaunchError::Ownership(
                OwnershipError::DuplicateAttachment,
            ));
        }
        if !terminal_matches_launch_spec(&terminal, &plan) {
            return Err(ProjectAgentLaunchError::TerminalDoesNotMatchLaunchSpec);
        }
        // The limit is on runs *running*, which is what the refusal says
        // ("N running -- close one to start another"). `agent_runs` is never
        // pruned within a session, so counting its length counted every run
        // since the project was opened, finished ones included, and closing a
        // run could never make room. This is the same rule the quit question
        // counts by (`quit_inventory`): one definition of a running run.
        if let Some(limit) = self.resource_limits.agent_run_limit
            && self.active_agent_run_count() >= limit
        {
            return Err(ProjectAgentLaunchError::AgentRunLimitExceeded { limit });
        }

        let (_, mut agent_run, terminal_launch_intent) = plan.into_parts();
        agent_run.attach_terminal(&terminal)?;
        terminal.environment_policy_ref =
            terminal_environment_policy_ref(terminal_launch_intent.environment_policy());
        let agent_run_id = agent_run.id.clone();

        self.terminal_sessions.push(terminal);
        self.agent_runs.push(agent_run);
        self.selected_agent_run = Some(agent_run_id.clone());
        self.record_activity();
        self.refresh_runtime_summary_from_collections();

        Ok(agent_run_id)
    }

    /// **Response 227 (found while planning the GUI wiring): this used to
    /// discard the `Option<ApprovalChannelEndpoint>` `prepare_agent_run_launch`
    /// returns.** `self.prepare_agent_run_launch(&mut plan)?;` in
    /// statement position propagated the error but threw away the `Ok`
    /// value -- for a real `Managed` launch through this one-shot
    /// convenience wrapper, the approval socket bound and was then
    /// immediately dropped before anything could `accept_proposal`/
    /// `serve_concurrently` on it. No production consequence yet
    /// (PR-022-D's own real profile is `Supervised`, which never binds
    /// an endpoint at all, and every real `Managed` round-trip test
    /// calls `prepare_agent_run_launch`/`launch_prepared_agent_run_with_runtime`
    /// as two separate steps specifically to keep the endpoint alive
    /// itself), but real for the first caller that launches `Managed`
    /// through this path. Now returns the endpoint alongside the
    /// existing two values, so a caller (the GUI's own
    /// `ApprovalCoordinator`/`serve_concurrently` machinery) can keep it.
    pub fn launch_agent_run_with_runtime(
        &mut self,
        plan: AgentRunLaunchPlan,
        runtime: &mut TerminalRuntime,
    ) -> Result<
        (
            AgentRunId,
            Vec<TerminalRuntimeEvent>,
            Option<ApprovalChannelEndpoint>,
        ),
        ProjectAgentRuntimeLaunchError,
    > {
        let (prepared, endpoint) = self.prepare_agent_run_launch(plan)?;
        let (agent_run_id, events) =
            self.launch_prepared_agent_run_with_runtime(prepared, runtime)?;
        Ok((agent_run_id, events, endpoint))
    }

    /// Validates, then assembles the real `runtime::terminal::
    /// TerminalLaunchSpec` and binds the approval channel, in that order
    /// -- both steps this project already owns (RFC-077 Stage 8's
    /// assembly, and now, per review 685's "move the binding cluster to
    /// project," the bind too). Returns a [`PreparedAgentRunLaunch`]
    /// alongside the bound `ApprovalChannelEndpoint` when `plan`'s profile
    /// is `Managed` (RFC-022 PR-022-C), `None` for `Plain`/`Supervised` --
    /// the caller threads both into `launch_prepared_agent_run_with_runtime`,
    /// the same two-step shape `launch_agent_run_with_runtime`'s own doc
    /// comment (response 227) already explains: a caller that needs the
    /// endpoint to stay alive keeps these two calls apart rather than
    /// going through the combined wrapper.
    ///
    /// **Takes `plan` by value (review 686 Required 2).** The plan and its
    /// assembled spec used to travel as two separate parameters between
    /// this method and `launch_prepared_agent_run_with_runtime`, which a
    /// caller could mismatch or mutate apart -- see [`PreparedAgentRunLaunch`]'s
    /// own doc comment for why that is now impossible rather than merely
    /// unobserved in practice.
    pub(crate) fn prepare_agent_run_launch(
        &mut self,
        mut plan: AgentRunLaunchPlan,
    ) -> Result<
        (PreparedAgentRunLaunch, Option<ApprovalChannelEndpoint>),
        ProjectAgentRuntimeLaunchError,
    > {
        self.validate_agent_launch_plan_before_runtime(&plan)?;
        self.ensure_agent_launch_active_file_safety()?;
        plan.prepare_transcript_capture()?;
        let mut terminal_launch_spec = assemble_terminal_launch_spec(plan.terminal_launch_intent());
        let endpoint = bind_adapter_approval(&plan, &mut terminal_launch_spec)?;
        Ok((
            PreparedAgentRunLaunch {
                plan,
                terminal_launch_spec,
            },
            endpoint,
        ))
    }

    /// RFC-077 Stage 8: `assemble_terminal_launch_spec` builds the real
    /// `runtime::terminal::TerminalLaunchSpec`, and (review 685 response)
    /// `bind_adapter_approval` attaches the approval channel to it when
    /// one applies -- both already done, in `prepare_agent_run_launch`,
    /// by the time this runs, and carried here as one
    /// [`PreparedAgentRunLaunch`] (review 686 Required 2) rather than two
    /// parameters a caller could pass out of sync.
    /// `terminal_launch_spec.adapter_approval_config()` is the single
    /// source of truth for which spawn path runs below, and now cannot
    /// disagree with what `prepare_agent_run_launch` actually configured,
    /// by construction rather than by caller discipline.
    pub(crate) fn launch_prepared_agent_run_with_runtime(
        &mut self,
        prepared: PreparedAgentRunLaunch,
        runtime: &mut TerminalRuntime,
    ) -> Result<(AgentRunId, Vec<TerminalRuntimeEvent>), ProjectAgentRuntimeLaunchError> {
        let PreparedAgentRunLaunch {
            mut plan,
            terminal_launch_spec,
        } = prepared;
        let transcript_storage_path = plan.transcript_storage_path().cloned();
        let transcript_budget_exhausted = plan.transcript_budget_exhausted();
        let is_adapter_launch = terminal_launch_spec.adapter_approval_config().is_some();

        plan.transition_agent_run_to(AgentRunStatus::Preparing)?;
        let (terminal, events) = if is_adapter_launch {
            runtime.launch_project_adapter(self, terminal_launch_spec)?
        } else {
            runtime.launch_project_shell(self, terminal_launch_spec)?
        };
        let terminal_id = terminal.id.clone();
        plan.transition_agent_run_to(AgentRunStatus::Running)?;

        let agent_run_id = self.attach_agent_launch_plan(plan, terminal)?;
        // RFC-050 D3: the runtime could not take the transcript file's lock,
        // so no writer exists and nothing was written. Attaching a record
        // would point this session's purge and retention at a file another
        // handle holds; the run records why it has no transcript instead.
        let writer_lock_unavailable = events.iter().any(|event| {
            matches!(
                event,
                TerminalRuntimeEvent::TranscriptWriterLockUnavailable { .. }
            )
        });
        if writer_lock_unavailable {
            self.agent_run_mut(&agent_run_id)?.transcript_absence =
                Some(TranscriptAbsence::WriterLockUnavailable);
        } else if transcript_budget_exhausted {
            // RFC-049 D4′: capture was disabled before the process started,
            // because cleanup could not bring a budget under its limit. The run
            // says so; there is no `Transcript` record to hold a state, and
            // `DisabledByOptOut` would blame the user for a policy decision.
            self.agent_run_mut(&agent_run_id)?.transcript_absence =
                Some(TranscriptAbsence::BudgetExhausted);
        } else if let Some(storage_path) = transcript_storage_path {
            self.attach_agent_run_transcript(
                agent_run_id.clone(),
                terminal_id,
                storage_path.transcript_file().to_path_buf(),
                "local-bounded-agent-run",
            )?;
        }
        Ok((agent_run_id, events))
    }

    pub(crate) fn apply_agent_terminal_outcome(
        &mut self,
        agent_run_id: &AgentRunId,
        terminal_id: &TerminalId,
        outcome: &TerminationOutcome,
    ) -> Result<(), ProjectAgentRuntimeLaunchError> {
        self.ensure_terminal_exists(terminal_id)?;
        self.ensure_agent_run_exists(agent_run_id)?;
        self.ensure_agent_run_attached_to_terminal(agent_run_id, terminal_id)?;

        match outcome {
            TerminationOutcome::Exited { exit_status } => {
                self.mark_terminal_exited(terminal_id, Some(*exit_status))?;
                if *exit_status == 0 {
                    self.transition_agent_run_status(agent_run_id, AgentRunStatus::Completed)?;
                } else {
                    self.transition_agent_run_status(agent_run_id, AgentRunStatus::Failed)?;
                }
            }
            // 2026-11-10: joined to the signal-based arm above rather
            // than given its own, after checking what each existing
            // option actually asserts downstream, not by default.
            // `AgentRunStatus::Detached` was considered and rejected --
            // `transition_to`'s own match sets `RunEnding::Unknown` for
            // it (`domain/agent.rs`), which this variant exists
            // specifically to not say: Tekstide *did* see this run end,
            // it just cannot tell with what code. `Cancelled` sets
            // `RunEnding::Ended(now)`, which is true here, at the cost of
            // `Cancelled`'s own name implying a deliberate stop this
            // runtime cannot actually confirm (this path is reachable
            // from a spontaneous poll with no termination request in
            // flight, not only from one) -- the same attribution
            // imprecision `Cancelled` already carries for
            // `KilledAfterTimeout` (an automatic escalation, not always a
            // direct user action either), so this does not introduce a
            // new kind of inaccuracy, only one more case of an existing
            // one. Between a wrong *ending* and a wrong *cause*, the
            // ending is the fact this variant was created to get right.
            TerminationOutcome::TerminatedBySignal { .. }
            | TerminationOutcome::KilledAfterTimeout { .. }
            | TerminationOutcome::CommittedToExit { .. } => {
                self.mark_terminal_exited(terminal_id, None)?;
                self.transition_agent_run_status(agent_run_id, AgentRunStatus::Cancelled)?;
            }
            TerminationOutcome::OrphanedUnknown { .. } => {
                self.transition_terminal_status(terminal_id, TerminalStatus::OrphanedUnknown)?;
                self.transition_agent_run_status(agent_run_id, AgentRunStatus::Detached)?;
            }
            TerminationOutcome::Failed { .. } => {
                self.transition_terminal_status(terminal_id, TerminalStatus::Failed)?;
                self.transition_agent_run_status(agent_run_id, AgentRunStatus::Failed)?;
            }
        }

        Ok(())
    }

    /// RFC-022 PR-022-E ("the arrival model"): `approval_requests` only
    /// ever grows -- nothing removes a decided or expired entry, since
    /// the whole point of retaining them is an honest, visible history
    /// (`ApprovalCoordinator`'s own map has the identical shape, for the
    /// identical reason). Left unbounded, that is unbounded growth in
    /// `ProjectSession` over a long session. `approval_history_limit`
    /// bounds it here -- **response 225: a separate field from
    /// `approval_request_limit`**, which bounds `ApprovalCoordinator`'s
    /// *live* queue for an unrelated reason (file-descriptor exhaustion,
    /// which an expired-or-decided entry does not contribute to at all).
    /// Reusing that field for this was the defect response 225 found and
    /// required fixing. At capacity, the oldest **terminal** entry
    /// (already decided, or marked expired via `mark_approval_expired`)
    /// is evicted to make room; a still-`Pending`-and-live entry is
    /// never evicted, since silently dropping an answerable request from
    /// view would be worse than the audit trail's own "the absence is
    /// the record" principle, which is about decided requests, not about
    /// deleting live ones. **Eviction here is real disclosure loss**
    /// (response 225): whatever surface renders
    /// [`Self::approval_requests`] must say it is showing the most
    /// recent `approval_history_limit` entries, not imply the list is
    /// complete. If no terminal entry exists to evict (every retained
    /// entry is genuinely still live), the new one is refused -- a
    /// backstop, not the primary enforcement, since
    /// `ApprovalCoordinator`'s own live-queue bound already prevents
    /// that many simultaneously-live proposals from existing at all
    /// (though the two bounds are independent numbers now, not
    /// guaranteed equal, so this backstop is not purely theoretical the
    /// way it was when both reused one field).
    /// Response 228 Required 2: returns the `ApprovalId` of whatever
    /// entry `approval_history_limit` eviction removed to make room, if
    /// any -- `Ok(None)` covers both "no eviction was needed" and "no
    /// limit is configured." A caller maintaining its own index keyed by
    /// `ApprovalId` (the GUI's `approval_proposal_ids` bridge; see
    /// `crates/tekstide/src/shell.rs`) needs this to know which entry
    /// just stopped existing here -- this module has no visibility into
    /// that caller's own map to prune it directly.
    pub fn add_approval_request(
        &mut self,
        approval: ApprovalRequest,
    ) -> Result<Option<ApprovalId>, ProjectApprovalError> {
        self.ensure_project_member(&approval.project_id)
            .map_err(ProjectApprovalError::Ownership)?;
        if let Some(agent_run_id) = &approval.agent_run_id {
            self.ensure_agent_run_exists(agent_run_id)
                .map_err(ProjectApprovalError::Ownership)?;
        }
        if self
            .approval_requests
            .iter()
            .any(|existing| existing.id == approval.id)
        {
            return Err(ProjectApprovalError::Ownership(
                OwnershipError::DuplicateAttachment,
            ));
        }
        let mut evicted = None;
        if let Some(limit) = self.resource_limits.approval_history_limit
            && self.approval_requests.len() as u32 >= limit
        {
            evicted = self.evict_oldest_terminal_approval_request();
            if evicted.is_none() {
                return Err(ProjectApprovalError::RetentionLimitExceeded { limit });
            }
        }
        self.approval_requests.push(approval);
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(evicted)
    }

    /// RFC-022 PR-022-E: marks a stored approval request as expired --
    /// its adapter's connection is gone, matching what
    /// `ApprovalCoordinator::is_still_answerable` would now report for
    /// it. Does not touch `ApprovalRequest.decision`, which stays
    /// `Pending`: nobody decided, and recording anything else would be
    /// false. `pending_approvals` (and therefore
    /// `AttentionState::ApprovalNeeded`) excludes ids in this set from
    /// the moment this is called.
    pub fn mark_approval_expired(
        &mut self,
        approval_id: &ApprovalId,
    ) -> Result<(), OwnershipError> {
        if !self
            .approval_requests
            .iter()
            .any(|request| request.id == *approval_id)
        {
            return Err(OwnershipError::MissingReference);
        }
        self.expired_approval_ids.insert(approval_id.clone());
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    /// The subset of [`Self::approval_requests`]'s ids known to have
    /// expired -- see [`Self::mark_approval_expired`].
    pub fn expired_approval_ids(&self) -> &std::collections::HashSet<ApprovalId> {
        &self.expired_approval_ids
    }

    /// RFC-022 PR-022-E ("the arrival model"): replaces a stored
    /// `ApprovalRequest` wholesale with the post-decision value
    /// `ApprovalCoordinator::decide`/`decide_with_edited_argv` already
    /// computed and returned (`DecideOutcome::Decided { request, .. }`)
    /// -- the coordinator is authoritative for what a request's decided
    /// state actually is (RFC-021's own domain), so this mirrors that
    /// value rather than re-deriving `decision`/`decided_at` field by
    /// field. Recomputes `pending_approvals` immediately: a decided
    /// request stops counting the same call that records it, not on the
    /// next unrelated mutation.
    pub fn replace_approval_request(
        &mut self,
        updated: ApprovalRequest,
    ) -> Result<(), OwnershipError> {
        let existing = self
            .approval_requests
            .iter_mut()
            .find(|request| request.id == updated.id)
            .ok_or(OwnershipError::MissingReference)?;
        *existing = updated;
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    fn evict_oldest_terminal_approval_request(&mut self) -> Option<ApprovalId> {
        let index = self.approval_requests.iter().position(|request| {
            request.decision != ApprovalDecision::Pending
                || self.expired_approval_ids.contains(&request.id)
        })?;
        Some(self.approval_requests.remove(index).id)
    }

    /// RFC-036 PR-036-B: not `pub` in production any more -- the real
    /// production attachment path is the private
    /// `attach_agent_run_transcript`, reached only from the real launch/
    /// write flow, which this crate's own test modules cannot call
    /// (private, not `pub(crate)`). `#[cfg(test)]` because this is those
    /// modules' own fixture for "a project with a transcript already
    /// attached" across tests that are not about attachment itself
    /// (`references`, `collections`, `transcripts`, plus one in
    /// `tekstide`'s own `shell/tests.rs`) -- the same shape as
    /// `add_agent_run`, above. `feature = "test-support"` too, not bare
    /// `#[cfg(test)]`, because that one `tekstide`-crate caller needs it
    /// visible across the dependency boundary -- the same reason
    /// `runtime/terminal/launch.rs`'s own leak guard uses this gate.
    #[cfg(any(test, feature = "test-support"))]
    pub fn add_transcript(&mut self, transcript: Transcript) -> Result<(), OwnershipError> {
        self.ensure_project_member(&transcript.project_id)?;
        if let Some(terminal_id) = transcript.terminal_id() {
            self.ensure_terminal_exists(terminal_id)?;
        }
        if let Some(agent_run_id) = transcript.agent_run_id() {
            self.ensure_agent_run_exists(agent_run_id)?;
        }
        if self
            .transcripts
            .iter()
            .any(|existing| existing.id == transcript.id)
        {
            return Err(OwnershipError::DuplicateAttachment);
        }
        self.transcripts.push(transcript);
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn purge_transcript(
        &mut self,
        transcript_id: &TranscriptId,
    ) -> Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError> {
        let index = self
            .transcripts
            .iter()
            .position(|transcript| transcript.id == *transcript_id)
            .ok_or(ProjectTranscriptError::MissingTranscript)?;
        self.purge_transcript_at(index, PurgeScope::UserPurge)
    }

    pub fn purge_agent_run_transcripts(
        &mut self,
        agent_run_id: &AgentRunId,
    ) -> Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError> {
        self.ensure_agent_run_exists(agent_run_id)
            .map_err(ProjectTranscriptError::Ownership)?;
        let transcript_ids = self
            .transcripts
            .iter()
            .filter(|transcript| transcript.agent_run_id() == Some(agent_run_id))
            .map(|transcript| transcript.id.clone())
            .collect::<Vec<_>>();

        self.purge_transcripts_by_id(transcript_ids)
    }

    pub fn purge_project_transcripts(
        &mut self,
    ) -> Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError> {
        let transcript_ids = self
            .transcripts
            .iter()
            .map(|transcript| transcript.id.clone())
            .collect::<Vec<_>>();

        let mut summary = self.purge_transcripts_by_id(transcript_ids)?;
        // RFC-056 D2, review 438: a record whose transcript retention already
        // removed is still a run's data, and a purge is the user asking for
        // it to go. Reached from the session's own maps, never from a scan.
        for (run_id, directory) in self.records_without_a_live_transcript() {
            summary.bytes_removed += self.remove_records_of(&run_id, &directory)?;
        }
        Ok(summary)
    }

    /// RFC-049 PR-049-B: expire, then relieve byte budgets, deleting only
    /// through RFC-033's purge. **No production caller yet** — PR-049-C
    /// adds the two triggers D2 names.
    ///
    /// **Order: expiry first, then byte budgets.** With one shared notion
    /// of age, the two orders leave the *same* transcripts behind — an
    /// expired transcript is always among the oldest, so a budget pass
    /// reaches it first anyway. What the order changes is **attribution**:
    /// a transcript removed because it was past its age is reported under
    /// `expired`, not under `budget`, which is the distinction RFC-011
    /// asks the record to carry.
    ///
    /// **Liveness gates marking as well as deletion** (D8′-a). Production
    /// never records `last_write_at`, so age always falls back to
    /// `created_at`, and a run writing for forty days under a thirty-day
    /// limit reads as expired while it is being written. Checking liveness
    /// only before deletion would still stamp a false `Expired` on a
    /// durable record; it is checked before anything is touched.
    ///
    /// **A live writer is never a budget candidate, at any pressure** (§2).
    /// When nothing else can be freed, the budget stays exhausted and says
    /// so in the result — refusing a `RequiredLocalBounded` launch on that
    /// is PR-049-C's D4 refusal, never deleting from under a running run.
    ///
    /// **Bytes come from the files** (D8′-b), through
    /// [`Self::real_retained_transcript_bytes`] — the source
    /// `remove_transcript_file` reads at delete time, so the figure cleanup
    /// selects on and the figure it deletes agree. `Transcript.byte_count`
    /// is `0` for every production transcript.
    ///
    /// **App-wide pressure is relieved from this project's transcripts
    /// only**, flagged for review. RFC-011 says app-wide cleanup processes
    /// inactive transcripts oldest first, and does not say across which
    /// projects. Deleting another project's transcripts because the user
    /// acted in this one is the less predictable reading of D2, and
    /// `AppState` can only count *open* projects anyway, so a cross-project
    /// "oldest" would be chosen from a partial list. Keeping more is §1's
    /// direction; the cost is that an app-wide budget can read exhausted
    /// while an older transcript sits in another project.
    ///
    /// **Failures never abort the call**, and the two passes treat them
    /// differently, both toward keeping: the expiry pass moves on, because
    /// one transcript failing to delete makes no other one less expired;
    /// the budget pass **stops**, because continuing would delete a newer
    /// transcript only because an older one could not be removed.
    ///
    /// Limits that are not bounded clean nothing, the same reading of
    /// `is_bounded()` PR-049-A's expiry already takes.
    pub fn apply_transcript_retention(
        &mut self,
        limits: TranscriptRetentionLimits,
        retained_bytes_in_other_projects: u64,
        now: &DomainTimestamp,
    ) -> TranscriptRetentionCleanup {
        let mut cleanup = TranscriptRetentionCleanup::default();
        if !limits.is_bounded() {
            return cleanup;
        }

        for index in 0..self.transcripts.len() {
            // RFC-049 PR-049-C (response 385, decision 5): a mark that is no
            // longer true is cleared before anything else is decided. The only
            // way to hold a stale one is a deletion that failed followed by a
            // raised limit, and nothing in production has ever cleared it.
            // Before the liveness check, because clearing removes a false claim
            // rather than making one, and touches no bytes.
            if clear_stale_expired_mark(&mut self.transcripts[index], limits, now) {
                cleanup.cleared_expired_marks += 1;
            }
            if self.transcript_may_still_be_written(index) {
                continue;
            }
            if !self.transcripts[index].lifecycle_state.has_retained_bytes()
                || !is_transcript_expired(&self.transcripts[index], limits, now)
            {
                continue;
            }
            if mark_transcript_expired_if_due(&mut self.transcripts[index], limits, now) {
                cleanup.marked_expired += 1;
            }
            match self.purge_transcript_at(index, PurgeScope::Retention) {
                Ok(summary) => cleanup.expired.merge(summary),
                Err(error) => cleanup.failures.push(error),
            }
        }

        let mut project_bytes = self.real_retained_transcript_bytes();
        for index in self.retention_budget_candidates_oldest_first() {
            if !budget_exceeded(project_bytes, retained_bytes_in_other_projects, limits) {
                break;
            }
            match self.purge_transcript_at(index, PurgeScope::Retention) {
                Ok(summary) => cleanup.budget.merge(summary),
                Err(error) => {
                    cleanup.failures.push(error);
                    break;
                }
            }
            project_bytes = self.real_retained_transcript_bytes();
        }

        cleanup.project_budget_exhausted = project_bytes > limits.max_bytes_per_project;
        cleanup.app_budget_exhausted = retained_bytes_in_other_projects
            .saturating_add(project_bytes)
            > limits.max_bytes_app_wide;
        cleanup
    }

    /// Liveness, **by origin first** (RFC-050 D3). This is the one exhaustive
    /// match on `TranscriptOrigin`: a new origin fails to compile here, in
    /// the function that decides whether a transcript may be deleted.
    ///
    /// - **Launched here:** RFC-049 D8′, unchanged — through the run.
    ///   **Unknown is live** (§1): a transcript naming no run, or a run this
    ///   session does not hold, is never touched.
    /// - **Found on disk:** whatever the one probe at load measured. A held
    ///   lock is live for the whole session. A free lock is not: a file an
    ///   earlier process left has no writer here, and a new run never
    ///   reopens an old file, because it writes under its own run id.
    fn transcript_may_still_be_written(&self, index: usize) -> bool {
        match &self.transcripts[index].origin {
            TranscriptOrigin::LaunchedHere { agent_run_id, .. } => {
                let Some(agent_run_id) = agent_run_id else {
                    return true;
                };
                match self.agent_run(agent_run_id) {
                    Ok(run) => agent_run_may_still_be_writing(run.status),
                    Err(_) => true,
                }
            }
            TranscriptOrigin::FoundOnDisk {
                writer_held_lock_at_load,
            } => *writer_held_lock_at_load,
        }
    }

    /// Oldest first by most recent activity — the later of `last_write_at`
    /// and `created_at`, the same age expiry measures. Only transcripts
    /// [`Self::real_retained_transcript_bytes`] counts are eligible, so
    /// nothing is selected that the budget figure does not include. A
    /// transcript whose age cannot be computed is not a candidate.
    fn retention_budget_candidates_oldest_first(&self) -> Vec<usize> {
        let mut candidates = self
            .transcripts
            .iter()
            .enumerate()
            .filter(|(_, transcript)| !transcript.is_tombstone())
            .filter(|(index, _)| !self.transcript_may_still_be_written(*index))
            .filter_map(|(index, transcript)| {
                most_recent_activity_seconds(transcript).map(|seconds| (seconds, index))
            })
            .collect::<Vec<_>>();
        candidates.sort_unstable();
        candidates.into_iter().map(|(_, index)| index).collect()
    }

    fn attach_agent_run_transcript(
        &mut self,
        agent_run_id: AgentRunId,
        terminal_id: TerminalId,
        storage_path: PathBuf,
        retention_policy: impl Into<String>,
    ) -> Result<(), OwnershipError> {
        self.ensure_terminal_exists(&terminal_id)?;
        self.ensure_agent_run_exists(&agent_run_id)?;
        self.ensure_agent_run_attached_to_terminal_for_ownership(&agent_run_id, &terminal_id)?;

        let transcript = Transcript::metadata(
            self.id.clone(),
            terminal_id.clone(),
            Some(agent_run_id.clone()),
            storage_path,
            retention_policy,
        );
        let transcript_id = transcript.id.clone();
        self.transcripts.push(transcript);

        let terminal = self.terminal_session_mut(&terminal_id)?;
        terminal.transcript_ref = Some(transcript_id.clone());
        let run = self.agent_run_mut(&agent_run_id)?;
        run.transcript_ref = Some(transcript_id);

        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn add_change_set(&mut self, change_set: ChangeSet) -> Result<(), OwnershipError> {
        self.ensure_project_member(&change_set.project_id)?;
        if let Some(agent_run_id) = &change_set.agent_run_id {
            self.ensure_agent_run_exists(agent_run_id)?;
        }
        if self
            .change_sets
            .iter()
            .any(|existing| existing.id == change_set.id)
        {
            return Err(OwnershipError::DuplicateAttachment);
        }
        if let Some(agent_run_id) = &change_set.agent_run_id {
            let run = self.agent_run_mut(agent_run_id)?;
            run.add_change_set(&change_set)?;
        }
        self.change_sets.push(change_set);
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn transition_change_set_review_state(
        &mut self,
        change_set_id: &ChangeSetId,
        review_state: ReviewState,
    ) -> Result<(), ProjectChangeSetError> {
        let change_set = self
            .change_sets
            .iter_mut()
            .find(|change_set| change_set.id == *change_set_id)
            .ok_or(ProjectChangeSetError::Ownership(
                OwnershipError::MissingReference,
            ))?;
        change_set.transition_review_to(review_state)?;
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    pub fn add_detected_generated_change_set(
        &mut self,
        baseline: &ReviewBaseline,
        detected: &DetectedChanges,
        candidate_agent_run_id: Option<&AgentRunId>,
        summary: impl Into<String>,
    ) -> Result<Option<ChangeSetId>, ProjectChangeSetError> {
        self.ensure_project_member(&baseline.project_id)?;
        self.ensure_project_member(&detected.project_id)?;
        if detected.baseline_snapshot_ref.as_ref() != Some(&baseline.baseline_snapshot_ref) {
            return Err(ProjectChangeSetError::BaselineMismatch);
        }
        if baseline.status != ChangeDetectionStatus::Complete {
            return Err(ProjectChangeSetError::DetectionNotComplete(baseline.status));
        }
        if detected.status != ChangeDetectionStatus::Complete {
            return Err(ProjectChangeSetError::DetectionNotComplete(detected.status));
        }

        let detector = GeneratedChangeDetector::default();
        let changed_files = detected
            .changed_paths
            .iter()
            .map(|changed_path| {
                detector.validate_changed_path(&self.root_location(), &changed_path.relative_path)
            })
            .collect::<Result<Vec<_>, _>>()?;
        if changed_files.is_empty() {
            return Ok(None);
        }

        let association = candidate_agent_run_id
            .map(|agent_run_id| self.detected_change_association(baseline, agent_run_id))
            .transpose()?;

        let change_set = match association {
            Some(DetectedChangeAssociation::Strong(agent_run_id)) => ChangeSet::agent_run_detected(
                self.id.clone(),
                agent_run_id,
                baseline.baseline_snapshot_ref.clone(),
                changed_files,
                summary,
            )
            .with_detection(detected.source, detected.status)
            .with_changed_files_omitted_by_detection(detected.changed_paths_omitted_by_limit),
            Some(DetectedChangeAssociation::Ambiguous) => {
                ChangeSet::unreviewed(self.id.clone(), None, changed_files, summary)
                    .with_detection(detected.source, detected.status)
                    .with_association_confidence(ChangeAssociationConfidence::Ambiguous)
                    .with_baseline_snapshot_ref(baseline.baseline_snapshot_ref.clone())
                    .with_changed_files_omitted_by_detection(
                        detected.changed_paths_omitted_by_limit,
                    )
            }
            None => ChangeSet::unreviewed(self.id.clone(), None, changed_files, summary)
                .with_detection(detected.source, detected.status)
                .with_baseline_snapshot_ref(baseline.baseline_snapshot_ref.clone())
                .with_changed_files_omitted_by_detection(detected.changed_paths_omitted_by_limit),
        };
        let change_set_id = change_set.id.clone();

        self.add_change_set(change_set)?;
        Ok(Some(change_set_id))
    }

    pub fn mark_opened(&mut self) {
        self.mark_opened_at(DomainTimestamp::now_utc());
    }

    pub fn mark_opened_at(&mut self, opened_at: DomainTimestamp) {
        self.last_opened_at = opened_at.clone();
        self.last_activity_at = opened_at;
    }

    pub fn record_activity(&mut self) {
        self.record_activity_at(DomainTimestamp::now_utc());
    }

    pub fn record_activity_at(&mut self, activity_at: DomainTimestamp) {
        self.last_activity_at = activity_at;
    }

    pub fn set_open_surface(&mut self, open_surface: ProjectOpenSurface) {
        self.open_surface = open_surface;
        self.record_activity();
    }

    pub fn set_mode(&mut self, mode: ProjectMode) {
        self.mode = mode;
        self.record_activity();
    }

    pub fn toggle_mode(&mut self) {
        self.set_mode(self.mode.toggled());
    }

    /// RFC-055 D7: whether this project's explorer draws the entries git says are
    /// ignored (`explorer.show_ignored`). Applied by the shell wherever it applies
    /// the other configured settings to a project.
    pub fn set_explorer_show_ignored(&mut self, show_ignored: bool) {
        self.content_workspace
            .set_explorer_show_ignored(show_ignored);
    }

    pub fn set_resource_limits(&mut self, resource_limits: ProjectResourceLimits) {
        self.resource_limits = resource_limits;
        self.record_activity();
    }

    /// RFC-067 D8: **no longer switches `mode` to `Content`.** This is shared infrastructure
    /// -- the explorer's own file activation, RFC-027's recovery offer, and any future
    /// caller all open documents through this one function -- and only the first of those
    /// is the user's own deliberate activation of a file. Before this RFC the explorer was
    /// the only reachable caller, so forcing `Content` here was indistinguishable from
    /// forcing it at the one call site that wanted it; RFC-067 made the sidebar (and this
    /// function) reachable from more than one caller, so the two stopped being the same
    /// decision. The mode switch moved to the explorer's own call site
    /// (`open_active_project_content_workspace`, called explicitly, right after this
    /// succeeds) rather than living here as a side effect every caller inherits whether it
    /// wants it or not. `open_surface` still updates unconditionally -- that is "what Content
    /// mode would show," not "move the user there," and is harmless for a caller that never
    /// switches mode.
    pub fn open_text_document(
        &mut self,
        selected_relative_path: impl AsRef<std::path::Path>,
    ) -> Result<(), ProjectContentError> {
        let root = self.root_handle();
        let result = self.content_workspace.open_text_document(
            &root,
            selected_relative_path,
            TextDocumentOpenPolicy::linux_mvp(),
            self.resource_limits.open_document_limit,
        );
        self.sync_file_state_from_content_workspace();
        self.set_open_surface(ProjectOpenSurface::TextEditor);
        result
    }

    /// RFC-027 PR-027-C, D5/Amendment 1: inserts a buffer recovered from a crash-recovery
    /// record into the open set, comparing the record's own snapshot against the file as
    /// it stands now (see [`ProjectContentWorkspace::recover_text_document`] and
    /// [`crate::content::TextDocument::recover`] for the three-way comparison itself).
    ///
    /// Deliberately **does not** call [`Self::set_open_surface`] the way
    /// [`Self::open_text_document`] does -- recovering a buffer is not the same act as
    /// activating it on screen (RFC-065 D1/D2's own distinction between the open set and
    /// what is active already draws this line); a caller that wants the recovered buffer
    /// visible calls [`Self::open_text_document`] on the same path afterward, which the
    /// existing dedup switch resolves with no further disk read. **RFC-067 D8, now
    /// answered rather than anticipated**: `open_text_document` no longer switches `mode`
    /// at all (see its own doc), so this method inherits exactly nothing to guard against
    /// here -- the recovery offer's own caller in `tekstide/src/shell.rs` can chain into
    /// `open_text_document` freely without moving the user out of a terminal they are
    /// watching, which is also what `accepting_a_recovery_offer_in_terminal_mode_does_not_
    /// switch_the_mode` (`shell/tests.rs`) now proves directly against a real offer.
    pub fn recover_text_document(
        &mut self,
        selected_relative_path: impl AsRef<std::path::Path>,
        recovered: RecoveredBufferInit,
    ) -> Result<(), ProjectContentError> {
        let root = self.root_handle();
        let result = self
            .content_workspace
            .recover_text_document(
                &root,
                selected_relative_path,
                TextDocumentOpenPolicy::linux_mvp(),
                recovered,
                self.resource_limits.open_document_limit,
            )
            .map(|_index| ());
        self.sync_file_state_from_content_workspace();
        result
    }

    /// RFC-065 PR-065-B: the Reload button's own entry point -- see
    /// [`ProjectContentWorkspace::reload_active_document`]'s own doc for why this is not
    /// `open_text_document` on the same path.
    pub fn reload_active_document(&mut self) -> Result<(), ProjectContentError> {
        let root = self.root_handle();
        let result = self
            .content_workspace
            .reload_active_document(&root, TextDocumentOpenPolicy::linux_mvp());
        self.sync_file_state_from_content_workspace();
        result
    }

    /// RFC-065 PR-065-C: see
    /// [`ProjectContentWorkspace::cycle_to_next_open_document`]'s own doc.
    pub fn cycle_to_next_open_document(&mut self) {
        self.content_workspace.cycle_to_next_open_document();
        self.sync_file_state_from_content_workspace();
        self.record_activity();
    }

    pub fn scan_content_explorer_directory(
        &mut self,
        selected_relative_path: impl Into<PathBuf>,
    ) -> Result<(), ProjectContentError> {
        let root = self.root_handle();
        let result = self.content_workspace.scan_explorer_directory(
            &root,
            selected_relative_path,
            &FileExplorerScanPolicy::linux_mvp(),
        );
        self.set_open_surface(ProjectOpenSurface::TextEditor);
        self.set_mode(ProjectMode::Content);
        result
    }

    /// RFC-052 PR-052-B: asks for the root directory's scan if it has not
    /// been asked for (or last failed). **Marks it pending and returns; it
    /// scans nothing.** The shell runs [`Self::explorer_scan_requests`] on a
    /// worker thread and hands each result to [`Self::apply_explorer_scan`].
    /// Returns whether a request was made.
    pub fn request_explorer_root_scan_if_needed(&mut self) -> bool {
        use crate::explorer_tree::ExplorerRootState;
        match self.content_workspace.explorer_tree().root_state() {
            ExplorerRootState::NotRequested | ExplorerRootState::Failed => {
                self.content_workspace
                    .request_explorer_scan(std::path::Path::new(""));
                true
            }
            ExplorerRootState::Pending | ExplorerRootState::Loaded => false,
        }
    }

    /// Expands or collapses the folder at `path`; expanding requests a scan.
    pub fn toggle_explorer_directory(
        &mut self,
        path: &Path,
    ) -> crate::explorer_tree::ExplorerToggle {
        self.content_workspace.toggle_explorer_directory(path)
    }

    /// RFC-026 D3: a drained scan window for `absolute` (a canonical directory). Requests
    /// the scan only for a folder the explorer shows: the root, or an expanded folder. A
    /// window for a collapsed folder changes nothing on screen, so it asks nothing. Returns
    /// whether a scan was requested.
    pub fn request_explorer_rescan(&mut self, absolute: &Path) -> bool {
        let Ok(relative) = absolute.strip_prefix(self.canonical_root_path()) else {
            return false;
        };
        let shown = relative.as_os_str().is_empty()
            || self
                .content_workspace
                .explorer_tree()
                .expanded_directories()
                .any(|expanded| expanded == relative);
        if shown {
            self.content_workspace.request_explorer_scan(relative);
        }
        shown
    }

    /// Every scan currently pending, runnable on any thread.
    pub fn explorer_scan_requests(&self) -> Vec<crate::explorer_tree::ExplorerScanRequest> {
        // The shell asks on every rebuild of its subscriptions; nearly always
        // there is nothing pending, and then no root handle is built.
        if self
            .content_workspace
            .explorer_tree()
            .pending()
            .next()
            .is_none()
        {
            return Vec::new();
        }
        let root = self.root_handle();
        self.content_workspace.explorer_scan_requests(&root)
    }

    /// Applies a finished scan; `false` if it was stale.
    pub fn apply_explorer_scan(
        &mut self,
        completed: crate::explorer_tree::ExplorerScanCompleted,
    ) -> bool {
        self.content_workspace.apply_explorer_scan(completed)
    }

    /// Runs every pending scan **on the calling thread**. Tests only: the
    /// shell never does this (a test pins it), because a scan is linear in
    /// path length and must stay off the render thread.
    #[cfg(any(test, feature = "test-support"))]
    pub fn complete_explorer_scans_blocking(&mut self) {
        for request in self.explorer_scan_requests() {
            self.apply_explorer_scan(request.run());
        }
    }

    /// RFC-038 PR-038-F: the scan-only counterpart to
    /// [`Self::scan_content_explorer_directory`] -- that method also sets
    /// `open_surface`/`mode`, correct for a user's own explicit directory
    /// selection (`handle_explorer_key`'s "browsing the file tree
    /// legitimately means show me the editor"), wrong for a caller that
    /// only wants a fresh scan without navigating anywhere. This one
    /// touches nothing but `ContentWorkspace`'s own scan state -- no
    /// `open_surface`, no `mode`, and (at the `ApplicationShell` layer
    /// above) no `route` either.
    pub fn scan_content_explorer_directory_without_navigating(
        &mut self,
        selected_relative_path: impl Into<PathBuf>,
    ) -> Result<(), ProjectContentError> {
        let root = self.root_handle();
        self.content_workspace.scan_explorer_directory(
            &root,
            selected_relative_path,
            &FileExplorerScanPolicy::linux_mvp(),
        )
    }

    pub fn replace_active_text(
        &mut self,
        text: impl Into<String>,
    ) -> Result<(), ProjectContentError> {
        let result = self.content_workspace.replace_active_text(text);
        self.sync_file_state_from_content_workspace();
        self.record_activity();
        result
    }

    /// RFC-006 Amendment 1: cursor position is not text mutation, so this
    /// does not call `sync_file_state_from_content_workspace` -- nothing
    /// in `ProjectFileState` (`open_buffer_count`, `dirty_file_count`,
    /// `active_path_hint`) derives from cursor position. `record_activity`
    /// still applies: moving the cursor is real user interaction, the
    /// same reasoning `set_mode`/`set_open_surface` already record it for.
    pub fn set_active_cursor(&mut self, cursor: TextCursor) -> Result<(), ProjectContentError> {
        let result = self.content_workspace.set_active_cursor(cursor);
        self.record_activity();
        result
    }

    /// RFC-057 PR-057-B: moves the active document's viewport. **Records no
    /// activity**: the window follows the cursor, which already did, and a
    /// scroll caused by typing is not a second user action.
    pub fn set_active_viewport(
        &mut self,
        viewport: TextViewport,
    ) -> Result<(), ProjectContentError> {
        self.content_workspace.set_active_viewport(viewport)
    }

    /// RFC-057 D3: records a real edit for undo. **Records no activity
    /// and does not sync file state** -- the edit's own `replace_active_text`
    /// call already did both, the same "this bookkeeping call touches
    /// nothing `set_active_viewport` doesn't" reasoning as that method's
    /// own doc.
    pub fn record_active_edit_operation(
        &mut self,
        operation: EditOperation,
    ) -> Result<(), ProjectContentError> {
        self.content_workspace
            .record_active_edit_operation(operation)
    }

    /// Pops and returns the active document's most recent undo entry.
    /// **Records no activity and does not sync file state on its own**:
    /// popping the stack is not yet a text change -- the caller applies
    /// the inverse through [`Self::replace_active_text`] (which does
    /// both), the same two-step shape an ordinary edit already uses.
    pub fn undo_active_document(&mut self) -> Result<Option<EditOperation>, ProjectContentError> {
        self.content_workspace.undo_active_document()
    }

    /// The mirror of [`Self::undo_active_document`].
    pub fn redo_active_document(&mut self) -> Result<Option<EditOperation>, ProjectContentError> {
        self.content_workspace.redo_active_document()
    }

    pub fn save_active_text_document(&mut self) -> Result<SaveDecision, ProjectContentError> {
        let root = self.root_handle();
        let result = self
            .content_workspace
            .save_active_document(&root, TextDocumentOpenPolicy::linux_mvp());
        self.sync_file_state_from_content_workspace();
        self.record_activity();
        result
    }

    /// RFC-065 PR-065-D: see [`ProjectContentWorkspace::save_all_documents`]'s own doc.
    pub fn save_all_text_documents(&mut self) -> SaveAllOutcome {
        let root = self.root_handle();
        let outcome = self
            .content_workspace
            .save_all_documents(&root, TextDocumentOpenPolicy::linux_mvp());
        self.sync_file_state_from_content_workspace();
        self.record_activity();
        outcome
    }

    pub fn refresh_active_text_document(
        &mut self,
    ) -> Result<ExternalChangeDecision, ProjectContentError> {
        let root = self.root_handle();
        let result = self
            .content_workspace
            .refresh_active_document(&root, TextDocumentOpenPolicy::linux_mvp());
        self.sync_file_state_from_content_workspace();
        self.record_activity();
        result
    }

    /// RFC-065 PR-065-B: see [`ProjectContentWorkspace::refresh_document_by_canonical_path`]'s
    /// own doc -- the watcher's scope follows the whole open set, so a notice naming a
    /// background document's file reaches that document, not only the active one.
    pub fn refresh_text_document_by_canonical_path(
        &mut self,
        canonical_path: &std::path::Path,
    ) -> Result<ExternalChangeDecision, ProjectContentError> {
        let root = self.root_handle();
        let result = self.content_workspace.refresh_document_by_canonical_path(
            canonical_path,
            &root,
            TextDocumentOpenPolicy::linux_mvp(),
        );
        self.sync_file_state_from_content_workspace();
        self.record_activity();
        result
    }

    pub fn assess_agent_launch_active_file_safety(
        &mut self,
    ) -> Result<ProjectActiveFileLaunchAssessment, ProjectContentError> {
        if self.content_workspace.active_document().is_some() {
            let root = self.root_handle();
            let result = self
                .content_workspace
                .refresh_active_document(&root, TextDocumentOpenPolicy::linux_mvp());
            self.sync_file_state_from_content_workspace();
            self.record_activity();
            result?;
        }

        Ok(self.content_workspace.active_file_launch_assessment())
    }

    /// RFC-039 PR-039-C, response 311's second required fix: symmetric,
    /// not a one-way downgrade. The previous version only ever moved
    /// `close_resources.provider_state` from `Complete` to `Unavailable`
    /// when the file provider was incomplete, and never moved it back
    /// even when handed `ProjectProviderState::Complete` again -- fine
    /// while the field's own default made it `Unavailable` forever
    /// regardless, but a real defect once the default becomes `Complete`
    /// (this same response): the first incomplete file-provider state
    /// would permanently poison this project's close assessment for the
    /// rest of the session, with no way back. `Complete` in, `Complete`
    /// out; incomplete in, `Unavailable` out -- this project's own
    /// `provider_state` now always mirrors `file_state.provider_state`
    /// directly, not a latch.
    pub fn set_file_state(&mut self, file_state: ProjectFileState) {
        self.runtime_summary.dirty_files = file_state.dirty_file_count;
        if file_state.provider_state == ProjectProviderState::Complete {
            self.runtime_summary.close_resources.dirty_files = file_state.dirty_file_count;
            self.runtime_summary.close_resources.provider_state =
                CloseResourceProviderState::Complete;
        } else {
            self.runtime_summary.close_resources.dirty_files = 0;
            self.runtime_summary.close_resources.provider_state =
                CloseResourceProviderState::Unavailable;
        }
        self.file_state = file_state;
        self.record_activity();
    }

    pub fn set_git_summary(&mut self, git_summary: ProjectGitSummary) {
        self.git_summary = git_summary;
        self.git_summary_refresh_in_flight = false;
        self.record_activity();
    }

    /// RFC-030 PR-030-B, review 410 ruling 3: the trigger point for a
    /// background Git evaluation (project open, or a managed process
    /// belonging to this project ending). Returns `false`, doing nothing
    /// else, if a refresh is already running -- the caller must not spawn
    /// a second background evaluation, which is this flag's entire job.
    ///
    /// On the *first* evaluation this project will ever have (the
    /// `NotImplemented` default is still in place, meaning `set_git_summary`
    /// has never once been called), `git_summary` is reset to `Unknown`
    /// -- "not computed yet" is a more accurate claim than "not
    /// implemented" now that something really does compute it. A
    /// *re*-evaluation leaves `git_summary` exactly as it was: the last
    /// known value stays on screen while a fresher one is read, which is
    /// not "stale state shown as current" (D1' §6) -- the ablation this
    /// guards is a real one, that a second overlapping evaluation could
    /// finish out of order and overwrite a fresher result with a staler
    /// one, not that the field ever visibly flickers to "not available"
    /// mid-refresh.
    pub fn begin_git_summary_refresh(&mut self) -> bool {
        if self.git_summary_refresh_in_flight {
            return false;
        }
        self.git_summary_refresh_in_flight = true;
        if self.git_summary.provider_state == ProjectProviderState::NotImplemented {
            self.git_summary = ProjectGitSummary {
                provider_state: ProjectProviderState::Unknown,
                branch_name: None,
                changed_file_count: None,
                ahead_count: None,
                behind_count: None,
                file_statuses: None,
            };
        }
        true
    }

    pub fn set_warning_state(&mut self, warning_state: ProjectWarningState) {
        self.runtime_summary.risk_warning = warning_state.has_risk_warning();
        self.warning_state = warning_state;
        self.record_activity();
    }

    fn sync_file_state_from_content_workspace(&mut self) {
        self.set_file_state(ProjectFileState {
            provider_state: ProjectProviderState::Complete,
            open_buffer_count: self.content_workspace.open_buffer_count(),
            dirty_file_count: self.content_workspace.dirty_file_count(),
            active_path_hint: self.content_workspace.active_path_hint(),
        });
    }

    /// RFC-082 slice A: how many followed mimlys tasks wait (`None`: nothing is followed). Written
    /// by the shell as it reads `task show`; read by the board's count line and its attention.
    pub fn set_mimlys_waiting(&mut self, waiting: Option<u32>) {
        self.runtime_summary.mimlys_waiting = waiting;
    }

    #[cfg(test)]
    pub fn set_runtime_summary(&mut self, runtime_summary: ProjectRuntimeSummary) {
        self.runtime_summary = runtime_summary;
    }

    fn ensure_project_member(&self, project_id: &ProjectId) -> Result<(), OwnershipError> {
        if &self.id == project_id {
            Ok(())
        } else {
            Err(OwnershipError::CrossProject)
        }
    }

    // Live collection inserts are intentionally order-dependent. Runtime callers must add a
    // referenced entity before adding records that link to it; a future restore builder can validate
    // out-of-order persisted graphs separately.
    fn ensure_terminal_exists(&self, terminal_id: &TerminalId) -> Result<(), OwnershipError> {
        self.terminal_sessions
            .iter()
            .any(|terminal| terminal.id == *terminal_id)
            .then_some(())
            .ok_or(OwnershipError::MissingReference)
    }

    fn terminal_session_mut(
        &mut self,
        terminal_id: &TerminalId,
    ) -> Result<&mut TerminalSession, OwnershipError> {
        self.terminal_sessions
            .iter_mut()
            .find(|terminal| terminal.id == *terminal_id)
            .ok_or(OwnershipError::MissingReference)
    }

    fn purge_transcripts_by_id(
        &mut self,
        transcript_ids: Vec<TranscriptId>,
    ) -> Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError> {
        let mut summary = ProjectTranscriptPurgeSummary::default();
        for transcript_id in transcript_ids {
            summary.merge(self.purge_transcript(&transcript_id)?);
        }
        Ok(summary)
    }

    fn purge_transcript_at(
        &mut self,
        index: usize,
        scope: PurgeScope,
    ) -> Result<ProjectTranscriptPurgeSummary, ProjectTranscriptError> {
        let transcript_id = self.transcripts[index].id.clone();
        if self.transcripts[index].is_tombstone() {
            let mut summary = ProjectTranscriptPurgeSummary {
                requested_transcripts: 1,
                tombstones_preserved: 1,
                ..ProjectTranscriptPurgeSummary::default()
            };
            // RFC-056 D2, review 438: a tombstone is a transcript retention
            // already removed, and **the run's record survived it on purpose**.
            // A purge must still be able to take that record, or the record
            // could never be removed by anything the user can do.
            if scope == PurgeScope::UserPurge
                && let Some((run_id, directory)) = self.record_directory_of_transcript(index)
            {
                summary.bytes_removed = self.remove_records_of(&run_id, &directory)?;
            }
            return Ok(summary);
        }
        // RFC-050 D3: purge obeys the lock. A found file some process was
        // still writing when the project opened is never unlinked under it.
        if matches!(
            self.transcripts[index].origin,
            TranscriptOrigin::FoundOnDisk {
                writer_held_lock_at_load: true
            }
        ) {
            return Ok(ProjectTranscriptPurgeSummary {
                requested_transcripts: 1,
                skipped_still_being_written: 1,
                ..ProjectTranscriptPurgeSummary::default()
            });
        }

        let storage_path = self.transcripts[index].storage_path.clone();
        if transcript_path_is_project_local(&storage_path, self.canonical_root_path()) {
            return Err(ProjectTranscriptError::UnsafeProjectPath {
                transcript_id,
                path: storage_path,
            });
        }

        // RFC-056 D2: **a purge takes the run's record with its transcript**,
        // or the purge is a lie -- `run.json` names the prompt summary, the
        // ids and the user's own notes. **Retention does not** (review 438):
        // `transcript_retention_days` expires transcripts, and a person cannot
        // predict from that name that it will delete what they wrote. The
        // record files come first, so a failure leaves the transcript in
        // place and a retry finds both. Then the transcript, as before. Then
        // the directory, by `remove_dir`, which the operating system refuses
        // unless the directory is empty: **a directory this purge did not find
        // empty is never removed**, and a file in it that this product did not
        // write is never touched. Only a directory in exactly the layout the
        // product writes is looked at (`product_run_directory_of`); any other
        // transcript path keeps the old behaviour, its file and nothing beside
        // it.
        let run_directory = product_run_directory_of(&storage_path);
        let record_bytes = match (&run_directory, scope) {
            (Some(directory), PurgeScope::UserPurge) => remove_run_record_files(directory)
                .map_err(|_| ProjectTranscriptError::DeleteFailed {
                    transcript_id: transcript_id.clone(),
                    path: directory.clone(),
                })?,
            _ => 0,
        };
        let bytes_removed = remove_transcript_file(&transcript_id, &storage_path)? + record_bytes;
        let run_of_transcript = self.run_id_of_transcript(index);
        self.transcripts[index].mark_purged();
        if let Some(directory) = &run_directory {
            let _ = fs::remove_dir(directory);
            // A directory that is still there holds the record retention
            // left. Remember where, since the tombstone no longer knows.
            if scope == PurgeScope::Retention
                && directory.is_dir()
                && let Some(run_id) = run_of_transcript
            {
                self.record_directories_after_expiry
                    .insert(run_id, directory.clone());
            }
        }
        if scope == PurgeScope::UserPurge {
            self.forget_restored_run_of(&transcript_id);
        }
        self.record_activity();

        Ok(ProjectTranscriptPurgeSummary {
            requested_transcripts: 1,
            purged_transcripts: 1,
            bytes_removed,
            tombstones_preserved: 1,
            skipped_still_being_written: 0,
        })
    }

    fn ensure_agent_run_exists(&self, agent_run_id: &AgentRunId) -> Result<(), OwnershipError> {
        self.agent_runs
            .iter()
            .any(|run| run.id == *agent_run_id)
            .then_some(())
            .ok_or(OwnershipError::MissingReference)
    }

    fn agent_run(&self, agent_run_id: &AgentRunId) -> Result<&AgentRun, OwnershipError> {
        self.agent_runs
            .iter()
            .find(|run| run.id == *agent_run_id)
            .ok_or(OwnershipError::MissingReference)
    }

    fn agent_run_mut(
        &mut self,
        agent_run_id: &AgentRunId,
    ) -> Result<&mut AgentRun, OwnershipError> {
        self.agent_runs
            .iter_mut()
            .find(|run| run.id == *agent_run_id)
            .ok_or(OwnershipError::MissingReference)
    }

    fn ensure_agent_run_attached_to_terminal(
        &self,
        agent_run_id: &AgentRunId,
        terminal_id: &TerminalId,
    ) -> Result<(), ProjectAgentRuntimeLaunchError> {
        let run = self
            .agent_runs
            .iter()
            .find(|run| run.id == *agent_run_id)
            .ok_or(OwnershipError::MissingReference)?;

        if run.terminal_id.as_ref() == Some(terminal_id) {
            Ok(())
        } else {
            Err(ProjectAgentRuntimeLaunchError::AgentTerminalMismatch)
        }
    }

    fn ensure_agent_run_attached_to_terminal_for_ownership(
        &self,
        agent_run_id: &AgentRunId,
        terminal_id: &TerminalId,
    ) -> Result<(), OwnershipError> {
        let run = self
            .agent_runs
            .iter()
            .find(|run| run.id == *agent_run_id)
            .ok_or(OwnershipError::MissingReference)?;

        if run.terminal_id.as_ref() == Some(terminal_id) {
            Ok(())
        } else {
            Err(OwnershipError::WrongAgentRun)
        }
    }

    fn transition_agent_run_status(
        &mut self,
        agent_run_id: &AgentRunId,
        status: AgentRunStatus,
    ) -> Result<(), ProjectAgentRuntimeLaunchError> {
        let run = self.agent_run_mut(agent_run_id)?;
        run.transition_to(status)?;
        self.record_activity();
        self.refresh_runtime_summary_from_collections();
        Ok(())
    }

    fn validate_agent_launch_plan_before_runtime(
        &self,
        plan: &AgentRunLaunchPlan,
    ) -> Result<(), ProjectAgentLaunchError> {
        self.ensure_project_member(plan.spec().project_id())?;
        self.ensure_project_member(plan.terminal_launch_intent().project_id())?;
        self.ensure_project_member(&plan.agent_run().project_id)?;
        if self
            .agent_runs
            .iter()
            .any(|existing| existing.id == plan.agent_run().id)
        {
            return Err(ProjectAgentLaunchError::Ownership(
                OwnershipError::DuplicateAttachment,
            ));
        }
        // RFC-077 Stage 8: the intent carries `compatibility_level`
        // directly rather than a precomputed `TerminalKind`, and the
        // mapping between the two is injective
        // (`terminal_kind_from_compatibility`, one `TerminalKind` per
        // `AgentCompatibilityLevel`), so comparing the pre-image here is
        // exactly equivalent to the image comparison this check used to
        // make, without re-deriving a `TerminalKind` on either side.
        if plan.terminal_launch_intent().compatibility_level()
            != plan.agent_run().compatibility_level
        {
            return Err(ProjectAgentLaunchError::TerminalDoesNotMatchLaunchSpec);
        }
        Ok(())
    }

    fn ensure_agent_launch_active_file_safety(
        &mut self,
    ) -> Result<ProjectActiveFileLaunchAssessment, ProjectAgentActiveFileLaunchError> {
        let assessment = self
            .assess_agent_launch_active_file_safety()
            .map_err(ProjectAgentActiveFileLaunchError::Refresh)?;
        if assessment.allows_launch() {
            Ok(assessment)
        } else {
            Err(ProjectAgentActiveFileLaunchError::Blocked(assessment))
        }
    }

    fn detected_change_association(
        &self,
        baseline: &ReviewBaseline,
        agent_run_id: &AgentRunId,
    ) -> Result<DetectedChangeAssociation, ProjectChangeSetError> {
        let run = self.agent_run(agent_run_id)?;
        if baseline.agent_run_id.as_ref() != Some(agent_run_id) {
            return Ok(DetectedChangeAssociation::Ambiguous);
        }
        if !agent_run_status_can_own_strong_changes(run.status) {
            return Ok(DetectedChangeAssociation::Ambiguous);
        }
        if self.agent_runs.iter().any(|other_run| {
            other_run.id != *agent_run_id
                && (agent_run_status_blocks_strong_association(other_run.status)
                    || other_run_temporally_overlaps_baseline(other_run, baseline))
        }) {
            return Ok(DetectedChangeAssociation::Ambiguous);
        }

        Ok(DetectedChangeAssociation::Strong(agent_run_id.clone()))
    }

    fn refresh_runtime_summary_from_collections(&mut self) {
        let terminal_count = len_as_u32(self.terminal_sessions.len());
        let agent_run_count = len_as_u32(self.agent_runs.len() + self.restored_agent_runs.len());
        // RFC-022 PR-022-E: an expired request stays `decision: Pending`
        // (nobody decided) but must not keep a project in
        // `AttentionState::ApprovalNeeded` forever -- the gate's own
        // "expired proposals stop counting toward pending_approvals."
        let pending_approvals = len_as_u32(
            self.approval_requests
                .iter()
                .filter(|approval| approval.decision == ApprovalDecision::Pending)
                .filter(|approval| !self.expired_approval_ids.contains(&approval.id))
                .count(),
        );
        let review_ready_changes = len_as_u32(
            self.change_sets
                .iter()
                .filter(|change_set| change_set.review_state == ReviewState::Unreviewed)
                .count(),
        );
        let running_processes = len_as_u32(
            self.terminal_sessions
                .iter()
                .filter(|terminal| terminal_status_is_active(terminal.status()))
                .count()
                + self
                    .agent_runs
                    .iter()
                    .filter(|run| agent_run_status_is_active(run.status))
                    .filter(|run| {
                        !self.agent_run_has_terminal_with_status(run, terminal_status_is_active)
                    })
                    .count(),
        );
        let failed_processes = len_as_u32(
            self.terminal_sessions
                .iter()
                .filter(|terminal| terminal.status() == TerminalStatus::Failed)
                .count()
                + self
                    .agent_runs
                    .iter()
                    .filter(|run| run.status == AgentRunStatus::Failed)
                    .filter(|run| {
                        !self.agent_run_has_terminal_with_status(run, |status| {
                            status == TerminalStatus::Failed
                        })
                    })
                    .count(),
        );
        let dirty_files = self.runtime_summary.dirty_files;

        self.runtime_summary.terminal_count = Some(terminal_count);
        self.runtime_summary.agent_run_count = Some(agent_run_count);
        self.runtime_summary.pending_approvals = pending_approvals;
        self.runtime_summary.review_ready_changes = review_ready_changes;
        self.runtime_summary.running_processes = running_processes;
        self.runtime_summary.failed_processes = failed_processes;
        self.runtime_summary.close_resources.running_processes = running_processes;
        self.runtime_summary.close_resources.dirty_files = dirty_files;
        self.runtime_summary.close_resources.pending_approvals = pending_approvals;
        self.runtime_summary.close_resources.review_ready_changes = review_ready_changes;
    }

    /// How many of this session's agent runs are still active, by
    /// [`agent_run_status_is_active`]. The count `agent_run_limit` is checked
    /// against. Restored runs are records of an earlier session with no
    /// process, and are not counted. `pub` so a caller that checks the limit
    /// before it plans a launch (the shell) asks this and does not count
    /// `agent_runs()` a second way.
    pub fn active_agent_run_count(&self) -> u32 {
        len_as_u32(
            self.agent_runs
                .iter()
                .filter(|run| agent_run_status_is_active(run.status))
                .count(),
        )
    }

    /// How many of this session's terminals are still live, by [`terminal_status_is_active`]: the
    /// count `terminal_session_limit` is checked against. `terminal_sessions` is never pruned within a
    /// session (an exited terminal stays, so its output can still be read), so counting its length
    /// counted every terminal since the project was opened, exited ones included, and ending one could
    /// never make room (review 776, F21: the defect `active_agent_run_count` fixed for runs). The
    /// limit is a budget for live panes (`metadata.rs`); an exited terminal holds no process. `pub`
    /// so a caller that checks the limit before it spawns (the shell) asks this and does not count
    /// `terminal_sessions()` a second way.
    pub fn active_terminal_session_count(&self) -> u32 {
        len_as_u32(
            self.terminal_sessions
                .iter()
                .filter(|terminal| terminal_status_is_active(terminal.status()))
                .count(),
        )
    }

    /// RFC-081 D1: what a quit counts in this project, apart from `assess_close`'s counts. The
    /// terminals to read are the active ones **no active agent run owns**: a run's own terminal is
    /// counted as the run, once. Restored runs are records of an earlier session with no process,
    /// and are not counted.
    pub fn quit_inventory(&self) -> QuitInventory {
        let active_runs: Vec<&AgentRun> = self
            .agent_runs
            .iter()
            .filter(|run| agent_run_status_is_active(run.status))
            .collect();
        let active_terminals: Vec<&TerminalSession> = self
            .terminal_sessions
            .iter()
            .filter(|terminal| terminal_status_is_active(terminal.status()))
            .collect();
        let unowned_terminals = active_terminals
            .iter()
            .filter(|terminal| {
                !active_runs
                    .iter()
                    .any(|run| run.terminal_id.as_ref() == Some(&terminal.id))
            })
            .map(|terminal| terminal.id.clone())
            .collect();
        QuitInventory {
            open_terminals: len_as_u32(active_terminals.len()),
            unowned_terminals,
            active_agent_runs: len_as_u32(active_runs.len()),
        }
    }

    fn agent_run_has_terminal_with_status(
        &self,
        run: &AgentRun,
        matches_status: impl Fn(TerminalStatus) -> bool,
    ) -> bool {
        run.terminal_id.as_ref().is_some_and(|terminal_id| {
            self.terminal_sessions
                .iter()
                .any(|terminal| terminal.id == *terminal_id && matches_status(terminal.status()))
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProjectTerminalError {
    Ownership(OwnershipError),
    InvalidTransition(TerminalTransitionError),
    /// Terminal launch UX handoff: `add_terminal_session` refuses once
    /// `ProjectResourceLimits::terminal_session_limit` is reached --
    /// enforced here, not at any call site, so no caller can forget the
    /// check. `limit` is carried through so a renderer can state the
    /// actual number rather than a generic refusal.
    SessionLimitExceeded {
        limit: u32,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectChangeSetError {
    Ownership(OwnershipError),
    InvalidReviewTransition(crate::domain::ReviewStateTransitionError),
    BaselineMismatch,
    DetectionNotComplete(ChangeDetectionStatus),
    InvalidChangedPath(ChangedPathValidationError),
}

/// RFC-022 PR-022-E ("the arrival model"): errors from
/// [`ProjectSession::add_approval_request`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectApprovalError {
    Ownership(OwnershipError),
    /// `approval_requests` is at `approval_history_limit`, and no
    /// terminal (decided or expired) entry exists to evict to make
    /// room -- every retained entry is genuinely still live. See
    /// `add_approval_request`'s own doc comment for why this is a
    /// backstop rather than the primary enforcement.
    RetentionLimitExceeded {
        limit: u32,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectAgentLaunchError {
    Ownership(OwnershipError),
    InvalidAgentRunTransition(AgentRunTransitionError),
    TerminalDoesNotMatchLaunchSpec,
    /// RFC-022 PR-022-D: mirrors `ProjectTerminalError::SessionLimitExceeded`
    /// -- enforced here, not at any call site, for the same reason: a limit
    /// enforced at the call site is one the next caller forgets. This is
    /// the first slice where a user action can spawn a real adapter
    /// process, so this is the only thing between a held-down keybinding
    /// and unbounded adapter processes.
    AgentRunLimitExceeded {
        limit: u32,
    },
}

/// RFC-077 (review 685 response, "move the binding cluster to project"):
/// moved here, unchanged in shape, from `agent::AgentAdapterApprovalError`.
/// This enum's own *definition* was one of three independent reasons
/// `agent -> approval` could not be cut while it lived in `agent` (review
/// 685, point 2) -- moving `bind_adapter_approval` here with it removes
/// that reason, alongside the other two (see the staging document's own
/// "Stage 9's third shape, directed" entry). `Bind` still carries only
/// `ApprovalChannelErrorReason` (`Copy`, content-free), not the full
/// `ApprovalChannelError` -- unchanged from the original reasoning.
/// `shell.rs`'s own refusal-symbol match still names
/// `AgentAdapterApprovalError::Bind(ApprovalChannelErrorReason::
/// SocketPathTooLong)` concretely (RFC-060 PR-060-D, response 113
/// Required 1): this type staying a plain, non-generic enum here is what
/// keeps that UX distinction intact.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AgentAdapterApprovalError {
    StateRootMissing,
    Path(ApprovalChannelPathError),
    Bind(ApprovalChannelErrorReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectAgentRuntimeLaunchError {
    Launch(ProjectAgentLaunchError),
    TerminalLaunch(TerminalLaunchError),
    Terminal(ProjectTerminalError),
    ActiveFile(ProjectAgentActiveFileLaunchError),
    TranscriptCapture(AgentRunTranscriptCaptureError),
    AdapterApproval(AgentAdapterApprovalError),
    InvalidAgentRunTransition(AgentRunTransitionError),
    AgentTerminalMismatch,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectAgentActiveFileLaunchError {
    Refresh(ProjectContentError),
    Blocked(ProjectActiveFileLaunchAssessment),
}

impl From<ProjectAgentLaunchError> for ProjectAgentRuntimeLaunchError {
    fn from(error: ProjectAgentLaunchError) -> Self {
        Self::Launch(error)
    }
}

impl From<TerminalLaunchError> for ProjectAgentRuntimeLaunchError {
    fn from(error: TerminalLaunchError) -> Self {
        Self::TerminalLaunch(error)
    }
}

impl From<ProjectTerminalError> for ProjectAgentRuntimeLaunchError {
    fn from(error: ProjectTerminalError) -> Self {
        Self::Terminal(error)
    }
}

impl From<ProjectAgentActiveFileLaunchError> for ProjectAgentRuntimeLaunchError {
    fn from(error: ProjectAgentActiveFileLaunchError) -> Self {
        Self::ActiveFile(error)
    }
}

impl From<AgentRunTranscriptCaptureError> for ProjectAgentRuntimeLaunchError {
    fn from(error: AgentRunTranscriptCaptureError) -> Self {
        Self::TranscriptCapture(error)
    }
}

impl From<AgentAdapterApprovalError> for ProjectAgentRuntimeLaunchError {
    fn from(error: AgentAdapterApprovalError) -> Self {
        Self::AdapterApproval(error)
    }
}

impl From<OwnershipError> for ProjectAgentRuntimeLaunchError {
    fn from(error: OwnershipError) -> Self {
        Self::Launch(ProjectAgentLaunchError::Ownership(error))
    }
}

impl From<AgentRunTransitionError> for ProjectAgentRuntimeLaunchError {
    fn from(error: AgentRunTransitionError) -> Self {
        Self::InvalidAgentRunTransition(error)
    }
}

impl From<OwnershipError> for ProjectAgentLaunchError {
    fn from(error: OwnershipError) -> Self {
        Self::Ownership(error)
    }
}

impl From<AgentRunTransitionError> for ProjectAgentLaunchError {
    fn from(error: AgentRunTransitionError) -> Self {
        Self::InvalidAgentRunTransition(error)
    }
}

impl From<OwnershipError> for ProjectTerminalError {
    fn from(error: OwnershipError) -> Self {
        Self::Ownership(error)
    }
}

impl From<TerminalTransitionError> for ProjectTerminalError {
    fn from(error: TerminalTransitionError) -> Self {
        Self::InvalidTransition(error)
    }
}

impl From<OwnershipError> for ProjectChangeSetError {
    fn from(error: OwnershipError) -> Self {
        Self::Ownership(error)
    }
}

impl From<crate::domain::ReviewStateTransitionError> for ProjectChangeSetError {
    fn from(error: crate::domain::ReviewStateTransitionError) -> Self {
        Self::InvalidReviewTransition(error)
    }
}

impl From<ChangedPathValidationError> for ProjectChangeSetError {
    fn from(error: ChangedPathValidationError) -> Self {
        Self::InvalidChangedPath(error)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum DetectedChangeAssociation {
    Strong(AgentRunId),
    Ambiguous,
}

/// RFC-039 PR-039-C: made `pub` (was module-private) so
/// `close_project`'s own confirmation flow can select exactly the
/// terminals `assess_project_close`'s `running_processes` count already
/// includes, rather than re-deriving a second "which statuses count"
/// list in the GUI crate that could drift from this one.
pub fn terminal_status_is_active(status: TerminalStatus) -> bool {
    matches!(
        status,
        TerminalStatus::Starting
            | TerminalStatus::Running
            | TerminalStatus::Terminating
            | TerminalStatus::OrphanedUnknown
    )
}

fn agent_run_status_can_own_strong_changes(status: AgentRunStatus) -> bool {
    matches!(
        status,
        AgentRunStatus::Completed
            | AgentRunStatus::Failed
            | AgentRunStatus::Cancelled
            | AgentRunStatus::ReviewReady
    )
}

fn agent_run_status_blocks_strong_association(status: AgentRunStatus) -> bool {
    matches!(
        status,
        AgentRunStatus::Preparing
            | AgentRunStatus::Running
            | AgentRunStatus::AwaitingApproval
            | AgentRunStatus::ReviewReady
            | AgentRunStatus::Detached
    )
}

fn other_run_temporally_overlaps_baseline(run: &AgentRun, baseline: &ReviewBaseline) -> bool {
    if !matches!(
        run.status,
        AgentRunStatus::Completed | AgentRunStatus::Failed | AgentRunStatus::Cancelled
    ) {
        return false;
    }

    run.ended_at
        .as_ref()
        .is_none_or(|ended_at| ended_at.as_str() >= baseline.captured_at.as_str())
}

/// Who is deleting a transcript. **A purge takes the run's record; retention
/// does not** (RFC-056 D2, review 438).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PurgeScope {
    UserPurge,
    Retention,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ProjectTranscriptPurgeSummary {
    pub requested_transcripts: u64,
    pub purged_transcripts: u64,
    pub bytes_removed: u64,
    pub tombstones_preserved: u64,
    /// RFC-050 D3: found transcripts whose lock was held at load, and so were
    /// left in place. The dialog names these; purge never removes them.
    pub skipped_still_being_written: u64,
}

impl ProjectTranscriptPurgeSummary {
    fn merge(&mut self, other: Self) {
        self.requested_transcripts += other.requested_transcripts;
        self.purged_transcripts += other.purged_transcripts;
        self.bytes_removed += other.bytes_removed;
        self.tombstones_preserved += other.tombstones_preserved;
        self.skipped_still_being_written += other.skipped_still_being_written;
    }
}

/// RFC-049 PR-049-B: what [`ProjectSession::apply_transcript_retention`]
/// did, for PR-049-C's triggers to record and act on.
///
/// `expired` and `budget` are kept apart because the record must say
/// **why** a transcript was removed. `project_budget_exhausted` and
/// `app_budget_exhausted` are the facts D4's `RequiredLocalBounded`
/// refusal reads: a budget still over its limit after every inactive
/// candidate was tried. **Strictly greater** — a budget exactly at its
/// limit is not over it (§1), the same comparison
/// `TranscriptLocalDataSummary` already uses for pressure.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TranscriptRetentionCleanup {
    pub marked_expired: u64,
    /// RFC-049 PR-049-C: `Expired` marks that were no longer true and were
    /// cleared. Not a removal: nothing was deleted for these.
    pub cleared_expired_marks: u64,
    pub expired: ProjectTranscriptPurgeSummary,
    pub budget: ProjectTranscriptPurgeSummary,
    pub failures: Vec<ProjectTranscriptError>,
    pub project_budget_exhausted: bool,
    pub app_budget_exhausted: bool,
}

impl TranscriptRetentionCleanup {
    /// Whether this cleanup deleted any transcript's bytes — what RFC-049 §4's
    /// *"a cleanup that deletes nothing writes nothing"* is measured on.
    ///
    /// Marking and clearing are **not** removals: a pass that only marked, or
    /// only cleared a stale mark, deleted nothing and must write no record.
    pub fn removed_anything(&self) -> bool {
        self.expired.purged_transcripts > 0 || self.budget.purged_transcripts > 0
    }

    /// RFC-049 PR-049-C (response 385): **"a deletion failed" is not "nothing
    /// is deletable"**, and a user's remedy differs between them.
    ///
    /// A failed candidate stops the budget pass on every trigger, so one
    /// undeletable file can keep a budget exhausted — and therefore keep
    /// launching runs without transcripts under D4′ — indefinitely. That has a
    /// remedy: the file can be looked at. A budget exhausted because every
    /// remaining transcript belongs to a live writer has none, and waiting is
    /// the only answer. A disclosure that says "nothing could be freed" for
    /// both tells the first user nothing they can act on.
    pub fn a_deletion_failed(&self) -> bool {
        !self.failures.is_empty()
    }

    /// Whether either budget is still over its limit after this pass.
    pub fn budget_still_exhausted(&self) -> bool {
        self.project_budget_exhausted || self.app_budget_exhausted
    }
}

fn budget_exceeded(
    project_bytes: u64,
    retained_bytes_in_other_projects: u64,
    limits: TranscriptRetentionLimits,
) -> bool {
    project_bytes > limits.max_bytes_per_project
        || retained_bytes_in_other_projects.saturating_add(project_bytes)
            > limits.max_bytes_app_wide
}

/// What [`ProjectSession::load_transcripts_from_disk`] did.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TranscriptLoadSummary {
    pub loaded: u64,
    pub already_known: u64,
    /// Entries in the project's transcript directory that are not a transcript
    /// this product wrote. Never loaded and never deleted.
    pub skipped_entries: u64,
    pub skipped_bytes: u64,
    /// RFC-056: runs restored from a `run.json` (D6).
    pub run_records_restored: u64,
    /// RFC-056 D7: records moved aside because they could not be read, and
    /// because they name a version this build does not know. Never deleted.
    pub run_records_set_aside_unreadable: u64,
    pub run_records_set_aside_unknown_version: u64,
    /// Unreadable and could not be renamed: still `run.json`.
    pub run_records_left_in_place: u64,
}

fn transcript_is_purgeable(transcript: &Transcript) -> bool {
    !transcript.is_tombstone()
        && !matches!(
            transcript.origin,
            TranscriptOrigin::FoundOnDisk {
                writer_held_lock_at_load: true
            }
        )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectTranscriptError {
    Ownership(OwnershipError),
    MissingTranscript,
    MissingTerminalTranscript,
    UnsafeProjectPath {
        transcript_id: TranscriptId,
        path: PathBuf,
    },
    StoragePathIsDirectory {
        transcript_id: TranscriptId,
        path: PathBuf,
    },
    DeleteFailed {
        transcript_id: TranscriptId,
        path: PathBuf,
    },
    /// RFC-056: a run's record could not be removed, so nothing beside it was.
    RunRecordDeleteFailed {
        path: PathBuf,
    },
}

impl From<OwnershipError> for ProjectTranscriptError {
    fn from(error: OwnershipError) -> Self {
        Self::Ownership(error)
    }
}

fn remove_transcript_file(
    transcript_id: &TranscriptId,
    storage_path: &Path,
) -> Result<u64, ProjectTranscriptError> {
    match fs::symlink_metadata(storage_path) {
        Ok(metadata) if metadata.is_dir() => Err(ProjectTranscriptError::StoragePathIsDirectory {
            transcript_id: transcript_id.clone(),
            path: storage_path.to_path_buf(),
        }),
        Ok(metadata) => {
            let byte_count = metadata.len();
            fs::remove_file(storage_path).map_err(|_| ProjectTranscriptError::DeleteFailed {
                transcript_id: transcript_id.clone(),
                path: storage_path.to_path_buf(),
            })?;
            Ok(byte_count)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(_) => Err(ProjectTranscriptError::DeleteFailed {
            transcript_id: transcript_id.clone(),
            path: storage_path.to_path_buf(),
        }),
    }
}

fn transcript_path_is_project_local(storage_path: &Path, canonical_root_path: &Path) -> bool {
    if storage_path.as_os_str().is_empty() || storage_path.is_relative() {
        return true;
    }
    if storage_path.starts_with(canonical_root_path) {
        return true;
    }
    let Ok(canonical_storage_path) = fs::canonicalize(storage_path) else {
        return false;
    };
    let Ok(canonical_project_root) = fs::canonicalize(canonical_root_path) else {
        return canonical_storage_path.starts_with(canonical_root_path);
    };
    canonical_storage_path.starts_with(canonical_project_root)
}

/// RFC-039 PR-039-C: `pub` for the same reason
/// [`terminal_status_is_active`] is -- the close confirmation flow needs
/// to know which of a project's agent runs `running_processes` already
/// counted, without a second, driftable copy of this list.
pub fn agent_run_status_is_active(status: AgentRunStatus) -> bool {
    matches!(
        status,
        AgentRunStatus::Preparing | AgentRunStatus::Running | AgentRunStatus::AwaitingApproval
    )
}

fn terminal_matches_launch_spec(terminal: &TerminalSession, plan: &AgentRunLaunchPlan) -> bool {
    let intent = plan.terminal_launch_intent();

    &terminal.project_id == intent.project_id()
        && terminal.kind == terminal_kind_from_compatibility(intent.compatibility_level())
        && terminal.title == intent.title()
        && terminal.cwd.as_path() == intent.cwd()
        && terminal.command_line_summary == intent.command_line_summary()
}

fn terminal_environment_policy_ref(policy: &TerminalEnvironmentPolicy) -> Option<String> {
    match policy {
        TerminalEnvironmentPolicy::Minimal => None,
        TerminalEnvironmentPolicy::Named(name) => Some(name.clone()),
        TerminalEnvironmentPolicy::ExplicitAllowlist(names) => {
            Some(format!("explicit allowlist: {}", names.join(", ")))
        }
    }
}

/// RFC-077 review 686 Required 2: the single carrier `prepare_agent_run_launch`
/// mints and `launch_prepared_agent_run_with_runtime` consumes. Before
/// this, the plan and its already-assembled `TerminalLaunchSpec` travelled
/// between those two methods as two separate parameters -- which a caller
/// could pass out of sync (a hand-assembled or stale spec alongside a
/// different plan) or mutate apart (changing `plan` between the two calls
/// without that being reflected in the spec), with nothing to catch
/// either. Both fields are private, and the only way to produce a value
/// of this type is `prepare_agent_run_launch` itself, so plan and spec
/// cannot be mismatched, and launching without ever calling
/// `prepare_agent_run_launch` no longer compiles -- closing an older gap
/// (a caller could always construct and launch a plan without going
/// through preparation at all) alongside the one this stage's own
/// refactor opened.
pub(crate) struct PreparedAgentRunLaunch {
    plan: AgentRunLaunchPlan,
    terminal_launch_spec: TerminalLaunchSpec,
}

impl PreparedAgentRunLaunch {
    /// A read-only pass-through to whether the prepared plan's own
    /// `transcript_storage_path` is set -- the one piece of
    /// post-preparation state a caller (today, only test code) needs to
    /// inspect between the two steps. Read-only and no-op for the
    /// guarantee above: it cannot be used to construct a mismatched
    /// value, only to look at one that is already internally consistent.
    ///
    /// Review 687: returns `bool`, not `Option<&TranscriptStoragePath>`
    /// as the first version did -- its one consumer only ever checked
    /// `.is_none()`, never read the value, and naming
    /// `crate::transcript::TranscriptStoragePath` in this signature
    /// counted as a production reference the capability graph gate
    /// measures, inflating `project`'s own reported fan-out with a
    /// reference that exists only in test builds.
    #[cfg(test)]
    pub(crate) fn has_transcript_storage_path(&self) -> bool {
        self.plan.transcript_storage_path().is_some()
    }
}

/// RFC-077 Stage 8, D5 move 3: the real `runtime::terminal::
/// TerminalLaunchSpec` a launch needs, assembled here from `agent`'s own
/// runtime-free `AgentTerminalLaunchIntent` -- `project` already has
/// edges to both `agent` and `runtime` (this file's own existing `use
/// crate::agent::...` and `use crate::runtime::terminal::...`), so this
/// is the one place that can name both without creating a new edge for
/// either. Review 685 response: the approval-channel *binding* is no
/// longer carried on the intent at all -- `bind_adapter_approval`, below,
/// attaches it to the spec this function returns directly, as a second
/// step `prepare_agent_run_launch` runs immediately after this one.
pub(crate) fn assemble_terminal_launch_spec(
    intent: &AgentTerminalLaunchIntent,
) -> TerminalLaunchSpec {
    let mut spec = TerminalLaunchSpec::plain_shell(
        intent.project_id().clone(),
        intent.title(),
        intent.cwd(),
        intent.shell(),
    );
    spec.command_line_summary = intent.command_line_summary().to_owned();
    spec.environment_policy = intent.environment_policy().clone();
    spec.kind = terminal_kind_from_compatibility(intent.compatibility_level());
    spec.dimensions = intent.dimensions();
    spec.set_transcript_writer_config(intent.transcript_writer_config().cloned());
    spec.authorize_validated_agent_run(intent.compatibility_level());
    spec
}

/// RFC-077 (review 685 response, "move the binding cluster to project"):
/// the real approval-channel bind, moved here verbatim in logic from
/// `agent::AgentRunLaunchPlan::prepare_adapter_approval` (deleted there).
/// Mirrors that method's own original shape -- resolve real
/// infrastructure now, using state already gathered during validation --
/// reading everything through `plan`'s existing public accessors rather
/// than private fields, since this is no longer a method on
/// `AgentRunLaunchPlan` itself.
///
/// Response 216's own requirement still holds: the state root is
/// `plan.spec().approval_state_root()`, independent of
/// `transcript_capture().state_root`, falling back to the latter only
/// when the former is unset -- `StateRootMissing` means "no
/// approval-channel location was ever configured, by either route."
///
/// Writes the socket path and token straight onto `terminal_launch_spec`
/// -- the spec `prepare_agent_run_launch` is already assembling -- rather
/// than through an intermediate `agent`-owned carrier: binding and
/// assembly now happen one step apart in the same function, so there is
/// no gap left for one to live in. Returns the bound endpoint itself (not
/// stored anywhere): the live listener a caller must
/// `accept_proposal`/`serve_concurrently` on to actually answer requests
/// has a different lifetime than either the plan or the spec do.
fn bind_adapter_approval(
    plan: &AgentRunLaunchPlan,
    terminal_launch_spec: &mut TerminalLaunchSpec,
) -> Result<Option<ApprovalChannelEndpoint>, AgentAdapterApprovalError> {
    if plan.spec().compatibility_level() != AgentCompatibilityLevel::Managed {
        return Ok(None);
    }
    let state_root = plan
        .spec()
        .approval_state_root()
        .or_else(|| plan.spec().transcript_capture().state_root.as_deref())
        .ok_or(AgentAdapterApprovalError::StateRootMissing)?;
    let directory = ApprovalChannelPathResolver
        .resolve(ApprovalChannelPathRequest::new(
            state_root.to_path_buf(),
            vec![plan.spec().project_root().to_path_buf()],
        ))
        .map_err(AgentAdapterApprovalError::Path)?;
    let (endpoint, raw_token) = ApprovalChannelEndpoint::bind(&directory, &plan.agent_run().id)
        .map_err(|error| AgentAdapterApprovalError::Bind(error.reason))?;
    let socket_path = directory.socket_path(&plan.agent_run().id);
    let token = validate_token(raw_token).expect(
        "bind() already validated this exact raw token internally, so re-validating the \
         identical string here cannot fail",
    );
    terminal_launch_spec
        .set_adapter_approval_config(Some(AdapterApprovalConfig { socket_path, token }));
    Ok(Some(endpoint))
}

fn len_as_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}
