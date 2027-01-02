//! RFC-015 PR-015-B/PR-015-C: window, layer composition, chrome, the
//! theme/i18n seams (PR-015-B), and real input routing (PR-015-C).
//! **No surfaces yet** -- PR-015-D adds the Project Board. Input
//! *classification* lives in [`crate::input`]; this module is the one
//! place that turns a classified [`input::RoutedInput`] into an actual
//! state change, via [`update`].
//!
//! **Layer composition** follows RFC-015's layer model:
//!
//! | Layer | Contents | Trust |
//! | --- | --- | --- |
//! | Chrome | top bar, status bar | Trusted |
//! | Content | placeholder (no surface yet) | untrusted content will land here from PR-015-D |
//! | Modal | layer-composition demo | Trusted, exclusive |
//!
//! Composed via `stack`/`opaque`, the mechanism the RFC-014 spike proved
//! (C8). Real dialogs are RFC-022's job; this slice's modal occupant is
//! still the PR-015-B placeholder (`implementation-handoff.md` §8's
//! explicit allowance), but PR-015-C makes it genuinely dismissible via
//! real input, since a placeholder that never closes cannot exercise
//! the focus-trap and modal-exclusivity properties this slice must
//! prove. Opening it remains env-gated (`TEKSTIDE_LAYER_DEMO`, read once
//! at boot) -- there is still no real trigger to open a dialog
//! (RFC-022), only a real way to close one now that input exists.
//!
//! **Modal exclusivity is structural**, via [`input::ModalAbsent`]: see
//! [`subscription`] and `input`'s module doc. While `state.modal` is
//! `Some`, the *only* subscription active is [`modal_subscription`],
//! which has no path to producing `input::SurfaceInput` or
//! `input::TextStream` at all -- not "produced and ignored."
//!
//! **No shell-local state mirrors core state** (`implementation-handoff.md`
//! §2). [`State`] holds exactly one [`ApplicationShell`] -- the sole
//! source of model state -- plus purely presentational fields
//! (`catalog`, `theme`, `focus`, `modal`), none of which duplicate a
//! value already inside it.

use crate::theme::Element;
use crate::theme::text;
use iced::futures::SinkExt;
use iced::widget::{center, column, container, opaque, row, scrollable, stack};
use iced::{Background, Border, Length, Subscription, Task, keyboard};

use tekstide_core::audit::AuditedAgentRunIdentity;
use tekstide_core::audit::TerminalSessionConfirmation;
use tekstide_core::command::AppCommand;
use tekstide_core::domain::{TerminalId, TerminalStatus};
use tekstide_core::navigation::{KeybindingPolicy, NavigationAction};
use tekstide_core::project::{ProjectMode, ProjectOpenSurface};
use tekstide_core::route::AppRoute;
use tekstide_core::runtime::terminal::{
    BoundedRuntimeSummary, TerminalInputDecision, TerminalInputDecisionReason, TerminalInputPolicy,
    TerminalInputSource, TerminalLaunchError, TerminalRuntime, TerminalRuntimeEvent,
    TerminalRuntimeHandle, TerminalTrustedUiState, TerminationOutcome, TerminationRequest,
    TerminationRequestSource,
};
use tekstide_core::shell::ApplicationShell;

use crate::i18n::{Catalog, CatalogArgs};
use crate::input::{self, FocusZone, RoutedInput, TextStream};
use crate::measurement::{self, Measurement};
use crate::theme::Theme;

/// RFC-015 PR-015-F: the synthetic typing-measurement surface's preloaded
/// content -- a real ~1,500-line source file, not a lorem-ipsum
/// placeholder, so the layout cost the measurement exercises is the same
/// shape a real editor would see. The RFC-014 spike crate
/// (`tekstide-gui-spike`, `publish = false`, deleted 2026-08-04 -- see
/// `rfcs/handoffs/014-desktop-gui-substrate-and-terminal-rendering/spike-crate-deletion.md`)
/// set the precedent of `include_str!`-ing this file directly out of
/// `tekstide-core`; `tekstide` is a published crate, and a package
/// tarball can never contain a sibling crate's source, so this is
/// a static, committed snapshot living inside this crate instead --
/// discovered by `cargo package`'s verification step during 0.4.0 RC prep,
/// not by inspection. Only loaded into `State.typing_doc` when actually
/// measuring `Typing` (see `State::new`); otherwise never referenced.
///
/// **Relocated review 445**: this lived at the crate root
/// (`typing-measurement-sample.rs`, chosen at 0.4.0 only so cargo would
/// never try to compile it as real source, since its content -- a frozen
/// `ProjectSession` snapshot -- names `crate::` paths that are valid in
/// `tekstide-core`, not here) rather than in a conventional location,
/// which made it invisible to every scan that walks `src/` and left it
/// looking abandoned rather than load-bearing. `tests/fixtures/` is
/// **not** auto-discovered by cargo as an integration test binary --
/// only files directly inside `tests/` are, never a subdirectory -- so
/// this stays exactly as inert as it always needed to be, in a location
/// a directory listing reads correctly.
const TYPING_MEASUREMENT_DOCUMENT: &str =
    include_str!("../tests/fixtures/typing-measurement-sample.rs");

/// The two focusable targets of the layer-composition demo modal --
/// still scaffolding (see the module doc), but now real enough for a
/// genuine focus-trap test: while `state.modal` is `Some`, Tab/Shift+Tab
/// must cycle only between these two, never `state.focus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalButton {
    Acknowledge,
    Dismiss,
}

impl ModalButton {
    const ORDER: [ModalButton; 2] = [ModalButton::Acknowledge, ModalButton::Dismiss];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-018 PR-018-C: the accept/reject targets of the real paste
/// confirmation dialog -- a distinct type from `ModalButton` even
/// though the two-item cycle shape is identical, since "Acknowledge"/
/// "Dismiss" do not describe what this dialog's buttons decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasteConfirmButton {
    Accept,
    Reject,
}

impl PasteConfirmButton {
    const ORDER: [PasteConfirmButton; 2] = [PasteConfirmButton::Accept, PasteConfirmButton::Reject];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-018 PR-018-C: the pasted content a confirmation dialog is
/// deciding about. `content` is the exact `String` `TerminalPasteResolved`
/// received -- already within `paste_bytes_within_bound`'s cap, since a
/// paste this large was already evaluated against that bound before
/// `RequiresConfirmation` could be reached -- so `content.as_bytes()`
/// is exactly what Accept writes. No second, possibly-diverged copy of
/// "what will be pasted" exists.
#[derive(Debug)]
pub(crate) struct PasteConfirmationModal {
    target: TerminalId,
    content: String,
    line_count: usize,
    focus: PasteConfirmButton,
}

/// RFC-032, `what-the-trust-dialog-must-say.md` §2: "the safe thing here
/// is not granting, and the asymmetry is larger [than the paste
/// dialog's]." Same two-item cycle shape as `PasteConfirmButton` and the
/// same reason for a distinct type: "Grant"/"Cancel" do not describe
/// what another dialog's buttons decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrustGrantButton {
    Grant,
    Cancel,
}

/// RFC-045 PR-045-C, D4: the first-use confirmation's own two-item
/// cycle. A distinct type rather than reusing `TrustGrantButton` for the
/// same reason `TranscriptPurgeButton` is distinct: "Launch"/"Cancel" do
/// not describe what granting workspace trust decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfiguredProfileButton {
    Launch,
    Cancel,
}

impl ConfiguredProfileButton {
    const ORDER: [ConfiguredProfileButton; 2] = [
        ConfiguredProfileButton::Launch,
        ConfiguredProfileButton::Cancel,
    ];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// **Review 771:** what `resolve_executable` produced, kept as what it is until the dialog's body
/// is built, so the words around it come from the catalog and the text of it is escaped once.
#[derive(Debug, Eq, PartialEq)]
pub(crate) enum ResolvedExecutable {
    /// An absolute path, as written.
    Absolute(String),
    /// A bare command, with the directories it will be looked for in.
    PathLookup { command: String, searched: String },
}

/// RFC-045 PR-045-C, D4 first use. **Carries the resolved executable
/// path, not the display name** — §5 is a security control, not a
/// formatting preference: `display_name` is user-controlled text, so a
/// profile calling itself "Claude Code" while pointing at `/tmp/x` is
/// precisely the spoof this confirmation exists to make visible.
#[derive(Debug)]
pub(crate) struct ConfiguredProfileConfirmModal {
    /// The profile id, which is what the confirmed set is keyed by.
    profile_id: String,
    /// What `resolve_executable` actually produced, rendered verbatim.
    resolved_executable: ResolvedExecutable,
    /// The file the profile came from — §5's other half. A user who did
    /// not know they had a `config.toml` learns where it is.
    source_file: std::path::PathBuf,
    /// RFC-049 D4′: **the verdict this dialog was opened with**, measured by the
    /// preflight cleanup before the dialog existed. The launch on confirm uses
    /// this value and never re-measures, so what the user reads here is what
    /// runs — even if bytes are freed elsewhere while the dialog is open.
    transcript_budget_exhausted: bool,
    focus: ConfiguredProfileButton,
}

/// RFC-045 PR-045-C, D4 reload: the confirmation for a reload that wants
/// to weaken the current posture. Reduces never reach here — they have
/// already applied by the time this exists.
#[derive(Debug)]
pub(crate) struct ConfigurationReloadConfirmModal {
    focus: ConfiguredProfileButton,
}

impl TrustGrantButton {
    const ORDER: [TrustGrantButton; 2] = [TrustGrantButton::Grant, TrustGrantButton::Cancel];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-032: the project a trust-grant dialog is deciding about.
/// `root_path`/`canonical_root_path` are captured once, at open time,
/// from the same `ProjectSession` fields the board and every other path
/// display already reads -- not re-read live while the dialog is open,
/// so what the user reads is exactly what `AuditCoordinator::grant_project_trust`
/// is asked to authorise, the same "captured, not re-read" shape
/// `ExternalChangeModal.relative_path` already uses.
#[derive(Debug)]
pub(crate) struct TrustGrantModal {
    project_id: tekstide_core::project::ProjectId,
    root_path: std::path::PathBuf,
    canonical_root_path: std::path::PathBuf,
    focus: TrustGrantButton,
}

/// RFC-033 PR-033-C: purge confirmation -- `what-purge-must-remove.md`'s
/// required reading names the two things the confirmation must state,
/// "what disappears and that it cannot be undone." Same two-item cycle
/// shape as `TrustGrantButton`, and the same reason for a distinct type:
/// "Purge"/"Cancel" do not describe what another dialog's buttons
/// decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TranscriptPurgeButton {
    Purge,
    Cancel,
}

impl TranscriptPurgeButton {
    const ORDER: [TranscriptPurgeButton; 2] =
        [TranscriptPurgeButton::Purge, TranscriptPurgeButton::Cancel];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-033 PR-033-C: the project a purge-confirmation dialog is deciding
/// about. `transcript_count`/`retained_bytes` are captured once, at open
/// time, from `ProjectSession::transcript_local_data_summary` -- the
/// same "captured, not re-read" shape `TrustGrantModal` already uses, so
/// what the confirmation states is exactly what was true when the user
/// chose to open it, not a value that could have drifted (e.g. from
/// another agent run writing a transcript) by the time they decide.
#[derive(Debug)]
pub(crate) struct TranscriptPurgeModal {
    project_id: tekstide_core::project::ProjectId,
    transcript_count: u64,
    retained_bytes: u64,
    /// RFC-050 D3: found files still being written when the project opened.
    /// Purge leaves them, and the dialog says so.
    still_being_written: u64,
    /// RFC-050 D3′: transcripts purge will delete whose run **may** still be in
    /// progress, by the conservative deletion predicate. The dialog says so, in
    /// those terms (response 394, F3).
    running_run_transcripts: u64,
    focus: TranscriptPurgeButton,
}

/// RFC-059 PR-059-C: the audit view's own purge confirmation -- the same
/// two-item cycle shape as [`TranscriptPurgeButton`], a distinct type for
/// the same reason that one is: "Purge"/"Cancel" name what *this*
/// dialog's buttons decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuditPurgeButton {
    Purge,
    Cancel,
}

impl AuditPurgeButton {
    const ORDER: [AuditPurgeButton; 2] = [AuditPurgeButton::Purge, AuditPurgeButton::Cancel];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-059 §4/D5: which records a confirmed purge deletes -- `Project`
/// names the one project, `Global` names none, the same "affirmative and
/// by exclusion" shape `TranscriptPurgeModal`'s own dialog body already
/// states (RFC-033). Not `tekstide_core::audit::AuditPurgeScope` itself:
/// that type is the receipt's own discriminant, carries no `ProjectId`,
/// and is constructed by `AuditStore::purge_project_records`/
/// `purge_all_records` internally -- this is the dialog's own intent,
/// chosen before either of those run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum AuditPurgeTarget {
    Project(tekstide_core::project::ProjectId),
    Global,
}

/// RFC-059 PR-059-C: the audit store's own purge confirmation.
/// `record_count` is captured once, at open time
/// (`AuditStore::count_matching`), the same "captured, not re-read" shape
/// [`TranscriptPurgeModal`] already uses -- what the confirmation states
/// is exactly what was true when the user chose to open it.
///
/// Review 532 Required: `AuditStore::has_applied_trust_grant` decides
/// trust by querying the exact rows a purge deletes, and
/// `verify_restored_trust_against` re-checks every restored project
/// against the store, demoting one whose `TrustChange`/`Applied` row is
/// gone. A purge therefore also revokes trust -- `revokes_trust` is
/// `true` only for `Project` scope when that project is trusted *right
/// now*, captured the same "at open time" way `record_count` is, so the
/// dialog never claims a consequence that project scope does not
/// actually have.
#[derive(Debug)]
pub(crate) struct AuditPurgeModal {
    target: AuditPurgeTarget,
    record_count: u64,
    revokes_trust: bool,
    focus: AuditPurgeButton,
}

/// RFC-039 PR-039-C: the close-confirmation dialog's own focus targets --
/// the same two-item cycle shape as [`TranscriptPurgeButton`], a distinct
/// type for the same reason: "Close"/"Cancel" name what *this* dialog's
/// buttons decide, not a generic pair reused across every confirmation
/// in this crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectCloseButton {
    Close,
    Cancel,
}

impl ProjectCloseButton {
    const ORDER: [ProjectCloseButton; 2] = [ProjectCloseButton::Close, ProjectCloseButton::Cancel];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §§1-2: the
/// project a close-confirmation dialog is deciding about. `reasons` and
/// `canonical_path` are captured once, at open time, from
/// `assess_project_close`'s own real `NeedsConfirmation` reasons and
/// `ProjectSession::canonical_root_path` -- the same "captured, not
/// re-read" shape `TranscriptPurgeModal` above already uses, so what the
/// confirmation states cannot drift from what was true when the user
/// opened it. `canonical_path` is required here specifically (§2): a
/// display name alone is not enough to identify *which* project is about
/// to be destroyed, unlike switching, where a wrong belief has no wrong
/// action.
///
/// **RFC-066 D3 (decided on acceptance): `can_close` is captured alongside the reasons,
/// from the identical `close_assessment_blocked_by_more_than_running_processes` check
/// `apply_project_close_confirmation` itself now gates on** -- the owner's own "a user must
/// not be able to misunderstand the interface" criterion means this is not a *disabled*
/// `Close` button when `false`: [`project_close_dialog_view`] renders no `Close` control at
/// all, and neither [`Message::ModalFocusNext`]/[`Message::ModalFocusPrevious`] nor
/// [`activate_current_modal`] can ever land this modal's own focus on
/// [`ProjectCloseButton::Close`] while it holds. A button that sometimes does nothing is
/// exactly what D3 exists to remove, not relocate into a disabled-but-visible state.
#[derive(Debug)]
pub(crate) struct ProjectCloseModal {
    project_id: tekstide_core::project::ProjectId,
    reasons: Vec<tekstide_core::close::CloseReason>,
    canonical_path: std::path::PathBuf,
    can_close: bool,
    /// RFC-081 slice E round 3: the counts the dialog of a close that can go ahead speaks in,
    /// captured with the reasons at open time.
    words: ProjectCloseWords,
    focus: ProjectCloseButton,
}

/// RFC-081 slice E round 3 (review 748, round 2): **the close dialog uses the quit question's lines
/// and words.** Why it asks comes from the shared predicate, `assess_quit` over this one project;
/// what it ends is counted as `running_processes` counts, so that the dialog says what ends by what
/// it is (terminals, agent runs) and not as "processes".
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ProjectCloseWords {
    /// Terminals running something besides an idle shell (`QuitQuestion::busy_terminals`).
    busy_terminals: u32,
    /// Agent runs in progress (`QuitQuestion::agent_runs`).
    agent_runs: u32,
    /// Every active terminal, idle or not: all of them end.
    ending_terminals: u32,
    /// Agent runs with no terminal of their own, which `running_processes` counts beside the
    /// terminals.
    ending_agent_runs: u32,
}

impl ProjectCloseWords {
    fn of(
        reading: &tekstide_core::quit::ProjectQuitReading,
        assessment: &tekstide_core::quit::QuitAssessment,
    ) -> Self {
        let (busy_terminals, agent_runs) = match assessment {
            tekstide_core::quit::QuitAssessment::Ask(question) => {
                (question.busy_terminals, question.agent_runs)
            }
            tekstide_core::quit::QuitAssessment::NothingWouldBeLost => (0, 0),
        };
        Self {
            busy_terminals,
            agent_runs,
            ending_terminals: reading.open_terminals,
            ending_agent_runs: reading
                .resources
                .running_processes
                .saturating_sub(reading.open_terminals),
        }
    }
}

/// RFC-081 D2 and D5: the quit dialog's buttons. Two of its dialogs have both (the question, and
/// the recovery write that failed); the third, **Quit** alone, has only the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QuitButton {
    Quit,
    Cancel,
}

impl QuitButton {
    const ORDER: [QuitButton; 2] = [QuitButton::Quit, QuitButton::Cancel];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-081 D2, D4, D5 and D6: the window close, as one modal in its own right. **It takes the
/// modal slot, and keeps what was in it** (`restore`): *Cancel restores exactly what was there,
/// including a modal that was open before the close request.* While it holds the slot, every
/// other modal's keystroke suppression holds too, so nothing else reacts to a key. A **second
/// close request finds the slot taken and changes nothing** (D6), in every phase.
#[derive(Debug)]
pub(crate) struct QuitModal {
    phase: QuitPhase,
    restore: Option<Box<ModalContent>>,
}

#[derive(Debug)]
enum QuitPhase {
    /// D2: something would be lost. Focus starts on **Cancel**.
    Asking {
        question: tekstide_core::quit::QuitQuestion,
        /// `persist_unsaved_buffers` when the question was asked: it decides which of the two
        /// unsaved-file lines is true, and is never both.
        recovery_on: bool,
        focus: QuitButton,
    },
    /// D5, first case: a recovery record could not be written. **Nothing has ended**, so there is
    /// still a way back: **Cancel** is focused, with **Quit anyway**.
    RecoveryFailed {
        files: Vec<std::path::PathBuf>,
        focus: QuitButton,
    },
    /// D4 step 2: the one sweep is running, off the UI thread. The window says *Quitting…* and
    /// accepts no other input. `sessions` is what each live terminal's session belongs to, read
    /// before the sweep, so a session it could not confirm can be named by its project.
    Quitting { sessions: Vec<QuitSession> },
    /// D5, second case: the sweep has done all it can and could not confirm every session. There
    /// is nothing left to choose, so there is one button.
    NotConfirmed { projects: Vec<std::path::PathBuf> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct QuitSession {
    session_id: i32,
    project_path: std::path::PathBuf,
}

/// What a press on the quit dialog does. Decided by [`quit_action_for_activate`] and
/// [`quit_action_for_dismiss`], so the table is a unit test and nothing is decided twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QuitAction {
    /// D6: during *Quitting…* a press changes nothing.
    Nothing,
    /// **Quit**: D4 from its first step.
    Quit,
    /// **Quit anyway**, after a recovery write that failed: D4 step 2.
    QuitAnyway,
    /// **Cancel**, or `Escape`: put back what was there. Nothing ends and nothing is written.
    Cancel,
    /// The not-confirmed dialog's one button: nothing is left to do but exit.
    Exit,
}

/// What `Enter` (or a click on the focused button) does.
fn quit_action_for_activate(modal: &QuitModal) -> QuitAction {
    match &modal.phase {
        QuitPhase::Asking { focus, .. } => match focus {
            QuitButton::Quit => QuitAction::Quit,
            QuitButton::Cancel => QuitAction::Cancel,
        },
        QuitPhase::RecoveryFailed { focus, .. } => match focus {
            QuitButton::Quit => QuitAction::QuitAnyway,
            QuitButton::Cancel => QuitAction::Cancel,
        },
        QuitPhase::Quitting { .. } => QuitAction::Nothing,
        QuitPhase::NotConfirmed { .. } => QuitAction::Exit,
    }
}

/// What `Escape` does: **always cancels** while there is something to cancel; closes the one-button
/// dialog (the same as its button); and does nothing while the sweep runs.
fn quit_action_for_dismiss(modal: &QuitModal) -> QuitAction {
    match &modal.phase {
        QuitPhase::Asking { .. } | QuitPhase::RecoveryFailed { .. } => QuitAction::Cancel,
        QuitPhase::Quitting { .. } => QuitAction::Nothing,
        QuitPhase::NotConfirmed { .. } => QuitAction::Exit,
    }
}

impl QuitModal {
    fn focus_next(&mut self) {
        match &mut self.phase {
            QuitPhase::Asking { focus, .. } | QuitPhase::RecoveryFailed { focus, .. } => {
                *focus = focus.next();
            }
            QuitPhase::Quitting { .. } | QuitPhase::NotConfirmed { .. } => {}
        }
    }

    fn focus_previous(&mut self) {
        match &mut self.phase {
            QuitPhase::Asking { focus, .. } | QuitPhase::RecoveryFailed { focus, .. } => {
                *focus = focus.previous();
            }
            QuitPhase::Quitting { .. } | QuitPhase::NotConfirmed { .. } => {}
        }
    }

    /// A click on **Quit** (or **Quit anyway**) sets the focus to it, then runs the same decision
    /// `Enter` does: a click and a key are never two copies of the logic.
    fn focus_quit(&mut self) {
        match &mut self.phase {
            QuitPhase::Asking { focus, .. } | QuitPhase::RecoveryFailed { focus, .. } => {
                *focus = QuitButton::Quit;
            }
            QuitPhase::Quitting { .. } | QuitPhase::NotConfirmed { .. } => {}
        }
    }
}

/// The sweep a [`State`] starts with. **In a test build it is one that sweeps nothing**: the real one
/// ends every live terminal in the process, which in a test binary includes the other tests', so no
/// test can reach it by accident. A test that wants a particular result sets its own.
#[cfg(not(test))]
fn default_quit_sweep_runner() -> QuitSweepRunner {
    tekstide_core::runtime::terminal::sweep_all_live_sessions_for_exit_detailed
}

#[cfg(test)]
fn default_quit_sweep_runner() -> QuitSweepRunner {
    || tekstide_core::runtime::terminal::ExitSweepDetail::new(0, Vec::new(), false)
}

/// RFC-081 D4 step 2: the sweep the window close runs. A seam: a test runs its own, because the
/// real one ends **every** live terminal in the process, which in a test binary includes the other
/// tests'. [`State`] holds the real one.
pub(crate) type QuitSweepRunner = fn() -> tekstide_core::runtime::terminal::ExitSweepDetail;

/// RFC-019 PR-019-D: the reload/dismiss targets of the real external-
/// change conflict dialog -- the same two-item cycle shape as
/// `PasteConfirmButton`, a distinct type for the same reason: "Reload"/
/// "Dismiss" do not describe what the paste dialog's buttons decide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalChangeButton {
    Reload,
    Dismiss,
}

impl ExternalChangeButton {
    const ORDER: [ExternalChangeButton; 2] =
        [ExternalChangeButton::Reload, ExternalChangeButton::Dismiss];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-019 PR-019-D: which document a save was refused for -- captured
/// from `active_document()`'s path at the moment `save_active_document`
/// returned `BlockedExternalChange`, not re-read later, since "Reload"
/// re-opens exactly this path.
///
/// RFC-019 PR-019-E: `had_local_edits` disambiguates the two situations a
/// `BlockedExternalChange` refusal covers -- a dirty buffer really would
/// lose local edits on Reload, but a *clean* document that merely
/// changed on disk has none to lose -- because the modal's own wording
/// needs to say which case this is, not because
/// `ProjectContentWorkspace::save_active_document` conflates them
/// (status-mapping-honesty-fixes Fix 2 removed that conflation;
/// `ProjectContentStatus` itself now distinguishes `Conflict` from
/// `ExternalChanged`). `TextDocument::save()` already computes the
/// distinction this field needs (`self.state` becomes `Conflict` only
/// `if self.is_dirty()`, `ExternalChanged` otherwise --
/// `content::document`'s own `block_external_change`), so this reads
/// that real, already-computed distinction rather than inventing a
/// second one.
#[derive(Debug)]
pub(crate) struct ExternalChangeModal {
    relative_path: std::path::PathBuf,
    had_local_edits: bool,
    focus: ExternalChangeButton,
}

/// RFC-022 PR-022-E ("the arrival model"): how often
/// `Message::ApprovalPollTick` fires. Disclosed trade-off in
/// `Message::ApprovalPollTick`'s own doc comment -- a plain interval,
/// not the wake-`eventfd` machinery `terminal_panes` uses, since an
/// approval proposal is far rarer than terminal output.
const APPROVAL_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(250);

/// RFC-056 PR-056-B: how often a launched run's record is brought up to date.
/// A run killed inside this window loses only what changed inside it; the
/// user's own annotations are written at once, not on this interval.
const RUN_RECORD_INTERVAL: std::time::Duration = std::time::Duration::from_secs(1);

/// RFC-027 D7: how often a dirty document's own recovery record is brought up to date.
/// Chosen against the paired-control harness, not by taste --
/// `editor_baseline.rs`'s own `editor_typing_latency_under_a_recovery_persist_tick`
/// measures ten *and* twenty dirty 3.3 MiB documents (the largest realistic size, twenty
/// being the open set's own bound, D4, measured directly rather than only extrapolated to
/// -- review 486): ~1.2 ms/document at both points, consistently within any one run,
/// confirming the rate is linear between ten and twenty. **The absolute cost moves with
/// the machine's own load, up to 1.7x between runs taken over this measurement's own
/// campaign** (review 487): twenty documents cost **24 to 41 ms/tick** across the runs
/// actually taken, not a single number -- a real cost, but only in the worst case of many
/// large documents dirty at once. **One document's own delta is below this harness's own
/// resolution** (review 485: its spread straddles zero in every run), so the per-document
/// rate is confirmed between ten and twenty, not from one. 2 seconds keeps the *range* of
/// measured worst cases rare rather than per-keystroke-adjacent, well above
/// `RUN_RECORD_INTERVAL`'s own 1 s for a much cheaper write. See `qa-evidence.md`'s own
/// measurement section for the full numbers.
const RECOVERY_PERSIST_INTERVAL: std::time::Duration = std::time::Duration::from_secs(2);

/// RFC-022 PR-022-E ("the arrival model"), response 227: how long a
/// freshly promoted approval dialog ignores modal input for -- long
/// enough that a keystroke already in flight (typing mid-word, or
/// dismissing a different modal that just closed) cannot reach this new
/// one, short enough that a user who genuinely wants to act on it right
/// away is not made to wait.
const APPROVAL_DIALOG_INPUT_IGNORE_WINDOW: std::time::Duration =
    std::time::Duration::from_millis(400);

/// RFC-022 PR-022-E: which button the approval dialog's focus is on.
/// `ApproveOnce`/`Reject` only -- `task-breakdown-pr-plan.md`'s own
/// PR-022-E review gate names Approve/Reject and the cooperative-limit
/// wording, not an edit-argv flow (`ApprovalCoordinator::decide_with_edited_argv`
/// exists in `tekstide-core` but has no caller from this slice's own
/// gate), so this type does not carry a third button for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ApprovalDialogButton {
    ApproveOnce,
    Reject,
}

impl ApprovalDialogButton {
    const ORDER: [ApprovalDialogButton; 2] = [
        ApprovalDialogButton::ApproveOnce,
        ApprovalDialogButton::Reject,
    ];

    fn next(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER
            .iter()
            .position(|button| *button == self)
            .unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }
}

/// RFC-022 PR-022-E ("the arrival model"): a live approval channel this
/// GUI is serving, one per `Managed` agent run with a bound endpoint --
/// registered by `register_approval_channel` once
/// `launch_agent_run_with_runtime` returns one (response 227's found
/// defect: this used to be silently dropped one layer down). Holds the
/// `mpsc::Receiver` side of `ApprovalChannelEndpoint::serve_concurrently`
/// (polled by `ApprovalPollTick`) and the `ServeShutdown` handle needed
/// to tear the accept loop down cleanly.
///
/// `verified_cwd`/`project_root`/`state_root` are captured once, at
/// launch time, and reused for every proposal this run's adapter later
/// sends -- `receive_proposal` needs all three on every call, but
/// `VerifiedCwd` has no public constructor accepting an arbitrary path
/// (the only way to obtain one is `AgentRunLaunchValidator::validate`,
/// which runs once at launch, not once per proposal).
struct ApprovalChannelServing {
    project_id: tekstide_core::project::ProjectId,
    agent_run_id: tekstide_core::domain::AgentRunId,
    verified_cwd: tekstide_core::agent::VerifiedCwd,
    project_root: std::path::PathBuf,
    state_root: std::path::PathBuf,
    receiver: std::sync::mpsc::Receiver<
        Result<
            tekstide_core::approval::AcceptedProposal,
            tekstide_core::approval::ApprovalChannelError,
        >,
    >,
    // `ApprovalChannelEndpoint::serve_concurrently` deliberately drops the
    // strong `Arc` it is given (see its own doc comment: the accept loop
    // holds only a `Weak`) and relies on the caller retaining a clone for
    // as long as serving should continue. Without this field, the
    // endpoint's strong count hit zero the instant `register_approval_channel`
    // returned -- running `ApprovalChannelEndpoint`'s `Drop` immediately,
    // which both closed the listener and removed the real socket special
    // file, before the accept-loop thread ever got a chance to call
    // `accept()`. This is what a real adapter's `connect()` was racing and
    // losing every time (`ENOENT`), not a socket-path mismatch. Never
    // explicitly read otherwise -- held purely to keep the endpoint (and
    // therefore the bound socket) alive for this serving's lifetime.
    #[allow(dead_code)]
    endpoint: std::sync::Arc<tekstide_core::approval::ApprovalChannelEndpoint>,
    // RFC-022 PR-022-E: never explicitly read -- held only so its own
    // `Drop` runs when this `ApprovalChannelServing` is dropped
    // (`poll_approval_channels` simply not re-inserting a disconnected
    // serving into `still_open`), the "simply dropping this value" half
    // of `ServeShutdown`'s own documented contract, not an oversight.
    #[allow(dead_code)]
    shutdown: tekstide_core::approval::ServeShutdown,
}

/// RFC-022 PR-022-E: the security surface -- see
/// `what-the-dialog-must-not-lie-about.md` and response 221. Holds the
/// full `ApprovalRequest` rather than a handful of extracted fields the
/// way `ExternalChangeModal` does: this dialog genuinely needs nearly
/// every field (`display_command`/`cwd` to render, `risk_level`/
/// `risk_reasons` to disclose, `id`/`agent_run_id` to call `decide`
/// against once a decision is made), so extracting a subset would just
/// be a second, partial copy of the same struct.
///
/// **Wired into `ModalContent` as of response 227's "the arrival
/// model."** `proposal_id` bridges back to `ApprovalCoordinator`'s own
/// map (keyed by the wire `ProposalId`, not the domain `ApprovalId`
/// `request.id` carries -- `ApprovalRequest` has no reference back to
/// the wire id, since it is the audit-facing type RFC-021 already
/// defined and this slice does not widen it for GUI-only convenience;
/// `State.approval_proposal_ids` records the mapping instead).
/// `ignore_input_until` is the post-promotion input-ignore window
/// (response 227, and `what-the-dialog-must-not-lie-about.md`'s own
/// "focus defaults to Reject" pairing) -- a stray keystroke already in
/// flight when this dialog is promoted (mid-edit, or dismissing a
/// *different* modal that just closed) must not immediately activate or
/// dismiss it.
#[derive(Debug)]
pub(crate) struct ApprovalDialog {
    request: tekstide_core::domain::ApprovalRequest,
    proposal_id: tekstide_core::approval::ProposalId,
    focus: ApprovalDialogButton,
    ignore_input_until: Option<std::time::Instant>,
    /// Review 774, U11: an **approval** could not be recorded, so nothing was sent and the request
    /// is still waiting. The dialog stays open and says so (`approval-dialog-not-recorded`).
    not_recorded: bool,
}

#[cfg(test)]
impl ApprovalDialog {
    /// Test-only constructor: every real dialog is built by
    /// `evaluate_promotion`, which always arms the input-ignore window
    /// -- this lets a test construct one with `ignore_input_until: None`
    /// to exercise `decide_approval`'s own real wire round trip in
    /// isolation from that window, which is proven separately
    /// (`modal_input_is_ignored_within_the_post_promotion_window`).
    pub(crate) fn for_test(
        request: tekstide_core::domain::ApprovalRequest,
        proposal_id: tekstide_core::approval::ProposalId,
        focus: ApprovalDialogButton,
    ) -> Self {
        Self {
            request,
            proposal_id,
            focus,
            ignore_input_until: None,
            not_recorded: false,
        }
    }
}

/// RFC-018 PR-018-C: `state.modal` must remain the *one* value
/// `input::ModalAbsent`/`SubscriptionMode::for_modal` gate on, so a
/// second real modal kind has to live inside this same type rather than
/// a second `Option` field on `State` -- a parallel field would not be
/// covered by that structural exclusivity at all, the same reasoning
/// that keeps `terminal_launch_notice`/`terminal_paste_notice` as
/// presentational state distinct from anything `ModalAbsent` gates.
#[derive(Debug)]
pub(crate) enum ModalContent {
    LayerDemo {
        focus: ModalButton,
    },
    PasteConfirmation(PasteConfirmationModal),
    /// RFC-019 PR-019-D: `TextDocument::save()` has no force-overwrite
    /// bypass -- `BlockedExternalChange` is unconditional once the disk
    /// snapshot has diverged from `last_known_snapshot`, regardless of
    /// local dirty state. This modal is the only way past it: Reload
    /// re-opens (discarding local edits), Dismiss/Escape leaves the file
    /// untouched.
    ExternalChange(ExternalChangeModal),
    /// RFC-022 PR-022-E ("the arrival model", response 220/227): a
    /// promoted `High`/`Destructive` approval request. Unlike every
    /// other modal here, this one is never opened directly in response
    /// to the keystroke that produced it -- `evaluate_promotion` sets
    /// it, from an adapter's own proposal arriving, possibly while the
    /// user is mid-edit elsewhere. Escape leaves the request pending
    /// (no decision recorded), matching `ApprovalCoordinator::decide`'s
    /// own "nobody decided" semantics -- unlike Reload/Accept above,
    /// there is no "closes without consequence" reading here: Reject is
    /// a real decision, reachable only by moving focus and activating,
    /// the same "one stray keystroke can only reject" property
    /// `focus: Reject` by default already gives Escape's usual meaning.
    // Boxed per clippy::large_enum_variant -- `ApprovalDialog` holds a
    // full `ApprovalRequest`, the same reason `ReceiveOutcome::Created`
    // boxes its own copy.
    Approval(Box<ApprovalDialog>),
    /// RFC-032: "the most consequential single click in this
    /// application" (`what-the-trust-dialog-must-say.md`). Always
    /// opened manually, from a control on the `TrustSettings` surface
    /// (`Message::OpenTrustGrantDialog`) -- never automatically, unlike
    /// `Approval` above. Only `Grant` is a real decision; `Cancel`, like
    /// `ModalDismiss`/Escape, closes without granting anything -- the
    /// paste dialog's shape, not the approval dialog's (both of that
    /// one's buttons are real decisions).
    TrustGrant(TrustGrantModal),
    /// RFC-045 PR-045-C, D4 first use. Opened from the launch attempt
    /// itself, not from a control — the one modal here that a user
    /// reaches by asking for something else. Only `Launch` is a real
    /// decision; `Cancel`/Escape launch nothing and confirm nothing,
    /// the paste dialog's shape.
    ConfiguredProfileFirstUse(ConfiguredProfileConfirmModal),
    /// RFC-045 PR-045-C, D4 reload. Same shape: only `Apply` (spelled
    /// `Launch` in the shared button type) applies the held-back
    /// increases; anything else leaves the store exactly as the reload
    /// left it, which is with every sensitive change still pending.
    ConfigurationReload(ConfigurationReloadConfirmModal),
    /// RFC-033 PR-033-C: opened manually from the `TrustSettings`
    /// surface's own purge control (`Message::OpenTranscriptPurgeDialog`),
    /// the same manual-only shape `TrustGrant` above uses. Only `Purge`
    /// is a real decision; `Cancel`, like `ModalDismiss`/Escape, closes
    /// without deleting anything -- the paste dialog's shape, not the
    /// approval dialog's.
    TranscriptPurge(TranscriptPurgeModal),
    /// RFC-059 PR-059-C, §4/D5: opened manually from the audit view's own
    /// purge controls (`Message::OpenAuditPurgeDialog`), the same
    /// manual-only, "only `Purge` is a real decision" shape
    /// `TranscriptPurge` above already has.
    AuditPurge(AuditPurgeModal),
    /// RFC-038 PR-038-C: the keyboard reference, moved off the Project
    /// Board (RFC-039's second principle: reference material does not
    /// live on a working surface) into a modal reachable from anywhere,
    /// `Ctrl+Alt+K`. Unlike every other variant here, there is nothing
    /// to focus or activate -- no fields, a unit variant -- so
    /// `ModalFocusNext`/`ModalFocusPrevious`/`ModalActivate` are no-ops
    /// against it; only `ModalDismiss`/Escape does anything, and that
    /// handler is already generic across every `ModalContent` variant.
    Help,
    /// RFC-038 PR-038-G: the folder browser -- overturns RFC-038's own
    /// D1 (a typed path is not an acceptable *primary* way to choose a
    /// folder). Unlike `Help`, has real state to navigate and a real
    /// decision (`FolderBrowserModal`'s own doc).
    FolderBrowser(FolderBrowserModal),
    /// RFC-039 PR-039-C: the tab strip's `×` handler
    /// (`Message::CloseProjectTabPressed`) opens this only when
    /// `assess_project_close` returns `NeedsConfirmation` --
    /// `what-closing-a-project-must-not-lose.md` §1's "idle closes
    /// directly" requirement means a project with nothing live never
    /// reaches this variant at all. Unlike `TranscriptPurge` above,
    /// **both** focus positions are real decisions here, the approval
    /// dialog's shape rather than the paste dialog's: `Close` runs the
    /// confirmed termination-then-close sequence, and `Cancel` --
    /// like `ModalDismiss`/Escape -- still records a real
    /// `safe_close_decision` (§4: "both outcomes, not only the
    /// destructive one"), just a different one, not a silent no-op.
    ProjectClose(ProjectCloseModal),
    /// RFC-081 slice B: the window close asks before it ends anything, says what could not be
    /// kept, and shows *Quitting…* while the one sweep runs. It keeps the modal that was open
    /// before the close request, for Cancel to put back (D6). See [`QuitModal`].
    Quit(QuitModal),
    /// RFC-027 PR-027-C, Amendment 1: offered the moment a project with recovery records
    /// on disk becomes open this session -- see [`offer_recovery_for_opened_project`] for
    /// the trigger itself (the presence of records, never the crash marker). Shares
    /// `FolderBrowser`'s own shape, not the paste dialog's: `ModalActivate` recovers the
    /// highlighted row and the modal **stays open** (there is more than one row to act
    /// on), so only `ModalDismiss`/Escape is "closes without further consequence" here --
    /// and even then, every row already recovered stays recovered (D11: recovering is one
    /// of the three things that removes a record, and declining what is left untouched
    /// means exactly that: the *remaining* records, never the ones already accepted).
    RecoveryOffer(RecoveryOfferModal),
    /// **RFC-083 T3 (review 763):** the theme picker, opened by `open_theme_picker`. A list modal like
    /// `FolderBrowser`, with three rows; `Up`/`Down` *show* a theme and `Enter` keeps it (writing
    /// `[theme] base` and reloading), so the keys and the activation are [`theme_picker`]'s.
    ThemePicker(Box<theme_picker::ThemePickerModal>),
    /// RFC-082 slice A: the mimlys surface's three dialogs (the first-use confirmation, *Start a
    /// task…*, and a followed task's card). One variant, so `state.modal` stays the one value modal
    /// exclusivity gates on.
    Mimlys(Box<mimlys::MimlysModal>),
}

/// RFC-038 PR-038-G: `scan`/`highlight` are always a **valid** scan --
/// a failed navigation attempt (`navigate_error`) or a failed commit
/// (`open_error`) never replaces them, the same "keep the last good
/// state, render the failure alongside it" shape `PathFieldError`
/// already established for the path field (`what-a-path-field-must-
/// not-trust.md` applies here too: whatever directory is ultimately
/// chosen is untrusted and re-validated in full by `add_project_from_path`,
/// exactly as a typed path is).
#[derive(Debug, Clone)]
pub(crate) struct FolderBrowserModal {
    scan: tekstide_core::project::root::DirectoryBrowseScan,
    highlight: usize,
    /// Set, to **the folder it failed on**, when the last `Enter` (navigate
    /// into a row) failed -- cleared on the next navigation attempt,
    /// successful or not, and by the next `Space` (743 round 4: only the latest
    /// action's result shows), so it never describes a stale attempt. The
    /// notice names this folder, not the current one.
    navigate_failed: Option<std::path::PathBuf>,
    /// Set when the last `Space` (commit `scan.current_dir` as the new
    /// project) failed. Reuses [`PathFieldError`] -- the same
    /// `add_project_from_path` call, the same failure shapes, the same
    /// "never a raw path in the error type itself" discipline. Cleared by the
    /// next `Space` and (743 round 4) by the next `Enter`.
    open_error: Option<PathFieldError>,
}

/// RFC-027 PR-027-C, D5: one recoverable buffer, named by its own project-relative path --
/// never by the record's content-stable filename hash, which is an on-disk detail this
/// surface has no reason to show. `outcome` is `None` until the row is activated; after
/// that it holds what [`recover_highlighted_offer_item`] learned --
/// `Recovered`/`RecoveredAsConflict` for D5's own two disk outcomes (unchanged vs.
/// changed-or-gone), or `Refused` when recovering was not possible at all -- so the row
/// can say what happened instead of silently vanishing into the open set.
#[derive(Debug, Clone)]
pub(crate) struct RecoveryOfferItem {
    relative_path: std::path::PathBuf,
    record: tekstide_core::recovery::RecoveryRecord,
    outcome: Option<RecoveryOfferOutcome>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub(crate) enum RecoveryOfferOutcome {
    /// D5 "unchanged": the buffer is back, dirty, exactly as it was captured.
    Recovered,
    /// D5 "changed" or "gone": recovered into the open set as a `Conflict`, through the
    /// same existing path a live document's own external change already uses -- never a
    /// state this constructor invented for the occasion.
    RecoveredAsConflict,
    /// Refused -- named rather than silently dropped (RFC-027 D9's own "a refusal is named
    /// to the user" obligation, extended by analogy to this refusal, which is not a byte
    /// bound but the same kind of fact: something that stopped being offered and must say
    /// so). The record is left on disk untouched either way (measurement 1's own promise
    /// extends to a refused recovery, not only a declined one). Carries a small, fixed
    /// reason symbol, never the raw error's own `Display` text -- the same
    /// `trusted_symbol` discipline `external_change_dialog_body`'s own "reason" argument
    /// already uses, rather than routing arbitrary error text through the catalog.
    Refused(RecoveryOfferRefusalReason),
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub(crate) enum RecoveryOfferRefusalReason {
    /// `ProjectContentError::RecoveryPathAlreadyOpen`.
    AlreadyOpen,
    /// `ProjectContentError::OpenSetAtLimit`.
    OpenSetAtLimit,
    /// Every other `ProjectContentError` this call can return (access/root-escape/
    /// symlink/size-cap/encoding failures on the live file being compared against) --
    /// named generically, the same "the actionable fact does not depend on which syscall
    /// failed" reasoning `RecoveryPersistRefusalReason::Io` already applies on the write
    /// side.
    Other,
}

/// RFC-027 PR-027-C, Amendment 1: the restart offer -- see [`ModalContent::RecoveryOffer`]
/// and [`offer_recovery_for_opened_project`] for the trigger and the "stays open across
/// more than one row" shape. `project_display_name` is read once, at the moment the offer
/// opens, from the same `ProjectSession::display_name` every other per-project surface
/// already reads -- not re-read live, since nothing on this modal can rename the project
/// while it is open.
#[derive(Debug, Clone)]
pub(crate) struct RecoveryOfferModal {
    project_id: tekstide_core::project::ProjectId,
    project_display_name: String,
    items: Vec<RecoveryOfferItem>,
    highlight: usize,
}

impl Default for ModalContent {
    fn default() -> Self {
        // Defaulting to the less destructive-sounding target, the same
        // reasoning the RFC-014 spike's `DialogButton::Deny` default
        // used -- this modal has no real consequence either way, but the
        // convention is cheap to keep consistent.
        Self::LayerDemo {
            focus: ModalButton::Dismiss,
        }
    }
}

/// Response 134 Required: measurement and the demo modal must be mutually
/// exclusive, or `subscription()`'s measurement branch (checked first,
/// ahead of `SubscriptionMode::for_modal` entirely -- see `subscription`'s
/// doc) would skip modal exclusivity while the modal is still on screen,
/// silently reopening the "produced-then-ignored" gap PR-015-C closed.
/// Measurement wins: it is a bounded, self-terminating diagnostic run
/// PR-015-C's structural property has no reason to apply to in the first
/// place, whereas the demo modal exists only to be screenshotted
/// interactively. A pure function, not inlined into `State::new`, so the
/// exclusivity itself is testable without racing on process-global
/// `TEKSTIDE_LAYER_DEMO`/`TEKSTIDE_MEASURE_CRITERION` env vars against
/// concurrently-running tests that also construct a `State`.
fn modal_for_state(measurement_active: bool, layer_demo_requested: bool) -> Option<ModalContent> {
    if measurement_active {
        None
    } else {
        layer_demo_requested.then(ModalContent::default)
    }
}

pub struct State {
    app_shell: ApplicationShell,
    catalog: Catalog,
    theme: Theme,
    focus: FocusZone,
    modal: Option<ModalContent>,
    /// RFC-058 D9: this process's own single window, learned from
    /// `iced::window::open_events()` once it exists. `None` only in the
    /// brief span before that first event arrives -- `request_user_attention`
    /// needs an id, and there is nowhere else to get one from a message
    /// handler that is not itself a window-lifecycle callback.
    window_id: Option<iced::window::Id>,
    /// Review 650 round 3: has [`Message::FirstFramePresented`] already fired. Once `true`,
    /// `subscription` stops offering `iced::window::frames()` -- the same reason this field
    /// exists at all: a CI step needs one stderr line, not a standing, redraw-forcing
    /// subscription for the rest of the session.
    first_frame_reported: bool,
    /// RFC-015 PR-015-F: `None` unless `TEKSTIDE_MEASURE_CRITERION` names
    /// a recognized criterion -- see `measurement`'s module doc.
    measurement: Option<Measurement>,
    /// RFC-015 PR-015-F: the typing-measurement surface's live content.
    /// Empty unless actually measuring `Typing`.
    typing_doc: String,
    /// RFC-017 PR-017-E, renamed by the terminal-launch-UX handoff (was
    /// `terminal_demo` -- misleading once `Ctrl+Alt+T` populates it too,
    /// not only `TEKSTIDE_TERMINAL_DEMO`). Every live `TerminalPane` this
    /// GUI is currently tracking, whichever of [`launch_terminal`]'s
    /// callers put it here. Rendering state only; *which* slot each
    /// pane's session occupies is asked of `tekstide-core` fresh each
    /// time (`active_project_terminal_sessions`), not cached alongside
    /// these panes.
    terminal_panes: Vec<crate::surface::terminal::TerminalPane>,
    /// Review 776 (F18 Group A): the refusal lines of the terminal workspace -- a terminal launch
    /// refused, an agent run launch refused (RFC-022 PR-022-D), a paste refused (RFC-018 PR-018-B).
    /// **Each belongs to what it is about** (a project; for a paste, the terminal session it was
    /// refused in) and is drawn only while that is what is shown. **A refusal that names a condition
    /// (a limit, a project that is not trusted) is removed when the condition stops holding**
    /// (`notices::remove_ended`, applied after every message); a refusal that reports an event stays
    /// until the next attempt of its kind in the same subject, or until the subject is gone. See
    /// `notices`' module doc for the rule.
    notices: notices::Notices,
    /// RFC-065 PR-065-D: the most recent save-all result, if any -- shell-local, transient,
    /// the same shape `terminal_paste_notice` above already is. Shown in the editor's own
    /// chrome (`content_mode_editor_view`) whenever `Some`, success included: a save-all that
    /// only speaks up on failure would leave a user unable to tell "nothing happened yet" from
    /// "all of it worked." Cleared when a new save-all runs (replaced with the fresh result,
    /// the same "most recent attempt" shape every other notice field here uses), not on a
    /// timer or a navigation away.
    save_all_notice: Option<tekstide_core::project::SaveAllOutcome>,
    /// RFC-027 PR-027-B, D9: the most recent recovery-persist pass's own refusals, if
    /// any -- the same shell-local, transient, "most recent attempt" shape every other
    /// notice field here uses. Replaced wholesale on every `RecoveryPersistTick`
    /// (`Vec::new()` when nothing was refused, not `None` -- a tick that refused
    /// something last time and refuses nothing this time must stop saying so). **Named to
    /// the user at the moment it happens** (D9, §1 row 4): a buffer too large, or one that
    /// would push the app-wide total over its own bound, is a protection that silently
    /// stopped, and silence here is exactly what D9 forbids.
    recovery_persist_refusals: Vec<tekstide_core::recovery::RecoveryPersistRefusal>,
    /// RFC-019 PR-019-B: which row of the *currently rendered* explorer
    /// listing the keyboard cursor is on. Shell-local UI state, not a
    /// duplicate of core's -- core has no concept of "which row a
    /// keyboard cursor is over," only `selected_explorer_path` (which
    /// directory is scanned). The direct analogue of `PasteConfirmButton`/
    /// `ModalButton`'s focus index: a rendering/interaction concern, not
    /// part of the document model `TextCursor`/`TextViewport` cover.
    /// Reset to `0` every time a scan succeeds, so it can never point
    /// past the end of a freshly-replaced row list.
    explorer_highlight: usize,
    /// RFC-052 PR-052-B: the first tree row the sidebar draws. The tree can
    /// be longer than the sidebar and **only the rows that fit are built
    /// into widgets** (the total-row bound, decided by measurement:
    /// virtualisation). Kept so that moving the highlight inside the window
    /// does not scroll it; [`crate::surface::explorer::window_for`] is the
    /// rule.
    explorer_top: usize,
    /// RFC-052 PR-052-B: the size the layout engine gave the sidebar, the
    /// same measure-don't-compute rule as `panes_region` (RFC-053 D3′).
    /// `None` until the first layout that contains it, when the window
    /// holds a default number of rows.
    explorer_viewport: Option<iced::Size>,
    /// RFC-057 PR-057-B: the size the layout engine gave the editor's body
    /// region, measured like `explorer_viewport` and for the same reason. `None`
    /// until the first layout that contains it.
    editor_viewport: Option<iced::Size>,
    /// Response 234: the `ApprovalHistory` surface's own keyboard cursor
    /// -- the direct analogue of `explorer_highlight` for a second,
    /// independent list in the same `MainArea` zone. A separate field
    /// rather than reusing `explorer_highlight`: the two lists render in
    /// different zones simultaneously reachable in the same Content
    /// mode session (sidebar explorer vs. main-area history), and their
    /// row counts are unrelated, so sharing one index would let
    /// switching surfaces leave a stale, out-of-range highlight behind.
    /// Not reset when the underlying list's *contents* change between
    /// key presses (a proposal arriving or expiring while the user is
    /// browsing) -- the same limitation `explorer_highlight` already
    /// has relative to a background rescan, clamped defensively on
    /// every read rather than tracked by id.
    approval_history_highlight: usize,
    /// RFC-022 PR-022-E ("the arrival model"): the live, security-critical
    /// coordinator. Lives here, not in `tekstide-core::project::ProjectSession`
    /// -- see `ApprovalDialog`'s own doc comment and response 224:
    /// `AcceptedProposal` holds a real `UnixStream`, so anything holding
    /// one can never be `Clone`/`PartialEq`, unlike `ProjectSession`.
    /// The same reason `TerminalPane` (also holding live OS resources)
    /// lives in `state.terminal_panes` rather than `tekstide-core`. One
    /// coordinator, not one per project: its internal map already keys
    /// by `AgentRunId` (globally unique), the same flat-collection shape
    /// `terminal_panes` already uses across every open project.
    approval_coordinator: tekstide_core::approval::ApprovalCoordinator,
    /// One entry per `AgentRun` with a live approval channel being
    /// served -- populated when `launch_agent_run_with_runtime` returns
    /// a bound endpoint for a `Managed` profile (response 227's found
    /// defect, now fixed one layer down). Polled by `ApprovalPollTick`.
    approval_channels: Vec<ApprovalChannelServing>,
    /// RFC-026 D10 (review 456, decision (a)): one watch owner per open project.
    /// Closing a project removes its entry, which drops its watches and ends its
    /// event stream. Reconciled only on a trigger (see [`reconcile_project_watch`]).
    project_watches: std::collections::BTreeMap<tekstide_core::project::ProjectId, ProjectWatch>,
    /// The source of each [`ProjectWatch::generation`], so a closed-and-reopened
    /// project never shares a subscription identity with its predecessor.
    watch_generation: u64,
    /// `ApprovalRequest` (the domain/audit-facing type, mirrored into
    /// `ProjectSession.approval_requests`) carries no reference back to
    /// the wire `ProposalId` `ApprovalCoordinator`'s own map is keyed
    /// by -- RFC-021 already defined that type's shape, and this slice
    /// does not widen it for GUI-only convenience. This is the bridge:
    /// populated on every `ReceiveOutcome::Created`, read whenever a
    /// rendered `ApprovalRequest.id` needs to become a real
    /// `decide`/`is_still_answerable` call.
    ///
    /// **Response 228 Required 2**: pruned on both routes an entry can
    /// stop existing elsewhere -- `receive_approval_proposal` removes the
    /// evicted id `ProjectSession::add_approval_request` reports when
    /// `approval_history_limit` eviction fires, and `decide_approval`
    /// removes its own entry the moment a `Decided` outcome is real
    /// (nothing ever looks up a decided request's `ProposalId` again).
    /// Expiry deliberately does not prune: an expired request is neither
    /// evicted nor decided, stays `Pending`, and remains retained until
    /// one of those two things eventually happens to it -- pruning here
    /// early would desync this map from a request that can still be
    /// looked up (`sweep_expired_approvals` itself, before it marks an
    /// entry expired) until eviction actually removes it.
    ///
    /// **Response 229: the bound this map now has is real but
    /// indirect, worth stating rather than leaving for a reader to
    /// derive.** This map is not bounded by anything of its own --
    /// eviction pruning is what bounds it, eviction itself is bounded by
    /// `approval_history_limit` (`ProjectResourceLimits`), and every
    /// entry here corresponds to exactly one `ApprovalRequest`
    /// `ProjectSession` retains. So this map's size is bounded
    /// transitively, through that limit, not by any check of its own.
    approval_proposal_ids: std::collections::HashMap<
        tekstide_core::domain::ApprovalId,
        tekstide_core::approval::ProposalId,
    >,
    /// Terminal resize handoff: the size of the region the terminal panes
    /// occupy -- `None` until the layout engine has produced one (every
    /// tracked pane keeps
    /// [`crate::surface::terminal::ROWS`]/[`crate::surface::terminal::COLS`]
    /// until then). `Message::PanesRegionMeasured`'s handler is the only
    /// writer; [`terminal_workspace_content_size`] is the only reader.
    ///
    /// RFC-053 D3: this is the size the layout engine **produced** for the
    /// region the panes occupy, published by
    /// [`crate::surface::frame::MeasureSize`] -- not a window size minus
    /// chrome constants. It replaced `window_size`, which fed a formula
    /// that subtracted named constants for the top bar, status bar, mode
    /// toggle, session bar and paddings, none of them enforced: measured
    /// against the `0.22.0` release binary, `seq 1 200` in a terminal
    /// ended at line 177 because the pane was taller than the space it
    /// was given (the top bar had grown to three rows without its
    /// constant following; the mode-toggle and launch-button rows were
    /// never in the formula at all).
    panes_region: Option<iced::Size>,
    /// change-detection-wiring handoff, Slice C: the filesystem baseline
    /// captured at agent-run launch (`attempt_agent_run_launch_with_profile`),
    /// held here until that run's terminal exits and detection can run
    /// against it (`record_terminal_exit`). Shell-local, transient
    /// coordination state -- the same per-`AgentRunId` map shape
    /// `approval_channels` uses, for the same reason: a captured
    /// baseline is not part of the durable project model, only a fact
    /// this GUI session needs to carry between two points in time.
    /// Removed the moment detection is attempted for a run (whether or
    /// not a real `ChangeSet` resulted) -- a baseline only makes sense
    /// against the one run it was captured for, and is never reused.
    agent_run_change_baselines: std::collections::HashMap<
        tekstide_core::domain::AgentRunId,
        tekstide_core::project::ReviewBaseline,
    >,
    /// change-detection-wiring handoff, Slice D (D2): the outcome of the
    /// most recent detection attempt for each run, recorded whether or
    /// not it produced a `ChangeSet`. **The reason this map exists**:
    /// `project.change_sets()` alone cannot tell a caller "this run's
    /// changes are unknown, the scan was truncated" apart from "this run
    /// genuinely touched nothing" -- both look identical, zero entries.
    /// `Some(ChangeDetectionStatus::Complete)` with no change set for a
    /// run means the second, honestly; anything else
    /// (`Partial`/`Failed`/`Unavailable`/`Unsupported`) means the first,
    /// and must never be presented as though it were the second. No
    /// renderer reads this yet (RFC-020 does not exist) -- this is the
    /// data that must already be honest before one does, not a rendered
    /// state itself.
    agent_run_change_detection_status: std::collections::HashMap<
        tekstide_core::domain::AgentRunId,
        tekstide_core::domain::ChangeDetectionStatus,
    >,
    /// RFC-041 D1: the `DetectedChanges` `attempt_generated_change_detection`
    /// would otherwise discard, retained session-scoped and keyed by
    /// `ChangeSetId` -- **not** a field on the persisted `ChangeSet`
    /// itself. `ChangeSet` is a domain type designed to hold metadata
    /// and outlive the session; `DetectedChanges` is a detector output
    /// whose usefulness expires with its baseline's authority. The
    /// relationship this shape protects: an entry here may be dropped
    /// (or simply never survive the application closing, the same
    /// in-memory-only limitation `agent_run_change_baselines` above
    /// already discloses) without the matching `ChangeSet` becoming
    /// wrong -- dropping it only means content preview stops being
    /// offered for that change set, never that the metadata the surface
    /// already shows is affected. `read_diff_content`/`gate_diff_content_read`
    /// borrow this by reference and read a bounded amount per call; this
    /// map is never the thing that holds file content itself.
    detected_changes_by_change_set: std::collections::HashMap<
        tekstide_core::domain::ChangeSetId,
        tekstide_core::project::DetectedChanges,
    >,
    /// RFC-041 PR-041-B: the Change Review surface's own keyboard cursor
    /// over `summary.shown_changed_files` -- the direct analogue of
    /// `approval_history_highlight`/`project_board_row_highlight` for a
    /// fourth, independent list. Moving it does not itself change what
    /// is previewed; `Enter` (or a row's own click) is the real
    /// activation, the same "cursor position is not a decision" shape
    /// `explorer_highlight` already establishes.
    change_review_highlight: usize,
    /// RFC-041 D1/D2: which file the Change Review surface is currently
    /// previewing, and the disk snapshot its first read captured --
    /// never the content itself. Content cannot be retained here even
    /// by mistake: `DiffContent` derives neither `Clone` nor
    /// `Serialize` (RFC-024 PR-024-C), so a field holding one would not
    /// compile, the same structural argument that already protects
    /// `ProjectSession` and every `AuditCoordinator::record_*` call.
    /// `baseline` is `None` when the first read never resolved a real
    /// file to snapshot (`Deleted`/`NonFile`/a gate refusal) -- nothing
    /// to go stale against, so every render simply re-evaluates fresh
    /// for those. `Some(snapshot)` is the reference point
    /// `diff_content_is_stale` (D2) checks on every subsequent render:
    /// if the file has moved since the moment this selection was made,
    /// the surface refuses rather than silently showing newer content
    /// under a selection the user made against an earlier state.
    /// `change_set_id`-scoped so a newer change set (a later agent run
    /// completing) does not silently keep a selection from an older one
    /// alive -- `change_review_view` checks this against the change set
    /// it is actually rendering, not merely trusts a selection exists.
    change_review_selection: Option<ChangeReviewSelection>,
    /// RFC-038 PR-038-A: the Project Board empty state's path field.
    /// Shell-local, transient UI state -- the same shape `typing_doc`
    /// already is -- not part of `tekstide-core`'s model, since it holds
    /// nothing until `Enter` turns it into a real
    /// `add_project_from_path` call. Raw, unescaped text: per
    /// `text_safety`'s own rule, escaping happens at render
    /// (`board::empty_state_view`), never before storing. Bounded to
    /// [`MAX_PATH_FIELD_CHARS`] as it grows, from either source
    /// (`push_to_path_field`), so neither typing nor a pasted clipboard
    /// value can grow this without bound.
    path_field: String,
    /// The most recent `add_project_from_path` failure reached through
    /// the field, if any -- same shell-local, transient shape as
    /// `terminal_launch_notice`. Cleared at the start of every new
    /// submit attempt. Holds no path of its own: `path_field` above is
    /// the one source `path_field_error_text` reads the (still-live,
    /// still-editable) typed value from when rendering this.
    path_field_notice: Option<PathFieldError>,
    /// RFC-058 D8: the most recent `add_project_from_path_protected`
    /// `Blocked` outcome, shared by all three real open call sites
    /// (reopen from the recent list, the typed path field, the folder
    /// browser) the same way `path_field_notice` already is -- cleared
    /// at the start of every new attempt, never auto-expiring on its
    /// own. `holder_pid` is kept for diagnostics even though the
    /// rendered text never shows it (D9 row 2: a raw pid means nothing
    /// to a user, and is not needed to satisfy "names the holder" --
    /// the knock itself addresses the holder by its project id, not by
    /// pid).
    project_open_blocked_notice: Option<ProjectOpenBlockedNotice>,
    /// RFC-038 PR-038-B: set by `Ctrl+Alt+O`
    /// (`NavigationAction::OpenProjectEntryField`), cleared on a
    /// successful open or `Escape`. The empty board's field is always
    /// showing on its own (`empty_state.is_some()`); this is what makes
    /// the field available on the *populated* board too, for the
    /// second-project case PR-038-A's field does not serve. `board::view`
    /// and `handle_project_board_path_field_key` both read this, the
    /// same single-signal shape `empty_state.is_some()` already is for
    /// the empty-board case, so the two cannot independently drift about
    /// when the field is showing.
    path_field_requested: bool,
    /// RFC-056 PR-056-D: the one open text field on the AgentRun Report
    /// (a custom classification, the notes, or an export path), and the last
    /// thing an action there said. Neither is stored anywhere: a field is a
    /// buffer and a purpose, applied only when submitted.
    run_report_field: Option<RunReportField>,
    run_report_notice: Option<RunReportNotice>,
    /// RFC-038 PR-038-D: the Project Board's own keyboard cursor over
    /// `project_board().rows` -- the direct analogue of
    /// `approval_history_highlight` for a third, independent list.
    /// Moves over every row (active sessions included); only `Enter` on
    /// a `Recent*`-kind row acts on it -- an `ActiveSession` row is
    /// already open, so `Enter` on one is still inert here
    /// (`handle_project_board_row_key`'s own doc); switching to it is
    /// now RFC-039 PR-039-B's own tab strip, a different control
    /// entirely, not this one. Clamped defensively on every read, the
    /// same "not tracked by id" limitation `explorer_highlight`/
    /// `approval_history_highlight` already carry relative to the list
    /// changing between key presses.
    project_board_row_highlight: usize,
    /// Where to snap the Project Board's card list after a highlight move
    /// (a fraction of the way down; see `surface::board::scroll_fraction`).
    /// Taken by `update`, which turns it into a scroll `Task`.
    project_board_scroll_request: Option<f32>,
    /// RFC-081 work order, 743: a modal scroll key pressed since the last
    /// `update` returned, for `update` to turn into a scroll `Task` in the one
    /// place no `return` can skip (the board's pattern above).
    modal_scroll_request: Option<ModalScrollKey>,
    /// RFC-039 PR-039-B: the tab strip's own keyboard cursor -- the
    /// fourth of this shape (`explorer_highlight`, `approval_history_
    /// highlight`, `project_board_row_highlight` are the other three).
    /// Index 0 is the permanent "Projects" home tab; indices `1..=N`
    /// are the `N` open projects, in `AppState::projects()`'s own
    /// order. Meaningful only while `focus == FocusZone::TabStrip`
    /// (`handle_tab_strip_key`'s own guard); left as-is otherwise, the
    /// same "stale but re-clamped on next use" shape every sibling
    /// highlight field already has.
    tab_strip_highlight: usize,
    /// RFC-047 PR-047-A: one instance, accumulating across the whole
    /// session, replacing the fresh `AuditHealth::default()` every one
    /// of the fourteen production audit-writing call sites used to
    /// construct and immediately drop. `Healthy` until the first
    /// `open_audit_store_recording_failure` failure or the first failed
    /// `AuditCoordinator` write; stays `Degraded` for the rest of the
    /// session even if a later write succeeds -- there is no code yet
    /// that clears it (PR-047-B's own recovery-and-record path is the
    /// first thing with a real reason to reset it, since only a real
    /// recovery, not a merely-lucky write, should turn this back to
    /// healthy).
    audit_health: tekstide_core::audit::AuditHealth,
    /// RFC-045 PR-045-B: the configuration RFC-023 built and nothing
    /// constructed. Threaded in from `boot()` for the same reason
    /// `audit_health` is -- the store must load **before** CLI project
    /// paths are opened, so D6's `agent_run_limit` applies to them, and
    /// `State` does not exist yet at that point.
    configuration: ConfigurationState,
    /// RFC-050 D5: bytes under all of `transcripts/`, closed projects
    /// included, and the part no open or recent project claims. Refreshed
    /// when a project's transcripts load and after a purge — never from a
    /// view, which runs every frame.
    transcript_disk_usage: tekstide_core::transcript::TranscriptDiskUsage,
    /// RFC-050 PR-050-C (D6′): `Some` only on the one start whose
    /// `recent-projects.json` could not be read. Never persisted, so a later
    /// start with a readable file has `None` and shows nothing.
    recent_project_list_repair: Option<RecentProjectListRepair>,
    /// RFC-081 work order, 742: the writer `boot()` saved the recent-projects
    /// list with, kept so a trust grant or revoke can reach the same file.
    /// `None` when the state directory could not be resolved (nothing is
    /// persisted then, exactly as at boot) and in every test that does not
    /// attach one.
    recent_project_store: Option<tekstide_core::project::recent::RecentProjectStore>,
    /// RFC-081 work order, 742 rounds 2 and 3: **the latest change to a
    /// project's trust, and the latest to its capture setting, that did not
    /// reach the recent-projects file**, per project, so Trust Settings can say
    /// so. One line per kind, so an unsaved capture change cannot hide an
    /// unsaved revoke. Any later successful save of that project's entry
    /// removes both (the entry it writes carries both settings).
    unsaved_project_changes:
        std::collections::HashMap<tekstide_core::project::ProjectId, UnsavedProjectChanges>,
    /// RFC-081 work order, 742 round 4: **the projects trusted for this session
    /// only**, because the grant could not be recorded, each with the trust the
    /// project had *before* the grant. **The saved list says `Trusted` only after
    /// a recorded grant**, so every save of such a project's entry writes the
    /// stored state instead of `Trusted`, whatever change caused the save (a
    /// later capture toggle must not write it). Removed by a revoke and by a
    /// recorded grant.
    session_only_trust: std::collections::HashMap<
        tekstide_core::project::ProjectId,
        tekstide_core::project::WorkspaceTrust,
    >,
    /// RFC-081 D4 step 2: the sweep the window close runs, off the UI thread. A seam, so a test can
    /// run its own: the real one ends every live terminal in the process.
    quit_sweep_runner: QuitSweepRunner,
    /// RFC-082 slice A: the mimlys tasks started here, in memory only (closing the project forgets
    /// them).
    mimlys: mimlys::Shell,
    /// RFC-081 D4 step 3: set when `iced::exit()` was returned. The `Task` cannot be inspected, so a
    /// test reads this. **Nothing in production reads it.**
    exit_issued: bool,
    /// RFC-049, response 385: what the last retention cleanup removed, for the
    /// project board to say so. `None` until a cleanup removes something or
    /// fails at something.
    transcript_cleanup_notice: Option<TranscriptCleanupNotice>,
    /// The containment watch's product decision (`release-checklist.md`,
    /// 2026-11-18): set when a project close could not confirm every
    /// live terminal session it tried to empty was actually empty
    /// afterward -- the one user-facing surface for the promise
    /// `project-close-dialog-running-process-detail` makes before the
    /// click (*"Backgrounded jobs end too, including jobs run with
    /// nohup or disown."*), which the close then kept
    /// silent on regardless of whether it could verify it. **App-level,
    /// not project-scoped**: by the time this is known, the project tab
    /// is already gone, so there is no project surface
    /// (`project_board_notifications`'s own `scope`) left to attach it
    /// to, and a still-open *other* project might be what the view
    /// routes to next -- `status_bar` renders on every frame regardless
    /// of route, which is the one place this is guaranteed seen. Never
    /// cleared automatically, the same "most recent attempt" shape
    /// every other notice field here uses -- replaced wholesale by the
    /// next close, not by a timer.
    containment_notice: Option<ContainmentNotice>,
    /// RFC-048 D6: what each audited launch this session needs in order for its
    /// **ending** to be recordable — chiefly the operation id its `Started`
    /// phase was written with, since the store admits a `Terminated` phase only
    /// after a `started` one for that same id.
    ///
    /// Session-scoped, and that is the honest bound: the two terminations this
    /// product observes (a terminal exiting, and a project close) both happen in
    /// the session that launched the run. A run whose process outlives the
    /// application is a detached run, which RFC-048 D2 records nothing for
    /// anyway.
    audited_agent_runs:
        std::collections::HashMap<tekstide_core::domain::AgentRunId, AuditedAgentRunIdentity>,
    /// RFC-059 D7: the audit view's own filters and current page --
    /// lives for the whole session, not only while `AppRoute::AuditView`
    /// is current, the same "field lives as long as `State` does" shape
    /// most of its neighbours already have, so filters survive leaving
    /// and returning to the view (`reload` re-runs them fresh on every
    /// open, never stale data left showing).
    audit_view: AuditViewState,
    /// RFC-027 PR-027-A, D1/D12: this instance's own crash-detection marker, written in
    /// `boot()` and held for the whole application lifetime so a normal exit's own `Drop`
    /// removes it -- the same "field lives as long as `State` does" shape `audit_health`
    /// already has. **Never read, by design**: this field's only job is to exist for as
    /// long as `State` does, so its `Drop` fires at the same moment -- the leading `_`
    /// is the same "held only for its `Drop`" signal `test_support::RealProcessSlot`'s own
    /// callers already spell with `let _real_process_slot = ...`, here on a struct field
    /// instead of a local. `None` only when `AppStatePathProvider::default_for_host()` itself
    /// failed (no `HOME`/`XDG_STATE_HOME`), the same condition that already leaves
    /// `RecentProjectStore` unconstructed in `boot()`; crash detection degrades silently
    /// in that case rather than failing the boot a missing environment variable should
    /// not be able to crash.
    _instance_marker: Option<tekstide_core::recovery::InstanceMarker>,
    /// RFC-076 D1/D5: the whole-UI scale factor, loaded in `boot()` from
    /// `tekstide_core::interface_scale::load_interface_scale` (never from
    /// `config.toml`, D5's own requirement) and read by `interface_scale`
    /// below, the function this crate's own `iced::application` builder
    /// passes to `.scale_factor(...)` in `main.rs`. **Always exactly a
    /// member of [`tekstide_core::interface_scale::INTERFACE_SCALE_STEPS`]
    /// or [`tekstide_core::interface_scale::INTERFACE_SCALE_RESET`]** --
    /// PR-076-C2's own fix closed the one door a value outside that set
    /// could arrive through: `load_interface_scale` now rejects a
    /// malformed or hand-edited current-version file's `scale` the same
    /// way it already rejected a missing/unreadable/unparseable file or a
    /// future `state_version`, and `set_interface_scale` is the only
    /// production writer besides the loader, always passed one of the
    /// same values. Nothing an older file or a future version could hold
    /// reaches here either: a future `state_version` is its own rejected
    /// case, and this format has had no predecessor to be "older" than.
    interface_scale: f32,
    /// RFC-076, review 659's own required item: whether `set_interface_
    /// scale`'s own most recent persistence attempt failed. **Read fresh
    /// by `project_board_interface_scale_notifications` every render**
    /// (`WhileConditionHolds`, not `ForTheStartItHappened`) -- a later
    /// successful save clears it, so the notice disappears the moment
    /// the underlying problem (a full disk, a read-only state
    /// directory) resolves, rather than staying pinned for the rest of
    /// the session once shown. `false` at boot: a load failure already
    /// degrades silently to the reset value by design (one keypress
    /// restores the preference either way), and this field is
    /// specifically about *writes*, not reads.
    interface_scale_save_failed: bool,
}

/// RFC-045 PR-045-B: what `boot()` made of the user's configuration
/// file, carried for the session.
///
/// **A missing file, an unreadable one, and an invalid one all boot
/// normally with compiled defaults** — RFC-023's own rule, which this
/// slice reaches rather than changes: refusing to start would turn a
/// typo into a denial of service. What D1 adds is that the user can
/// *see* it happened (`project_board_configuration_lines`).
/// Why the file on disk was not used, **and when that happened**, because the two moments have
/// different consequences and the board must say which one it is describing. At startup nothing
/// was in force before, so the compiled defaults are what applies. After a reload the settings
/// from before the reload stay in force (`ConfigStore::reload` leaves `current` untouched), and
/// saying "defaults in force" there would be untrue. Recorded where the diagnostic is stored, so
/// the board reads the fact and does not infer it.
#[derive(Debug)]
struct ConfigurationProblem {
    diagnostic: tekstide_core::config::ConfigDiagnostic,
    when: ConfigurationProblemWhen,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ConfigurationProblemWhen {
    /// Found while the configuration was first loaded: the defaults are in force.
    AtStartup,
    /// Found by a reload (`Ctrl+Alt+C`): the settings from before the reload stay in force.
    AtReload,
}

#[derive(Debug)]
pub struct ConfigurationState {
    /// `None` only when the configuration **path** could not be
    /// resolved at all (no `$XDG_CONFIG_HOME`, no `$HOME`) — there is
    /// no file to load, reload, or name. Every other failure still
    /// yields a store holding compiled defaults, because
    /// `ConfigStore::load` does not fail.
    store: Option<tekstide_core::config::ConfigStore>,
    /// Why the file on disk was not used, when it was not. `None` means
    /// either "loaded fine" or "there is no file", which are the same
    /// thing to every reader here: the defaults are in force and
    /// nothing is wrong.
    diagnostic: Option<ConfigurationProblem>,
    /// Keys this build has never heard of. Non-fatal by RFC-023's own
    /// forward-compatibility rule — **and the reason D1's board line
    /// must name them** (response 376): since PR-045-A a typo like
    /// `defualt_profile` warns and does nothing, and this line is the
    /// only thing standing between that and a user who believes their
    /// profile is the default.
    warnings: Vec<tekstide_core::config::ConfigWarning>,
    /// RFC-054 D4: settings whose configured value was **not used**, one per
    /// setting, with the reason. The rest of the file applied; the board
    /// names each of these.
    fallbacks: Vec<tekstide_core::config::SettingFallback>,
    /// RFC-054 PR-054-A: the chords in force -- the shipped defaults with the
    /// user's accepted rebinds applied. **Computed when the file is loaded or
    /// reloaded, not per key press.** Routing, the Help modal and the
    /// subscription all read this one value.
    keybinding_policy: tekstide_core::navigation::KeybindingPolicy,
    /// RFC-054 PR-054-B: the colours, sizes and family in force -- the shipped
    /// look with the user's accepted settings laid over it. Computed when the
    /// file is loaded or reloaded, like `keybinding_policy`; `State::theme` is
    /// what the view reads, set from this.
    theme: Theme,
    /// **RFC-083 T4:** what the system has said about light or dark, for `[theme] base = "system"`.
    system_theme: system_theme::SystemThemeState,
    /// D8: the profile the launch button runs, when the file names one.
    /// **PR-045-C consumed this and removed the `#[allow(dead_code)]`
    /// PR-045-B carried** — an allow that names its closing slice is
    /// closed by that slice, or it was never a plan.
    default_profile: Option<tekstide_core::agent::AiCliProfile>,
    /// D4: which configuration-defined profile ids this **session** has
    /// confirmed. Session-scoped like `AuditHealth`, and deliberately
    /// not persisted: §3's invariant is that between the file and the
    /// process there is always one click that names the executable, and
    /// a confirmation remembered across restarts would mean a file
    /// edited while Tekstide was closed launches a new executable under
    /// an old name with no act at all.
    ///
    /// Cleared by a reload whose pending changes include `AgentProfiles`
    /// — a changed profile is a new executable with an old name, so the
    /// first-use gate re-arms rather than a second dialog stacking on
    /// the first.
    confirmed_config_profiles: std::collections::BTreeSet<String>,
    /// D4's reload half: the freshly parsed document whose
    /// security-sensitive values are still held back, kept only between
    /// `ReloadConfiguration` opening its confirmation and that
    /// confirmation being answered. `None` whenever no reload is
    /// awaiting an answer.
    ///
    /// Held here rather than inside `ConfigStore` for the reason
    /// `ConfigReloadOutcome::candidate`'s own doc gives: a retained
    /// candidate goes stale on the next reload with nothing to say so.
    /// Replaced wholesale by each new reload, so the answer always
    /// applies to the parse the user was shown.
    pending_reload: Option<PendingConfigurationReload>,
}

/// RFC-045 PR-045-C, D4's reload trigger: what one `ReloadConfiguration`
/// found that needs a deliberate act before it can take effect.
///
/// Only *increases* land here. RFC-023's asymmetry is that tightening
/// applies directly — `reload_configuration` applies each reducing field
/// and records `_reduce` before this value is ever built, so anything in
/// `fields` is a change that weakens the current posture and is waiting
/// on the user.
#[derive(Debug)]
pub(crate) struct PendingConfigurationReload {
    /// The parse the pending values come from. Answering an older
    /// reload's confirmation against a newer parse is exactly the
    /// staleness `ConfigReloadOutcome::candidate` exists to prevent.
    candidate: tekstide_core::config::ConfigurationDocument,
    fields: Vec<tekstide_core::config::SecuritySensitiveField>,
}

impl ConfigurationState {
    /// No file, no store, nothing to say -- the state every test that
    /// does not care about configuration gets. `#[allow(dead_code)]`
    /// for the same reason `default_profile` above carries one:
    /// production always has a real `ConfigurationState` from
    /// `load_configuration_at_boot`, so this constructor exists for the
    /// tests written before this slice, which must keep asserting what
    /// they always did.
    #[allow(dead_code)]
    pub fn unconfigured() -> Self {
        Self {
            store: None,
            diagnostic: None,
            warnings: Vec::new(),
            fallbacks: Vec::new(),
            keybinding_policy: tekstide_core::navigation::KeybindingPolicy::linux_mvp(),
            theme: Theme::default(),
            system_theme: system_theme::SystemThemeState::default(),
            default_profile: None,
            confirmed_config_profiles: std::collections::BTreeSet::new(),
            pending_reload: None,
        }
    }

    /// D6. `None` means unlimited, which is both the compiled default
    /// and what `ProjectResourceLimits` already means by `None`.
    fn agent_run_limit(&self) -> Option<u32> {
        self.store.as_ref()?.current().resources.agent_run_limit
    }

    /// **RFC-083 T4, slice E.** Whether `[theme] base` says `"system"` (the choice, not the theme it
    /// resolved to). No store, no choice: a theme by name (dark).
    fn follows_the_system(&self) -> bool {
        self.store.as_ref().is_some_and(|store| {
            store.current().theme.choice == tekstide_core::config::ThemeChoice::System
        })
    }

    /// **RFC-054 PR-054-C.** How many lines of history a terminal pane keeps: the
    /// user's `[terminal] scrollback_lines` (already capped), or the shipped
    /// default. Total like every reader here -- no store, no setting, the default.
    fn scrollback_lines(&self) -> usize {
        self.store
            .as_ref()
            .map_or(tekstide_core::config::DEFAULT_SCROLLBACK_LINES, |store| {
                store.current().terminal.scrollback_lines()
            })
    }

    /// **RFC-055 D7.** `explorer.show_ignored`; `false` with no store or no key.
    fn explorer_show_ignored(&self) -> bool {
        self.store
            .as_ref()
            .is_some_and(|store| store.current().explorer.show_ignored)
    }

    /// **RFC-027 D15.** `recovery.persist_unsaved_buffers`; `true` with no store or no
    /// key -- the opposite fallback direction from `explorer_show_ignored` above, since
    /// this setting's own compiled default is *on*, not off.
    fn recovery_persist_unsaved_buffers(&self) -> bool {
        self.store
            .as_ref()
            .is_none_or(|store| store.current().recovery.persist_unsaved_buffers)
    }

    /// D9. Falls back to the compiled constant when there is no store,
    /// so a caller never has to handle "unset" -- the same totality
    /// `ConfigurationDocument`'s own defaults provide.
    fn transcript_retention_days(&self) -> u32 {
        self.store.as_ref().map_or(
            tekstide_core::transcript::DEFAULT_TRANSCRIPT_MAX_AGE_DAYS,
            |store| store.current().agent.transcript_retention_days,
        )
    }

    /// The file `ConfigStore` was loaded from, when there is one.
    pub fn config_file(&self) -> Option<&std::path::Path> {
        self.store.as_ref().map(|store| store.config_file())
    }

    pub fn default_profile(&self) -> Option<&tekstide_core::agent::AiCliProfile> {
        self.default_profile.as_ref()
    }
}

impl State {
    /// `audit_health` is threaded in rather than started fresh here:
    /// `boot()` (`main.rs`) may already have recorded a failure opening
    /// the store for the CLI-argument project-added producer, before
    /// `State` exists to hold anything -- passing that value in, rather
    /// than discarding it and starting over, is what makes `State`'s
    /// own copy the true accumulation for the whole session rather than
    /// missing whatever happened before it existed.
    /// `cli_project_open_blocked` is threaded in the same way
    /// `instance_marker` is: `boot()`'s own CLI-argument open can be
    /// refused (RFC-058 D8) before `State` exists to hold the notice a
    /// GUI-driven refusal already sets. Review 519: a CLI-launched
    /// instance refused this way used to log to `stderr` alone, which a
    /// desktop launcher or a terminal the user stops watching would
    /// never show -- the window opened with an empty board and no
    /// explanation, exactly the silent-refusal class this RFC exists to
    /// end. `None` when no CLI argument was refused, same as every other
    /// boot that opens cleanly.
    pub fn new(
        mut app_shell: ApplicationShell,
        catalog: Catalog,
        mut audit_health: tekstide_core::audit::AuditHealth,
        configuration: ConfigurationState,
        instance_marker: Option<tekstide_core::recovery::InstanceMarker>,
        cli_project_open_blocked: Option<ProjectOpenBlockedNotice>,
        interface_scale: f32,
    ) -> Self {
        // RFC-032 PR-032-C, response 245: the audit store, not the
        // user-writable recent-projects cache, is authoritative for
        // whether a boot-time (CLI-argument) project is really trusted.
        // Must run before anything reads `trust_state()` for a security
        // decision -- this is the one place every boot-time project is
        // in place before the event loop starts.
        //
        // **Corrected in PR-038-E (response 302's own finding)**: the
        // original comment here said "currently nothing does yet"
        // about RFC-032's dialog and restricted-mode gates, true when
        // written and false since those shipped. Worse, this call is
        // no longer the *only* place trust gets verified: RFC-038
        // PR-038-D added three more (`reopen_recent_project`,
        // `attempt_open_project_from_path_field`,
        // `choose_current_browsed_directory`) once it became possible
        // to restore a project's trust from the recent-projects cache
        // *after* boot, mid-session -- each calls `verify_restored_trust`
        // itself, right after its own `add_project_from_path` succeeds.
        // This call covers only the CLI-argument projects already live
        // when `State::new` runs.
        verify_restored_trust(&mut app_shell, &mut audit_health);
        let seeded_change_review_demo = seed_change_review_demo_data(&mut app_shell);
        // RFC-045 PR-045-B, D6: every project that already exists at
        // boot -- the CLI arguments `boot()` opened just above, and any
        // restored session -- gets the configured limit here, in the one
        // place all of them are in hand before the event loop starts.
        // The three mid-session open routes apply it themselves, the
        // same division `verify_restored_trust` above already has.
        apply_configured_project_settings(&mut app_shell, &configuration);

        let measurement = Measurement::from_env();
        let typing_doc = if matches!(
            measurement.as_ref().map(Measurement::criterion),
            Some(measurement::Criterion::Typing)
        ) {
            TYPING_MEASUREMENT_DOCUMENT.to_string()
        } else {
            String::new()
        };

        let transcript_disk_usage = transcript_disk_usage_for(&app_shell);

        let modal = modal_for_state(
            measurement.is_some(),
            std::env::var("TEKSTIDE_LAYER_DEMO").is_ok(),
        );
        // RFC-017 PR-017-F: the store itself (not just the event) is
        // opened only inside `launch_terminal_demo_panes`, behind the
        // same `TEKSTIDE_TERMINAL_DEMO` gate -- response 152 Required 1:
        // opening unconditionally here created
        // `$XDG_STATE_HOME/tekstide/audit/audit.sqlite3` (empty, but
        // with the full schema) on every ordinary launch, which made
        // the README's "ordinary use still does not create this file"
        // false.
        // RFC-017 PR-017-G: `TerminalFlood` gets its own, separate
        // launch path -- not `launch_terminal_demo_panes` -- because
        // that function also opens the real, durable audit store
        // (PR-017-F), and this measurement path must not exercise that
        // unrelated I/O while timing, the same non-contamination
        // principle every other criterion already follows.
        //
        // `TEKSTIDE_TERMINAL_FLOOD_DEMO` (response 155 item 5) launches
        // the exact same pane-plus-flood scenario **without** enabling
        // measurement -- the control the non-contamination proof needs:
        // identical workload, instrumentation the only difference,
        // rather than comparing against a genuinely idle baseline that
        // cannot separate the two. Same disclosed, checked-but-usually-
        // absent shape every other demo/measurement env var here uses.
        //
        // RFC-047 PR-047-A: `audit_health` is no longer a fresh,
        // dropped-here instance -- it is the parameter threaded in from
        // `boot()`, continued through this demo/measurement path, and
        // stored on `Self` below, so a failure here is not lost either.
        let terminal_panes = if measurement.as_ref().map(Measurement::criterion)
            == Some(measurement::Criterion::TerminalFlood)
            || std::env::var("TEKSTIDE_TERMINAL_FLOOD_DEMO").is_ok()
        {
            launch_measurement_terminal_pane(&mut app_shell)
        } else {
            launch_terminal_demo_panes(&mut app_shell, &mut audit_health)
        };

        let mut state = Self {
            app_shell,
            catalog,
            theme: configuration.theme,
            focus: FocusZone::MainArea,
            modal,
            window_id: None,
            first_frame_reported: false,
            measurement,
            typing_doc,
            terminal_panes,
            notices: notices::Notices::default(),
            save_all_notice: None,
            recovery_persist_refusals: Vec::new(),
            explorer_highlight: 0,
            explorer_top: 0,
            explorer_viewport: None,
            editor_viewport: None,
            approval_history_highlight: 0,
            approval_coordinator: tekstide_core::approval::ApprovalCoordinator::new(),
            approval_channels: Vec::new(),
            project_watches: std::collections::BTreeMap::new(),
            watch_generation: 0,
            approval_proposal_ids: std::collections::HashMap::new(),
            panes_region: None,
            agent_run_change_baselines: std::collections::HashMap::new(),
            agent_run_change_detection_status: std::collections::HashMap::new(),
            detected_changes_by_change_set: seeded_change_review_demo.into_iter().collect(),
            change_review_highlight: 0,
            change_review_selection: None,
            path_field: String::new(),
            path_field_notice: None,
            project_open_blocked_notice: cli_project_open_blocked,
            path_field_requested: false,
            run_report_field: None,
            run_report_notice: None,
            project_board_row_highlight: 0,
            project_board_scroll_request: None,
            modal_scroll_request: None,
            tab_strip_highlight: 0,
            audit_health,
            configuration,
            transcript_disk_usage,
            recent_project_list_repair: None,
            recent_project_store: None,
            unsaved_project_changes: std::collections::HashMap::new(),
            session_only_trust: std::collections::HashMap::new(),
            quit_sweep_runner: default_quit_sweep_runner(),
            mimlys: mimlys::Shell::default(),
            exit_issued: false,
            transcript_cleanup_notice: None,
            containment_notice: None,
            audited_agent_runs: std::collections::HashMap::new(),
            audit_view: AuditViewState::default(),
            _instance_marker: instance_marker,
            interface_scale,
            interface_scale_save_failed: false,
        };
        // RFC-054 PR-054-B: the configured family, before the first frame.
        crate::theme::set_ui_font(state.theme.font());
        // ...and PR-054-C's scrollback, on the panes the constructor launched.
        let scrollback = state.configuration.scrollback_lines();
        for pane in &mut state.terminal_panes {
            pane.set_scrollback_lines(scrollback);
        }
        // RFC-049 D2, **inside the constructor rather than at a call site**
        // (response 397, U2). Every project open must run the cleanup, and the
        // command-line open reaches this type with its project already open --
        // the gap the live walkthrough found. A `boot()` that had to remember to
        // call it is a line someone can delete and no test would notice, which
        // is exactly what happened; here there is no such line.
        run_transcript_retention_for_open_projects(&mut state);
        // RFC-026 D10, the same gap as the retention trigger above (review 459 and the live
        // walkthrough): a command-line project is open before `State` exists and never reaches
        // the add-project arms, so its watch is placed here rather than at a call site.
        reconcile_project_watches_for_open_projects(&mut state);
        // RFC-027 PR-027-C, Amendment 1: the same gap, same reason -- a command-line
        // project is open before `State` exists and never reaches the three mid-session
        // add-project arms that each call `offer_recovery_for_opened_project` themselves.
        offer_recovery_for_open_projects(&mut state);
        state
    }

    /// RFC-050 PR-050-C: `boot()` hands in what loading the recent list
    /// found, so the board can say, on that start only, that it was reset.
    ///
    /// **This is where the byte figure is frozen** (response 394, F1). `new()`
    /// has just scanned `transcripts/`, and nothing has been written or purged
    /// since, so `transcript_disk_usage.total_bytes` here is exactly "what was on
    /// disk before this start". The notice renders that number for the rest of
    /// the session, never the live one.
    /// RFC-081 work order, 742: hands the state the store `boot()` already
    /// loaded and saved through, so `persist_recent_project_after_trust_change`
    /// writes with the same flags (whether saving is allowed, whether this
    /// session's list came from a real load) the startup write used.
    pub(crate) fn with_recent_project_store(
        mut self,
        store: Option<tekstide_core::project::recent::RecentProjectStore>,
    ) -> Self {
        self.recent_project_store = store;
        self
    }

    pub(crate) fn with_recent_project_list_repair(
        mut self,
        reset: Option<RecentProjectListRepair>,
    ) -> Self {
        self.recent_project_list_repair = reset.map(|reset| RecentProjectListRepair {
            transcript_bytes_at_boot: self.transcript_disk_usage.total_bytes,
            ..reset
        });
        self
    }

    pub fn window_title(&self) -> String {
        self.catalog.get("app-title")
    }

    /// RFC-076 D1: `main.rs`'s own `iced::application(...).scale_factor(
    /// shell::State::interface_scale)` reads this every frame iced asks
    /// for a scale factor -- the same `Fn(&State) -> f32` shape
    /// `window_title` above already fills for `.title(...)`. The window
    /// itself is never resized by a scale change (this project's own GUI
    /// rule, size fixed at launch): `iced` scales the logical layout
    /// space inside the fixed physical window instead, which is the
    /// whole mechanism D1 asks for.
    pub fn interface_scale(&self) -> f32 {
        self.interface_scale
    }

    /// RFC-083 T0 slice B: `main.rs`'s `.theme(shell::State::iced_theme)`. The theme is built from the
    /// roles in force, so a reload that changes them changes it too.
    ///
    /// **RFC-083 T4, slice E (review 769): its mode.** Under a theme by name **on Linux** the mode is the
    /// roles' own (`Light` or `Dark`), so `iced` pins the window to it, as it always has. **Under
    /// `base = "system"` it is `Mode::None`**: the window is left unpinned, so the system's change of
    /// setting reaches the program on macOS too. **Round 2: on macOS it is `Mode::None` under every theme**
    /// (see `pins_the_window`). The colors drawn are the resolved theme's either way.
    pub fn iced_theme(&self) -> crate::theme::AppTheme {
        let mode = if self.pins_the_window() {
            self.theme.named_mode()
        } else {
            iced::theme::Mode::None
        };
        self.theme.iced_theme(mode)
    }

    /// **RFC-083 T4, slice E, round 2 (review 769): whether the window is pinned to the theme's mode.**
    /// Only on Linux, and only under a theme by name. **Never on macOS.** There `winit` ignores the
    /// system's change while the window is pinned and, once it is unpinned, sends no event when the system
    /// is by then in the pinned mode, so `iced`'s cached answer stays stale: the picker's *now* line would
    /// be false, and choosing `"system"` would show the wrong theme with no line (measured in the job
    /// `macos-theme-probe`, `rfcs/handoffs/083-t4-spike.md`). A window never pinned on macOS always hears
    /// the system. The cost: under a theme by name there, the title bar follows the system, not the theme.
    /// Linux needs none of it: `mundy` reports every change whatever the window's mode.
    fn pins_the_window(&self) -> bool {
        self.configuration.system_theme.platform == tekstide_core::config::SystemPlatform::Linux
            && !self.configuration.follows_the_system()
    }

    /// Whether `content_area` should substitute the synthetic
    /// typing-measurement view for the real content (RFC-015 PR-015-F).
    /// `false` for `ModeSwitch`: C4 measures the *real* content's view
    /// cost, so nothing is substituted for it.
    pub fn is_measuring_typing(&self) -> bool {
        matches!(
            self.measurement.as_ref().map(Measurement::criterion),
            Some(measurement::Criterion::Typing)
        )
    }

    /// Whether `main.rs`'s view wrapper should time this render as a
    /// view-build-cost sample (RFC-015 PR-015-F/PR-015-E). `Startup`
    /// times its one frame via `frames()` instead and needs no view-cost
    /// log; with no measurement active (the default), this is always
    /// `false`. Broader than [`Self::is_measuring_typing`]: `ModeSwitch`
    /// also needs view-cost timing, but over the real content, not a
    /// substituted one.
    pub fn is_measuring_view_cost(&self) -> bool {
        matches!(
            self.measurement.as_ref().map(Measurement::criterion),
            Some(measurement::Criterion::Typing) | Some(measurement::Criterion::ModeSwitch)
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Input(RoutedInput),
    ModalFocusNext,
    ModalFocusPrevious,
    /// RFC-081 work order, 743: `PageUp`/`PageDown`/`Home`/`End` while a modal
    /// is open. Scrolls the body of a modal that has no highlighted list; a
    /// no-op in the two that have one (see [`modal_scrolls_by_keys`]).
    ModalScroll(ModalScrollKey),
    ModalActivate,
    ModalDismiss,
    /// RFC-081 D1: the window's close button (or the window manager's close) was used. Without
    /// `exit_on_close_request(false)` this would end the app; with it, this decides.
    WindowCloseRequested(iced::window::Id),
    /// RFC-081 D7 (review 746): `Cmd+Q` on macOS. The Quit item's action of Tekstide's own
    /// (`quit_menu`) handed the shell a quit request through `quit_request`. It is **the same
    /// question** the window's close button asks, answered by the same code.
    QuitRequested,
    /// RFC-081 D2, D5: a click on **Quit** (or **Quit anyway**): sets focus to it, then runs the
    /// decision `Enter` runs.
    QuitDialogQuitPressed,
    /// RFC-081 D4 step 2: the one sweep finished. `None`: it could not be run or did not answer,
    /// which counts as not confirmed.
    QuitSweepFinished(Option<tekstide_core::runtime::terminal::ExitSweepDetail>),
    /// RFC-040 PR-040-B: the real, clickable "Accept" button on the
    /// paste confirmation dialog -- `iced`'s own click dispatch, the
    /// same mouse-is-outside-the-keyboard-router reasoning
    /// `OpenFolderBrowserButtonPressed` already established. Its own
    /// arm in `update` sets `focus` to `Accept` and calls
    /// [`activate_current_modal`], the exact function `Enter` already
    /// calls -- not a second, parallel decision path. "Reject" has no
    /// message of its own: it is button-for-button identical to
    /// `ModalDismiss` (Escape), so its own button dispatches that
    /// message directly.
    PasteConfirmAcceptPressed,
    /// RFC-040 PR-040-B: the external-change dialog's real "Reload"
    /// button -- same shape as [`Message::PasteConfirmAcceptPressed`].
    /// "Dismiss" dispatches `ModalDismiss` directly, for the same
    /// reason "Reject" above does.
    ExternalChangeReloadPressed,
    /// RFC-040 PR-040-B: the approval dialog's real "Approve once"
    /// button. Unlike every other modal here, *neither* of this
    /// dialog's buttons is `ModalDismiss`-equivalent (RFC-022 PR-022-E:
    /// both focus positions are real decisions), so both get their own
    /// message.
    ApprovalApproveOncePressed,
    /// RFC-040 PR-040-B: the approval dialog's real "Reject" button --
    /// see [`Message::ApprovalApproveOncePressed`]'s doc for why this
    /// one, alone among the "second button" cases in this enum, is not
    /// just `ModalDismiss`.
    ApprovalRejectPressed,
    /// RFC-040 PR-040-B: the trust-grant dialog's real "Grant" button --
    /// same shape as [`Message::PasteConfirmAcceptPressed`]. "Cancel"
    /// dispatches `ModalDismiss` directly.
    TrustGrantGrantPressed,
    /// RFC-045 PR-045-C, D4 first use: the configured-profile
    /// confirmation's real "Launch" button -- same shape as
    /// [`Message::TrustGrantGrantPressed`]. "Cancel" dispatches
    /// `ModalDismiss` directly, so a stray keystroke can only decline.
    ConfiguredProfileLaunchPressed,
    /// RFC-045 PR-045-C, D4 reload: applies the held-back increases this
    /// reload found. Same shape and same default-to-decline property.
    ConfigurationReloadApplyPressed,
    /// RFC-040 PR-040-B: the transcript-purge dialog's real "Purge"
    /// button -- same shape as [`Message::PasteConfirmAcceptPressed`].
    /// "Cancel" dispatches `ModalDismiss` directly.
    TranscriptPurgePressed,
    /// RFC-059 PR-059-C: the audit-purge dialog's real "Purge" button --
    /// same shape as [`Message::TranscriptPurgePressed`]. "Cancel"
    /// dispatches `ModalDismiss` directly.
    AuditPurgePressed,
    /// RFC-040 PR-040-B: the project-close dialog's real "Close" button
    /// -- same shape as [`Message::PasteConfirmAcceptPressed`]. "Cancel"
    /// dispatches `ModalDismiss` directly -- the literal same message
    /// `Escape` already sends, which is what proves this dialog's own
    /// `Cancelled` audit record is identical by click or by key: both
    /// paths are the same `Message` value, not just the same outcome.
    ProjectCloseClosePressed,
    /// RFC-040 PR-040-B: a real, clickable folder-browser row --
    /// `usize` is the row's index into `visible_browse_rows`, the same
    /// index `highlight` already tracks. Its own arm sets `highlight`
    /// to this index and calls [`activate_current_modal`], the exact
    /// function `Enter` already calls for this modal -- a click
    /// navigates into the row exactly the way pressing `Enter` with it
    /// highlighted already does, through the same
    /// [`navigate_folder_browser`] call. The "commit this directory"
    /// button (`Space`'s own action) reuses
    /// `Message::FolderBrowserChooseCurrentDirectory` directly rather
    /// than adding a second message for it.
    FolderBrowserRowPressed(usize),
    /// **RFC-083 T3 (review 763):** a theme row clicked in the picker. It *shows* that theme (as `Up`
    /// and `Down` do) and keeps nothing: `Keep` or `Enter` keeps.
    ThemePickerRowPressed(usize),
    /// The picker's `Keep` button: the same as `Enter` on the row shown.
    ThemePickerKeepPressed,
    /// RFC-082 slice A: *Start a task…* on the mimlys surface.
    MimlysStartButtonPressed,
    /// The top-level button that opens the mimlys surface (the visible control for `open_mimlys`).
    OpenMimlysButtonPressed,
    /// A task's row: opens its card.
    MimlysRowPressed(usize),
    /// The first-use confirmation's *Run it*.
    MimlysConfirmRunPressed,
    /// The *Start* dialog's *Start*.
    MimlysStartSubmitPressed,
    /// A copy button of the open card, by command index.
    MimlysCopyPressed(usize),
    /// **Part 2:** a decision button of the open card, with the id of the request it was drawn for.
    MimlysDecisionPressed(
        tekstide_core::mimlys::decision::Decision,
        tekstide_core::mimlys::MimlysId,
    ),
    /// A typed character (or a line break) into the *Start* field.
    MimlysText(String),
    MimlysBackspace,
    MimlysPaste,
    MimlysPasteResolved(Option<String>),
    /// The two-second follow tick.
    MimlysTick,
    /// What a thread found: the first-time sequence, a start, one task's poll.
    MimlysPreflightFinished(Option<mimlys::Preflighted>),
    MimlysStartFinished(Option<mimlys::StartDone>),
    MimlysPollFinished(Option<mimlys::PollDone>),
    /// Part 2: a decision's two halves: the daemon read, then what mimlys said.
    MimlysDecisionDaemonChecked(Option<mimlys::DaemonChecked>),
    MimlysDecisionFinished(Option<mimlys::DecisionDone>),
    /// **RFC-083 T4:** the reply to the startup question `iced::system::theme()`: the system's answer.
    SystemThemeReply(iced::theme::Mode),
    /// **RFC-083 T4:** `iced::system::theme_changes()`: the system's setting changed (ignored until the
    /// reply has come).
    SystemThemeChanged(iced::theme::Mode),
    /// RFC-027 PR-027-C: a real, clickable row on the recovery offer -- same shape as
    /// [`Message::FolderBrowserRowPressed`]: sets `highlight` to this index and calls
    /// [`activate_current_modal`], the function `Enter` already calls for this modal, so
    /// a mouse decision and a keyboard decision run through the identical recovery call.
    RecoveryOfferRowPressed(usize),
    /// RFC-040 PR-040-C: the workspace's own real, clickable mode
    /// toggle -- `main_area_view`'s new small header, visible in both
    /// Content and Terminal Immersion. `Ctrl+Alt+M` is the same action's
    /// keyboard accelerator, not the only route to it -- both converge
    /// on [`toggle_active_project_mode`].
    ToggleProjectModeButtonPressed,
    /// RFC-040 PR-040-C: Terminal Immersion's own real "+ New Terminal"
    /// button (`terminal_workspace_view`'s session bar). `Ctrl+Alt+T` is
    /// the accelerator; both converge on
    /// [`launch_terminal_in_active_project`].
    LaunchTerminalButtonPressed,
    /// **Review 771:** a session bar entry's own click -- makes that session `Primary`, the
    /// pointer's route to `next_terminal`/`previous_terminal`'s effect. Any session, an exited
    /// one included: its last output is still the thing to read.
    TerminalSessionPressed(TerminalId),
    /// RFC-040 PR-040-C: the editor's own real "Save" button
    /// (`content_mode_editor_view`'s chrome, shown whenever a document
    /// is open). `Ctrl+S` is the accelerator; both converge on
    /// `attempt_save_active_document` (via
    /// [`save_active_document_button_pressed`]'s own guard).
    SaveActiveDocumentButtonPressed,
    /// RFC-026, release 0.29.0: the editor's own real "Reload" button
    /// (`content_mode_editor_view`'s chrome, shown only when the active
    /// document's status is `ExternalChanged` or `Conflict`). A user-driven
    /// path to the same dialog `attempt_save_active_document`'s own
    /// `BlockedExternalChange` arm opens, reached directly rather than only
    /// discovered by trying to save. No keyboard accelerator: unlike Save,
    /// this button is not always present, so a global chord would be bound
    /// to an action that does nothing most of the time.
    ReloadActiveDocumentButtonPressed,
    /// RFC-065 PR-065-D, D6: the editor's own real "Save All" button
    /// (`content_mode_editor_view`'s chrome, shown whenever a document is
    /// open, the same always-available rule `SaveActiveDocumentButtonPressed`
    /// uses). `Ctrl+Shift+S` is the accelerator -- the near-universal "save
    /// all" convention, the same class of pre-existing muscle memory `Ctrl+S`/
    /// `Ctrl+Z`/`Ctrl+Shift+Z`/`Ctrl+Shift+V` already are, not a
    /// `Ctrl+Alt+<letter>` this crate mints. Both converge on
    /// [`tekstide_core::shell::ApplicationShell::save_all_active_project_text_documents`].
    SaveAllDocumentsButtonPressed,
    /// RFC-040 PR-040-C: `TrustSettings`'s own real "Launch AI CLI Run"
    /// button -- D2's "agent run where a trusted project's actions
    /// live." `Ctrl+Alt+A` is the accelerator; both converge on
    /// [`launch_agent_run_in_active_project`].
    LaunchAgentRunButtonPressed,
    /// RFC-040 PR-040-C: `TrustSettings`'s own real "AgentRun Report"
    /// button. `Ctrl+Alt+R` is the accelerator; both converge on
    /// [`open_current_agent_run_detail`].
    OpenCurrentAgentRunDetailButtonPressed,
    /// RFC-040 PR-040-C: `TrustSettings`'s own real "Approval History"
    /// button. `Ctrl+Alt+H` is the accelerator; both converge on
    /// [`open_approval_history`].
    OpenApprovalHistoryButtonPressed,
    /// RFC-040 PR-040-C: the top bar's own real "Trust Settings" button
    /// -- global, visible whenever a project is active, the entry point
    /// to the surface every other `TrustSettings`-hosted button above
    /// lives on. `Ctrl+Alt+U` is the accelerator; both converge on
    /// [`open_trust_settings`].
    OpenTrustSettingsButtonPressed,
    /// RFC-040 PR-040-C: the top bar's own real "?" button -- global,
    /// visible always. `Ctrl+Alt+K` is the accelerator; both converge on
    /// [`open_help`].
    OpenHelpButtonPressed,
    /// RFC-020, the change review surface: `TrustSettings`'s own real
    /// "Change Review" button, alongside the other three PR-040-C hosted
    /// there. `Ctrl+Alt+D` is the accelerator; both converge on
    /// [`open_diff_review`].
    OpenDiffReviewButtonPressed,
    /// RFC-059 D7: the top bar's own real "Audit" button, global and
    /// always shown -- `OpenHelpButtonPressed`'s own shape, not
    /// `OpenDiffReviewButtonPressed`'s (that one needs an active
    /// project; this route does not). `Ctrl+Alt+V` is the accelerator;
    /// both converge on [`open_audit_view`].
    OpenAuditViewButtonPressed,
    /// RFC-076 PR-076-C, D4's own amendment: the top bar's own real
    /// "Text size" button -- visible without a chord, the control a
    /// reader who cannot read the text (and so cannot discover
    /// `Ctrl+Alt+<digit>`) can actually find. Advances
    /// `state.interface_scale()` to the next of
    /// [`tekstide_core::interface_scale::INTERFACE_SCALE_STEPS`],
    /// **clamped at the largest step** (response 660's own required
    /// correction -- unlike `AuditViewCycleFamilyPressed` below, text
    /// size has a direction, so wrapping back to the smallest would make
    /// the one control that exists to make text larger occasionally make
    /// it smaller instead, right when a reader pressed it because they
    /// could not read the screen). "Reset" is the way back to default.
    /// Deliberately not six messages, one per
    /// `NavigationAction::SetInterfaceScaleToStep*` -- a single relative
    /// control, not a static per-step one, which is also why those five
    /// actions stay `ControlCoverage::KeyboardOnly`: `control_coverage`'s
    /// own doc comment names this.
    CycleInterfaceScaleButtonPressed,
    /// RFC-076 PR-076-C: the same control's own "Reset" affordance,
    /// beside it -- unlike the cycle above, this targets one specific,
    /// named value, the same value `NavigationAction::ResetInterfaceScale`
    /// does, so that action's own `control_coverage` entry becomes
    /// `VisibleControl` through this button.
    ResetInterfaceScaleButtonPressed,
    /// RFC-059 D4: cycles the audit view's own family filter, wrapping
    /// through `None` ("All") and every `AuditEventFamily`.
    AuditViewCycleFamilyPressed,
    /// The outcome filter's own cycle, the same shape as
    /// `AuditViewCycleFamilyPressed`.
    AuditViewCycleOutcomePressed,
    /// The project filter's own cycle, through the currently open
    /// projects plus `None` ("All projects") -- never a project the
    /// board does not currently show (§5: no path to reconstruct or
    /// guess for one that is gone).
    AuditViewCycleProjectPressed,
    /// Resets every filter to `None` in one press, rather than cycling
    /// three buttons back to their own starts individually.
    AuditViewClearFiltersPressed,
    /// Appends the next page via `before_sequence` -- D3's own keyset
    /// paging, never an offset.
    AuditViewLoadMorePressed,
    /// A shown record's own operation id, clicked to see that
    /// operation's full chain -- clears the other three filters at the
    /// same time ([`audit_view::show_operation`]'s own doc explains
    /// why).
    AuditViewShowOperationPressed(tekstide_core::domain::AuditOperationId),
    /// RFC-041 PR-041-B: a shown file's own row button on the Change
    /// Review surface -- converges with `handle_change_review_key`'s own
    /// `Enter` case on [`select_change_review_file`], the same "one
    /// setup, two routes" shape `OpenDiffReviewButtonPressed` above
    /// already uses. Carries the path directly rather than an index: a
    /// row is a specific file, not a position a keyboard cursor happens
    /// to occupy.
    ChangeReviewFileRowPressed(std::path::PathBuf),
    /// RFC-034: a decision button on the Change Review surface. Carries
    /// [`ChangeReviewDecision`], not `tekstide_core::domain::ReviewState`
    /// directly -- D1 offers exactly two opinions
    /// (`Accepted`/`Rejected`), never `PartiallyAccepted` (has no way to
    /// be true without per-file review) or `Superseded` (a fact about a
    /// later change set, not a user's opinion, and a button press is not
    /// its source of truth). The wider `ReviewState` staying reachable
    /// from this message would make those two representable here even
    /// though nothing may ever construct them from a click -- the same
    /// "narrower than the domain type" idiom `ContentLifecycle` already
    /// uses ahead of `ChangeLifecycle`.
    ChangeReviewDecisionButtonPressed(ChangeReviewDecision),
    /// RFC-056 PR-056-D: the AgentRun Report's classification buttons (`None`
    /// clears). Not a `NavigationAction`, for the same reason the Change
    /// Review decision buttons are not: no global chord names it.
    RunReportClassifyPressed(Option<tekstide_core::domain::RunClassification>),
    /// Opens the custom-classification, notes or export field.
    RunReportOpenFieldPressed(RunReportFieldKind),
    RunReportFieldSubmitPressed,
    RunReportFieldCancelPressed,
    /// The clipboard's answer to `Ctrl+V` in a report field.
    RunReportFieldPasteResolved(Option<String>),
    /// RFC-015 PR-015-F: a synthetic measurement keystroke arrived; the
    /// `Instant` is when the measurement subscription first saw it, not
    /// when `update` gets around to handling it -- the gap between the
    /// two is exactly the input-to-state-change sample.
    MeasuredKey(std::time::Instant),
    /// RFC-015 PR-015-F: periodic check for whether the measurement run
    /// has reached its sample target and should self-exit.
    MeasurementTick,
    /// RFC-015 PR-015-F: a frame was painted during `Startup` measurement.
    MeasurementFrame(std::time::Instant),
    /// RFC-015 PR-015-E: a synthetic C4 measurement keystroke arrived;
    /// same timing convention as `MeasuredKey`, but its handler dispatches
    /// the real `AppCommand::ToggleActiveProjectMode` instead of
    /// appending to a synthetic document.
    MeasuredModeSwitch(std::time::Instant),
    /// RFC-017 PR-017-G: a synthetic C3 measurement keystroke arrived;
    /// same timing convention as `MeasuredKey`, but its handler writes a
    /// real byte directly into the one real, live `TerminalPane` this
    /// criterion launches, under a concurrent bounded background output
    /// flood -- see `measurement`'s module doc for why this one skips
    /// the view-build half of the decomposition.
    MeasuredTerminalInput(std::time::Instant),
    /// RFC-017 Amendment 1, PR-A1-C: replaces `TerminalPollTick` (a
    /// fixed 50ms timer polling every pane) with an event carrying only
    /// which one pane has something to report -- see
    /// [`terminal_wake_subscription`]. **Carries a `TerminalId` and
    /// nothing else, deliberately**: `Message` derives `Debug` and
    /// `Clone`, so a payload of raw PTY bytes here would be formattable
    /// and duplicable outside the one reviewed ingress -- the exact
    /// shape P2 exists to deny, the reasoning response 205 settled this
    /// slice's design on. Fires on real data arriving, and once more on
    /// EOF/termination even if the pane produced nothing (a silently
    /// exited shell must still be noticed) -- see `WakeNotifier`'s own
    /// module doc in `tekstide-core`. Handled per-pane
    /// (`handle_terminal_woke`), not by iterating every tracked pane the
    /// way the old tick's handler did; a pane not named by this message
    /// is not touched.
    TerminalWoke(tekstide_core::domain::TerminalId),
    /// RFC-058 D9/D10: a real knock arrived on a project's own attention
    /// listener (`attention_listener_subscription`, driven by
    /// `AppState::try_clone_attention_listener`) -- this process holds
    /// that project's lock, and another instance just connected to ask
    /// for attention. Carries no `project_id`: there is one window, not
    /// one per project, so which project was knocked at changes nothing
    /// about what happens next -- `iced::window::request_user_attention`,
    /// best-effort, never a claim that it was raised, switched to, or
    /// focused (D9's own wording constraint).
    ProjectAttentionRequested,
    /// RFC-058 D9: this process's own single window exists and has this
    /// id -- learned once, from `iced::window::open_events()`, since
    /// `request_user_attention` needs an id this crate otherwise has no
    /// way to obtain from inside a message handler.
    WindowOpened(iced::window::Id),
    /// Review 650 round 3, PR-028-F scope item 2: the first real `iced::window::frames()`
    /// tick this process has seen -- "a frame was painted," the same signal
    /// `measurement`'s own `Criterion::Startup` uses (see that module's doc for why
    /// `frames()`, not `open_events()`, is the only application-level "painted" signal).
    /// Reported once, to stderr, so a CI step capturing this process's own window can wait
    /// for it instead of guessing a sleep is long enough or comparing screenshots that can
    /// differ for a reason that has nothing to do with this window (a Dock animation, a
    /// clock tick). `subscription` stops offering `frames()` the moment
    /// `State::first_frame_reported` is set, the same "checked but usually absent, and
    /// permanently absent after the one event that matters" shape `WindowOpened`'s own
    /// `window_id` already uses -- unlike `Criterion::Startup`, this process does not exit
    /// afterward, so the subscription must actually stop rather than merely not matter.
    FirstFramePresented,
    /// RFC-030 PR-030-B, review 410: a background Git evaluation
    /// (`tekstide_core::runtime::git::compute_summary`) has finished for
    /// one project, triggered by [`git_summary_subscription`]. Applied by
    /// `ProjectSession::set_git_summary`, which also clears that
    /// project's in-flight flag -- if the project has since closed,
    /// `project_mut` finds nothing and the result is simply dropped, not
    /// an error (the same shape `apply_agent_terminal_outcome_and_record`
    /// already tolerates for a project that closed mid-flight).
    GitSummaryComputed {
        project_id: tekstide_core::project::ProjectId,
        summary: tekstide_core::project::ProjectGitSummary,
    },
    /// RFC-018 PR-018-B: a real clipboard read, triggered by
    /// `Ctrl+Shift+V`, has resolved. `target` is the terminal that was
    /// keyboard-focused when the key was pressed, captured then rather
    /// than looked up now -- `content` is `None` if the clipboard was
    /// empty or unreadable. Deliberately carries no policy decision:
    /// `TerminalInputPolicy::evaluate` is called fresh in this message's
    /// own handler, against state as it stands *now*, so a modal opening
    /// or focus moving during the async round trip is judged against
    /// reality rather than a stale snapshot from before the read.
    TerminalPasteResolved {
        target: TerminalId,
        content: Option<String>,
    },
    /// RFC-022 PR-022-E ("the arrival model"): periodic check of every
    /// `state.approval_channels` entry for a newly-arrived proposal, and
    /// every retained-but-`Pending` `ApprovalRequest` for whether its
    /// connection has since closed. A plain interval tick
    /// (`iced::time::every`), not the wake-`eventfd` machinery
    /// `terminal_panes` uses -- disclosed trade-off, not an oversight:
    /// an approval proposal is far rarer than terminal output (the
    /// adapter is already blocked waiting up to 30 seconds once one
    /// arrives), so a few hundred milliseconds of polling latency to
    /// notice it is a small fraction of that budget, not a
    /// user-perceptible delay for something the user was not expecting
    /// at that exact instant anyway.
    ApprovalPollTick,
    /// RFC-056 PR-056-B, D9: a launched run's record follows the run. A
    /// plain interval, offered only while some open project has a launched
    /// run; a classification or note is written at once by its own setter
    /// and does not wait for this. The pass derives each record from the run
    /// and writes only the ones that differ from what was last written, so an
    /// idle run costs a comparison.
    RunRecordTick,
    /// RFC-027 PR-027-B, D7: a dirty document's own unsaved text, cursor and viewport are
    /// persisted to a recovery record. A plain interval, offered only while some open
    /// project has a dirty document -- the same "checked but usually absent" shape
    /// `RunRecordTick` already has. Every currently dirty document is rewritten each tick
    /// (no unchanged-skip optimisation: this slice measures the real per-tick cost, D8,
    /// rather than an optimised one); a document found clean (saved, or undone back to
    /// the text it was opened with) has its own stale record removed, the same "a clean
    /// document's content is already on disk" principle D2 states for why one is never
    /// written in the first place.
    RecoveryPersistTick,
    /// Response 233: fired by a live entry's control on the
    /// `ApprovalHistory` surface. Reuses the exact same `ApprovalDialog`
    /// construction `evaluate_promotion` uses (see
    /// `open_approval_history_entry`) rather than a second, inline
    /// decision UI -- "one decision, one command, read individually"
    /// must hold regardless of how the dialog was reached.
    OpenApprovalHistoryEntry(tekstide_core::domain::ApprovalId),
    /// RFC-053 D3: the region the terminal panes occupy was laid out at a
    /// new size. Published by [`crate::surface::frame::MeasureSize`] on the
    /// redraw after a layout, and only when the size differs from the last
    /// one it published -- a resize costs one message and a steady window
    /// none. Replaces `WindowResized`/`WindowOpened`, which existed only to
    /// feed a constants-based formula. `apply_terminal_geometry` applies it
    /// to every tracked pane; many of these during a drag collapse to the
    /// same character grid until a glyph/line boundary is crossed
    /// (`TerminalPane::resize`'s own no-op-when-unchanged check).
    PanesRegionMeasured(iced::Size),
    /// RFC-052 PR-052-B: a directory scan the explorer asked for has come
    /// back from its worker thread ([`explorer_scan_subscription`]). Applied
    /// by `ProjectSession::apply_explorer_scan`, which drops it if a newer
    /// request for that directory has superseded it; if the project has
    /// since closed there is nothing to apply it to and it is simply
    /// dropped (the shape [`Message::GitSummaryComputed`] already has).
    ExplorerScanFinished {
        project_id: tekstide_core::project::ProjectId,
        completed: tekstide_core::project::ExplorerScanCompleted,
    },
    /// RFC-026 D10, B2 step 3: the platform reported something in one project's
    /// watched directories ([`project_watch_subscription`]). Recorded into that
    /// project's batcher by [`record_project_watch_notice`]; a `generation` that is no
    /// longer the project's current one is a closed project's stale notice, dropped.
    ProjectWatchNotice {
        project_id: tekstide_core::project::ProjectId,
        generation: u64,
        notice: tekstide_core::project::WatchNotice,
    },
    /// RFC-026 D3, B2 step 3: a scan window may have closed. Offered only while some
    /// project has a directory waiting on its window ([`subscription`]), so an idle
    /// app is not polled.
    WatchDrainTick,
    /// RFC-052 PR-052-B: the size the layout engine gave the explorer's
    /// sidebar, published by [`crate::surface::frame::MeasureSize`] when it
    /// changes.
    ExplorerViewportMeasured(iced::Size),
    /// RFC-057 PR-057-B: the editor's body region was laid out at this size.
    EditorViewportMeasured(iced::Size),
    /// RFC-032: fired by the `TrustSettings` surface's own "Grant"
    /// control -- opens the real confirmation dialog. No I/O here; the
    /// real grant only happens on `ModalActivate` with focus on `Grant`
    /// (see `TrustGrantModal`'s own doc for why this dialog is not
    /// folded into `AppCommand::OpenActiveProjectSurface` the way
    /// opening the surface itself is).
    OpenTrustGrantDialog,
    /// RFC-032: fired by the `TrustSettings` surface's own "Revoke"
    /// control. Unlike granting, revocation has no confirmation dialog
    /// of its own -- `what-the-trust-dialog-must-say.md` §5 requires
    /// revoking to be *reachable*, not gated the way the RFC's own
    /// larger, harder-to-undo grant is; this is the direct, one-action
    /// path that makes it so.
    RevokeWorkspaceTrust,
    /// RFC-033 PR-033-B: fired by the `TrustSettings` surface's own
    /// capture-opt-out control. Unlike the trust action above, this
    /// control is always present regardless of trust state (declining
    /// capture is independent of trust), so it cannot reuse Enter --
    /// see `handle_trust_settings_key`'s own doc comment for why Space
    /// is the key. No confirmation dialog: declining is the safe
    /// direction, the same reasoning `RevokeWorkspaceTrust` already
    /// applies to revocation.
    ToggleTranscriptCaptureDeclined,
    /// RFC-033 PR-033-C: fired by the `TrustSettings` surface's own
    /// purge control -- opens the real confirmation dialog. No I/O here;
    /// the real purge only happens on `ModalActivate` with focus on
    /// `Purge` (see `TranscriptPurgeModal`'s own doc for why this dialog
    /// is not folded into a direct mutation the way capture-decline is:
    /// deletion is irreversible, and `what-purge-must-remove.md` requires
    /// the confirmation to name the scope and say it cannot be undone).
    OpenTranscriptPurgeDialog,
    /// RFC-059 PR-059-C, §4/D5: fired by the audit view's own two purge
    /// controls -- opens the real confirmation dialog, naming the scope
    /// the carried [`AuditPurgeTarget`] decides. No I/O here, the same
    /// "no mutation until `ModalActivate` with focus on `Purge`" shape
    /// `OpenTranscriptPurgeDialog` already has.
    OpenAuditPurgeDialog(AuditPurgeTarget),
    /// RFC-038 PR-038-A: `Ctrl+V` while the Project Board's empty-state
    /// path field would receive the key (`handle_project_board_path_
    /// field_key`) -- the same async-round-trip shape `TerminalPasteResolved`
    /// already established for `Ctrl+Shift+V`, since `iced` has no
    /// synchronous clipboard access. Simpler than that one: this field is
    /// not a PTY, so there is no `TerminalInputPolicy` decision to defer
    /// -- `None` (empty or unreadable clipboard) is a silent no-op, the
    /// same as an empty terminal paste.
    PathFieldPasteResolved(Option<String>),
    /// RFC-038 PR-038-G: the Project Board's real, clickable "Browse..."
    /// button -- `iced`'s own click dispatch, not the reviewed keyboard
    /// router (mouse input was never part of that router's threat
    /// model; see `board::empty_state_view`'s own doc on why keyboard
    /// input specifically needed one). `NavigationAction::
    /// OpenFolderBrowser`'s `Shell` handler and this arm both call
    /// [`open_folder_browser`], so a mouse click and `Ctrl+Alt+B` open
    /// the exact same modal through the exact same setup, not two
    /// independently-maintained copies of it.
    OpenFolderBrowserButtonPressed,
    /// RFC-038 PR-038-G: `Space` while the folder browser is open --
    /// commits `scan.current_dir` as the new project, through the same
    /// `add_project_from_path` entry point every other route uses.
    /// `modal_subscription`'s own doc explains why this is a new
    /// recognised key rather than reusing `ModalActivate` (`Enter`):
    /// `Enter` already means "navigate into the highlighted row," and a
    /// folder browser genuinely needs both actions distinguishable.
    FolderBrowserChooseCurrentDirectory,
    /// RFC-038 PR-038-D: the Project Board's real, clickable "Open"
    /// button on a `Recent*`-kind row -- `iced`'s own click dispatch,
    /// the same mouse-is-outside-the-keyboard-router reasoning
    /// `OpenFolderBrowserButtonPressed` already established. Both this
    /// arm and `handle_project_board_row_key`'s own `Enter` case call
    /// [`reopen_recent_project`], so a mouse click and the keyboard
    /// one-key reopen (RFC-038's own OQ1: "offering it as one-key
    /// reopen") converge on the exact same setup.
    ReopenRecentProjectRowPressed(tekstide_core::project::ProjectId),
    /// RFC-039 PR-039-B: a real, clickable tab on the strip -- both this
    /// arm and `handle_tab_strip_key`'s own `Enter` case (when the
    /// highlighted item is index `1..=N`, not the home tab) call
    /// [`switch_to_project_tab`], so a mouse click and the strip's own
    /// keyboard navigation converge on the exact same setup. Distinct
    /// from `NavigationAction::SwitchActiveProject`'s global `Ctrl+Alt+N`
    /// accelerator, which *cycles*; this switches to the one specific
    /// project the user clicked or highlighted.
    SwitchActiveProjectTabPressed(tekstide_core::project::ProjectId),
    /// RFC-039 D1: the strip's permanent leftmost "Projects" tab -- both
    /// this arm and `handle_tab_strip_key`'s own `Enter` case (when the
    /// highlighted item is index 0) call [`go_to_project_board`], the
    /// visible control workflow 5 names, alongside the pre-existing
    /// `Ctrl+Alt+P` accelerator (unchanged, not replaced).
    GoToProjectBoardTabPressed,
    /// RFC-039 PR-039-C: the tab strip's own `×`, one per project tab
    /// (never on the permanent home tab -- `Projects` is not a project
    /// to close). [`attempt_close_project_tab`]'s own doc explains the
    /// idle-vs-confirmation split this dispatches into.
    CloseProjectTabPressed(tekstide_core::project::ProjectId),
}

/// RFC-040 PR-040-C/D, response 317's required follow-up, made
/// load-bearing by response 320's: which of two obligations a real
/// click's own `Message` carries -- never neither, for any message a
/// `.on_press` anywhere in this crate can actually produce.
///
/// **Not `#[cfg(test)]`**, unlike `keyboard_help::ControlCoverage`:
/// `update`'s own central guard (below) is now this type's real
/// production caller, the same "has a real caller, not just a test's
/// own question" distinction `keyboard_help::action_catalog_key`
/// already draws against `control_coverage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClickMessageKind {
    /// A background (non-modal) control's own click -- must refuse (a
    /// no-op) while `state.modal` is `Some`, so a control behind an
    /// open modal can never act. Response 317's finding: twelve guards
    /// existed, only two were exhaustively enumerated by a test: this
    /// classification is what makes "every one, not a sample" checkable
    /// again the moment a thirteenth background message is added.
    BackgroundControl,
    /// A modal's own decision button -- must act unconditionally: by
    /// construction, nothing but that modal's own view can ever have
    /// produced this message, so there is no "another modal is open"
    /// case for it to refuse against (only one modal can ever be open
    /// at a time -- `state.modal: Option<ModalContent>`, not a stack).
    ModalDecision,
}

/// Exhaustive over every `Message` variant, the same discipline
/// `keyboard_help::control_coverage` already established for
/// `NavigationAction`: a new variant fails to *compile* here until
/// someone decides whether it is a background control, a modal
/// decision, or (the common case -- most of `Message` is keyboard
/// routing, async resolutions, timers, and window/terminal events, none
/// of which any `.on_press` ever constructs) not click-originated at
/// all, returning `None`.
///
/// Payload fields are matched with `_`/`..` throughout -- this function
/// classifies *which variant*, never inspects *what it carries*, so a
/// `ProjectId`/`ApprovalId`/`usize` payload needs no real value to
/// pattern-match against.
///
/// Response 320's own required change: this classification now drives
/// `update`'s own central guard (an exhaustive, compile-enforced proof
/// that every `BackgroundControl` message refuses while a modal is
/// open), in addition to -- not instead of -- each handler's own
/// existing `state.modal.is_some()` check. Both stay: the per-handler
/// guards are the actual defense-in-depth (several are also reachable
/// from a surface-specific keyboard handler --
/// `handle_trust_settings_key`, `handle_project_board_row_key`,
/// `handle_tab_strip_key` -- whose own `Message::Input(RoutedInput::
/// Surface(_))` this classification cannot single out from
/// `RoutedInput::Shell`'s, so removing them would have silently
/// widened what "an already-open modal is never replaced" actually
/// covers; found by a real test failure
/// (`open_trust_grant_dialog_does_not_replace_an_already_open_modal`)
/// during review, not left as a hypothetical). This classification's
/// own job is narrower and still real: proving the click-message half
/// of that property exhaustively rather than by a two-message sample.
fn click_message_kind(message: &Message) -> Option<ClickMessageKind> {
    match message {
        // -- background controls (`reopen_recent_project`'s own doc
        // names every one of these ten background handler functions,
        // each carrying the identical `state.modal.is_some()` guard) --
        Message::GoToProjectBoardTabPressed
        | Message::SwitchActiveProjectTabPressed(_)
        | Message::CloseProjectTabPressed(_)
        | Message::ReopenRecentProjectRowPressed(_)
        | Message::OpenFolderBrowserButtonPressed
        | Message::RevokeWorkspaceTrust
        | Message::OpenTrustGrantDialog
        | Message::ToggleTranscriptCaptureDeclined
        | Message::OpenTranscriptPurgeDialog
        | Message::OpenAuditPurgeDialog(_)
        | Message::OpenApprovalHistoryEntry(_)
        // RFC-040 PR-040-C's own eight new background controls:
        | Message::ToggleProjectModeButtonPressed
        | Message::LaunchTerminalButtonPressed
        | Message::TerminalSessionPressed(_)
        | Message::SaveActiveDocumentButtonPressed
        | Message::ReloadActiveDocumentButtonPressed
        | Message::SaveAllDocumentsButtonPressed
        | Message::LaunchAgentRunButtonPressed
        | Message::OpenCurrentAgentRunDetailButtonPressed
        | Message::OpenApprovalHistoryButtonPressed
        | Message::OpenTrustSettingsButtonPressed
        | Message::OpenHelpButtonPressed
        | Message::OpenDiffReviewButtonPressed
        // RFC-082 slice A: the mimlys surface's own controls, the same classification as the
        // other surfaces' buttons beside them.
        | Message::OpenMimlysButtonPressed
        | Message::MimlysStartButtonPressed
        | Message::MimlysRowPressed(_)
        // RFC-059 D7: the top bar's own "Audit" button and the audit
        // view's own five controls (filter cycles, clear, load more, a
        // shown record's "view chain" button) -- each handler carries
        // the identical `state.modal.is_some()` guard the ten above do.
        | Message::OpenAuditViewButtonPressed
        // RFC-076 PR-076-C: the top bar's own Text size cycle and Reset
        // controls -- the identical `state.modal.is_some()` guard every
        // background control above already carries.
        | Message::CycleInterfaceScaleButtonPressed
        | Message::ResetInterfaceScaleButtonPressed
        | Message::AuditViewCycleFamilyPressed
        | Message::AuditViewCycleOutcomePressed
        | Message::AuditViewCycleProjectPressed
        | Message::AuditViewClearFiltersPressed
        | Message::AuditViewLoadMorePressed
        | Message::AuditViewShowOperationPressed(_)
        // RFC-041 PR-041-B: a row on the Change Review surface selecting
        // which file to preview -- not a `NavigationAction` (no global
        // keybinding names it, the same shape explorer/approval-history
        // row activation already has), so `control_coverage` has no
        // entry for it; this classification is what governs it instead.
        | Message::ChangeReviewFileRowPressed(_)
        // RFC-034: a decision button on the same surface -- not a
        // `NavigationAction` either, for the identical reason.
        | Message::ChangeReviewDecisionButtonPressed(_)
        // RFC-056 PR-056-D: the AgentRun Report's own controls, the same
        // classification as the Change Review decision buttons beside them.
        | Message::RunReportClassifyPressed(_)
        | Message::RunReportOpenFieldPressed(_)
        | Message::RunReportFieldSubmitPressed
        | Message::RunReportFieldCancelPressed => Some(ClickMessageKind::BackgroundControl),

        // -- modal decisions (RFC-040 PR-040-B): the destructive/
        // decision-committing half of a two-button modal, a folder
        // browser row or its commit button, or `ModalDismiss` itself --
        // the literal message seven different "safe" buttons dispatch
        // directly, alongside `Escape` (see `project_close_dialog_view`'s
        // own doc for why `Cancel` is one of them, not a thirteenth
        // message of its own) --
        Message::PasteConfirmAcceptPressed
        | Message::ExternalChangeReloadPressed
        | Message::ApprovalApproveOncePressed
        | Message::ApprovalRejectPressed
        | Message::TrustGrantGrantPressed
        // RFC-045 PR-045-C: both confirmations' committing button --
        // the same classification every other two-button modal's real
        // decision already has.
        | Message::ConfiguredProfileLaunchPressed
        | Message::ConfigurationReloadApplyPressed
        | Message::TranscriptPurgePressed
        | Message::AuditPurgePressed
        | Message::ProjectCloseClosePressed
        | Message::QuitDialogQuitPressed
        | Message::FolderBrowserRowPressed(_)
        // RFC-083 T3: a row click only shows a theme, and `Keep` keeps it: both are decisions made on
        // this modal, the same classification as a folder browser row.
        | Message::ThemePickerRowPressed(_)
        | Message::ThemePickerKeepPressed
        // RFC-082 slice A: the mimlys dialogs' deciding buttons -- a confirmation's *Run it*, the
        // *Start* dialog's *Start*, and a card's copy buttons are decisions made on that modal.
        | Message::MimlysConfirmRunPressed
        | Message::MimlysStartSubmitPressed
        | Message::MimlysCopyPressed(_)
        | Message::MimlysDecisionPressed(_, _)
        | Message::FolderBrowserChooseCurrentDirectory
        // RFC-027 PR-027-C: a recovery-offer row, the same classification as a folder
        // browser row -- a real click committing a real decision against this modal.
        | Message::RecoveryOfferRowPressed(_)
        | Message::ModalDismiss => Some(ClickMessageKind::ModalDecision),

        // -- not click-originated: `ModalActivate`/`ModalFocusNext`/
        // `ModalFocusPrevious` are `Enter`/`Tab`/`Shift+Tab`-only --
        // no button anywhere in this crate dispatches any of the three
        // (a click reaches a decision through its own dedicated
        // message instead, set-focus-then-`activate_current_modal`, not
        // through `ModalActivate` itself) -- and everything below is
        // keyboard routing, an async resolution, a timer, or a
        // window/terminal event, none of which a `.on_press` call
        // anywhere in this crate ever constructs.
        Message::ModalActivate
        | Message::ModalFocusNext
        | Message::ModalFocusPrevious
        | Message::ModalScroll(_)
        | Message::Input(_)
        | Message::MeasuredKey(_)
        | Message::MeasurementTick
        | Message::MeasurementFrame(_)
        | Message::MeasuredModeSwitch(_)
        | Message::MeasuredTerminalInput(_)
        | Message::TerminalWoke(_)
        | Message::GitSummaryComputed { .. }
        | Message::TerminalPasteResolved { .. }
        | Message::ApprovalPollTick
        | Message::RunReportFieldPasteResolved(_)
        | Message::RunRecordTick
        | Message::RecoveryPersistTick
        | Message::PanesRegionMeasured(_)
        | Message::ExplorerScanFinished { .. }
        | Message::ProjectWatchNotice { .. }
        | Message::WatchDrainTick
        | Message::ExplorerViewportMeasured(_)
        | Message::EditorViewportMeasured(_)
        | Message::PathFieldPasteResolved(_)
        | Message::ProjectAttentionRequested
        | Message::WindowOpened(_)
        | Message::WindowCloseRequested(_)
        | Message::QuitRequested
        | Message::QuitSweepFinished(_)
        // RFC-082 slice A: typed text, a paste, the follow tick, and what a thread found are not
        // clicks.
        | Message::MimlysText(_)
        | Message::MimlysBackspace
        | Message::MimlysPaste
        | Message::MimlysPasteResolved(_)
        | Message::MimlysTick
        | Message::MimlysPreflightFinished(_)
        | Message::MimlysStartFinished(_)
        | Message::MimlysPollFinished(_)
        | Message::MimlysDecisionDaemonChecked(_)
        | Message::MimlysDecisionFinished(_)
        // RFC-083 T4: the system's answers are not clicks.
        | Message::SystemThemeReply(_)
        | Message::SystemThemeChanged(_)
        | Message::FirstFramePresented => None,
    }
}

/// RFC-040 PR-040-B: the one place a modal's own decision is made,
/// shared by `Enter` (`Message::ModalActivate`) and every modal's new
/// click button -- a click sets `focus` to the button that was pressed,
/// then calls this exact function, so a decision reached by mouse runs
/// through the identical code a decision reached by keyboard already
/// did, never a second, parallel copy of the same logic.
fn activate_current_modal(state: &mut State) {
    match state.modal.take() {
        Some(ModalContent::PasteConfirmation(modal)) if modal.focus == PasteConfirmButton::Accept => {
            // Review 783, F36: **written only if `active_terminal_focus` still names the terminal the
            // paste was addressed to.** The dialog can outlive the route (a late chord, see `update`'s
            // check) or the focus. `active_terminal_focus` ignores the dialog by design (see
            // `terminal_with_the_keyboard`'s doc), so it answers the question here, with the dialog
            // already taken off. Otherwise nothing is written and the refusal is the one a paste that
            // resolves late gets: [`block_a_paste`], with `WrongTerminal`.
            if active_terminal_focus(state).as_ref() == Some(&modal.target) {
                write_terminal_input(state, &modal.target, modal.content.as_bytes());
            } else if let Some(project_id) = state
                .app_shell
                .state()
                .projects()
                .iter()
                .find(|project| project.terminal_session(&modal.target).is_some())
                .map(|project| project.id().clone())
            {
                block_a_paste(
                    state,
                    project_id,
                    modal.target.clone(),
                    tekstide_core::runtime::terminal::TerminalInputDecisionReason::WrongTerminal,
                );
            }
        }
        // RFC-019 PR-019-D: Reload re-opens the document fresh -- takes
        // disk's current content and drops local edits, the only way
        // past a conflict `TextDocument::save()` itself provides. Any
        // other focus (Dismiss), or `ModalDismiss` (Escape), closes the
        // modal without touching the file at all -- the same "every
        // dismissal path defaults to not overwriting" shape the paste
        // dialog's own Reject/Escape arms already hold.
        //
        // RFC-065 PR-065-B: `reload_active_project_document`, not
        // `open_active_project_text_document` on `modal.relative_path` --
        // once "open" started switching to an already-open path rather
        // than re-reading it (review 468), it stopped being able to do
        // what Reload needs here. The modal always names the *active*
        // document's own path (`open_external_change_dialog_for_
        // active_document`'s own doc), so reloading the active document
        // is exactly the right target regardless.
        Some(ModalContent::ExternalChange(modal))
            if modal.focus == ExternalChangeButton::Reload =>
        {
            let _ = state.app_shell.reload_active_project_document();
        }
        // RFC-022 PR-022-E: unlike Paste/ExternalChange above, *both*
        // of this dialog's own focus positions are real decisions --
        // there is no "closes without consequence" reading for
        // Approve/Reject the way Dismiss/anything-but-Reload is for
        // the other two. `decide_approval` records whichever one
        // focus landed on.
        Some(ModalContent::Approval(dialog)) => {
            let decision = match dialog.focus {
                ApprovalDialogButton::ApproveOnce => {
                    tekstide_core::approval::SimpleDecision::ApprovedOnce
                }
                ApprovalDialogButton::Reject => tekstide_core::approval::SimpleDecision::Rejected,
            };
            decide_approval(state, *dialog, decision);
        }
        // RFC-032: the paste dialog's shape, not the approval
        // dialog's -- only `Grant` is a real decision. Any other
        // focus (`Cancel`), or `ModalDismiss` (Escape), closes
        // without granting anything.
        Some(ModalContent::TrustGrant(modal)) if modal.focus == TrustGrantButton::Grant => {
            apply_workspace_trust_grant(state, &modal);
        }
        // RFC-033 PR-033-C: the paste dialog's shape again --
        // only `Purge` is a real decision. Any other focus
        // (`Cancel`), or `ModalDismiss` (Escape), closes
        // without deleting anything.
        Some(ModalContent::TranscriptPurge(modal))
            if modal.focus == TranscriptPurgeButton::Purge =>
        {
            apply_transcript_purge(state, &modal);
        }
        // RFC-059 PR-059-C: the same "paste dialog" shape again -- only
        // `Purge` is a real decision.
        Some(ModalContent::AuditPurge(modal)) if modal.focus == AuditPurgeButton::Purge => {
            audit_view::apply_purge(state, &modal);
        }
        // RFC-039 PR-039-C: unlike every guarded arm above,
        // `ProjectCloseModal` has no "closes without
        // consequence" reading at all -- `Cancel` is a real
        // decision too, `safe_close_decision`'s own `Cancelled`
        // outcome, not a silent drop.
        //
        // RFC-066 D3/D10: a modal that opened `can_close: false` has no `Close` to
        // activate at all (`modal.focus` can never reach `ProjectCloseButton::Close` while
        // it holds -- see `ModalFocusNext`/`ModalFocusPrevious` above), so this guard is
        // checked first and unconditionally records `Blocked`, never `Cancelled`: nothing
        // was ever offered here for the user to decline. The two arms below are unchanged
        // from before this RFC, reached only when `can_close` is `true`: the guarded one
        // handles `Close`; the unguarded `ProjectClose` arm a few lines below catches
        // `Cancel` (the guard having failed falls through to the next matching pattern,
        // the same mechanism every other guarded arm here relies on).
        Some(ModalContent::ProjectClose(modal)) if !modal.can_close => {
            record_project_close_blocked_up_front(state, &modal.project_id);
        }
        Some(ModalContent::ProjectClose(modal)) if modal.focus == ProjectCloseButton::Close => {
            apply_project_close_confirmation(state, modal.project_id.clone());
        }
        Some(ModalContent::ProjectClose(modal)) => {
            record_project_close_cancelled(state, &modal.project_id);
        }
        // RFC-045 PR-045-C, D4 first use: the paste dialog's shape --
        // only `Launch` is a real decision, and it is the *only* thing
        // that puts this profile in the session's confirmed set. Any
        // other focus (`Cancel`), or `ModalDismiss` (Escape), launches
        // nothing and confirms nothing, so §3's invariant survives
        // every dismissal path rather than only the deliberate one.
        Some(ModalContent::ConfiguredProfileFirstUse(modal))
            if modal.focus == ConfiguredProfileButton::Launch =>
        {
            confirm_and_launch_configured_profile(state, &modal);
        }
        // RFC-045 PR-045-C, D4 reload: same shape. Declining leaves the
        // store exactly as the reload left it -- every sensitive change
        // still pending, nothing applied.
        Some(ModalContent::ConfigurationReload(modal))
            if modal.focus == ConfiguredProfileButton::Launch =>
        {
            apply_pending_configuration_reload(state);
        }
        Some(ModalContent::ConfiguredProfileFirstUse(_))
        | Some(ModalContent::ConfigurationReload(_)) => {}
        // RFC-038 PR-038-G: unlike every arm above, this one
        // does not represent a final decision -- `Enter` (or a row
        // click, RFC-040 PR-040-B) navigates the browser, it does not
        // close it. `modal` is `state.modal.take()`'s own owned value
        // (this whole match runs against it, not a
        // `state.modal.as_mut()` borrow), so it must be explicitly put
        // back; every other arm's implicit "stays closed" is what this
        // one deliberately does not do.
        Some(ModalContent::FolderBrowser(mut modal)) => {
            navigate_folder_browser(&mut modal);
            state.modal = Some(ModalContent::FolderBrowser(modal));
        }
        // RFC-027 PR-027-C: the same "does not represent a final decision" shape
        // `FolderBrowser` just above already has -- there is more than one row here too,
        // and activating one must not close the rest off from the user. `modal` is put
        // back explicitly, same reason.
        Some(ModalContent::RecoveryOffer(mut modal)) => {
            recover_highlighted_offer_item(state, &mut modal);
            state.modal = Some(ModalContent::RecoveryOffer(modal));
        }
        // RFC-083 T3: `Enter` keeps the theme shown. `modal` is put back by `activate` when the
        // picker has something to say (written, or refused), and not when it closes.
        Some(ModalContent::ThemePicker(modal)) => theme_picker::activate(state, *modal),
        Some(ModalContent::LayerDemo { .. })
        | Some(ModalContent::PasteConfirmation(_))
        | Some(ModalContent::ExternalChange(_))
        | Some(ModalContent::TrustGrant(_))
        | Some(ModalContent::TranscriptPurge(_))
        | Some(ModalContent::AuditPurge(_))
        // RFC-038 PR-038-C: nothing to activate -- closes the
        // same way `ModalDismiss` does, the same "no real
        // decision for this arm" shape every other no-op case
        // above already has.
        | Some(ModalContent::Help)
        // RFC-081: `Enter` on the quit dialog never reaches here: `Message::ModalActivate`
        // sends it to `activate_quit_dialog`, which returns the `Task` this cannot.
        | Some(ModalContent::Quit(_))
        // RFC-082 slice A: `Enter` and the buttons on a mimlys dialog never reach here: they go to
        // `mimlys::activate`, which returns the `Task` this cannot.
        | Some(ModalContent::Mimlys(_))
        | None => {}
    }
    // RFC-022 PR-022-E, response 227: re-evaluate after every
    // activation, not only a real approval decision -- any
    // `ModalActivate` closes whatever modal was open (its own
    // action, or a no-op focus), freeing the slot the same way
    // `ModalDismiss` does below.
    evaluate_promotion(state);
}

pub fn update(state: &mut State, message: Message) -> Task<Message> {
    // RFC-081 work order, 743: where a list modal's highlight is *before* the
    // message, so that a move -- by a key, a click or an `Enter` that enters a
    // folder -- is followed after it, whichever path in `update_message` made it.
    let list_before = modal_list_position(state);
    let task = update_message(state, message);
    // Review 776: **the one place** a refusal that has ended is removed, and a report field whose
    // run can no longer be shown is discarded -- after every message, whichever path it took.
    notices::remove_ended(state);
    run_report::discard_field_of_a_run_no_longer_shown(state);
    // Review 781 (F33): focus rests only on a zone the route draws, whichever message changed the route.
    settle_focus(state);
    // RFC-083 T4: what the system said is put in force here, after any message, once no theme picker
    // holds it back (it applies when the picker has closed, whichever way it closed).
    system_theme::apply_latest(state);
    // **Every** path out of the message handler comes through here, including
    // its early `return`s. The key-press arm returns before the end of
    // `update_message`, which is where the board's scroll request used to be
    // consumed -- so a board `Down` set the request and nothing ever ran it
    // (found by a live capture at review 424, and missed by a unit test that
    // only asserted the request was set). The request becomes a `Task` in one
    // place no `return` can skip.
    let mut tasks = vec![task];
    if let Some(y) = state.project_board_scroll_request.take() {
        tasks.push(iced::widget::operation::snap_to(
            iced::widget::Id::new(crate::surface::board::BOARD_SCROLL_ID),
            iced::widget::scrollable::RelativeOffset {
                x: None,
                y: Some(y),
            },
        ));
    }
    if let Some(key) = state.modal_scroll_request.take() {
        tasks.push(modal_scroll_task(key));
    }
    if let Some(y) = modal_list_follow_fraction(&list_before, &modal_list_position(state)) {
        tasks.push(iced::widget::operation::snap_to(
            modal_body_scroll_id(),
            iced::widget::scrollable::RelativeOffset {
                x: None,
                y: Some(y),
            },
        ));
    }
    if tasks.len() == 1 {
        tasks.remove(0)
    } else {
        Task::batch(tasks)
    }
}

fn update_message(state: &mut State, message: Message) -> Task<Message> {
    // RFC-022 PR-022-E ("the arrival model"), response 227: a promoted
    // approval dialog briefly ignores modal input after appearing, so a
    // keystroke already in flight (typing mid-word, or dismissing a
    // *different* modal that just closed and re-triggered promotion)
    // cannot immediately activate or dismiss it. Checked once, ahead of
    // the real `match` below, for exactly the four modal-input messages
    // every other modal already responds to -- this dialog's own
    // rendering/promotion/decision logic is otherwise unaffected.
    if matches!(
        message,
        Message::ModalFocusNext
            | Message::ModalFocusPrevious
            | Message::ModalActivate
            | Message::ModalDismiss
            // RFC-040 PR-040-B: the only two messages a click on *this*
            // dialog's own buttons can ever produce -- extending the
            // same brief-ignore-window protection to the mouse the same
            // way it already covers `Enter`/`Escape`/`Tab`.
            | Message::ApprovalApproveOncePressed
            | Message::ApprovalRejectPressed
    ) && let Some(ModalContent::Approval(dialog)) = state.modal.as_ref()
        && dialog
            .ignore_input_until
            .is_some_and(|until| std::time::Instant::now() < until)
    {
        return Task::none();
    }

    // RFC-040 PR-040-D, response 320's required addition: an
    // exhaustive, compile-enforced proof that every `BackgroundControl`
    // click message refuses while a modal is open, ahead of the real
    // `match`, the same "checked once" shape the promoted-approval-dialog
    // check immediately above already uses. `click_message_kind`'s own
    // exhaustive match over `Message` is what makes this exhaustive
    // rather than sampled -- a new `BackgroundControl` message is
    // covered here the moment it is classified as one. Additive, not a
    // replacement for each handler's own `state.modal.is_some()` check
    // (see `click_message_kind`'s own doc for why both stay).
    if state.modal.is_some()
        && click_message_kind(&message) == Some(ClickMessageKind::BackgroundControl)
    {
        return Task::none();
    }
    // Review 783, F36: **a chord that arrives while a dialog is open does nothing**, in the clicks'
    // shape. The non-modal subscription routes a key with the state it was built from, so a chord
    // routed just before a dialog opened can arrive just after it; without this it would change the
    // route or the mode, or launch a terminal or a run, behind the dialog. It refuses every shell
    // action, because **no dialog's own subscription produces one** (`SubscriptionMode::for_modal`
    // turns the keyboard into `Modal*` and `Mimlys*` messages only: `modal_key_message` and
    // `mimlys::text_modal_key_message`), so there is nothing of a dialog's own to let through.
    if state.modal.is_some() && matches!(message, Message::Input(RoutedInput::Shell(_))) {
        return Task::none();
    }

    match message {
        Message::Input(RoutedInput::Shell(shell_input)) => {
            let action = shell_input.action();
            if let Some(command) = app_command_for(action) {
                // RFC-040 PR-040-C: `LaunchTerminal`/`LaunchAgentRun` --
                // both need real I/O alongside the route/mode change
                // `dispatch` itself performs -- are handled by
                // [`launch_terminal_in_active_project`]/
                // [`launch_agent_run_in_active_project`] instead of
                // inline here, so the keyboard accelerator and this
                // slice's own new buttons converge on the exact same
                // function, the same "one setup, two routes to it" shape
                // `open_folder_browser` already established.
                if command == AppCommand::LaunchTerminal {
                    launch_terminal_in_active_project(state);
                } else if command == AppCommand::LaunchAgentRun {
                    launch_agent_run_in_active_project(state);
                } else if command == AppCommand::OpenAuditView {
                    // RFC-059 D7: the same reason `LaunchTerminal`/
                    // `LaunchAgentRun` above are special-cased rather than
                    // reached through the generic `dispatch` branch -- the
                    // first page is real I/O against the audit store,
                    // which `AppCommand::OpenAuditView`'s own `dispatch`
                    // arm (a pure route change) does not perform.
                    open_audit_view(state);
                } else {
                    state.app_shell.dispatch(command);
                    // RFC-019 PR-019-B: any command that could have
                    // changed which project or mode is active is a point
                    // where the explorer tree might now need a scan it
                    // has never had -- `scan_active_project_explorer_directory`
                    // had no production caller before this slice
                    // (confirmed by enumeration), so nothing else
                    // triggers the first one.
                    ensure_explorer_scanned(state);
                }
            }
            // RFC-018 PR-018-B: `PasteIntoTerminal` maps to no
            // `AppCommand` (there is no core route/mode change), so it
            // is handled here, the same way `LaunchTerminal`'s real I/O
            // half is -- but unlike that command, this one needs a real
            // `Task` (the clipboard read), so it returns early rather
            // than falling through to the function's own `Task::none()`.
            if action == NavigationAction::PasteIntoTerminal {
                return attempt_paste_into_terminal(state);
            }
            // RFC-019 PR-019-D: `SaveActiveDocument` needs the same real
            // I/O `LaunchTerminal` needs, but no `Task` round trip --
            // `save_active_document` is bounded, synchronous local disk
            // I/O, the same shape `ensure_explorer_scanned`'s scan
            // already is.
            if action == NavigationAction::SaveActiveDocument {
                attempt_save_active_document(state);
            }
            // RFC-065 PR-065-D: `SaveAllDocuments` needs the same real I/O `SaveActiveDocument`
            // needs above, not an `AppCommand` -- `save_all_documents_button_pressed` is the
            // identical modal guard plus the one-shot call, the same shape as every other
            // button/chord pair in this match.
            if action == NavigationAction::SaveAllDocuments {
                save_all_documents_button_pressed(state);
            }
            // RFC-057 D3: `Ctrl+Z`/`Ctrl+Shift+Z` need the same real,
            // document-level write `SaveActiveDocument` needs above, not
            // an `AppCommand`.
            if action == NavigationAction::UndoActiveDocument {
                attempt_undo_active_document(state);
            }
            if action == NavigationAction::RedoActiveDocument {
                attempt_redo_active_document(state);
            }
            // RFC-038 PR-038-B: the route change itself now goes through
            // the normal `Some(command)` branch above
            // (`app_command_for`'s own doc on this action explains why
            // that is safe again as of PR-038-F) -- this only sets the
            // one piece of shell-local UI state `dispatch` has no way to
            // express.
            if action == NavigationAction::OpenProjectEntryField {
                state.path_field_requested = true;
            }
            // RFC-038 PR-038-C: reachable from anywhere, any route or
            // mode -- global keybindings are matched by
            // `route_non_modal_input` before terminal focus or shell
            // zone are even consulted, and `non_modal_subscription`
            // (the only source of `RoutedInput::Shell`) only runs while
            // no modal is already open, so this can never overwrite one.
            // RFC-040 PR-040-C: routed through [`open_help`] now, the
            // same function this slice's own new "?" button uses --
            // that function's own `state.modal.is_some()` guard is a
            // no-op here (never true, per the doc above), not a change
            // in keyboard behaviour.
            if action == NavigationAction::OpenHelp {
                open_help(state);
            }
            // RFC-038 PR-038-G: the keyboard accelerator alongside the
            // real button (`Message::OpenFolderBrowserButtonPressed`) --
            // both converge on `open_folder_browser`.
            if action == NavigationAction::OpenFolderBrowser {
                open_folder_browser(state);
            }
            // RFC-045 PR-045-C, D5: RFC-023 §Hot Reload specified "a
            // command or API call" and only the API call existed, so a
            // file a user edited stayed unread until restart. This is
            // the command.
            if action == NavigationAction::ReloadConfiguration {
                reload_configuration(state);
            }
            // RFC-083 T3 (review 763): the theme picker, shell-local UI state like `OpenHelp`.
            if action == NavigationAction::OpenThemePicker {
                theme_picker::open(state);
            }
            // RFC-039 PR-039-B: no single `AppCommand` can express
            // "switch to the next project" -- *which* project that is
            // depends on `AppState::projects()`'s own current order and
            // the currently active id, both shell-layer computations
            // core has no route/mode command for. The global
            // accelerator alongside the strip's own real, visible
            // controls (a tab click, or the strip's own keyboard
            // navigation) -- `app_command_for`'s own doc on this action
            // explains why it is not in that function's `Some` group.
            if action == NavigationAction::SwitchActiveProject {
                cycle_to_next_active_project(state);
            }
            // Review 771: the two actions that bring any terminal of the project back. Like
            // `SwitchActiveProject`, they have no `AppCommand`: which session is next depends on
            // the session list's own order and on which one is `Primary` now.
            if action == NavigationAction::NextTerminal {
                cycle_terminal_session(state, TerminalCycle::Next);
            }
            if action == NavigationAction::PreviousTerminal {
                cycle_terminal_session(state, TerminalCycle::Previous);
            }
            // RFC-065 PR-065-C: the direct analogue of the arm above, for the open
            // document set rather than the project list -- `app_command_for`'s own
            // doc on `SwitchActiveDocument` explains why it is not in that
            // function's `Some` group either.
            if action == NavigationAction::SwitchActiveDocument {
                state
                    .app_shell
                    .cycle_to_next_open_document_in_active_project();
            }
            // RFC-076 D1, PR-076-B: absolute steps, not relative --
            // `app_command_for`'s own doc on this group explains why
            // none of the six is in that function's `Some` group.
            // `set_interface_scale` is the one place that mutates and
            // persists `state.interface_scale`; everything below only
            // decides which fixed value to hand it.
            if action == NavigationAction::SetInterfaceScaleToStep1 {
                set_interface_scale(
                    state,
                    tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[0],
                );
            }
            if action == NavigationAction::SetInterfaceScaleToStep2 {
                set_interface_scale(
                    state,
                    tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[1],
                );
            }
            if action == NavigationAction::SetInterfaceScaleToStep3 {
                set_interface_scale(
                    state,
                    tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[2],
                );
            }
            if action == NavigationAction::SetInterfaceScaleToStep4 {
                set_interface_scale(
                    state,
                    tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[3],
                );
            }
            if action == NavigationAction::SetInterfaceScaleToStep5 {
                set_interface_scale(
                    state,
                    tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[4],
                );
            }
            if action == NavigationAction::ResetInterfaceScale {
                set_interface_scale(state, tekstide_core::interface_scale::INTERFACE_SCALE_RESET);
            }
        }
        Message::Input(RoutedInput::Surface(surface_input)) => {
            // RFC-019 PR-019-B: the explorer tree is the first real
            // consumer of this routed input (PR-015-D's own note above
            // named this exact arm as where "select a row and open it"
            // would eventually land). Every other zone still has nothing
            // to consume it.
            // Review 781 (F32): the route is decided here, in the shape of the `MainArea` arm below: an
            // exhaustive match, no wildcard. The sidebar is drawn only on the workspace route
            // (`active_project_workspace_view`), so only there does a key reach the explorer; on the other
            // two routes it reaches nothing. A new route fails to compile here until someone says.
            if surface_input.target() == FocusZone::Sidebar {
                match state.app_shell.route() {
                    AppRoute::ActiveProjectWorkspace => {
                        handle_explorer_key(state, surface_input.key());
                    }
                    AppRoute::ProjectBoard | AppRoute::AuditView => {}
                }
            }
            // RFC-039 PR-039-B: the tab strip is the first, and so far
            // only, `TabStrip` consumer -- naturally mutually exclusive
            // with every `Sidebar`/`MainArea` consumer below, since
            // `surface_input.target()` is always exactly one zone.
            if surface_input.target() == FocusZone::TabStrip {
                handle_tab_strip_key(state, surface_input.key());
            }
            // Review 780 (F31): **a key reaches a surface only while that surface is drawn, decided
            // once, here, by route.** Every `MainArea` consumer used to check its own guard and nothing
            // about the route, so with the Project Board on screen and a project left on (say) Trust
            // Settings, `Enter` both reopened the highlighted recent project and revoked that
            // project's trust. Now the route picks the consumers, and each consumer's own guard keeps
            // only what is its own (its surface, its mode) -- the route is not checked twice. **The
            // match is exhaustive, with no wildcard, and that is the point:** a consumer added later
            // goes under the branch of the route it is drawn on and cannot see a key meant for another
            // screen, and a new route fails to compile here until someone says which consumers it has.
            //
            // Routes and the consumers they reach:
            // - `ActiveProjectWorkspace`: the editor (RFC-019 PR-019-D, review 779), Approval History
            //   (response 234), Trust Settings (RFC-032, response 248), the mimlys surface (RFC-082
            //   slice A), Change Review (RFC-041 PR-041-B) and the AgentRun report (RFC-056 PR-056-D).
            //   They check `open_surface` themselves and are mutually exclusive by it.
            // - `ProjectBoard`: the board's row keys (RFC-038 PR-038-D) and its path field (RFC-038
            //   PR-038-A/B). The row keys refuse while the path field is showing (`Enter` means two
            //   things to the two of them), so the row keys are called first.
            // - `AuditView`: none; it has no keys of its own, so a key typed there reaches nothing.
            if surface_input.target() == FocusZone::MainArea {
                return match state.app_shell.route() {
                    AppRoute::ActiveProjectWorkspace => {
                        handle_editor_key(state, surface_input.key());
                        handle_approval_history_key(state, surface_input.key());
                        handle_trust_settings_key(state, surface_input.key());
                        // The mimlys surface may start a thread, so it returns a `Task`.
                        let mimlys_task = mimlys::handle_key(state, surface_input.key());
                        handle_change_review_key(state, surface_input.key());
                        // The AgentRun report may need a clipboard `Task` (`Ctrl+V` in a field).
                        let report_task =
                            run_report::handle_agent_run_report_key(state, surface_input.key());
                        Task::batch([report_task, mimlys_task])
                    }
                    AppRoute::ProjectBoard => {
                        handle_project_board_row_key(state, surface_input.key());
                        // `Ctrl+V` in the path field is an async clipboard read, a `Task`.
                        handle_project_board_path_field_key(state, surface_input.key())
                    }
                    AppRoute::AuditView => Task::none(),
                };
            }
        }
        Message::Input(RoutedInput::Terminal(text_stream)) => {
            // `terminal_stream_targets_a_live_terminal` gets its first
            // real caller this slice: the demo panes are now registered
            // `TerminalSession`s on the real active project (RFC-017
            // PR-017-E), so the check RFC-015 wrote against the real
            // project model finally has something real to check.
            //
            // The modal-exclusivity gate itself now lives in
            // `write_terminal_input` (RFC-018 PR-018-B), the one place
            // both this arm and the paste path actually write -- see
            // that function's doc comment for why it is checked there
            // and not here.
            //
            // Review 782 (F34): **written only if the target is the terminal that has the keyboard
            // now.** The subscription routed this key with the state it was built from, so a key
            // routed just before a route change can arrive just after it; `active_terminal_focus` is
            // the very function that routed it, asked again at the point of writing, so the two cannot
            // disagree (it is `Some` only on the workspace route, for the primary terminal of a
            // project in Terminal mode, with focus on the main area).
            if active_terminal_focus(state).as_ref() == Some(text_stream.target())
                && terminal_stream_targets_a_live_terminal(&state.app_shell, &text_stream)
                && let Some(bytes) = text_stream.to_pty_bytes()
            {
                write_terminal_input(state, text_stream.target(), &bytes);
            }
        }
        Message::TerminalPasteResolved { target, content } => {
            // RFC-018 PR-018-B: the policy decision cannot be made until
            // now -- `evaluate` needs real, current state (the active
            // project's id, whichever terminal is *now* focused, whether
            // a modal has opened since the key was pressed), none of
            // which existed synchronously at the moment `Ctrl+Shift+V`
            // fired. No active project is a silent no-op, the same
            // precedent `attempt_terminal_launch` already sets: state
            // changed enough during the round trip that there is nothing
            // left to address the paste to.
            let Some(project) = state.app_shell.state().active_project() else {
                return Task::none();
            };
            // Response 169 Required: refuses rather than truncates, and
            // does so *before* `evaluate` is ever called. Truncating
            // first let truncation change the classification itself (a
            // paste whose only newline sits past the cap truncated to
            // `SingleLine` and `Allow`ed) and, worse, would silently
            // write a prefix of what the user actually copied. `evaluate`
            // always sees the paste's real, complete content now, or the
            // paste is refused before it is ever called.
            let Some(content) = content_within_bound(content) else {
                state
                    .notices
                    .set_terminal_paste(target.clone(), TerminalPasteRefusal::TooLarge);
                return Task::none();
            };
            let project_id = project.id().clone();
            let target_handle = TerminalRuntimeHandle::new(target.clone(), project_id.clone());
            let active_handle = active_terminal_focus(state)
                .map(|id| TerminalRuntimeHandle::new(id, project_id.clone()));

            // No classification here -- every `Allow`/`Block`/
            // `RequiresConfirmation` originates from `evaluate`, exactly
            // as it does for the RFC-009 boundary this renders.
            let decision = TerminalInputPolicy.evaluate(
                &target_handle,
                active_handle.as_ref(),
                TerminalInputSource::Paste,
                content.as_bytes(),
                trusted_ui_state(state),
            );

            match decision {
                TerminalInputDecision::Allow { .. } => {
                    write_terminal_input(state, &target, content.as_bytes());
                }
                // RFC-018 PR-018-C: renders the real confirmation dialog
                // rather than blocking -- `evaluate`'s own classification
                // (`classify_paste`) only ever reaches `RequiresConfirmation`
                // via `TerminalPasteClass::Multiline`, so `line_count` is
                // always a real, positive count here. `content` moves into
                // the modal unchanged: it is exactly what `ModalActivate`'s
                // `Accept` path writes, not a second copy that could
                // diverge from what the dialog actually showed.
                TerminalInputDecision::RequiresConfirmation { .. } => {
                    let line_count = content.lines().count().max(1);
                    state.modal = Some(ModalContent::PasteConfirmation(PasteConfirmationModal {
                        target,
                        content,
                        line_count,
                        focus: PasteConfirmButton::Reject,
                    }));
                }
                TerminalInputDecision::Block { reason, .. } => {
                    // RFC-018 PR-018-D: only a real, `evaluate`-produced
                    // `Block` is `paste_blocked` -- `valid_paste_blocked`
                    // requires `outcome == Blocked`, and neither
                    // `RequiresConfirmation` (a real, deferred decision,
                    // now rendered into the dialog above rather than
                    // forced into blocking) nor `TooLarge` (a shell-level
                    // resource bound that never reached `evaluate` at
                    // all, so it has no `TerminalInputDecisionReason` to
                    // report) is one. Auditing either would misrepresent
                    // *why* nothing was written.
                    block_a_paste(state, project_id, target, reason);
                }
            }
        }
        Message::PathFieldPasteResolved(content) => {
            // Same "state changed enough during the round trip" silent
            // no-op precedent `TerminalPasteResolved` sets, checked with
            // the same [`path_field_is_showing`]
            // `handle_project_board_path_field_key` itself reads: the
            // field may have been dismissed (`Escape`) or already
            // submitted by the time this async read resolves.
            if !path_field_is_showing(state) {
                return Task::none();
            }
            if let Some(content) = content {
                push_to_path_field(state, &content);
            }
        }
        Message::OpenFolderBrowserButtonPressed => {
            open_folder_browser(state);
        }
        Message::FolderBrowserChooseCurrentDirectory => {
            choose_current_browsed_directory(state);
        }
        Message::ReopenRecentProjectRowPressed(project_id) => {
            reopen_recent_project(state, &project_id);
        }
        Message::SwitchActiveProjectTabPressed(project_id) => {
            switch_to_project_tab(state, &project_id);
        }
        Message::GoToProjectBoardTabPressed => {
            go_to_project_board(state);
        }
        Message::CloseProjectTabPressed(project_id) => {
            attempt_close_project_tab(state, project_id);
        }
        Message::Input(RoutedInput::FocusNext) => {
            state.focus = next_drawn_focus_zone(state.app_shell.route(), state.focus, true);
        }
        Message::Input(RoutedInput::FocusPrevious) => {
            state.focus = next_drawn_focus_zone(state.app_shell.route(), state.focus, false);
        }
        Message::ModalFocusNext => match state.modal.as_mut() {
            Some(ModalContent::LayerDemo { focus }) => *focus = focus.next(),
            Some(ModalContent::PasteConfirmation(modal)) => modal.focus = modal.focus.next(),
            Some(ModalContent::ExternalChange(modal)) => modal.focus = modal.focus.next(),
            Some(ModalContent::Approval(dialog)) => dialog.focus = dialog.focus.next(),
            Some(ModalContent::TrustGrant(modal)) => modal.focus = modal.focus.next(),
            Some(ModalContent::TranscriptPurge(modal)) => modal.focus = modal.focus.next(),
            Some(ModalContent::AuditPurge(modal)) => modal.focus = modal.focus.next(),
            // RFC-066 D3: a modal that opened `can_close: false` has no `Close` to
            // cycle to -- focus stays put (there is only `Cancel` to be on, and it
            // already is).
            Some(ModalContent::ProjectClose(modal)) if modal.can_close => {
                modal.focus = modal.focus.next()
            }
            Some(ModalContent::ProjectClose(_)) => {}
            Some(ModalContent::Quit(modal)) => modal.focus_next(),
            Some(ModalContent::ConfiguredProfileFirstUse(modal)) => {
                modal.focus = modal.focus.next()
            }
            Some(ModalContent::ConfigurationReload(modal)) => modal.focus = modal.focus.next(),
            // RFC-038 PR-038-C: nothing to focus -- a read-only surface,
            // not a dialog with buttons.
            Some(ModalContent::Help) => {}
            // RFC-038 PR-038-G: moves the highlighted row, clamped (not
            // wrapping) -- the same shape `handle_explorer_key` already
            // uses for the project explorer's own Up/Down, since this is
            // a list to move through, not a small Tab-cycled button set
            // like every other modal above.
            Some(ModalContent::FolderBrowser(modal)) => {
                let row_count = crate::surface::explorer::visible_browse_rows(&modal.scan).len();
                if row_count > 0 {
                    modal.highlight = (modal.highlight + 1).min(row_count - 1);
                }
            }
            // RFC-027 PR-027-C: the same clamped-list shape `FolderBrowser` already uses
            // just above -- a list of rows to move through, not a small button set.
            Some(ModalContent::RecoveryOffer(modal)) if !modal.items.is_empty() => {
                modal.highlight = (modal.highlight + 1).min(modal.items.len() - 1);
            }
            Some(ModalContent::RecoveryOffer(_)) => {}
            // RFC-083 T3: `Down` shows the next theme.
            Some(ModalContent::ThemePicker(_)) => theme_picker::focus_next(state),
            Some(ModalContent::Mimlys(_)) => mimlys::focus_next(state),
            None => {}
        },
        Message::ModalFocusPrevious => match state.modal.as_mut() {
            Some(ModalContent::LayerDemo { focus }) => *focus = focus.previous(),
            Some(ModalContent::PasteConfirmation(modal)) => modal.focus = modal.focus.previous(),
            Some(ModalContent::ExternalChange(modal)) => modal.focus = modal.focus.previous(),
            Some(ModalContent::Approval(dialog)) => dialog.focus = dialog.focus.previous(),
            Some(ModalContent::TrustGrant(modal)) => modal.focus = modal.focus.previous(),
            Some(ModalContent::TranscriptPurge(modal)) => modal.focus = modal.focus.previous(),
            Some(ModalContent::AuditPurge(modal)) => modal.focus = modal.focus.previous(),
            // RFC-066 D3: same reasoning as `ModalFocusNext` above -- no `Close` to
            // cycle to while `can_close` is `false`.
            Some(ModalContent::ProjectClose(modal)) if modal.can_close => {
                modal.focus = modal.focus.previous()
            }
            Some(ModalContent::ProjectClose(_)) => {}
            Some(ModalContent::Quit(modal)) => modal.focus_previous(),
            Some(ModalContent::ConfiguredProfileFirstUse(modal)) => {
                modal.focus = modal.focus.previous()
            }
            Some(ModalContent::ConfigurationReload(modal)) => modal.focus = modal.focus.previous(),
            Some(ModalContent::Help) => {}
            Some(ModalContent::FolderBrowser(modal)) => {
                modal.highlight = modal.highlight.saturating_sub(1);
            }
            Some(ModalContent::RecoveryOffer(modal)) => {
                modal.highlight = modal.highlight.saturating_sub(1);
            }
            Some(ModalContent::ThemePicker(_)) => theme_picker::focus_previous(state),
            Some(ModalContent::Mimlys(_)) => mimlys::focus_previous(state),
            None => {}
        },
        // RFC-018 PR-018-C: the layer-demo placeholder still has no
        // decision to record (RFC-022's real dialogs own that). The
        // paste dialog does: `ModalActivate` writes real bytes through
        // `write_terminal_input` -- PR-018-B's one ingress, not a new
        // one -- only when focus is on `Accept`; any other focus, or
        // `ModalDismiss` (Escape) regardless of focus, closes the modal
        // without writing anything. Escape defaulting to "not pasting"
        // holds structurally: `ModalDismiss`'s arm never touches the
        // write path at all, for either modal kind.
        Message::ModalScroll(key) => {
            // RFC-081 work order, 743: only a modal without a highlighted list.
            // In the folder browser and the recovery offer these four keys stay
            // unmapped: scrolling a list away from its highlight would let
            // `Enter` act on a row the user cannot see.
            if state.modal.as_ref().is_some_and(modal_scrolls_by_keys) {
                state.modal_scroll_request = Some(key);
            }
        }
        Message::ModalActivate => {
            if matches!(state.modal, Some(ModalContent::Quit(_))) {
                return activate_quit_dialog(state);
            }
            // RFC-082 slice A: the mimlys dialogs may start work on a thread, so they return a
            // `Task` too.
            if matches!(state.modal, Some(ModalContent::Mimlys(_))) {
                return mimlys::activate(state);
            }
            activate_current_modal(state)
        }
        // RFC-081: the window close, as a decision of its own. Each returns: the quit's steps
        // end in a `Task` (the sweep, then the exit).
        Message::WindowCloseRequested(_) | Message::QuitRequested => {
            return begin_quit_request(state);
        }
        Message::QuitDialogQuitPressed => {
            if let Some(ModalContent::Quit(modal)) = state.modal.as_mut() {
                modal.focus_quit();
            }
            return activate_quit_dialog(state);
        }
        Message::QuitSweepFinished(detail) => return finish_quit_sweep(state, detail),
        Message::PasteConfirmAcceptPressed => {
            if let Some(ModalContent::PasteConfirmation(modal)) = state.modal.as_mut() {
                modal.focus = PasteConfirmButton::Accept;
            }
            activate_current_modal(state);
        }
        Message::ExternalChangeReloadPressed => {
            if let Some(ModalContent::ExternalChange(modal)) = state.modal.as_mut() {
                modal.focus = ExternalChangeButton::Reload;
            }
            activate_current_modal(state);
        }
        Message::ApprovalApproveOncePressed => {
            if let Some(ModalContent::Approval(dialog)) = state.modal.as_mut() {
                dialog.focus = ApprovalDialogButton::ApproveOnce;
            }
            activate_current_modal(state);
        }
        Message::ApprovalRejectPressed => {
            if let Some(ModalContent::Approval(dialog)) = state.modal.as_mut() {
                dialog.focus = ApprovalDialogButton::Reject;
            }
            activate_current_modal(state);
        }
        Message::TrustGrantGrantPressed => {
            if let Some(ModalContent::TrustGrant(modal)) = state.modal.as_mut() {
                modal.focus = TrustGrantButton::Grant;
            }
            activate_current_modal(state);
        }
        Message::TranscriptPurgePressed => {
            if let Some(ModalContent::TranscriptPurge(modal)) = state.modal.as_mut() {
                modal.focus = TranscriptPurgeButton::Purge;
            }
            activate_current_modal(state);
        }
        Message::AuditPurgePressed => {
            if let Some(ModalContent::AuditPurge(modal)) = state.modal.as_mut() {
                modal.focus = AuditPurgeButton::Purge;
            }
            activate_current_modal(state);
        }
        // RFC-045 PR-045-C: both follow `TrustGrantGrantPressed`'s exact
        // shape -- set focus to the committing button, then run the one
        // shared decision path, so a mouse decision and a keyboard
        // decision are never two copies of the same logic.
        Message::ConfiguredProfileLaunchPressed => {
            if let Some(ModalContent::ConfiguredProfileFirstUse(modal)) = state.modal.as_mut() {
                modal.focus = ConfiguredProfileButton::Launch;
            }
            activate_current_modal(state);
        }
        Message::ConfigurationReloadApplyPressed => {
            if let Some(ModalContent::ConfigurationReload(modal)) = state.modal.as_mut() {
                modal.focus = ConfiguredProfileButton::Launch;
            }
            activate_current_modal(state);
        }
        Message::ProjectCloseClosePressed => {
            if let Some(ModalContent::ProjectClose(modal)) = state.modal.as_mut() {
                modal.focus = ProjectCloseButton::Close;
            }
            activate_current_modal(state);
        }
        Message::FolderBrowserRowPressed(index) => {
            if let Some(ModalContent::FolderBrowser(modal)) = state.modal.as_mut() {
                modal.highlight = index;
            }
            activate_current_modal(state);
        }
        Message::RecoveryOfferRowPressed(index) => {
            if let Some(ModalContent::RecoveryOffer(modal)) = state.modal.as_mut() {
                modal.highlight = index;
            }
            activate_current_modal(state);
        }
        Message::SystemThemeReply(mode) => system_theme::reply(state, mode),
        Message::SystemThemeChanged(mode) => system_theme::changed(state, mode),
        Message::ThemePickerRowPressed(index) => theme_picker::row_pressed(state, index),
        // RFC-082 slice A, Part 1 (review 772).
        Message::MimlysStartButtonPressed => return mimlys::begin_start(state),
        Message::OpenMimlysButtonPressed => open_mimlys(state),
        Message::MimlysRowPressed(index) => mimlys::row_pressed(state, index),
        Message::MimlysConfirmRunPressed => {
            if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
                && let mimlys::MimlysModal::Confirm { focus } = modal.as_mut()
            {
                *focus = mimlys::ConfirmFocus::Run;
            }
            return mimlys::activate(state);
        }
        Message::MimlysStartSubmitPressed => {
            if let Some(ModalContent::Mimlys(modal)) = state.modal.as_mut()
                && let mimlys::MimlysModal::Start { focus, .. } = modal.as_mut()
            {
                *focus = mimlys::StartFocus::Start;
            }
            return mimlys::activate(state);
        }
        Message::MimlysCopyPressed(index) => return mimlys::copy_pressed(state, index),
        Message::MimlysDecisionPressed(decision, approval) => {
            return mimlys::decision_pressed(state, decision, approval);
        }
        Message::MimlysText(typed) => mimlys::push_text(state, &typed),
        Message::MimlysBackspace => mimlys::backspace(state),
        Message::MimlysPaste => {
            if mimlys::modal_takes_text(state) {
                return iced::clipboard::read().map(Message::MimlysPasteResolved);
            }
        }
        Message::MimlysPasteResolved(content) => mimlys::paste_resolved(state, content),
        Message::MimlysTick => return mimlys::tick(state),
        Message::MimlysPreflightFinished(done) => return mimlys::preflight_finished(state, done),
        Message::MimlysStartFinished(done) => return mimlys::start_finished(state, done),
        Message::MimlysPollFinished(done) => mimlys::poll_finished(state, done),
        Message::MimlysDecisionDaemonChecked(done) => {
            return mimlys::decision_daemon_checked(state, done);
        }
        Message::MimlysDecisionFinished(done) => mimlys::decision_finished(state, done),
        Message::ThemePickerKeepPressed => {
            if matches!(state.modal, Some(ModalContent::ThemePicker(_))) {
                activate_current_modal(state);
            }
        }
        Message::ToggleProjectModeButtonPressed => toggle_active_project_mode(state),
        Message::LaunchTerminalButtonPressed => launch_terminal_in_active_project(state),
        Message::TerminalSessionPressed(terminal_id) => {
            show_terminal_session(state, &terminal_id);
        }
        Message::SaveActiveDocumentButtonPressed => save_active_document_button_pressed(state),
        Message::ReloadActiveDocumentButtonPressed => {
            open_external_change_dialog_for_active_document(state)
        }
        Message::SaveAllDocumentsButtonPressed => save_all_documents_button_pressed(state),
        Message::LaunchAgentRunButtonPressed => launch_agent_run_in_active_project(state),
        Message::OpenCurrentAgentRunDetailButtonPressed => open_current_agent_run_detail(state),
        Message::OpenApprovalHistoryButtonPressed => open_approval_history(state),
        Message::OpenTrustSettingsButtonPressed => open_trust_settings(state),
        Message::OpenHelpButtonPressed => open_help(state),
        Message::OpenDiffReviewButtonPressed => open_diff_review(state),
        Message::OpenAuditViewButtonPressed => open_audit_view(state),
        Message::CycleInterfaceScaleButtonPressed => cycle_interface_scale_button_pressed(state),
        Message::ResetInterfaceScaleButtonPressed => reset_interface_scale_button_pressed(state),
        Message::AuditViewCycleFamilyPressed => audit_view::cycle_family(state),
        Message::AuditViewCycleOutcomePressed => audit_view::cycle_outcome(state),
        Message::AuditViewCycleProjectPressed => audit_view::cycle_project(state),
        Message::AuditViewClearFiltersPressed => audit_view::clear_filters(state),
        Message::AuditViewLoadMorePressed => audit_view::load_more(state),
        Message::AuditViewShowOperationPressed(operation_id) => {
            audit_view::show_operation(state, operation_id)
        }
        Message::ChangeReviewFileRowPressed(path) => select_change_review_file(state, path),
        Message::ChangeReviewDecisionButtonPressed(decision) => {
            record_change_review_decision(state, decision)
        }
        Message::RunReportClassifyPressed(classification) => {
            run_report::classify(state, classification)
        }
        Message::RunReportOpenFieldPressed(kind) => run_report::open_field(state, kind),
        Message::RunReportFieldSubmitPressed => run_report::field_submit(state),
        Message::RunReportFieldCancelPressed => run_report::field_cancel(state),
        Message::RunReportFieldPasteResolved(content) => {
            run_report::field_paste_resolved(state, content)
        }
        Message::ModalDismiss => {
            // RFC-081 D2, D6: `Escape` always cancels the quit question, and does nothing while
            // the sweep runs.
            if matches!(state.modal, Some(ModalContent::Quit(_))) {
                return dismiss_quit_dialog(state);
            }
            // RFC-039 PR-039-C: Escape on a `ProjectClose` dialog is a
            // real decision too (`safe_close_decision`'s `Cancelled`),
            // the one departure from every other modal's own "Escape
            // closes without consequence" shape -- so this arm has to
            // inspect what was open, not blindly discard it the way the
            // plain `= None` below still correctly does for every other
            // variant.
            //
            // RFC-066 D10: when the modal opened `can_close: false`, nothing was ever
            // offered for the user to decline -- the assessment already blocked the
            // close before this dialog existed. Escape on that modal records `Blocked`,
            // not `Cancelled`.
            // RFC-083 T3: `Escape` puts the `Theme` in force back, whole, before the picker closes.
            theme_picker::dismiss(state);
            if let Some(ModalContent::ProjectClose(modal)) = state.modal.take() {
                if modal.can_close {
                    record_project_close_cancelled(state, &modal.project_id);
                } else {
                    record_project_close_blocked_up_front(state, &modal.project_id);
                }
            }
            // RFC-022 PR-022-E, response 227: re-evaluate on every modal
            // close, not only this dialog's own -- dismissing the paste
            // dialog can free the slot a queued Destructive proposal for
            // the active project has been waiting on. `evaluate_promotion`
            // itself is a no-op if nothing qualifies.
            evaluate_promotion(state);
        }
        Message::MeasuredKey(sent_at) => {
            if let Some(measurement) = state.measurement.as_mut() {
                measurement.record_input(sent_at);
            }
            state.typing_doc.push('x');
        }
        Message::MeasurementTick => {
            if state.measurement.as_ref().is_some_and(Measurement::is_done) {
                // Response 155 item 3 / response 156: printed once,
                // right before exit, rather than left to accumulate
                // unread -- the same "ad hoc, computed externally"
                // evidence convention every other measurement figure
                // here already uses (no percentile computation lives in
                // this binary either). `bytes_read_total` paired with
                // `elapsed_secs` is the precondition check: divide the
                // two externally to get observed in-app throughput, and
                // compare against the flood script's own standalone
                // throughput -- if far lower, the flood never reached
                // rate inside the application and the run is void.
                if let (Some(pane), Some(measurement)) =
                    (state.terminal_panes.first(), state.measurement.as_ref())
                {
                    // RFC-017 Amendment 1, PR-A1-C: `dropped_bytes_total`
                    // no longer appears here -- the field it read was
                    // dead state since PR-A1-B (nothing incremented it
                    // once `poll()` stopped calling
                    // `read_available_bounded_for`), and this slice
                    // removes that function entirely, so there is no
                    // code left anywhere that could ever produce a
                    // non-zero count. Removed rather than kept printing
                    // a permanent, structurally-guaranteed `0`.
                    eprintln!(
                        "terminal_flood bytes_read_total {} elapsed_secs {:.3}",
                        pane.bytes_read_total(),
                        measurement.elapsed().as_secs_f64(),
                    );
                }
                std::process::exit(0);
            }
        }
        Message::MeasurementFrame(at) => {
            if let Some(measurement) = state.measurement.as_mut() {
                measurement.record_startup_frame(at);
                if measurement.is_done() {
                    std::process::exit(0);
                }
            }
        }
        Message::MeasuredModeSwitch(sent_at) => {
            if let Some(measurement) = state.measurement.as_mut() {
                measurement.record_input(sent_at);
            }
            // The real command a `Ctrl+Alt+M` press would dispatch --
            // measuring the actual state mutation and the view rebuild
            // it causes, not a synthetic stand-in. Requires a real
            // active project (see `pr-015-e-mode-switching.md`'s C4
            // section); a measurement run without one records real,
            // if uninformative, ~0-cost samples rather than panicking.
            state
                .app_shell
                .dispatch(tekstide_core::command::AppCommand::ToggleActiveProjectMode);
        }
        Message::MeasuredTerminalInput(sent_at) => {
            // Response 154 Finding 1: `record_input` must come *after*
            // `write_input`, not before -- the interval it computes is
            // supposed to span this message's own work. Recording first
            // measured only iced's event-to-update dispatch latency (the
            // same quantity `Typing` already measures), with the write
            // itself silently excluded. The real `write_input` call is
            // the one a routed keystroke would eventually make --
            // bypassing only the `TextStream`/routing-target lookup
            // step, the same kind of bypass `MeasuredModeSwitch` already
            // established. `launch_measurement_terminal_pane` guarantees
            // exactly one pane exists whenever this criterion is active;
            // a measurement run somehow missing one records real, if
            // uninformative, samples against nothing rather than
            // panicking, matching `MeasuredModeSwitch`'s own "no active
            // project" fallback.
            // RFC-017 Amendment 1, PR-A1-D, response 209's required fix:
            // write a fresh, never-reused marker to the pty instead of
            // the bare `MEASURED_KEY_CHARACTER` -- `check_echo_visible`
            // (called from `handle_terminal_woke` on this pane's next
            // real wake) looks for *this* marker's own first appearance,
            // immune to the redraw-duplication finding a bare repeated
            // character's occurrence count was vulnerable to. See
            // `Measurement::next_echo_marker`'s own doc.
            let marker = state
                .measurement
                .as_mut()
                .map(measurement::Measurement::next_echo_marker);
            if let Some(pane) = state.terminal_panes.first_mut() {
                let bytes = marker
                    .as_deref()
                    .unwrap_or(measurement::MEASURED_KEY_CHARACTER);
                pane.write_input(bytes.as_bytes());
            }
            if let Some(measurement) = state.measurement.as_mut() {
                if let Some(marker) = marker {
                    measurement.note_measured_send(sent_at, marker);
                }
                measurement.record_input(sent_at);
            }
        }
        Message::TerminalWoke(terminal_id) => {
            handle_terminal_woke(state, &terminal_id);
        }
        Message::WindowOpened(window_id) => {
            state.window_id = Some(window_id);
            // RFC-081 D7: `winit` has built its default menu before any event reaches here.
            #[cfg(target_os = "macos")]
            install_quit_menu();
        }
        Message::FirstFramePresented => {
            // Review 650 round 3: a one-line, always-on readiness signal a CI step can wait
            // on instead of a fixed sleep or a before/after screenshot comparison (either of
            // which can be fooled by something unrelated changing on screen -- a Dock
            // animation, a clock tick).
            //
            // Review 650 round 4: the check and the set live in the same handler, and the
            // print is gated on the check, not merely the set -- `iced`'s own `frames()`
            // subscription does not stop as sharply as `subscription`'s own code reads
            // (confirmed live: `TEKSTIDE_FIRST_FRAME_PRESENTED` appeared twice in one real
            // run, the one in-flight tick that was already queued when the first one flipped
            // this flag). A startup trace line that announces the *first* frame twice would
            // mislead a reader the same way any other user-visible text that overclaims does;
            // this guard is what makes "first" true regardless of how many ticks `frames()`
            // delivers after the flag is set.
            if state.first_frame_reported {
                return Task::none();
            }
            state.first_frame_reported = true;
            eprintln!("TEKSTIDE_FIRST_FRAME_PRESENTED");
        }
        // RFC-058 D9: best-effort, and worded by construction rather than
        // by care at each call site -- `request_user_attention` never
        // claims the window was raised, switched to, or focused (there is
        // no `Task` here that could say so even if someone tried); on a
        // platform where it does nothing (Wayland's own `gain_focus` is
        // "Unsupported" there, per winit's own documentation -- this
        // function is the one that *does* work), the compositor's own
        // silence is the only difference, never a wrong claim from this
        // process. `None` (no window learned yet) is a silent no-op, the
        // same degradation every other `state.window_id`-dependent path
        // would have.
        Message::ProjectAttentionRequested => {
            return match state.window_id {
                Some(window_id) => iced::window::request_user_attention(
                    window_id,
                    Some(iced::window::UserAttention::Informational),
                ),
                None => Task::none(),
            };
        }
        Message::GitSummaryComputed {
            project_id,
            summary,
        } => {
            if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
                project.set_git_summary(summary);
            }
        }
        Message::ApprovalPollTick => {
            poll_approval_channels(state);
        }
        Message::RunRecordTick => {
            persist_agent_run_records(&mut state.app_shell);
        }
        Message::RecoveryPersistTick => {
            persist_recovery_records(state);
        }
        Message::OpenApprovalHistoryEntry(approval_id) => {
            open_approval_history_entry(state, &approval_id);
        }
        Message::PanesRegionMeasured(size) => {
            state.panes_region = Some(size);
            apply_terminal_geometry(state);
        }
        Message::ExplorerScanFinished {
            project_id,
            completed,
        } => {
            if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
                project.apply_explorer_scan(completed);
            }
            reconcile_project_watch(state, &project_id);
            settle_explorer_highlight(state);
        }
        Message::ProjectWatchNotice {
            project_id,
            generation,
            notice,
        } => {
            record_project_watch_notice(state, &project_id, generation, notice);
        }
        Message::WatchDrainTick => {
            drain_project_watches(state);
        }
        Message::ExplorerViewportMeasured(size) => {
            state.explorer_viewport = Some(size);
            settle_explorer_highlight(state);
        }
        Message::EditorViewportMeasured(size) => {
            state.editor_viewport = Some(size);
            settle_editor_viewport(state);
        }
        Message::OpenTrustGrantDialog => {
            open_trust_grant_dialog(state);
        }
        Message::RevokeWorkspaceTrust => {
            revoke_workspace_trust(state);
        }
        Message::ToggleTranscriptCaptureDeclined => {
            toggle_transcript_capture_declined(state);
        }
        Message::OpenTranscriptPurgeDialog => {
            open_transcript_purge_dialog(state);
        }
        Message::OpenAuditPurgeDialog(target) => {
            audit_view::open_purge_dialog(state, target);
        }
    }
    Task::none()
}

/// The width/height of the region `terminal_workspace_view` gives the
/// panes, or `None` until the layout engine has produced one (see
/// `state.panes_region`). The one function both [`apply_terminal_geometry`]
/// (`update()`, real I/O) and [`terminal_workspace_view`] (`view()`, the
/// split decision) call.
///
/// RFC-053 D3: this **reads** a size; it no longer computes one. It used to
/// subtract seven named constants (top bar, status bar, sidebar, paddings,
/// spacing, session bar) from the window size, and every constant was a
/// claim about how tall or wide something renders that nothing checked. The
/// status bar wraps to three lines at 520px, the top bar had become three
/// rows, and two rows of the workspace were never in the formula -- so a
/// terminal was sized for space it did not have. The layout engine already
/// knows the answer; [`crate::surface::frame::MeasureSize`] hands it over.
fn terminal_workspace_content_size(state: &State) -> Option<(f32, f32)> {
    state
        .panes_region
        .map(|region| (region.width, region.height))
}

/// Terminal resize handoff: the single point where a computed window
/// geometry becomes a real PTY resize. Applies the same computed
/// `(rows, cols)` to **every** tracked pane, visible or hidden
/// (`state.terminal_panes`, not just the currently-shown slots) --
/// response 242: "a computed size needs no measurement, so a hidden pane
/// can be sized on the same basis as a visible one." `TerminalPane::resize`
/// is itself a no-op when the clamped size is unchanged, which is the
/// resize-storm bound this handoff's review gate asks for.
///
/// Called from `Message::PanesRegionMeasured`'s handler and from both
/// production pane-launch call sites (`attempt_terminal_launch`,
/// `attempt_agent_run_launch_with_profile`), right after the new pane is
/// pushed -- a pane launched after the region is already known is sized at
/// launch, not left at the `ROWS`/`COLS` default until the next resize
/// (response 243). A `None` region (before the first layout that contains
/// one) makes this a no-op, and the pane self-corrects the moment the
/// region is measured.
fn apply_terminal_geometry(state: &mut State) {
    let Some((panes_width, panes_height)) = terminal_workspace_content_size(state) else {
        return;
    };
    let font_size = state.theme.font_size_body();

    let per_pane_width = match crate::surface::terminal::layout_class_for(panes_width, font_size) {
        tekstide_core::navigation::TerminalLayoutClass::Wide => {
            (panes_width - crate::surface::terminal::PANE_GAP_PX) / 2.0
        }
        tekstide_core::navigation::TerminalLayoutClass::Narrow => panes_width,
    };

    let (cols, rows) =
        crate::surface::terminal::pane_dimensions_for_area(per_pane_width, panes_height, font_size);

    for pane in &mut state.terminal_panes {
        let _ = pane.resize(rows, cols);
    }
}

/// RFC-017 Amendment 1, PR-A1-C: the per-pane replacement for the old
/// tick handler's loop body. Same two-pass shape the tick handler
/// already used and for the same reason (pass 1 touches only
/// `state.terminal_panes` -- `check_exit`/`poll`, no `tekstide-core`
/// access; pass 2, factored into [`record_terminal_exit`], only touches
/// `state.app_shell` -- the status transition, slot release, audit
/// write -- avoiding a simultaneous `&state.app_shell` and
/// `&mut state.terminal_panes` borrow), just scoped to the one pane this
/// wake named instead of iterating every tracked pane on a fixed
/// schedule. Exit detection stays folded into the same handler that
/// polls, per the terminal-launch-UX handoff's own reasoning -- "wire it
/// into the existing poll path... which is where a non-blocking exit
/// check belongs" -- unchanged by moving from a tick to a wake.
fn handle_terminal_woke(state: &mut State, terminal_id: &tekstide_core::domain::TerminalId) {
    let already_exited = terminal_already_exited(state, terminal_id);
    if already_exited {
        // Already reflected in core -- "stop polling that pane's PTY."
        return;
    }

    let Some(pane) = state
        .terminal_panes
        .iter_mut()
        .find(|pane| pane.terminal_id() == terminal_id)
    else {
        // The pane this wake named closed between the wake firing and
        // this message reaching `update` -- nothing left to poll.
        return;
    };

    if let Some(outcome) = pane.check_exit() {
        record_terminal_exit(state, terminal_id.clone(), outcome);
        return;
    }

    // Response 156's discriminator: this handler's own wall time (the
    // PTY read plus VTE parse) -- unlike `record_input`'s figure, this
    // does not itself need a quiet machine to be informative.
    let started = std::time::Instant::now();
    pane.poll();
    if let Some(measurement) = state.measurement.as_mut() {
        measurement.record_tick_handler(started.elapsed(), pane.bytes_read_total());
        // RFC-017 Amendment 1, PR-A1-D: this wake may be the one
        // carrying a `MeasuredTerminalInput` send's own echo --
        // `Message::TerminalWoke` cannot say so itself (deliberately, by
        // response 205's design), so this checks the grid directly.
        // Gated on `should_check_echo`, not called unconditionally --
        // see that method's own doc for why "only while pending" alone
        // was still not enough under a real flood.
        if measurement.should_check_echo() {
            measurement.check_echo_visible(&pane.rendered_text());
        }
    }
}

/// Whether core already reflects `terminal_id` as exited or failed -- the signal to stop polling
/// that pane's PTY.
///
/// **Review 754, round 2, B: read in the project that owns the terminal, not the one on screen.**
/// A pane outlives a project switch, so a terminal of a background project wakes too; reading
/// only the active project's sessions never found it, so it was never recognised as already
/// ended and its PTY was polled on every wake. Factored out of [`handle_terminal_woke`] so a test
/// can fail when this one change alone is reverted.
fn terminal_already_exited(state: &State, terminal_id: &tekstide_core::domain::TerminalId) -> bool {
    let all_projects = state.app_shell.state().projects();
    all_projects
        .iter()
        .flat_map(tekstide_core::project::ProjectSession::terminal_sessions)
        .any(|session| {
            session.id == *terminal_id
                && matches!(
                    session.status(),
                    tekstide_core::domain::TerminalStatus::Exited
                        | tekstide_core::domain::TerminalStatus::Failed
                )
        })
}

/// The exit-recording half of [`handle_terminal_woke`], factored out so
/// it can be called for the one terminal a single wake found exited,
/// without needing the old tick handler's `Vec` of possibly several.
fn record_terminal_exit(
    state: &mut State,
    terminal_id: tekstide_core::domain::TerminalId,
    outcome: tekstide_core::runtime::terminal::TerminationOutcome,
) {
    // Review 754, item 2: **an exit is handled for the project that owns the terminal, whichever
    // project is on screen.** This used to take the *active* project's id and look for the owning
    // run only there, so a run in a background project was never marked ended, its change
    // detection never ran, and the Git refresh went to the project on screen instead. A terminal
    // no open project owns has nothing to record, and is no longer recorded against the active
    // project by mistake.
    let Some(project_id) = project_owning_terminal(state, &terminal_id) else {
        return;
    };
    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);

    // change-detection-wiring handoff, Slice C (D3): exit is the
    // completion trigger, but only for a terminal an `AgentRun` actually
    // owns -- a plain terminal (`Ctrl+Alt+T`) keeps the exact behaviour
    // in the `else` branch below, unchanged. Read fresh rather than
    // cached, the same discipline every other post-launch fact in this
    // module already follows.
    let owning_agent_run_id = state
        .app_shell
        .state()
        .project(&project_id)
        .and_then(|project| {
            project
                .agent_runs()
                .iter()
                .find(|run| run.terminal_id.as_ref() == Some(&terminal_id))
        })
        .map(|run| run.id.clone());

    if let Some(agent_run_id) = owning_agent_run_id {
        // `apply_agent_terminal_outcome` marks the terminal exited *and*
        // transitions the run's own status together, so the two facts
        // cannot land out of step with each other the way calling
        // `mark_terminal_exited` and a separate status transition
        // sequentially could.
        apply_agent_terminal_outcome_and_record(
            state,
            &project_id,
            &agent_run_id,
            &terminal_id,
            &outcome,
            &mut audit_store,
        );
        attempt_generated_change_detection(state, &project_id, &agent_run_id);
    } else {
        // `mark_terminal_exited` always transitions to `Exited` and records
        // the real exit code; any other outcome (signalled, or an ambiguous
        // `Failed`/`OrphanedUnknown` shape `try_wait` cannot itself produce
        // here) transitions to `Failed` via the more general status API
        // instead -- "the session bar stops lying" either way, best-effort
        // past this point for the same reason `launch_terminal`'s own
        // post-registration steps are.
        //
        // **2026-11-10: `CommittedToExit` pulled out of this match's own
        // wildcard on purpose, not left for it to catch silently.** The
        // session bar renders `TerminalStatus::Failed` as the literal word
        // "failed" (`session_bar.rs`) -- showing that for a process that
        // has committed to exiting, not errored, is the exact lie this
        // variant exists to stop. `Terminating` was considered and
        // rejected: `terminal_status_is_active` counts it as live, and
        // this pane is about to be dropped from `state.terminal_panes`
        // with nothing left to ever move it past `Terminating` again --
        // a status that can never be observed moving is worse than an
        // imprecise but *resting* one. Routed through the same
        // no-exit-code path `Exited`'s own arm already proves safe
        // (`mark_terminal_exited(.., None)`), the identical shape
        // `TerminatedBySignal`/`KilledAfterTimeout` get at the
        // agent-run-owned call site (`session.rs`) -- this branch has no
        // agent-run status to also decide, so there is nothing further
        // to choose here.
        //
        // **Review 668: the wildcard itself is gone, not only this
        // variant's share of it.** A `_ =>` here would have stayed
        // unreached by the compiler's own exhaustiveness check for any
        // future variant, which is the exact failure mode this enum
        // staying non-`#[non_exhaustive]` exists to catch -- the two
        // sites below are the ones that check found open. Written out as
        // `TerminatedBySignal | KilledAfterTimeout | OrphanedUnknown |
        // Failed`, the same four cases the old wildcard covered, same
        // grouping, so the next new variant fails to compile here instead
        // of silently rendering as "failed."
        // Review 754, item 2: addressed to the owning project (`project_mut`), not to whichever
        // project is active -- `AppState::mark_terminal_exited` and
        // `AppState::transition_terminal_status` are active-project-only wrappers.
        if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
            let _ = match &outcome {
                tekstide_core::runtime::terminal::TerminationOutcome::Exited { exit_status } => {
                    project.mark_terminal_exited(&terminal_id, Some(*exit_status))
                }
                tekstide_core::runtime::terminal::TerminationOutcome::CommittedToExit {
                    ..
                } => project.mark_terminal_exited(&terminal_id, None),
                tekstide_core::runtime::terminal::TerminationOutcome::TerminatedBySignal {
                    ..
                }
                | tekstide_core::runtime::terminal::TerminationOutcome::KilledAfterTimeout {
                    ..
                }
                | tekstide_core::runtime::terminal::TerminationOutcome::OrphanedUnknown {
                    ..
                }
                | tekstide_core::runtime::terminal::TerminationOutcome::Failed { .. } => project
                    .transition_terminal_status(
                        &terminal_id,
                        tekstide_core::domain::TerminalStatus::Failed,
                    ),
            };
        }
        // RFC-030 PR-030-B, review 411 R-a: a plain terminal is still a
        // managed process the application launched, with its own audit
        // record (`record_plain_terminal_terminated`, below) -- review
        // 410's ruling was "a managed process belonging to that project
        // ends", not "an agent run ends", and the book already claims
        // this trigger for *any* process Tekstide launched. The agent-run
        // branch above triggers via `apply_agent_terminal_outcome_and_record`;
        // this was the gap.
        trigger_git_summary_refresh(&mut state.app_shell, &project_id);
    }

    if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
        let _ = project
            .assign_terminal_visible_slot(&terminal_id, tekstide_core::domain::VisibleSlot::Hidden);
    }
    if let Some(store) = audit_store.as_mut() {
        let _ = tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
            .record_plain_terminal_terminated(project_id, terminal_id, &outcome);
    }
}

/// Review 754, item 2: the open project that owns `terminal_id`, found by the terminal's id across
/// every open project -- never "the active project". A terminal's pane outlives a project switch,
/// so its exit can arrive while another project is on screen.
fn project_owning_terminal(
    state: &State,
    terminal_id: &tekstide_core::domain::TerminalId,
) -> Option<tekstide_core::project::ProjectId> {
    state
        .app_shell
        .state()
        .projects()
        .iter()
        .find(|project| project.terminal_session(terminal_id).is_some())
        .map(|project| project.id().clone())
}

/// change-detection-wiring handoff, Slice C: the completion half of the
/// wiring -- runs generated-change detection against the baseline
/// captured at launch (`state.agent_run_change_baselines`, populated by
/// `attempt_agent_run_launch_with_profile`), and calls
/// `add_detected_generated_change_set` for real when there is one to
/// create. Best-effort past this point, the same discipline
/// `record_terminal_exit` already follows for everything after a
/// terminal's exit is recorded: a missing baseline (this run's terminal
/// exited before launch finished capturing one, a `None` active
/// project, or detection already ran once for this run) is not an
/// error, just nothing further to do.
///
/// Makes a real `ChangeSet` buildable in production, and -- as of
/// RFC-041 PR-041-A -- keeps what content preview needs alongside it.
/// RFC-020's own change review surface (`Ctrl+Alt+D`) has rendered this
/// function's metadata output since `0.13.0`; RFC-041 is what makes the
/// same run's *content* reachable from that surface too.
///
/// **D2**: always records `detected.status` in
/// `state.agent_run_change_detection_status`, whether or not a
/// `ChangeSet` results -- a truncated or failed scan must stay
/// distinguishable from a genuinely clean one (`Complete`, zero
/// changes), never collapse into the same "no `ChangeSet` for this run"
/// shape both currently produce in `project.change_sets()` alone.
///
/// **RFC-041 D1**: `detected` is moved into
/// `state.detected_changes_by_change_set`, keyed by the real
/// `ChangeSetId` `add_detected_generated_change_set` returns -- only
/// when a `ChangeSet` was actually created. A run whose detection
/// produced no `ChangeSet` (nothing changed, or the association was
/// ambiguous and validation still failed) has no id to key on and
/// nothing worth retaining; `detected` is simply dropped, the same
/// outcome as if this slice did not exist.
fn attempt_generated_change_detection(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
    agent_run_id: &tekstide_core::domain::AgentRunId,
) {
    let Some(baseline) = state.agent_run_change_baselines.remove(agent_run_id) else {
        return;
    };
    // Review 754, item 2: the project the run belongs to, named by the caller -- not the one on
    // screen. Detection scans *that* project's root and the change set is added to *that* project.
    let Some(project) = state.app_shell.state().project(project_id) else {
        return;
    };
    let detector =
        tekstide_core::project::GeneratedChangeDetector::new(generated_change_detection_policy());
    let detected = detector.detect_filesystem_changes(&project.root_location(), &baseline);
    state
        .agent_run_change_detection_status
        .insert(agent_run_id.clone(), detected.status);
    let change_set_id = state
        .app_shell
        .state_mut()
        .project_mut(project_id)
        .and_then(|project| {
            project
                .add_detected_generated_change_set(
                    &baseline,
                    &detected,
                    Some(agent_run_id),
                    "Filesystem changes detected after this run exited",
                )
                .ok()
                .flatten()
        });
    if let Some(change_set_id) = change_set_id {
        state
            .detected_changes_by_change_set
            .insert(change_set_id, detected);
    }
}

/// Terminal launch UX handoff: why a real launch was refused -- a typed
/// answer the shell can render, never a panic and never a silent no-op.
/// `SessionLimitExceeded` is the one the review gate names explicitly;
/// `Launch`/`Registration` cover the rarer, more mechanical failure
/// paths (the shell couldn't be spawned at all; registration failed for
/// a reason other than the limit -- structurally near-impossible today,
/// since [`launch_terminal`] only calls `attach_terminal_session` after
/// confirming there is an active project to own the session).
#[derive(Debug, Clone, PartialEq, Eq)]
enum TerminalLaunchRefusal {
    SessionLimitExceeded { limit: u32 },
    Launch(tekstide_core::runtime::terminal::TerminalLaunchError),
    Registration(tekstide_core::project::ProjectTerminalError),
}

/// A compile-time literal symbol, not the displayed word -- the words
/// live in `en.ftl`'s `terminal-launch-refused` select expression, the
/// same division of labour `session_bar::slot_symbol`/`route_symbol`
/// already use.
fn terminal_launch_refusal_symbol(refusal: &TerminalLaunchRefusal) -> &'static str {
    match refusal {
        TerminalLaunchRefusal::SessionLimitExceeded { .. } => "limit",
        TerminalLaunchRefusal::Launch(_) | TerminalLaunchRefusal::Registration(_) => "error",
    }
}

/// The one catalog lookup a refusal's full text takes -- factored out,
/// same reason `session_bar::entry_text` is, so a test can assert over
/// what actually renders rather than over the symbol name alone.
fn terminal_launch_refusal_text(catalog: &Catalog, refusal: &TerminalLaunchRefusal) -> String {
    let mut args =
        CatalogArgs::new().trusted_symbol("reason", terminal_launch_refusal_symbol(refusal));
    if let TerminalLaunchRefusal::SessionLimitExceeded { limit } = refusal {
        args = args.number("limit", *limit);
    }
    catalog.get_with_args("terminal-launch-refused", &args)
}

/// RFC-038 PR-038-A: `add_project_from_path`'s error, minus the raw path
/// it embeds in its own `Display` -- that path lives in
/// `state.path_field` already (the field the user is still looking at
/// and can correct), and rendering `error.to_string()` directly would
/// hand an un-escaped, un-bounded filesystem path straight to `text(...)`,
/// exactly what `what-a-path-field-must-not-trust.md` §1 says never to
/// do. This enum carries only *which kind* of refusal happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PathFieldError {
    DoesNotExist,
    NotDirectory,
    PermissionDenied,
    CannotReadFolder,
    SymlinkAmbiguous,
}

/// RFC-058 D8: `ProjectOpenOutcome::Blocked`, carried the same
/// path-free, display-safe way [`PathFieldError`] carries its own
/// validation failure -- `holder_pid` is the one field worth keeping
/// (a diagnostic, never rendered; see `project_open_blocked_notice`'s
/// own doc comment for why).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProjectOpenBlockedNotice {
    pub(crate) holder_pid: Option<u32>,
}

/// Review 517 Required 1: `holder_pid` needed a real consumer or it
/// should have been removed -- this is the one. The same non-fatal,
/// stderr-only shape `boot()`'s own crash-detection line already uses
/// for an informational fact nothing in the product renders: a real
/// diagnostic for whoever launched Tekstide from a terminal, never
/// user-facing text (D9 row 2 is about the rendered notice, which this
/// is not), and `None` (the holder could not be named) is simply silent
/// rather than printing a placeholder.
pub(crate) fn log_project_open_blocked(holder_pid: Option<u32>) {
    if let Some(pid) = holder_pid {
        eprintln!("tekstide: this project is already open and held by pid {pid}");
    }
}

impl PathFieldError {
    fn from_validation_error(
        error: &tekstide_core::project::root::ProjectRootValidationError,
    ) -> Self {
        use tekstide_core::project::root::ProjectRootValidationError as E;
        match error {
            E::DoesNotExist { .. } => Self::DoesNotExist,
            E::NotDirectory { .. } => Self::NotDirectory,
            E::PermissionDenied { .. } => Self::PermissionDenied,
            E::CannotReadFolder { .. } => Self::CannotReadFolder,
            E::SymlinkAmbiguous { .. } => Self::SymlinkAmbiguous,
        }
    }
}

/// A compile-time literal symbol, not the displayed word -- same
/// division of labour `terminal_launch_refusal_symbol` already uses.
fn path_field_error_symbol(error: PathFieldError) -> &'static str {
    match error {
        PathFieldError::DoesNotExist => "does-not-exist",
        PathFieldError::NotDirectory => "not-directory",
        PathFieldError::PermissionDenied => "permission-denied",
        PathFieldError::CannotReadFolder => "cannot-read-folder",
        PathFieldError::SymlinkAmbiguous => "symlink-ambiguous",
    }
}

/// The one catalog lookup a path-field failure's full text takes -- same
/// shape `terminal_launch_refusal_text` uses, so a test can assert over
/// what actually renders. `raw_path` is bounded and escaped here, at
/// render (`what-a-path-field-must-not-trust.md` §3), following RFC-023's
/// `bound_key_segment` in spirit -- truncate the **raw** chars first,
/// escape second -- but through `text_safety::quote_untrusted`'s single
/// canonical whole-string API rather than a second, hand-rolled escaping
/// call: `quote_untrusted` already does the escaping *and* the bidi
/// isolation this embedded value needs, and `escape_untrusted_chars`
/// alone would either skip isolation or (called in addition to
/// `quote_untrusted`) escape the same text twice for no benefit --
/// `what-a-path-field-must-not-trust.md` §3's "do not write a second
/// escaping routine" reading applies to *calling* the primitive twice,
/// not only to reimplementing it. Truncating before escaping (not
/// after) is still required: escaping expands (a marker is several
/// characters), so truncating post-escape could cut one in half.
const MAX_PATH_FIELD_ERROR_DISPLAY_CHARS: usize = 128;

/// A path as an error notice shows it: bounded to
/// [`MAX_PATH_FIELD_ERROR_DISPLAY_CHARS`] characters, then escaped as untrusted
/// text. Shared by the path field's error and the folder browser's notices, so
/// the two cannot disagree on how a path is shown.
fn bounded_quoted_path(raw_path: &str) -> tekstide_core::text_safety::DisplayText {
    let mut truncated: String = raw_path
        .chars()
        .take(MAX_PATH_FIELD_ERROR_DISPLAY_CHARS)
        .collect();
    if raw_path.chars().count() > MAX_PATH_FIELD_ERROR_DISPLAY_CHARS {
        truncated.push('\u{2026}');
    }
    tekstide_core::text_safety::quote_untrusted(&truncated)
}

/// 743 round 4: the folder browser's notice for a failed `Enter`, naming the
/// folder it failed **on** (the row's, not the current one), bounded and
/// escaped as `open_error`'s path is.
fn folder_browser_navigate_error_text(catalog: &Catalog, failed: &std::path::Path) -> String {
    let quoted = bounded_quoted_path(&failed.display().to_string());
    catalog.get_with_args(
        "browse-navigate-error",
        &CatalogArgs::new().untrusted("path", &quoted),
    )
}

fn path_field_error_text(catalog: &Catalog, raw_path: &str, error: PathFieldError) -> String {
    let quoted = bounded_quoted_path(raw_path);
    catalog.get_with_args(
        "project-board-path-field-error",
        &CatalogArgs::new()
            .trusted_symbol("reason", path_field_error_symbol(error))
            .untrusted("path", &quoted),
    )
}

/// The **one ingress** for creating and registering a real, PTY-backed
/// terminal session (RFC-017 PR-017-B/C's "no parallel construction
/// path" requirement, extended by the terminal-launch-UX handoff from
/// the filter/pane to session *creation* itself): [`launch_terminal_demo_panes`]'s
/// env-gated bootstrap and a real `Ctrl+Alt+T` press both call this same
/// function, never a second copy.
///
/// **`terminal_session_limit` is enforced in `tekstide-core`**
/// (`add_terminal_session`), not here -- this function's own pre-check
/// (below) exists only to avoid spawning a real process we already know
/// will be refused, not as the actual enforcement; `attach_terminal_session`'s
/// own check is what a caller cannot bypass by skipping this one.
///
/// On success: registers the session, transitions it `Starting` ->
/// `Running` (immediately -- a `TerminalPane::launch` success means the
/// shell has been spawned; leaving sessions at `Starting` forever, as
/// every launch path did before this handoff, is the same "session bar
/// stops lying" truthfulness gap `Exited` detection closes, just the
/// other end of it), assigns `target_slot`, and records a `Started`
/// `plain_terminal_observation` (best-effort, matching every other
/// producer call in this crate: an audit write failing must never fail
/// the terminal launch it observes).
#[allow(clippy::too_many_arguments)]
fn launch_terminal(
    app_shell: &mut ApplicationShell,
    project_id: tekstide_core::project::ProjectId,
    title: impl Into<String>,
    root: std::path::PathBuf,
    symlink_policy: tekstide_core::project::root::SymlinkPolicy,
    target_slot: tekstide_core::domain::VisibleSlot,
    audit_store: Option<&mut tekstide_core::audit::AuditStore>,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) -> Result<crate::surface::terminal::TerminalPane, TerminalLaunchRefusal> {
    if let Some(project) = app_shell.state().active_project()
        && let Some(limit) = notices::terminal_limit_reached(project)
    {
        return Err(TerminalLaunchRefusal::SessionLimitExceeded { limit });
    }

    let (pane, session) = crate::surface::terminal::TerminalPane::launch(
        project_id.clone(),
        title,
        root,
        std::path::PathBuf::from("/bin/sh"),
        symlink_policy,
    )
    .map_err(TerminalLaunchRefusal::Launch)?;
    let terminal_id = session.id.clone();
    app_shell
        .state_mut()
        .attach_terminal_session(session)
        .map_err(TerminalLaunchRefusal::Registration)?;
    // Best-effort past this point: the session is already attached and
    // real, so a `Running`/slot-assignment failure would be a
    // `tekstide-core` invariant this function cannot itself repair --
    // the pane is still returned, rendering something real rather than
    // discarding a live process over a bookkeeping mismatch.
    let _ = app_shell
        .state_mut()
        .transition_terminal_status(&terminal_id, tekstide_core::domain::TerminalStatus::Running);
    let _ = app_shell
        .state_mut()
        .assign_terminal_visible_slot(&terminal_id, target_slot);

    if let Some(store) = audit_store {
        let _ = tekstide_core::audit::AuditCoordinator::new(store, audit_health)
            .record_plain_terminal_started(project_id, terminal_id);
    }

    Ok(pane)
}

/// RFC-022 PR-022-D: `TerminalLaunchRefusal`'s sibling for `LaunchAgentRun`
/// -- a typed answer the shell can render, never a panic and never a
/// silent no-op. `RunLimitExceeded` mirrors `TerminalLaunchRefusal::SessionLimitExceeded`
/// exactly, for the same reason (see [`attempt_agent_run_launch`]'s own
/// doc comment on why its pre-check is not the real enforcement). The
/// other variants wrap the real `tekstide-core` error at the coarsest
/// boundary that still lets the renderer distinguish "no AI CLI found"
/// (`Validation`'s `ExecutableUnavailable` case -- the honest, common
/// first-run state per response 218) and "this project is untrusted"
/// (`Validation`'s `WorkspaceDiscoveryBlocked` case) from every other,
/// rarer failure.
#[derive(Debug, Clone, PartialEq, Eq)]
enum AgentRunLaunchRefusal {
    RunLimitExceeded {
        limit: u32,
    },
    /// The profile's executable could not be found. Carries what was
    /// looked for and where, taken from the profile itself at the one
    /// place the refusal is built, so the message can say what it wanted
    /// rather than only that something was missing -- a refusal that
    /// names what it wanted is an instruction, not a dead end
    /// (`onboarding-guides-assessment.md`, finding 1). Both are
    /// untrusted text (a configured profile chooses them) and are quoted
    /// before display.
    ExecutableNotFound {
        command: String,
        searched: Vec<std::path::PathBuf>,
    },
    Validation(tekstide_core::agent::AgentRunLaunchValidationError),
    PlanTransition(tekstide_core::domain::AgentRunTransitionError),
    Runtime(tekstide_core::project::ProjectAgentRuntimeLaunchError),
    Registration(TerminalLaunchError),
}

/// A compile-time literal symbol, not the displayed word -- the words
/// live in `en.ftl`'s `agent-run-launch-refused` select expression, the
/// same division of labour `terminal_launch_refusal_symbol` already
/// uses.
fn agent_run_launch_refusal_symbol(refusal: &AgentRunLaunchRefusal) -> &'static str {
    use tekstide_core::agent::AgentRunLaunchValidationError;
    use tekstide_core::approval::ApprovalChannelErrorReason;
    use tekstide_core::project::{AgentAdapterApprovalError, ProjectAgentRuntimeLaunchError};
    match refusal {
        AgentRunLaunchRefusal::RunLimitExceeded { .. } => "limit",
        AgentRunLaunchRefusal::ExecutableNotFound { searched, .. } if searched.is_empty() => {
            "not-found-at-path"
        }
        AgentRunLaunchRefusal::ExecutableNotFound { .. } => "not-found-in-directories",
        AgentRunLaunchRefusal::Validation(
            AgentRunLaunchValidationError::WorkspaceDiscoveryBlocked { .. }
            | AgentRunLaunchValidationError::ProjectNotTrusted { .. },
        ) => "workspace-blocked",
        // RFC-060 PR-060-D: `bind()` already distinguishes this reason
        // (response 113 Required 1) specifically so it would not have to
        // be diagnosed from a generic refusal -- before RFC-060 no
        // configuration could reach `Managed` at all, so this arm was
        // unreachable in production until PR-060-A made it reachable.
        // Named here rather than left to fall into the `error` catch-all
        // below, which is what PR-060-C's own live capture actually hit.
        AgentRunLaunchRefusal::Runtime(ProjectAgentRuntimeLaunchError::AdapterApproval(
            AgentAdapterApprovalError::Bind(ApprovalChannelErrorReason::SocketPathTooLong),
        )) => "approval-socket-path-too-long",
        AgentRunLaunchRefusal::Validation(_)
        | AgentRunLaunchRefusal::PlanTransition(_)
        | AgentRunLaunchRefusal::Runtime(_)
        | AgentRunLaunchRefusal::Registration(_) => "error",
    }
}

/// The one catalog lookup a refusal's full text takes -- same factoring
/// as `terminal_launch_refusal_text`.
fn agent_run_launch_refusal_text(catalog: &Catalog, refusal: &AgentRunLaunchRefusal) -> String {
    let mut args =
        CatalogArgs::new().trusted_symbol("reason", agent_run_launch_refusal_symbol(refusal));
    if let AgentRunLaunchRefusal::RunLimitExceeded { limit } = refusal {
        args = args.number("limit", *limit);
    }
    // Owned here so the borrows in `args` outlive the lookup below.
    let quoted_command;
    let quoted_searched;
    if let AgentRunLaunchRefusal::ExecutableNotFound { command, searched } = refusal {
        quoted_command = tekstide_core::text_safety::quote_untrusted(command);
        let joined = searched
            .iter()
            .map(|path| path.display().to_string())
            .collect::<Vec<_>>()
            .join(", ");
        quoted_searched = tekstide_core::text_safety::quote_untrusted(&joined);
        args = args
            .untrusted("command", &quoted_command)
            .untrusted("searched", &quoted_searched);
    }
    if agent_run_launch_refusal_symbol(refusal) == "approval-socket-path-too-long" {
        return approval_socket_path_too_long_text(catalog, &args);
    }
    catalog.get_with_args("agent-run-launch-refused", &args)
}

/// What a too-long approval socket path tells the user to change, which depends on the platform
/// because the platform decides where the socket is. On Linux it is under the state directory,
/// which `XDG_STATE_HOME` moves (the `approval-socket-path-too-long` case of
/// `agent-run-launch-refused`). On macOS it is under the per-user temporary folder, which
/// `std::env::temp_dir()` reads from `TMPDIR` each time the channel is resolved
/// (`approval/channel.rs`, `channel_dir_under`), and `XDG_STATE_HOME` changes nothing there.
/// Chosen with `cfg`, where the platform is known, and not by reading an environment variable.
#[cfg(target_os = "macos")]
fn approval_socket_path_too_long_text(catalog: &Catalog, _args: &CatalogArgs) -> String {
    catalog.get("agent-run-launch-refused-socket-path-macos")
}

#[cfg(not(target_os = "macos"))]
fn approval_socket_path_too_long_text(catalog: &Catalog, args: &CatalogArgs) -> String {
    catalog.get_with_args("agent-run-launch-refused", args)
}

/// Turns a validation failure into the refusal the shell shows. Only
/// `ExecutableUnavailable` is reshaped, and only to attach what the
/// profile itself says it looked for; every other failure keeps its
/// original shape, so nothing that matches on `Validation(..)` changes.
fn executable_not_found_refusal(
    profile: &tekstide_core::agent::AiCliProfile,
    error: tekstide_core::agent::AgentRunLaunchValidationError,
) -> AgentRunLaunchRefusal {
    use tekstide_core::agent::{AgentRunLaunchValidationError, AiCliExecutable};
    if !matches!(
        error,
        AgentRunLaunchValidationError::ExecutableUnavailable { .. }
    ) {
        return AgentRunLaunchRefusal::Validation(error);
    }
    match &profile.executable {
        AiCliExecutable::PathLookup {
            command,
            lookup_paths,
            ..
        } => AgentRunLaunchRefusal::ExecutableNotFound {
            command: command.clone(),
            searched: lookup_paths
                .iter()
                .map(|entry| entry.path.clone())
                .collect(),
        },
        AiCliExecutable::Absolute { path, .. } => AgentRunLaunchRefusal::ExecutableNotFound {
            command: path.display().to_string(),
            searched: Vec::new(),
        },
    }
}

/// RFC-031 PR-031-A: `restricted_mode_blocked`'s only call site.
/// **Only the workspace-discovery refusal, not every refusal** --
/// `RunLimitExceeded` and `ExecutableUnavailable` are not restricted-mode
/// blocks and must not produce this family. Reuses
/// `agent_run_launch_refusal_symbol`'s own `"workspace-blocked"`
/// discrimination by matching the identical pattern that symbol checks,
/// rather than re-deriving the distinction a second way that could drift
/// from the first. Best-effort, matching every other producer call site
/// in this crate (`record_paste_blocked`'s own): a failed audit write
/// must never turn a real refusal into a second, different failure.
fn record_restricted_mode_blocked_if_applicable(
    state: &mut State,
    refusal: &AgentRunLaunchRefusal,
) {
    if !matches!(
        refusal,
        AgentRunLaunchRefusal::Validation(
            tekstide_core::agent::AgentRunLaunchValidationError::WorkspaceDiscoveryBlocked { .. }
                | tekstide_core::agent::AgentRunLaunchValidationError::ProjectNotTrusted { .. }
        )
    ) {
        return;
    }
    let Some(project_id) = state.app_shell.state().active_project_id().cloned() else {
        return;
    };
    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
    if let Some(store) = audit_store.as_mut() {
        let _ = tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
            .record_restricted_mode_blocked(project_id);
    }
}

/// RFC-022 PR-022-D: `AppStatePathProvider::default_for_host()` -- RFC-013's
/// own "one resolution, N consumers" convention, rather than inventing
/// new XDG resolution logic in this crate. `None` degrades to "no
/// transcript capture for this launch," not a launch refusal:
/// `TranscriptCaptureMode::LocalBounded` (what `AgentRunLaunchRequest::new`
/// defaults to) does not reject launch when unavailable -- only
/// `RequiredLocalBounded` does, and this slice does not ask for that.
///
/// `suite-assumes-it-owns-the-machine.md`, item 1: this was the **last**
/// production consumer of the real state root a test could still reach
/// after `resolve_audit_state_dir`'s own split closed the `audit/`
/// version of the same gap -- confirmed by that handoff's own
/// before/after diff, `transcripts/`/`approval/` moved, `audit/` did
/// not. `resolve_agent_run_state_dir`, below, gets the identical split
/// `resolve_audit_state_dir` already has -- this function's own body is
/// otherwise unchanged, since isolation belongs in the one place the
/// root is resolved, not here where it is merely used.
fn open_real_agent_run_state_root() -> Option<std::path::PathBuf> {
    let state_dir = resolve_agent_run_state_dir()?;
    std::fs::create_dir_all(&state_dir).ok()?;
    Some(state_dir)
}

/// RFC-027 PR-027-B: recovery records live under the same `<state_root>/recovery/`
/// `AppStatePathProvider::default_for_host` already resolves for `recent-projects.json`,
/// the audit store and transcripts -- "one resolution, many consumers"
/// (`recent/store.rs`'s own `state_dir` doc), not a fresh, independently-isolated lookup.
/// **Reuses `resolve_agent_run_state_dir`, not `AppStatePathProvider::default_for_host`
/// directly**, specifically for its `#[cfg(test)]` isolation: every site this function
/// is called from (the persist tick, a project close, the purge) is reachable from
/// `update()`, which a test drives directly, and `suite-assumes-it-owns-the-machine.md`'s
/// own lesson is exactly that a production call site reachable from a test must not be
/// able to resolve the real, developer-owned state root.
///
/// `pub(crate)`, review 521: `main.rs`'s own `open_cli_project_path_and_record` resolved
/// `AppStatePathProvider::default_for_host()` **directly** for RFC-058's project lock, the
/// one call site this exact isolation split had not yet reached -- reachable from a test
/// in this crate's own `tests.rs` (every CLI-path test calls it), so every such test bound
/// a real `AF_UNIX` socket and wrote a real lock file under the developer's actual
/// `project-locks/`. Reusing this function closes that the same way every other consumer
/// of the real state root already is closed, rather than inventing a second isolation split
/// for one caller.
pub(crate) fn open_real_recovery_state_root() -> Option<std::path::PathBuf> {
    let state_dir = resolve_agent_run_state_dir()?;
    std::fs::create_dir_all(&state_dir).ok()?;
    Some(state_dir)
}

#[cfg(not(test))]
fn resolve_agent_run_state_dir() -> Option<std::path::PathBuf> {
    let path_provider =
        tekstide_core::project::recent::AppStatePathProvider::default_for_host().ok()?;
    Some(path_provider.state_dir().to_path_buf())
}

/// The only source of a state directory [`open_real_agent_run_state_root`]
/// can see in a test build -- the same shape `resolve_audit_state_dir`
/// already has, reused rather than reinvented per that handoff's own
/// instruction. No fallback to `AppStatePathProvider::default_for_host()`
/// compiles into this function at all, so the real, developer-owned
/// `$XDG_STATE_HOME`/`$HOME` is structurally unreachable from any test in
/// this crate through this path -- not only the ~9 tests that reach it
/// via [`attempt_agent_run_launch_with_profile`] today, the same class of
/// site the audit fix's own postmortem warns against enumerating by
/// hand.
///
/// Lazily created the first time this function runs on a given thread,
/// then memoized in the same thread-local for the rest of that test --
/// no per-test wiring required, the property that actually satisfies
/// "prevent, do not merely redirect" for every test in this crate,
/// including ones written after this comment. A thread-local, not a
/// process-global, for the identical reason `resolve_audit_state_dir`'s
/// own comment gives: `cargo test` runs each `#[test]` fn on its own
/// freshly spawned OS thread, so no cross-test synchronisation is
/// needed.
///
/// **No named-override hook, unlike `resolve_audit_state_dir`'s own
/// [`test_audit_state_dir`].** That hook exists because 23 audit-store
/// tests read records back out of a store they need to name; nothing
/// reaching this function inspects `transcripts/`/`approval/` contents
/// through it -- `agent_run_transcript_window_with_state_root` already
/// gives transcript-path tests an explicit `state_root` parameter that
/// bypasses this function entirely, and every test reaching
/// [`attempt_agent_run_launch_with_profile`]'s plain two-argument form
/// only needs the directory to exist and be isolated, never to be a
/// specific, known path. Add one if that stops being true; do not add it
/// speculatively.
///
/// **Belt and suspenders**: the resolved directory is checked against
/// the real one (`AppStatePathProvider::default_for_host`, when resolvable)
/// and this panics loudly, naming both paths, if they ever coincide.
#[cfg(test)]
fn resolve_agent_run_state_dir() -> Option<std::path::PathBuf> {
    let dir = TEST_AGENT_RUN_STATE_DIR.with(|cell| {
        let mut cell = cell.borrow_mut();
        if let Some(dir) = cell.as_ref() {
            return dir.path.clone();
        }
        let dir = fresh_default_test_agent_run_state_dir();
        std::fs::create_dir_all(&dir).expect(
            "a fresh temp directory for a test's own agent-run state root must be creatable",
        );
        *cell = Some(TestStateDir::owned(dir.clone()));
        dir
    });
    assert_not_the_real_agent_run_state_dir(&dir);
    Some(dir)
}

/// Deliberately **not** `fresh_default_test_audit_state_dir`'s own,
/// longer naming scheme (`tekstide-audit-test-default-<pid>-<sequence>-
/// <ThreadId debug repr>`) -- an approval socket gets bound *under* this
/// directory (`ApprovalChannelDirectory::socket_path`,
/// `<state_root>/approval/<agent run id>.sock`), and `sockaddr_un`'s
/// `sun_path` has real, small capacity (`max_socket_path_len`, ~107
/// bytes). Found the hard way, not reasoned out in advance: the longer
/// scheme, tried first, produced `SocketPathTooLong` in every test
/// reaching a real `Managed` launch the moment this seam went live.
/// `std::thread::ThreadId`'s own `Debug` (`ThreadId(23)`) costs more
/// bytes than it buys here -- the global, monotonic `COUNTER` already
/// guarantees a distinct directory per call regardless of which thread
/// makes it, so the thread id adds no uniqueness this scheme does not
/// already have. The pid stays, short-form, so two concurrent
/// invocations of this same test binary (two `cargo test -p tekstide`
/// runs, or a sharded CI) still cannot collide.
#[cfg(test)]
fn fresh_default_test_agent_run_state_dir() -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!("tekstide-run-{}-{sequence}", std::process::id()))
}

#[cfg(test)]
fn assert_not_the_real_agent_run_state_dir(dir: &std::path::Path) {
    if let Ok(real_provider) =
        tekstide_core::project::recent::AppStatePathProvider::default_for_host()
    {
        assert_ne!(
            dir,
            real_provider.state_dir(),
            "open_real_agent_run_state_root resolved the real, developer-owned state directory \
             ({dir:?}) inside a test build. See rfcs/handoffs/suite-assumes-it-owns-the-machine.md."
        );
    }
}

/// A test's per-thread state directory, and whether this thread made it.
///
/// **Owned** directories (the lazy defaults) are removed when the thread
/// exits: `cargo test` gives every `#[test]` its own thread, so the
/// thread-local's destructor is the end of the test. Before this, the
/// suite left one directory behind per test per run -- 14 780
/// `tekstide-run-*` and 3 504 `tekstide-audit-test-default-*` in one
/// `/tmp`, enough to fill a 30 GB tmpfs (review 421). **Named**
/// directories are the test's own to manage and are never removed here.
#[cfg(test)]
struct TestStateDir {
    path: std::path::PathBuf,
    owned: bool,
}

#[cfg(test)]
impl TestStateDir {
    fn owned(path: std::path::PathBuf) -> Self {
        Self { path, owned: true }
    }

    fn named(path: std::path::PathBuf) -> Self {
        Self { path, owned: false }
    }
}

#[cfg(test)]
impl Drop for TestStateDir {
    fn drop(&mut self) {
        if self.owned {
            // A directory, or (for the wrapper-script builders) a file.
            if std::fs::remove_dir_all(&self.path).is_err() {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    static TEST_SCRATCH: std::cell::RefCell<Vec<TestStateDir>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Hands `path` to the current test's thread to remove when the test ends,
/// and returns it. **How a builder that returns a bare `PathBuf` stops
/// leaking without changing its hundreds of callers**: every `#[test]` has
/// its own thread, so the thread-local's destructor is the end of the
/// test. Review 421/422: the `tekstide-shell-test-*` family and the
/// short-named `tsr`/`tsms` builders were ~500 leaked entries a run.
///
/// Not for a directory another thread or a child process must outlive
/// this test's thread; nothing here does.
#[cfg(test)]
pub(crate) fn scratch_for_this_test(path: std::path::PathBuf) -> std::path::PathBuf {
    TEST_SCRATCH.with(|scratch| scratch.borrow_mut().push(TestStateDir::owned(path.clone())));
    path
}

#[cfg(test)]
thread_local! {
    static TEST_AGENT_RUN_STATE_DIR: std::cell::RefCell<Option<TestStateDir>> =
        const { std::cell::RefCell::new(None) };
}

/// RFC-022 PR-022-D: the real `Ctrl+Alt+A` path, and `launch_agent_run_with_runtime`'s
/// first production caller (response 218's own required outcome for
/// this slice). Points at [`tekstide_core::agent::AiCliProfile::default_for_host`],
/// a real, code-defined profile for a genuinely installed AI CLI at
/// `Supervised` compatibility -- not the reference adapter (stays
/// test-only, see `what-the-dialog-must-not-lie-about.md` §4) and not
/// an unconditional stub refusal (response 218: a typed refusal is the
/// honest outcome only when nothing genuinely resolves, not a stand-in
/// for real behaviour).
///
/// `agent_run_limit` is enforced for real in `tekstide-core`
/// (`ProjectSession::attach_agent_launch_plan`); the pre-check below
/// exists only to avoid spawning a real subprocess we already know will
/// be refused -- the same non-authoritative shape [`launch_terminal`]'s
/// own pre-check documents for `terminal_session_limit`, doubly
/// important here since (per response 217) this is the first slice
/// where a user action can spawn a real, transcript-capturing, audited
/// process: whatever limit is enforced is the only thing between a
/// held-down keybinding and unbounded adapter processes.
///
/// No active project is a silent no-op, matching [`attempt_terminal_launch`]'s
/// own precedent.
/// RFC-045 PR-045-C, D8's launch and **§3's invariant**: *between the
/// file and the process there is always one click that names the
/// executable.*
///
/// A configuration-defined `default_profile` launches only once this
/// session has confirmed that id. Until then this opens the
/// confirmation — which names the resolved executable path and the file
/// it came from (§5) — and **launches nothing**. That is the refusal:
/// not an error message the user must go elsewhere to clear, but the
/// deliberate act itself, offered while the launch they asked for is
/// still completable.
///
/// Absent a configured default, this is exactly what it always was.
fn attempt_agent_run_launch(state: &mut State) -> Result<(), AgentRunLaunchRefusal> {
    // RFC-049 D2/D4′: the preflight cleanup runs **once per launch attempt**,
    // here, before either branch below — including the branch that only opens a
    // confirmation. The dialog has to state what this launch will do, so the
    // work that decides it cannot wait until after the click.
    let budget_exhausted = preflight_transcript_retention_for_active_project(state);
    let capture_enabled = transcript_capture_enabled_for_active_project(state);

    let Some(profile) = state.configuration.default_profile().cloned() else {
        return attempt_prepared_agent_run_launch(
            state,
            tekstide_core::agent::AiCliProfile::default_for_host(),
            open_real_agent_run_state_root(),
            capture_enabled,
            budget_exhausted,
        );
    };

    // 741: a project that is not trusted refuses every run, so it must not be
    // asked to confirm one. The confirmation says "this will run <path>", and
    // confirming it also records a `config_policy_increase`; both would be
    // false for a launch the validator is about to refuse. Going straight to
    // the launch gives the user the refusal, and its reason, at once.
    let restricted = state
        .app_shell
        .state()
        .active_project()
        .is_some_and(|project| tekstide_core::security::is_restricted_mode(project.trust_state()));

    if restricted
        || state
            .configuration
            .confirmed_config_profiles
            .contains(&profile.id)
    {
        return attempt_prepared_agent_run_launch(
            state,
            profile,
            open_real_agent_run_state_root(),
            capture_enabled,
            budget_exhausted,
        );
    }
    // Falling through to the confirmation: the cleanup above has already run,
    // which is what the dialog needs in order to state what this launch will do.

    // Never replace an open modal -- the same guard every other
    // modal-opening handler in this file carries.
    if state.modal.is_none() {
        let source_file = state
            .configuration
            .config_file()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_default();
        state.modal = Some(ModalContent::ConfiguredProfileFirstUse(
            configured_profile_confirmation(&profile, source_file, budget_exhausted),
        ));
    }
    Ok(())
}

/// §5's content, built in one place so what a test asserts about the
/// confirmation is what production puts in it — and so asserting that
/// content does not require the launch gate above to have fired, which
/// would tie a test about *the dialog* to a test about *the gate*.
fn configured_profile_confirmation(
    profile: &tekstide_core::agent::AiCliProfile,
    source_file: std::path::PathBuf,
    transcript_budget_exhausted: bool,
) -> ConfiguredProfileConfirmModal {
    ConfiguredProfileConfirmModal {
        profile_id: profile.id.clone(),
        resolved_executable: configured_profile_resolved_executable(profile),
        source_file,
        transcript_budget_exhausted,
        // Defaults to declining: a stray Enter must not start a process
        // the user has never been shown the path of.
        focus: ConfiguredProfileButton::Cancel,
    }
}

/// §5: **the path `resolve_executable` actually produced**, never the
/// display name. `AiCliExecutable` is the resolved value
/// `to_ai_cli_profile` built — an absolute path as written, or a bare
/// command that will be looked up on the reviewed system path, rendered
/// as what it is so the user is not shown a bare word that looks like a
/// path.
fn configured_profile_resolved_executable(
    profile: &tekstide_core::agent::AiCliProfile,
) -> ResolvedExecutable {
    match &profile.executable {
        tekstide_core::agent::AiCliExecutable::Absolute { path, .. } => {
            ResolvedExecutable::Absolute(path.display().to_string())
        }
        tekstide_core::agent::AiCliExecutable::PathLookup {
            command,
            lookup_paths,
            ..
        } => {
            let searched: Vec<String> = lookup_paths
                .iter()
                .map(|lookup| lookup.path.display().to_string())
                .collect();
            ResolvedExecutable::PathLookup {
                command: command.to_string(),
                searched: searched.join(", "),
            }
        }
    }
}

/// RFC-040 PR-040-C: `Message::LaunchAgentRunButtonPressed`'s handler,
/// and the same function the keyboard accelerator's `RoutedInput::Shell`
/// arm now calls too -- the same "one setup, two routes to it" shape
/// [`launch_terminal_in_active_project`] just established for
/// `LaunchTerminal`. See `reopen_recent_project`'s own doc for why the
/// guard exists alongside `opaque`'s layout capture.
fn launch_agent_run_in_active_project(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let launching_in = state.app_shell.state().active_project_id().cloned();
    if let Some(project_id) = &launching_in {
        state.notices.clear_agent_run_launch(project_id);
    }
    if let Err(refusal) = attempt_agent_run_launch(state) {
        record_restricted_mode_blocked_if_applicable(state, &refusal);
        if let Some(project_id) = launching_in {
            state.notices.set_agent_run_launch(project_id, refusal);
        }
    }
    state.app_shell.dispatch(AppCommand::LaunchAgentRun);
    ensure_explorer_scanned(state);
}

/// change-detection-wiring handoff, Slice C, review response 252's D4
/// decision: the production entry cap, explicit rather than inherited
/// from `GeneratedChangeDetectionPolicy::default()`'s `4,096`. This
/// repository alone is 1,506 entries after the D1 exclusions -- 37% of
/// the default cap -- so a project a few times this size already gets
/// nothing back under the default. `16,384` measures to a worst-case
/// synchronous cost of ~60ms at this project's own measured per-entry
/// rate (3.65 µs/entry, response 252), once at agent-run launch and
/// once at exit, on the calling thread -- accepted as comfortably
/// inside what a process spawn already costs at those two moments.
/// `65,536` was considered and rejected: a ~239ms stall, twice per run,
/// is not a cost response 252 was willing to accept on the calling
/// thread. `max_changed_paths` is untouched -- a separate limit with
/// its own semantics, left for Slice D.
fn generated_change_detection_policy() -> tekstide_core::project::GeneratedChangeDetectionPolicy {
    tekstide_core::project::GeneratedChangeDetectionPolicy {
        max_entries: 16_384,
        ..tekstide_core::project::GeneratedChangeDetectionPolicy::default()
    }
}

/// [`attempt_agent_run_launch`] split out with the profile as a
/// parameter -- the same testability shape [`launch_terminal`]'s own
/// explicit `shell: PathBuf` parameter uses (hardcoded to `/bin/sh` by
/// its one real caller, injectable by tests). Tests use this to exercise
/// the real launch plumbing against a controlled profile without
/// depending on what happens to be installed on the machine running the
/// suite, and without ever pointing it at the real, live product this
/// profile is modelled on.
///
/// **RFC-049 PR-049-C: production no longer enters here.** `attempt_agent_run_launch`
/// runs the preflight cleanup itself, because the confirmation branch needs the
/// verdict without launching anything, and then calls
/// [`attempt_prepared_agent_run_launch`] directly — so the cleanup runs exactly
/// once per launch attempt. This wrapper stays as the seam tests reach for, and
/// runs the same preflight so that what they exercise is the same sequence.
#[cfg(test)]
fn attempt_agent_run_launch_with_profile(
    state: &mut State,
    profile: tekstide_core::agent::AiCliProfile,
) -> Result<(), AgentRunLaunchRefusal> {
    let budget_exhausted = preflight_transcript_retention_for_active_project(state);
    let capture_enabled = transcript_capture_enabled_for_active_project(state);
    attempt_prepared_agent_run_launch(
        state,
        profile,
        open_real_agent_run_state_root(),
        capture_enabled,
        budget_exhausted,
    )
}

/// RFC-049 D2: **the launch trigger**, and the only place it runs for a launch.
/// Returns D4′'s fact — whether a byte budget is *still* over its limit once
/// everything deletable has been deleted.
///
/// Each wrapper below calls this exactly once and then hands the answer to
/// [`attempt_prepared_agent_run_launch`], which never recomputes it. That is
/// what makes "the decision shown is the decision applied" true through the
/// confirmation: the modal carries this same boolean, and bytes freed between
/// the dialog opening and the click cannot silently turn capture back on.
fn preflight_transcript_retention_for_active_project(state: &mut State) -> bool {
    let Some(project_id) = state
        .app_shell
        .state()
        .active_project()
        .map(|project| project.id().clone())
    else {
        return false;
    };
    run_transcript_retention_cleanup(state, &project_id)
        .is_some_and(|cleanup| cleanup.budget_still_exhausted())
}

/// RFC-033 PR-033-B's per-project opt-out, read from the active project.
/// Capture-on when there is no active project: the value is discarded before it
/// matters, matching the launch's own early return.
fn transcript_capture_enabled_for_active_project(state: &State) -> bool {
    !state
        .app_shell
        .state()
        .active_project()
        .is_some_and(|project| project.transcript_capture_declined())
}

/// transcript-capture-evidence handoff: the same testability split
/// [`attempt_agent_run_launch_with_profile`] already gives `profile` --
/// applied to `state_root` too, so a test can point transcript capture
/// at a temporary directory instead of the developer's real
/// `$XDG_STATE_HOME`/`open_real_agent_run_state_root`. The real launch
/// path (`attempt_agent_run_launch_with_profile`, `Ctrl+Alt+A`'s own
/// route) is the only production caller of the real resolution; every
/// existing test that does not care about transcript paths keeps
/// calling that wrapper unchanged.
///
/// RFC-033 PR-033-B: this is also the one production caller that reads
/// the real per-project opt-out (`ProjectSession::transcript_capture_declined`)
/// and threads it into `capture_enabled` -- `attempt_agent_run_launch_with_profile_state_root_and_capture`'s
/// own seam, built in PR-033-A specifically so this wiring would be a
/// value change here, not a restructure. Defaults to capture-on
/// (`true`) when there is no active project, matching the inner
/// function's own early-return-on-no-project shape: the value is
/// discarded before it matters.
#[cfg(test)]
fn attempt_agent_run_launch_with_profile_and_state_root(
    state: &mut State,
    profile: tekstide_core::agent::AiCliProfile,
    state_root: Option<std::path::PathBuf>,
) -> Result<(), AgentRunLaunchRefusal> {
    let budget_exhausted = preflight_transcript_retention_for_active_project(state);
    let capture_enabled = transcript_capture_enabled_for_active_project(state);
    attempt_prepared_agent_run_launch(
        state,
        profile,
        state_root,
        capture_enabled,
        budget_exhausted,
    )
}

/// RFC-033 PR-033-A handoff: the third testability split this same
/// function has now had -- `capture_enabled` is the seam PR-033-B's
/// real per-project opt-out will drive (a persisted setting instead of
/// a test literal); the wrappers above keep capture on, matching every
/// existing caller's current, unchanged behaviour.
///
/// **The fix this slice exists for**: `approval_state_root` is now set
/// explicitly, from the same `state_root`, whenever one is available --
/// unconditionally, not only when `with_local_bounded_transcript` is
/// also called. Before this, a `Managed` launch with capture disabled
/// (not reachable yet -- `default_for_host` is `Supervised` --
/// but about to become reachable the moment PR-033-B lands) would have
/// had no state root to bind its approval channel to at all, and failed
/// closed with `AgentAdapterApprovalError::StateRootMissing`.
/// `prepare_adapter_approval`'s own fallback to `transcript_state_root`
/// (RFC-022 PR-022-C response 216) was never wrong -- this call site
/// simply never took up the escape hatch response 216 built.
/// RFC-045 PR-045-B: the launch plan production builds, split out of
/// `attempt_agent_run_launch_with_profile_state_root_and_capture` --
/// the fourth testability split that function has had, and for the
/// familiar reason: **the value D9 configures is not readable back from
/// a launched run.**
///
/// Nothing retains `TranscriptRetentionLimits` past the launch. The plan
/// is consumed, `AgentRun` does not carry it, and the `Transcript`
/// attached afterwards records a fixed `retention_policy` string
/// (`"local-bounded-agent-run"`) rather than the limits themselves. So a
/// test that wants to prove the configured value **reached a real
/// launch's `TranscriptPrivacyPolicy`**, rather than merely that the
/// file parsed, has to read the plan production builds -- which is what
/// this function returns, from the same code the real launch runs.
///
/// Widening what a launch retains would be a change to RFC-011's data
/// model, not a rider on a reachability slice; named in `qa-evidence.md`
/// rather than taken here.
fn configured_agent_run_launch_plan(
    project: &tekstide_core::project::ProjectSession,
    configuration: &ConfigurationState,
    profile: &tekstide_core::agent::AiCliProfile,
    state_root: Option<std::path::PathBuf>,
    capture_enabled: bool,
    budget_exhausted: bool,
) -> Result<tekstide_core::agent::AgentRunLaunchPlan, AgentRunLaunchRefusal> {
    let mut request = tekstide_core::agent::AgentRunLaunchRequest::new(
        project.id().clone(),
        &profile.id,
        "Interactive Claude Code session",
    );
    // RFC-045 PR-045-B, D9: the one configured value with a consumer
    // already waiting. `transcript_retention_days` is already a
    // `SecuritySensitiveField`, so it is also the one key that
    // exercises PR-045-C's increase/reduce path against a real field
    // rather than a fixture.
    //
    // Only `max_age_days` moves: the other three bounds keep
    // `agent_run_default()`'s values because the file has no key for any
    // of them (D3' withdrew `max_agent_transcript_mb_per_run` with the
    // rest), and building the whole limits struct from a document that
    // knows one field is how the other three would silently acquire this
    // function's opinion of them.
    request = request.with_transcript_retention_limits(configured_retention_limits(configuration));
    // RFC-049 D4′: the fact, measured once at preflight. The core decides what
    // it costs — `LocalBounded` starts without capture, `RequiredLocalBounded`
    // refuses before any process starts.
    request = request.with_transcript_budget_exhausted(budget_exhausted);
    if let Some(state_root) = state_root {
        request = if capture_enabled {
            request.with_local_bounded_transcript(state_root.clone())
        } else {
            request.without_transcript_capture()
        };
        request = request.with_approval_channel(state_root);
    }

    let validation = tekstide_core::agent::AgentRunLaunchValidator
        .validate(project, profile, &request)
        .map_err(|error| executable_not_found_refusal(profile, error))?;
    tekstide_core::agent::AgentRunLaunchPlan::from_validation(validation, "Claude Code")
        .map_err(AgentRunLaunchRefusal::PlanTransition)
}

#[cfg(test)]
fn attempt_agent_run_launch_with_profile_state_root_and_capture(
    state: &mut State,
    profile: tekstide_core::agent::AiCliProfile,
    state_root: Option<std::path::PathBuf>,
    capture_enabled: bool,
) -> Result<(), AgentRunLaunchRefusal> {
    let budget_exhausted = preflight_transcript_retention_for_active_project(state);
    attempt_prepared_agent_run_launch(
        state,
        profile,
        state_root,
        capture_enabled,
        budget_exhausted,
    )
}

/// The launch itself, with **every decision already made**: the opt-out has been
/// read, and RFC-049 D4′'s budget verdict has been measured once by
/// [`preflight_transcript_retention_for_active_project`]. Nothing here consults
/// either again, which is the property D4′ asks for — what the user was shown is
/// what runs.
fn attempt_prepared_agent_run_launch(
    state: &mut State,
    profile: tekstide_core::agent::AiCliProfile,
    state_root: Option<std::path::PathBuf>,
    capture_enabled: bool,
    budget_exhausted: bool,
) -> Result<(), AgentRunLaunchRefusal> {
    let plan = {
        let Some(project) = state.app_shell.state().active_project() else {
            return Ok(());
        };
        if let Some(limit) = notices::run_limit_reached(project) {
            return Err(AgentRunLaunchRefusal::RunLimitExceeded { limit });
        }

        configured_agent_run_launch_plan(
            project,
            &state.configuration,
            &profile,
            state_root,
            capture_enabled,
            budget_exhausted,
        )?
    };

    let project_id = plan.spec().project_id().clone();
    // Captured before `plan` is consumed below -- `receive_proposal`
    // needs all three on every future proposal this run's adapter
    // sends, not only at launch (`ApprovalChannelServing`'s own doc
    // comment explains why `VerifiedCwd` specifically has to be captured
    // now rather than re-derived later).
    let verified_cwd = plan.spec().verified_cwd().clone();
    let project_root = plan.spec().project_root().to_path_buf();

    // change-detection-wiring handoff, Slice D (review response 258,
    // Slice D item 1): captured *before* the process is spawned below,
    // not merely "as early as possible after" it (Slice C's original
    // shape) -- a filesystem scan is not atomic with respect to a
    // concurrent writer, so a baseline taken while the agent process is
    // already live could observe a file mid-write and read it as
    // unchanged forever after. This closes that race by construction
    // rather than shrinking the window: nothing has run yet. Carries no
    // `agent_run_id` until one exists a few lines below --
    // `detected_change_association` requires an exact match for a
    // `Strong` association, so that assignment is load-bearing, not
    // cosmetic. Best-effort: no active project here would mean the
    // launch below could not succeed either, so this is not expected to
    // be skipped in practice, but a missing baseline is not fatal to a
    // launch that goes on to succeed anyway -- see
    // `attempt_generated_change_detection`'s own doc for what a missing
    // baseline means at the other end.
    let pre_launch_baseline = state.app_shell.state().active_project().map(|project| {
        tekstide_core::project::GeneratedChangeDetector::new(generated_change_detection_policy())
            .capture_filesystem_baseline(&project.root_location())
    });

    let mut runtime = TerminalRuntime::new();
    // RFC-046 PR-046-C: the launch that workspace trust and command
    // approval exist to control gets its durable trail from here on --
    // see `AuditCoordinator::launch_audited_agent_run`'s own doc comment
    // for exactly what it answers (launched, when, under which profile)
    // and does not (still running, how it ended, why a non-Restricted-
    // Mode refusal happened -- D3/D5). `open_audit_store_recording_
    // failure` is the one seam every other audit-writing call site
    // already goes through -- D1 (RFC-047 D4's own rule) means a launch
    // must proceed either way, so `None` (the store will not even
    // *open*, PR-047-B's own fixtures reproduce this) falls back to the
    // plain, unaudited launch below rather than refusing anything.
    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
    // RFC-046 PR-046-C response 371 R1: checked *before* `plan` is moved
    // into `launch_audited_agent_run` below, using that function's own
    // exported predicate -- a `Plain` profile or a profile id outside
    // `AuditReference`'s bounded charset both mean "launch this
    // unaudited," the same as the store itself failing to open, not a
    // crash. Deciding here (rather than matching on the error that
    // producer would have returned) is what keeps `plan` available for
    // the fallback branch to still consume.
    let plan_is_auditable = tekstide_core::audit::plan_is_auditable(&plan);
    let Some(project) = state.app_shell.state_mut().project_mut(&project_id) else {
        // Same shape `AppState::launch_agent_run_with_runtime`'s own
        // wrapper already produced for this case -- calling
        // `AuditCoordinator`/`ProjectSession` directly here (instead of
        // through that wrapper, which cannot also carry the audit store)
        // means this function now states the check explicitly rather
        // than inheriting it.
        return Err(AgentRunLaunchRefusal::Runtime(
            tekstide_core::project::ProjectAgentRuntimeLaunchError::Launch(
                tekstide_core::project::ProjectAgentLaunchError::Ownership(
                    tekstide_core::domain::OwnershipError::MissingProject,
                ),
            ),
        ));
    };
    let (agent_run_id, _events, approval_endpoint, audited_identity) = match &mut audit_store {
        Some(store) if plan_is_auditable => {
            let launched =
                tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
                    .launch_audited_agent_run(project, plan, &mut runtime)
                    .map_err(|error| match error {
                        tekstide_core::audit::AuditIntegrationError::AgentLaunch(error) => {
                            AgentRunLaunchRefusal::Runtime(error)
                        }
                        // D1's own failure kind (`RequiredAuditUnavailable`, now
                        // unreachable since the `Authorized` write is
                        // `append_observation`) and `InvalidTypedContext` for a
                        // `Plain` plan or an invalid profile id (both already
                        // filtered out above by `plan_is_auditable`) never
                        // actually arise from this call site any more. Three
                        // `InvalidTypedContext` sources remain inside
                        // `launch_audited_agent_run`, all genuine internal-
                        // consistency checks rather than ordinary bad input,
                        // unlike the two `plan_is_auditable` already routes
                        // around: the pre-launch project/agent-run-id mismatch
                        // (guaranteed consistent here -- this same `project_id`
                        // built the request that produced `plan`), and two
                        // checks *after* `launch_prepared_agent_run_with_runtime`
                        // has already returned `Ok` -- `launched_agent_run_id !=
                        // agent_run_id`, and the terminal-id lookup's own
                        // `.ok_or(InvalidTypedContext)`. By the time either of
                        // those two could fire, the real process already exists
                        // and `plan` has been consumed: there is no fallback
                        // left to take (it would double-launch, and cannot
                        // compile anyway), so this `panic!` -- with its orphaned,
                        // still-running child process -- is what response 372
                        // recorded as the honest cost of a producer that returns
                        // `Err` after a process already exists, rather than a
                        // launch with a degraded audit status. Matches this
                        // module's own convention of `.expect()`-ing a structural
                        // invariant rather than inventing a refusal for a state
                        // that cannot occur (`open_real_agent_run_state_root()`'s
                        // own `.expect()` a few lines below is the same call).
                        other => panic!(
                            "launch_audited_agent_run returned {other:?} from production, where \
                         plan_is_auditable already ruled out every InvalidTypedContext cause but \
                         a genuine internal-consistency violation -- if this fires after the \
                         process was already spawned, it is left running, orphaned"
                        ),
                    })?
                    .value;
            // RFC-048 D6: taken **before** the launch's one-shot payload is
            // moved out below. `AuditedAgentLaunch` cannot be kept — the
            // approval endpoint owns a live listener — so production used to
            // drop the operation id with it and had nothing to write a
            // `Terminated` phase against.
            let identity = launched.identity();
            (
                launched.agent_run_id().clone(),
                launched.runtime_events,
                launched.approval_endpoint,
                Some(identity),
            )
        }
        _ => {
            // An unaudited launch: either no store opened, or the plan is not
            // auditable. There is no `Started` phase, so there can be no
            // `Terminated` one either — D6's ordering is the store's, and this
            // is the honest way to respect it.
            let (agent_run_id, events, endpoint) = project
                .launch_agent_run_with_runtime(plan, &mut runtime)
                .map_err(AgentRunLaunchRefusal::Runtime)?;
            (agent_run_id, events, endpoint, None)
        }
    };
    if let Some(identity) = audited_identity {
        state
            .audited_agent_runs
            .insert(identity.agent_run_id.clone(), identity);
    }
    if let Some(mut baseline) = pre_launch_baseline {
        baseline.agent_run_id = Some(agent_run_id.clone());
        state
            .agent_run_change_baselines
            .insert(agent_run_id.clone(), baseline);
    }
    // `default_for_host` is `Supervised`, which never binds an
    // approval endpoint -- `None` here today. Registered for real once a
    // `Managed` profile can reach this path (response 227's found
    // defect: this endpoint used to be silently dropped one layer down;
    // it no longer is, and this is where a real one would be handed to
    // `state.approval_coordinator`'s own serving machinery). Re-resolves
    // the state root rather than reusing the one captured above (already
    // moved into the request at that point) -- cheap, and guaranteed
    // consistent: `prepare_adapter_approval` could only have bound a
    // real endpoint at all if this same resolution had already produced
    // `Some` once, earlier in this same call.
    if let Some(endpoint) = approval_endpoint {
        let state_root = open_real_agent_run_state_root()
            .expect("a resolvable state root, or prepare_adapter_approval would have failed closed instead of binding an endpoint");
        register_approval_channel(
            state,
            project_id.clone(),
            agent_run_id.clone(),
            verified_cwd,
            project_root,
            state_root,
            endpoint,
        );
    }

    // The run this call just attached always has a terminal id --
    // `launch_prepared_agent_run_with_runtime` attaches the terminal
    // before returning `Ok` -- but this reads the real record rather
    // than assuming it, the same discipline every other post-launch
    // fact in this module is read fresh rather than cached.
    let terminal_id = state
        .app_shell
        .state()
        .active_project()
        .and_then(|project| {
            project
                .agent_runs()
                .iter()
                .find(|run| run.id == agent_run_id)
        })
        .and_then(|run| run.terminal_id.clone());
    let Some(terminal_id) = terminal_id else {
        return Ok(());
    };

    let handle = TerminalRuntimeHandle::new(terminal_id.clone(), project_id.clone());
    let mut pane = crate::surface::terminal::TerminalPane::from_launched(runtime, handle)
        .map_err(AgentRunLaunchRefusal::Registration)?;
    pane.set_scrollback_lines(state.configuration.scrollback_lines());
    state.terminal_panes.push(pane);
    // Review 771: **the run's terminal is shown and takes the keyboard, exactly as the terminal
    // `Ctrl+Alt+T` launches does** (`attempt_terminal_launch` assigns `Primary` the same way).
    // The session attached above has the default slot, `Hidden`, and nothing ever brought a
    // hidden terminal back, so no AI CLI run's terminal could be seen or typed into. A previous
    // `Primary` becomes `Hidden` -- `assign_terminal_visible_slot`'s own demotion -- and stays
    // addressable from the session bar. Best-effort as in `launch_terminal`: the process is
    // already real, and the slot is bookkeeping.
    if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
        let _ = project.assign_terminal_visible_slot(
            &terminal_id,
            tekstide_core::domain::VisibleSlot::Primary,
        );
    }
    // Response 243's required fix: size the freshly launched pane
    // immediately from whatever geometry is already known, rather than
    // leaving it at the launch-time default until the next live resize.
    apply_terminal_geometry(state);
    Ok(())
}

/// RFC-019 PR-019-B: the explorer tree needs a scan to render, and
/// `scan_active_project_explorer_directory` had no production caller
/// anywhere before this slice. A bounded, synchronous, local directory
/// listing does not need a `Task` round trip the way the clipboard read
/// in [`attempt_paste_into_terminal`] does -- it is called directly,
/// after any command that could have changed which project or mode is
/// active. A scan failure is recorded as `ProjectExplorerStatus::Error`
/// by `ProjectContentWorkspace` itself and rendered by
/// `surface::explorer::view`, not silently dropped; the `Result` here is
/// therefore intentionally not propagated further.
///
/// RFC-038 PR-038-F: calls the scan-only entry point
/// (`scan_active_project_explorer_directory_without_navigating`), not
/// the navigating one. Response 233's own finding was that the
/// navigating method's `open_surface` side effect silently overwrote
/// `OpenActiveProjectSurface(surface)` for any surface but `TextEditor`,
/// worked around here by saving and restoring `open_surface` around the
/// call; PR-038-B found a second instance of the identical root cause
/// (the navigating method's `route` side effect undoing
/// `OpenProjectEntryField`'s own route change), worked around by
/// routing that action out of `app_command_for` entirely
/// (`app_command_for`'s own doc on `NavigationAction::OpenProjectEntryField`).
/// Two different pieces of state, two different workarounds, one
/// conflation -- closed at the root here instead of waiting for a third
/// workaround. The `open_surface` save/restore dance is gone: the
/// scan-only method never touches `open_surface` (or `mode`, or
/// `route`) in the first place, so there is nothing to save or restore.
fn ensure_explorer_scanned(state: &mut State) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    // RFC-067 D1: the explorer renders in both modes now, not only Content, so scanning it
    // must not stay gated to the one mode that used to show it -- a project opened straight
    // into Terminal mode would otherwise show the always-visible tree stuck pending forever.
    let project_id = project.id().clone();
    // RFC-052 PR-052-B: **asks, does not scan.** The root's scan is marked
    // pending here and run on a worker thread by
    // [`explorer_scan_subscription`]; `Message::ExplorerScanFinished` applies
    // it. A scan is linear in path length (65 ms at depth 1 500), so the
    // render thread never performs one -- pinned by
    // `the_shell_never_scans_a_directory_on_the_render_thread`.
    let requested = state
        .app_shell
        .state_mut()
        .project_mut(&project_id)
        .is_some_and(tekstide_core::project::ProjectSession::request_explorer_root_scan_if_needed);
    if requested {
        state.explorer_highlight = 0;
        state.explorer_top = 0;
    }
}

/// How many tree rows the sidebar can draw, from the size the layout
/// engine last gave it.
fn explorer_window_capacity(state: &State) -> usize {
    // RFC-026 D2, B2 step 5: the stopped sentence takes two lines the window does not have.
    // They come out of the rows only while it is shown, inside the one floor that
    // `rows_that_fit` applies last (review 459).
    let extra_lines = if active_watch_stopped(state) {
        crate::surface::explorer::WATCH_STOPPED_LINES
    } else {
        0
    };
    crate::surface::explorer::rows_that_fit(
        state.explorer_viewport.map(|size| size.height),
        state.theme.font_size_body(),
        extra_lines,
    )
}

/// Whether the active project's watching has stopped (RFC-026 D2): the one state the
/// sidebar speaks about watching.
fn active_watch_stopped(state: &State) -> bool {
    state
        .app_shell
        .state()
        .active_project_id()
        .and_then(|project_id| state.project_watches.get(project_id))
        .is_some_and(|watch| *watch.watcher.state() == tekstide_core::project::WatchState::Stopped)
}

/// How many lines the editor's body region can draw, from the size the layout
/// engine last gave it.
fn editor_window_capacity(state: &State) -> usize {
    crate::surface::editor::rows_that_fit(
        state.editor_viewport.map(|size| size.height),
        state.theme.font_size_body(),
    )
}

/// RFC-057 PR-057-C, Q2: how many columns of body text the editor's region can
/// draw, after the gutter -- sized to the **active document's own** total
/// line count (`gutter_digits`), the same "whole file, not what is on screen"
/// rule that keeps the text column from shifting while scrolling. `None`
/// (no active document) reads as no gutter reserved.
fn editor_column_capacity(state: &State) -> usize {
    let digits = state
        .app_shell
        .state()
        .active_project()
        .and_then(|project| project.content_workspace().active_document())
        .map_or(1, |document| {
            crate::surface::editor::gutter_digits(crate::surface::editor::line_count(
                document.text(),
            ))
        });
    crate::surface::editor::columns_that_fit(
        state.editor_viewport.map(|size| size.width),
        state.theme.font_size_body(),
        digits,
    )
}

/// RFC-057 PR-057-B, D9: brings the active document's viewport to where the
/// cursor is, after an edit, a cursor move or a re-measure -- the window moves
/// only when the cursor would otherwise be off it. A no-op without a document.
fn settle_editor_viewport(state: &mut State) {
    let row_capacity = editor_window_capacity(state);
    let column_capacity = editor_column_capacity(state);
    let Some(document) = state
        .app_shell
        .state()
        .active_project()
        .and_then(|project| project.content_workspace().active_document())
    else {
        return;
    };
    let following = crate::surface::editor::viewport_following(
        document.text(),
        document.cursor(),
        document.viewport(),
        row_capacity,
        column_capacity,
    );
    if following != document.viewport() {
        let _ = state.app_shell.set_active_project_viewport(following);
    }
}

/// Keeps the highlight on a row that exists and the window on the
/// highlight, after the tree or the viewport changed under them.
fn settle_explorer_highlight(state: &mut State) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let total = project.content_workspace().explorer_tree().rows().len();
    state.explorer_highlight = state.explorer_highlight.min(total.saturating_sub(1));
    state.explorer_top = crate::surface::explorer::window_for(
        total,
        state.explorer_highlight,
        state.explorer_top,
        explorer_window_capacity(state),
    )
    .top;
}

/// **Review 781 (F32): the route is decided by `update`'s `Sidebar` arm**, which calls this only on
/// `ActiveProjectWorkspace` (the only route that draws the sidebar); the guard here keeps only what is
/// its own (an active project and an explorer row), and the route is not asked twice.
///
/// RFC-019 PR-019-B: the explorer tree's own keyboard navigation --
/// Up/Down move the highlight among the rows [`crate::surface::explorer::view`]
/// is currently rendering, Enter on a directory (or the synthetic parent
/// row) re-scans into it. A no-op without an active project or a scan
/// yet -- there is nothing to navigate. Enter on a file row is PR-019-C's
/// job (opening a document); nothing here does it.
///
/// **RFC-067 D1/D7: no longer a no-op outside Content mode.** The explorer
/// is reachable in both modes now, so its own keyboard handling must be
/// too -- Enter on a file row still opens it (`Action::Open`), and that
/// arm is also the one and only place D7's mode switch lives (D8, §row 1:
/// everywhere else a document opens, the mode must hold).
///
/// Every borrow of `state.app_shell` ends before `action` is bound, so
/// the mutations below (`state.explorer_highlight`, the real rescan
/// call) do not conflict with it -- computing an owned `Action` first,
/// then matching on it, is what makes that true rather than merely
/// hoped for.
fn handle_explorer_key(state: &mut State, key: &input::KeyPress) {
    enum Action {
        MoveUp,
        MoveDown,
        Toggle(std::path::PathBuf),
        Open(std::path::PathBuf),
        None,
    }

    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let project_id = project.id().clone();
    let tree = project.content_workspace().explorer_tree();
    let rows = tree.rows();
    let row_count = rows.len();
    if row_count == 0 {
        return;
    }

    let action = match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => Action::MoveDown,
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Action::MoveUp,
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            match rows.get(state.explorer_highlight) {
                // Enter on a folder opens or closes it in place; on a file it
                // opens the file. A blocked, unreadable or non-directory
                // entry, and the rows that only say something ("Loading",
                // "N more entries not shown"), do nothing.
                Some(tekstide_core::project::ExplorerTreeRow {
                    kind:
                        tekstide_core::project::ExplorerTreeRowKind::Node {
                            node,
                            expandable: true,
                            ..
                        },
                    ..
                }) => Action::Toggle(node.relative_path.clone()),
                Some(tekstide_core::project::ExplorerTreeRow {
                    kind: tekstide_core::project::ExplorerTreeRowKind::Node { node, .. },
                    ..
                }) if node.kind == tekstide_core::project::root::ExplorerNodeKind::File => {
                    Action::Open(node.relative_path.clone())
                }
                _ => Action::None,
            }
        }
        _ => Action::None,
    };
    drop(rows);

    match action {
        Action::MoveDown => {
            state.explorer_highlight = (state.explorer_highlight + 1).min(row_count - 1);
        }
        Action::MoveUp => {
            state.explorer_highlight = state.explorer_highlight.saturating_sub(1);
        }
        Action::Toggle(path) => {
            if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
                project.toggle_explorer_directory(&path);
            }
            reconcile_project_watch(state, &project_id);
        }
        Action::Open(path) => {
            if state
                .app_shell
                .open_active_project_text_document(path)
                .is_ok()
            {
                // RFC-067 D7: activating a file switches to Content mode and shows it --
                // the one call site D8 names as the exception to "no document open moves
                // the user out of a terminal they are watching."
                state
                    .app_shell
                    .state_mut()
                    .open_active_project_content_workspace();
                reconcile_project_watch(state, &project_id);
            }
        }
        Action::None => {}
    }
    settle_explorer_highlight(state);
}

/// RFC-019 PR-019-D: turns a key routed to `MainArea` into an edit,
/// applying [`crate::surface::editor::apply_edit_key`]'s decision (or
/// doing nothing if it returns `None` -- not an edit key, or nothing to
/// remove). A no-op outside Content mode or without an active document,
/// the same shape [`handle_explorer_key`] uses for its own zone.
///
/// **Response 234**: also a no-op when `open_surface` does not render
/// the editor -- without this, a document left open from an earlier
/// `TextEditor` visit would keep silently absorbing keystrokes the user
/// is aiming at a different surface after switching, since this
/// function previously had no way to know any other surface existed
/// (`open_surface` had no real reader anywhere before response 233's
/// own `content_mode_view`).
///
/// **Response 235**: this guard and `content_mode_view`'s own render
/// decision used to be two separate, hand-written lists with nothing
/// keeping them in agreement -- both now defer to one predicate, so the
/// two questions cannot silently diverge again the way they did between
/// this function's first version and response 235's fix. **Review 779
/// (F30):** that predicate is now [`surface_draws_editor`] (the
/// response-235 one, `surface_renders_editor`, put `TrustSettings` on the
/// editor's side and was removed).
fn handle_editor_key(state: &mut State, key: &input::KeyPress) {
    // Review 779 (F30): the editor takes a key only where it is drawn: Content mode and a surface that
    // draws the editor ([`project_draws_editor`], the question the view and undo/redo ask too).
    // Review 780 (F31): **the route is decided once, in `update`'s `MainArea` arm**, which calls this
    // only on the workspace route, so it is not asked again here. (Undo and redo are reached from
    // outside that arm and ask [`editor_is_shown`], which keeps the route.)
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    if !project_draws_editor(project) {
        return;
    }
    let Some(document) = project.content_workspace().active_document() else {
        return;
    };
    let text = document.text().to_string();
    let cursor = document.cursor();

    // RFC-006 Amendment 1: an edit key wins over a navigation key when
    // both could apply (they never do here -- the two functions'
    // `Named` arms do not overlap -- but the order states which of the
    // two this arm treats as primary). `apply_edit_key` writes both
    // halves together (`replace_active_project_text` then
    // `set_active_project_cursor`) so the cursor always lands exactly
    // where the edit left it, never recomputed from a second, possibly
    // stale read of `document.cursor()` after the text already changed.
    if let Some(outcome) = crate::surface::editor::apply_edit_key(&text, cursor, &key.key) {
        let _ = state
            .app_shell
            .replace_active_project_text(outcome.result.text);
        let _ = state
            .app_shell
            .set_active_project_cursor(outcome.result.cursor);
        // RFC-057 D3: recorded after the edit itself lands, matching the
        // order `attempt_undo_active_document`/`attempt_redo_active_document`
        // apply theirs in -- the operation being recorded is the one that
        // just happened, never one about to.
        let _ = state
            .app_shell
            .record_active_project_edit_operation(outcome.operation);
        settle_editor_viewport(state);
        return;
    }
    if let Some(new_cursor) = crate::surface::editor::navigate_cursor(&text, cursor, &key.key) {
        let _ = state.app_shell.set_active_project_cursor(new_cursor);
        settle_editor_viewport(state);
    }
}

/// Response 234: keyboard access for the `ApprovalHistory` surface --
/// the same Up/Down-moves-highlight, Enter-activates shape
/// [`handle_explorer_key`] already establishes for the sidebar's own
/// list, so this crate's one interaction model (Tab/focus-marker/Enter)
/// covers the history list too, not only its mouse button.
///
/// **Why this was required, not optional polish**: RFC-022's own
/// design (`what-the-dialog-must-not-lie-about.md`, response 231) keeps
/// `Low`/`Medium` proposals off the promoted-modal path specifically
/// because *some genuinely are answerable* if the user reaches them
/// inside the adapter's window -- "reachable" assumed a working
/// interaction model. A mouse-only list makes every non-promoted
/// proposal unanswerable in principle for a keyboard user, silently
/// re-imposing the relabel-as-history design the owner rejected, for
/// most of this application's own interaction model. Response 234
/// named this a precedent decision, not a detail.
///
/// A no-op outside Content mode, off the `ApprovalHistory` surface, or
/// with nothing retained to navigate -- the same guard shape
/// [`handle_explorer_key`] uses for its own zone and list.
fn handle_approval_history_key(state: &mut State, key: &input::KeyPress) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    if project.mode() != ProjectMode::Content
        || project.open_surface() != ProjectOpenSurface::ApprovalHistory
    {
        return;
    }
    let row_count = project.approval_requests().len();
    if row_count == 0 {
        return;
    }
    state.approval_history_highlight = state.approval_history_highlight.min(row_count - 1);

    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            state.approval_history_highlight =
                (state.approval_history_highlight + 1).min(row_count - 1);
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            state.approval_history_highlight = state.approval_history_highlight.saturating_sub(1);
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            let Some(project) = state.app_shell.state().active_project() else {
                return;
            };
            let Some(highlighted) = project
                .approval_requests()
                .get(state.approval_history_highlight)
            else {
                return;
            };
            let is_expired = project.expired_approval_ids().contains(&highlighted.id);
            if approval_request_is_live(highlighted, is_expired) {
                let approval_id = highlighted.id.clone();
                open_approval_history_entry(state, &approval_id);
            }
        }
        _ => {}
    }
}

/// RFC-041 PR-041-B: keyboard access to the Change Review surface's own
/// file list -- the direct analogue of [`handle_approval_history_key`]
/// for a second, independent `MainArea` list, same shape throughout.
/// `Enter` converges with the row's own button
/// (`Message::ChangeReviewFileRowPressed`) on [`select_change_review_file`],
/// RFC-040's "one setup, two routes" pattern. A no-op outside Content
/// mode, off the `DiffReview` surface, or with nothing shown to
/// navigate -- the same guard shape [`handle_explorer_key`]/
/// [`handle_approval_history_key`] already use for their own zones.
///
/// **RFC-034, response 334 Required 1**: the decision controls
/// (`a`/`r`) are checked *before* the row-navigation guard below returns
/// early when there are no rows to show. A real `ChangeSet` always has
/// at least one changed file in production, but a decision is about the
/// whole change set, not the file list -- it must not become
/// unreachable in the same hypothetical zero-row case the row list
/// itself already defends against defensively. Fixed keys, not a shared
/// highlight cursor: `handle_trust_settings_key`'s own reasoning
/// (response 248) for Grant/Revoke Trust applies unchanged here --
/// "Mark accepted"/"Mark rejected" are two independent actions, not
/// interchangeable list rows, so forcing a cursor to move past one to
/// reach the other would be the wrong shape. `a`/`r` are unclaimed:
/// every global keybinding in `KeybindingPolicy::linux_mvp()` requires
/// at least `Ctrl+`, so a bare, unmodified character key never matches
/// `matching_global_action` (`input.rs`) and always reaches here.
fn handle_change_review_key(state: &mut State, key: &input::KeyPress) {
    if let keyboard::Key::Character(character) = &key.key {
        let decision = match character.as_str() {
            "a" => Some(ChangeReviewDecision::Accepted),
            "r" => Some(ChangeReviewDecision::Rejected),
            _ => None,
        };
        if let Some(decision) = decision {
            let offered = state
                .app_shell
                .state()
                .active_project()
                .filter(|project| {
                    project.mode() == ProjectMode::Content
                        && project.open_surface() == ProjectOpenSurface::DiffReview
                })
                .and_then(|project| project.change_sets().last())
                .is_some_and(|change_set| {
                    change_review_decision_controls_offered(change_set.review_state)
                });
            if offered {
                record_change_review_decision(state, decision);
            }
            return;
        }
    }

    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    if project.mode() != ProjectMode::Content
        || project.open_surface() != ProjectOpenSurface::DiffReview
    {
        return;
    }
    let Some(change_set) = project.change_sets().last() else {
        return;
    };
    let row_count = change_set.default_summary().shown_changed_files.len();
    if row_count == 0 {
        return;
    }
    state.change_review_highlight = state.change_review_highlight.min(row_count - 1);

    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            state.change_review_highlight = (state.change_review_highlight + 1).min(row_count - 1);
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            state.change_review_highlight = state.change_review_highlight.saturating_sub(1);
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            let Some(project) = state.app_shell.state().active_project() else {
                return;
            };
            let Some(change_set) = project.change_sets().last() else {
                return;
            };
            let Some(relative_path) = change_set
                .default_summary()
                .shown_changed_files
                .get(state.change_review_highlight)
                .cloned()
            else {
                return;
            };
            select_change_review_file(state, relative_path);
        }
        _ => {}
    }
}

/// RFC-032, response 248's required fix: keyboard access for the
/// `TrustSettings` surface -- without this, "Grant Trust…"/"Revoke
/// Trust" were `crate::theme::button(state.theme, ...)` with no key handler at all, mouse-only
/// exactly as `ApprovalHistory` was before response 234's fix. Worse
/// here: this surface is the *only* route to granting trust
/// (`app_command_for`'s mapping is `TrustSettings`'s one path in), so
/// mouse-only would have meant a keyboard user could not grant trust at
/// all, leaving the entire chain RFC-032 exists to unblock unreachable
/// for them.
///
/// **Still no highlight index**, even with three controls here now
/// (RFC-033 PR-033-B added the second, PR-033-C this third) --
/// [`handle_approval_history_key`]'s list needs one because its rows are
/// interchangeable (any row might be the one a user wants); this
/// surface's controls are not interchangeable, they are *independent*
/// settings, so a shared cursor would force navigating past ones a user
/// does not want to reach the one they do, for no reason. Each keeps its
/// own fixed key instead: Enter still activates whichever trust action
/// is currently shown (unchanged from before PR-033-B, mirroring
/// `trust_settings_view`'s own `is_trusted` branch exactly); Space
/// toggles capture, independent of trust state and always available;
/// Delete opens the purge confirmation, also always available and also
/// independent of trust state -- named-key choice deliberate, the same
/// reasoning Space's own doc comment already gives, and unclaimed by any
/// other handler in this file at the time of writing (confirmed before
/// use). What each key does still always matches what is rendered --
/// there are just three keys doing that now instead of one.
fn handle_trust_settings_key(state: &mut State, key: &input::KeyPress) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    if project.mode() != ProjectMode::Content
        || project.open_surface() != ProjectOpenSurface::TrustSettings
    {
        return;
    }
    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            if project.trust_state() == tekstide_core::project::WorkspaceTrust::Trusted {
                revoke_workspace_trust(state);
            } else {
                open_trust_grant_dialog(state);
            }
        }
        keyboard::Key::Named(keyboard::key::Named::Space) => {
            toggle_transcript_capture_declined(state);
        }
        keyboard::Key::Named(keyboard::key::Named::Delete) => {
            open_transcript_purge_dialog(state);
        }
        _ => {}
    }
}

/// A real filesystem path can legitimately be long -- reasoned against
/// Linux's own `PATH_MAX` (4096 bytes) rather than an arbitrary
/// UI-driven number, so this bound never rejects a real path while still
/// bounding worst-case cost from a hostile or oversized paste. This
/// caps `state.path_field` itself (both typing and paste share
/// [`push_to_path_field`]); the separate, much tighter
/// [`MAX_PATH_FIELD_ERROR_DISPLAY_CHARS`] bounds only the *failure
/// notice*'s embedded copy of it, per `what-a-path-field-must-not-trust.md`
/// §3.
const MAX_PATH_FIELD_CHARS: usize = 4096;

/// The one signal deciding whether the path field is showing at all --
/// read by [`handle_project_board_path_field_key`] and `board::view`'s
/// call site alike, so the two cannot independently drift about it.
/// `true` in two disjoint cases: the board is genuinely empty
/// (`ProjectBoardViewModel::from_app_state`'s own `empty_state`), or
/// `Ctrl+Alt+O` asked for it on a populated board
/// (`state.path_field_requested`, RFC-038 PR-038-B's own addition for
/// the second-project case).
fn path_field_is_showing(state: &State) -> bool {
    state.app_shell.project_board().empty_state.is_some() || state.path_field_requested
}

/// RFC-038 PR-038-D, RFC-038's own OQ1 ("one-key reopen"): `Up`/`Down`
/// move `project_board_row_highlight` over every board row (mirrors
/// [`handle_approval_history_key`]'s own shape exactly -- clamp on
/// entry, then move, not wrapping); `Enter` reopens the highlighted row
/// through [`reopen_recent_project`], but only when it names a
/// `Recent*`-kind row. An `ActiveSession` row is already open -- there
/// is nothing for `Enter` to do to it, and switching to it is
/// `NavigationAction::SwitchActiveProject`, still `Configurable`/`None`
/// and out of this RFC's scope (see the known-limitations note PR-038-B's
/// own qa-evidence.md section already carries).
///
/// Called only on the `ProjectBoard` route (review 780, F31: `update`'s
/// `MainArea` arm decides the route once, so this zone's keys mean
/// something different on every other route and never arrive there), and
/// guarded on `!path_field_is_showing(state)`
/// (mutual exclusion with [`handle_project_board_path_field_key`] --
/// `Enter` means two different things to the two of them).
fn handle_project_board_row_key(state: &mut State, key: &input::KeyPress) {
    if path_field_is_showing(state) {
        return;
    }
    let row_count = state.app_shell.project_board().rows.len();
    if row_count == 0 {
        return;
    }
    state.project_board_row_highlight = state.project_board_row_highlight.min(row_count - 1);

    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
            state.project_board_row_highlight =
                (state.project_board_row_highlight + 1).min(row_count - 1);
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => {
            state.project_board_row_highlight = state.project_board_row_highlight.saturating_sub(1);
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            let board = state.app_shell.project_board();
            let Some(row) = board.rows.get(state.project_board_row_highlight) else {
                return;
            };
            if row.row_kind != tekstide_core::project_board::BoardRowKind::ActiveSession {
                let project_id = row.project_id.clone();
                reopen_recent_project(state, &project_id);
            }
        }
        _ => {}
    }
    state.project_board_scroll_request =
        crate::surface::board::scroll_fraction(state.project_board_row_highlight, row_count);
}

/// RFC-038 PR-038-D: reopens a remembered-but-not-currently-open
/// project by its id, through the exact same `add_project_from_path`
/// entry point PR-038-A's field and PR-038-G's browser both already
/// use -- the same audit record, the same live re-validation
/// (`what-a-path-field-must-not-trust.md` applies unchanged: a
/// remembered path is untrusted exactly as a typed or browsed one is,
/// however long it has sat in the cache).
///
/// **The property this function exists to guarantee**: `add_project_
/// session`'s own cached-trust restoration (`AppState::add_project_
/// session`, keyed by canonical root) is *not* proof by itself -- it is
/// the same user-writable display hint `project_board.rs`'s own
/// `recent_project_row` doc already calls one. [`verify_restored_trust`]
/// is called immediately after a successful add, the same demotion
/// pass [`State::new`] already runs once at boot for CLI-opened
/// projects, so a cached `Trusted` label the durable audit store does
/// not confirm is demoted before this function returns, never rendered
/// or acted on as real trust. See this slice's own qa-evidence.md for
/// the finding that led here: this same gap was live, unfixed, in both
/// pre-existing non-CLI call sites (the path field, the browser) --
/// fixed there too, in this same slice, not left for a third call site
/// to repeat.
///
/// A row whose remembered path no longer resolves (missing, unreadable,
/// permission-denied) fails through `add_project_from_path`'s own
/// real, live validation -- rendered by reusing the path field's own
/// notice machinery (`path_field`/`path_field_requested`/
/// `path_field_notice`) rather than a second, parallel notice type, so
/// the user lands on an editable field showing exactly the path that
/// failed and why, the same "never a silent no-op" shape
/// `a_bad_path_renders_a_notice_and_the_application_keeps_running`
/// already proves for a typed path.
fn reopen_recent_project(state: &mut State, project_id: &tekstide_core::project::ProjectId) {
    // RFC-040 PR-040-B: `opaque(center(...))` already makes this button
    // unreachable by a real click while a modal is open (`view`'s own
    // `stack!` puts the scrim on top, full-window) -- this guard does
    // not depend on that layout fact holding, the same
    // defense-in-depth reasoning `attempt_close_project_tab` already
    // established (RFC-039 PR-039-C) and `SubscriptionMode::for_modal`
    // plus the terminal-write-site guard already apply to keyboard.
    if state.modal.is_some() {
        return;
    }
    state.project_board_row_highlight = 0;
    let Some(restored) = state
        .app_shell
        .state()
        .recent_projects()
        .iter()
        .find(|restored| &restored.recent_project.project_id == project_id)
    else {
        return;
    };
    let root_path = restored.recent_project.root_path.clone();
    state.project_open_blocked_notice = None;

    let Some(state_root) = open_real_recovery_state_root() else {
        // RFC-058: no resolvable state root means no lock is even
        // attempted (the same "no `XDG_STATE_HOME`/`HOME`" degradation
        // every other real-state-root consumer in this file already has)
        // -- opens unprotected rather than refusing, matching D5's own
        // policy one level up.
        match state.app_shell.add_project_from_path(&root_path) {
            Ok(tekstide_core::app::AddProjectOutcome::Added(project_id)) => {
                finish_opening_reopened_project(state, project_id);
            }
            Ok(tekstide_core::app::AddProjectOutcome::FocusedExisting(_)) => {}
            Err(error) => {
                state.path_field = root_path.display().to_string();
                state.path_field_requested = true;
                state.path_field_notice = Some(PathFieldError::from_validation_error(&error));
            }
        }
        return;
    };

    match state
        .app_shell
        .add_project_from_path_protected(&root_path, &state_root)
    {
        Ok(tekstide_core::app::ProjectOpenOutcome::Added(project_id)) => {
            finish_opening_reopened_project(state, project_id);
        }
        // Should not normally happen -- a `Recent*`-kind row is, by
        // construction, not currently open -- but if the board's rows
        // and the live project set have somehow diverged, "nothing new
        // happened" is still the correct, existing precedent
        // (`attempt_open_project_from_path_field`'s own `FocusedExisting`
        // arm), not an error.
        Ok(tekstide_core::app::ProjectOpenOutcome::FocusedExisting(_)) => {}
        // RFC-058 D8: another live process holds this project. No session
        // was added -- there is nothing to reconcile, trigger, or offer
        // recovery for, unlike the `Added` arm above.
        Ok(tekstide_core::app::ProjectOpenOutcome::Blocked { holder_pid, .. }) => {
            log_project_open_blocked(holder_pid);
            state.project_open_blocked_notice = Some(ProjectOpenBlockedNotice { holder_pid });
        }
        Err(error) => {
            state.path_field = root_path.display().to_string();
            state.path_field_requested = true;
            state.path_field_notice = Some(PathFieldError::from_validation_error(&error));
        }
    }
}

/// The `Added` arm every real open call site shares -- factored out once
/// a fourth outcome (`Blocked`, RFC-058) made each call site's own match
/// long enough that duplicating this arm's own five lines a third time
/// would have been the first real cost of not sharing it.
fn finish_opening_reopened_project(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
) {
    record_new_project_added(state, project_id.clone());
    reconcile_project_watch(state, &project_id);
    verify_restored_trust(&mut state.app_shell, &mut state.audit_health);
    // RFC-045 PR-045-B, D6: "projects opened after load"
    // includes this one. Applied here rather than centrally
    // for the same reason `verify_restored_trust` above is:
    // there is no single point every newly-opened project
    // passes through.
    apply_configured_project_settings(&mut state.app_shell, &state.configuration);
    // RFC-050 PR-050-B: the transcripts earlier runs left for this
    // project, so purge and the figures cover what exists.
    load_earlier_transcripts_for_opened_project(state, &project_id);
    trigger_git_summary_refresh(&mut state.app_shell, &project_id);
    // RFC-027 PR-027-C, Amendment 1: this is exactly the reopen a crash or an
    // unsaved quit leaves records for -- the project the user is returning to.
    offer_recovery_for_opened_project(state, &project_id);
}

/// RFC-039 PR-039-B: workflow 4 ("Enter a project and work in it"),
/// reached by clicking a tab or by the strip's own keyboard navigation
/// landing `Enter` on one -- both converge here. `ApplicationShell::
/// switch_active_project` is the real state change *and* the route
/// change that makes it visible (own doc comment); `ensure_explorer_
/// scanned` afterward matches every other route-changing path in this
/// function, so entering a project this way primes its explorer cache
/// exactly as entering it any other way already does. A `project_id`
/// that no longer names an open project (the strip and the live project
/// set having somehow diverged between render and this call) is a
/// silent no-op -- the same precedent `reopen_recent_project`'s own
/// `FocusedExisting` arm already sets for an equivalent impossible case.
fn switch_to_project_tab(state: &mut State, project_id: &tekstide_core::project::ProjectId) {
    // RFC-040 PR-040-B: see `reopen_recent_project`'s own doc for why
    // this guard exists alongside `opaque`'s layout capture rather than
    // relying on it alone. Harmless to the keyboard route this function
    // also serves: `SubscriptionMode::for_modal` already keeps `Enter`
    // on the tab strip from reaching here while a modal is open, so
    // this guard changes nothing about it.
    if state.modal.is_some() {
        return;
    }
    let _ = state.app_shell.switch_active_project(project_id);
    ensure_explorer_scanned(state);
}

/// RFC-039 D1: workflow 5 ("Return to the entrance"), reached by
/// clicking the strip's own permanent leftmost tab, by `Enter` with it
/// highlighted, or by the pre-existing `Ctrl+Alt+P` accelerator
/// (`app_command_for`'s own `OpenProjectBoard` arm) -- all three
/// converge on the same `AppCommand::OpenProjectBoard` dispatch, not
/// three independent copies of it.
fn go_to_project_board(state: &mut State) {
    // RFC-040 PR-040-B: see `reopen_recent_project`'s own doc. Harmless
    // to the `Ctrl+Alt+P`/`Enter`-on-strip keyboard routes this function
    // also serves, for the same reason `switch_to_project_tab`'s guard
    // is.
    if state.modal.is_some() {
        return;
    }
    state.app_shell.dispatch(AppCommand::OpenProjectBoard);
    ensure_explorer_scanned(state);
}

/// RFC-040 PR-040-C: `Message::ToggleProjectModeButtonPressed`'s
/// handler -- the same "own function, same two statements the keyboard
/// arm's generic `Some(command)` branch already runs, guard added for
/// the click" shape `go_to_project_board` established for
/// `OpenProjectBoard` above.
fn toggle_active_project_mode(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state
        .app_shell
        .dispatch(AppCommand::ToggleActiveProjectMode);
    ensure_explorer_scanned(state);
}

/// RFC-040 PR-040-C: `Message::OpenCurrentAgentRunDetailButtonPressed`'s
/// handler -- same shape as [`toggle_active_project_mode`] just above.
fn open_current_agent_run_detail(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state
        .app_shell
        .dispatch(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::AgentRunDetail,
        ));
    ensure_explorer_scanned(state);
}

/// RFC-040 PR-040-C: `Message::OpenApprovalHistoryButtonPressed`'s
/// handler -- same shape as [`toggle_active_project_mode`] above.
fn open_approval_history(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state
        .app_shell
        .dispatch(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::ApprovalHistory,
        ));
    ensure_explorer_scanned(state);
}

/// RFC-082 slice A: `Message::OpenMimlysButtonPressed`'s handler -- same shape as
/// [`open_approval_history`]. **Opening the surface runs nothing.**
fn open_mimlys(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    mimlys::sync_configuration(state);
    state
        .app_shell
        .dispatch(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::Mimlys,
        ));
}

/// RFC-040 PR-040-C: `Message::OpenTrustSettingsButtonPressed`'s
/// handler -- same shape as [`toggle_active_project_mode`] above.
fn open_trust_settings(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state
        .app_shell
        .dispatch(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::TrustSettings,
        ));
    ensure_explorer_scanned(state);
}

/// RFC-039 PR-039-B: `Ctrl+Alt+N`'s own handler -- cycles to the next
/// project in `AppState::projects()`'s own order, wrapping; a no-op
/// with fewer than two projects open (nothing to cycle to), and starts
/// from index 0 if, somehow, no project is currently active despite one
/// being open (defensive; `active_project_id()` should always be `Some`
/// whenever `projects()` is non-empty, but this function does not rely
/// on that holding to stay correct).
fn cycle_to_next_active_project(state: &mut State) {
    let project_count = state.app_shell.state().projects().len();
    if project_count < 2 {
        return;
    }
    let current_index = state
        .app_shell
        .state()
        .active_project_id()
        .and_then(|active_id| {
            state
                .app_shell
                .state()
                .projects()
                .iter()
                .position(|project| project.id() == active_id)
        });
    let next_index = match current_index {
        Some(index) => (index + 1) % project_count,
        None => 0,
    };
    let next_id = state.app_shell.state().projects()[next_index].id().clone();
    switch_to_project_tab(state, &next_id);
}

/// Review 771: which way [`cycle_terminal_session`] goes through the session bar's order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TerminalCycle {
    Next,
    Previous,
}

/// Review 771: `next_terminal` and `previous_terminal`. The next (or previous) session of the
/// active project, **in the session bar's own order** (`terminal_sessions()`, registration
/// order), becomes `Primary`; going past either end wraps; with none or one session nothing
/// happens. When no session is `Primary` (every one hidden, or an exited one just sent away),
/// the first (next) or the last (previous) is the one shown.
fn cycle_terminal_session(state: &mut State, direction: TerminalCycle) {
    let sessions = active_project_terminal_sessions(state);
    let count = sessions.len();
    if count < 2 {
        return;
    }
    let primary = sessions
        .iter()
        .position(|session| session.visible_slot() == tekstide_core::domain::VisibleSlot::Primary);
    let target = match (direction, primary) {
        (TerminalCycle::Next, Some(index)) => (index + 1) % count,
        (TerminalCycle::Next, None) => 0,
        (TerminalCycle::Previous, Some(index)) => (index + count - 1) % count,
        (TerminalCycle::Previous, None) => count - 1,
    };
    let terminal_id = sessions[target].id.clone();
    show_terminal_session(state, &terminal_id);
}

/// Review 771: makes `terminal_id` the `Primary` session of the active project -- the one that
/// is shown first and takes the keyboard. The session that held `Primary` becomes `Hidden`
/// (`assign_terminal_visible_slot`'s own demotion), still addressable from the session bar. A
/// session of another project, or none, is left alone.
fn show_terminal_session(state: &mut State, terminal_id: &TerminalId) {
    if state.modal.is_some() {
        return;
    }
    let Some(project_id) = state.app_shell.state().active_project_id().cloned() else {
        return;
    };
    let Some(project) = state.app_shell.state_mut().project_mut(&project_id) else {
        return;
    };
    if !project
        .terminal_sessions()
        .iter()
        .any(|session| session.id == *terminal_id)
    {
        return;
    }
    let _ = project
        .assign_terminal_visible_slot(terminal_id, tekstide_core::domain::VisibleSlot::Primary);
}

/// RFC-039 PR-039-B: the tab strip's own keyboard navigation --
/// `ArrowLeft`/`ArrowRight` move `tab_strip_highlight` among the
/// strip's own items (index 0 is the permanent "Projects" home tab;
/// indices `1..=N` are the `N` open projects), clamped, not wrapping,
/// the same shape every other highlight in this crate already uses,
/// just along the strip's own horizontal axis rather than a vertical
/// list's. `Enter` activates whichever is highlighted. A no-op outside
/// `FocusZone::TabStrip` -- this is the zone's own guard, the same
/// "each MainArea consumer checks its own precondition" shape this
/// function's siblings use, just for a zone rather than a mode/surface.
fn handle_tab_strip_key(state: &mut State, key: &input::KeyPress) {
    if state.focus != FocusZone::TabStrip {
        return;
    }
    let item_count = 1 + state.app_shell.state().projects().len();
    state.tab_strip_highlight = state.tab_strip_highlight.min(item_count - 1);

    match &key.key {
        keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
            state.tab_strip_highlight = (state.tab_strip_highlight + 1).min(item_count - 1);
        }
        keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
            state.tab_strip_highlight = state.tab_strip_highlight.saturating_sub(1);
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            if state.tab_strip_highlight == 0 {
                go_to_project_board(state);
            } else {
                let index = state.tab_strip_highlight - 1;
                if let Some(project) = state.app_shell.state().projects().get(index) {
                    let project_id = project.id().clone();
                    switch_to_project_tab(state, &project_id);
                }
            }
        }
        // RFC-044 PR-044-B: `SurfaceAction::TabStripCloseProject`, the
        // one `MouseOnly` entry PR-044-A's own inventory found -- the
        // access defect that widened this RFC's scope, closed first per
        // the handoff's own required ordering, since RFC-043's whole
        // termination behaviour was otherwise unreachable by keyboard.
        // `Delete` confirmed unclaimed in this zone before use, the same
        // check `handle_trust_settings_key`'s own doc records making --
        // this handler's own match above uses only `ArrowRight`/
        // `ArrowLeft`/`Enter`. Only meaningful with a real project
        // highlighted (index 0 is the "Projects" board entry, which
        // `×` itself has no button for either); a no-op on the board
        // entry, the same "guard, then act" shape every sibling
        // MainArea handler already uses rather than a special case here.
        keyboard::Key::Named(keyboard::key::Named::Delete) if state.tab_strip_highlight > 0 => {
            let index = state.tab_strip_highlight - 1;
            if let Some(project) = state.app_shell.state().projects().get(index) {
                let project_id = project.id().clone();
                attempt_close_project_tab(state, project_id);
            }
        }
        _ => {}
    }
}

/// RFC-039 PR-039-C: `request_terminate`'s own SIGTERM grace period
/// before the SIGKILL fallback, mirroring the 2-second figure this
/// crate's own runtime tests already use for the same call
/// (`linux_runtime_terminates_process_group_with_sigterm` and its
/// siblings) -- long enough for a cooperative shell to exit cleanly on
/// SIGTERM, short enough that closing a project with several terminals
/// does not visibly freeze the window for many seconds. `wait_for_process_group_outcome`
/// polls in 10ms steps, so this is a ceiling, not a fixed wait.
const PROJECT_CLOSE_SIGTERM_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(2);
/// The SIGKILL fallback's own ceiling, once SIGTERM has not been
/// observed to work -- shorter than the SIGTERM grace period since a
/// process that survived SIGKILL this long is the `OrphanedUnknown`
/// case §6 already names, not one still cooperatively shutting down.
const PROJECT_CLOSE_SIGKILL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(1);

/// RFC-039 PR-039-C: `×`'s own handler
/// (`Message::CloseProjectTabPressed`). `what-closing-a-project-must-not-lose.md`
/// §1's own required split: idle closes directly, live work opens the
/// confirmation naming real counts. Guards on `state.modal.is_some()`
/// the same way `open_transcript_purge_dialog` does -- never replace an
/// already-open modal.
fn attempt_close_project_tab(state: &mut State, project_id: tekstide_core::project::ProjectId) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = state.app_shell.state().project(&project_id) else {
        return;
    };
    let assessment = state.app_shell.state().assess_project_close(&project_id);
    // RFC-066 D3: the identical check `apply_project_close_confirmation` itself gates
    // termination on -- a project blocked by anything other than its own running
    // processes cannot be made closeable by confirming, so the dialog this opens must not
    // offer a `Close` that would then silently fail.
    let can_close = !close_assessment_blocked_by_more_than_running_processes(&assessment);
    match assessment {
        tekstide_core::close::CloseAssessment::SafeToClose => {
            let closed = matches!(
                state.app_shell.state_mut().close_project(&project_id),
                Ok(tekstide_core::close::CloseAssessment::SafeToClose)
            );
            if closed {
                state.project_watches.remove(&project_id);
                // RFC-082 slice A: what was followed for this project is forgotten (the tasks go
                // on under mimlys's daemon).
                state.mimlys.forget_project(&project_id);
                remove_project_recovery_records_best_effort(&project_id);
            }
            finish_project_close_navigation(state);
        }
        tekstide_core::close::CloseAssessment::NeedsConfirmation { reasons } => {
            // RFC-081 slice E (review 748): when the close is not blocked and the shared predicate
            // finds nothing to ask about (every terminal an idle shell), it goes ahead without the
            // dialog. It runs the sequence a confirmed close runs, records included, with the press
            // of `x` or `Delete` itself as the user's action (`Authorized` says that, and not that
            // a question was shown). Everything else, a busy terminal, an agent run and every
            // *Blocked by* reason, opens the dialog as before.
            // The shared predicate is `assess_quit` over this one project, read once: it decides
            // whether to ask, and the dialog speaks in what it found (round 3).
            let reading = quit_reading_of(state, project);
            let quit = tekstide_core::quit::assess_quit(std::slice::from_ref(&reading));
            if can_close
                && matches!(
                    quit,
                    tekstide_core::quit::QuitAssessment::NothingWouldBeLost
                )
            {
                apply_project_close_confirmation(state, project_id);
                return;
            }
            let canonical_path = project.canonical_root_path().clone();
            state.modal = Some(ModalContent::ProjectClose(ProjectCloseModal {
                project_id,
                reasons,
                canonical_path,
                can_close,
                words: ProjectCloseWords::of(&reading, &quit),
                // §4a: closing is destructive and irreversible; the safe
                // default is not closing, the same "Cancel by default"
                // reasoning `open_transcript_purge_dialog` already
                // documents for the identical shape.
                focus: ProjectCloseButton::Cancel,
            }));
        }
        // No confirmation is possible to build (the close-resource
        // provider itself is unavailable/unknown) -- leaves the project
        // open rather than guessing at reasons that were never computed.
        // The pre-PR-039-C behavior for this case was identical: no GUI
        // caller of `close_project` existed at all, so it always left
        // the project untouched.
        tekstide_core::close::CloseAssessment::UnsupportedOrUnknown { .. } => {}
    }
}

/// §4: the declined half of `safe_close_decision` -- reachable from both
/// `ModalActivate` (focus on `Cancel`) and `ModalDismiss` (Escape),
/// since RFC-039 treats them as the same decision, unlike every other
/// modal in this crate where Escape and an explicit Cancel both simply
/// close with nothing recorded. Single-phase: `Cancelled` never has a
/// preceding `record_safe_close_authorized` call, because no operation
/// began.
fn record_project_close_cancelled(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
) {
    if let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
            .record_safe_close_decision(
                project_id.clone(),
                tekstide_core::audit::SafeCloseDecision::Cancelled,
            );
    }
}

/// RFC-066 D10: the sibling of [`record_project_close_cancelled`] above, for a modal that
/// opened `can_close: false`. `assess_close` already blocked the close before this dialog
/// ever existed, so nothing was offered for the user to decline -- `Cancelled` would claim a
/// choice that was never on the table. Reachable from both `activate_current_modal` (any
/// focus -- `can_close: false` keeps focus off `Close` structurally, so every activation here
/// is this case) and `ModalDismiss` (Escape). Single-phase, same reasoning as `Cancelled`: no
/// operation ever began for this decision to be a phase of.
fn record_project_close_blocked_up_front(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
) {
    if let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
            .record_safe_close_decision(
                project_id.clone(),
                tekstide_core::audit::SafeCloseDecision::Blocked,
            );
    }
}

/// RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §6's confirmed sequence:
/// `request_terminate` on each of the project's live terminals, wait for the runtime to
/// observe the group gone (its first production caller -- treat it as new code, not
/// plumbing), *then* `close_project`. Never bypassing `assess_project_close`.
///
/// **RFC-066 D1, found at review 489 and reproduced at review 490 (`a_confirmed_close_
/// blocked_by_a_dirty_file_kills_the_terminal_anyway`): this doc comment's own "never the
/// reverse" was wrong for over two releases.** The code terminated every live terminal
/// *before* ever asking whether the close could proceed at all, so a project blocked by a
/// dirty file (or a pending approval, or a review-ready change) lost its running terminal
/// sessions to a close that then refused -- real, unrecoverable process state destroyed by
/// a confirmation that did not go through. Fixed: `assess_project_close` runs first,
/// read-only, with every terminal still alive; only when nothing *other than* a live
/// process blocks does anything get terminated at all, because a live process is the one
/// reason termination itself resolves. The `AuditStore` handle is opened once, here, before
/// `close_project` can remove the project from `AppState::projects()` -- `open_real_audit_store`
/// reads that list to build its own project-root allowlist, so opening it after removal
/// would silently narrow what it allows. `record_safe_close_authorized` runs first
/// (response 310's confirmed two-phase requirement: `AuditStore` rejects a bare
/// `Applied`/`Failed` record with no matching `Authorized` for the same `operation_id`, the
/// same discipline `ManagedProcessLifecycle` already follows), `record_safe_close_decision`
/// last.
///
/// **RFC-081 slice E (review 748): it takes the project, not the dialog.** It runs after the user
/// answered the dialog, or, when the shared predicate found nothing to ask about (only idle shells),
/// straight after the close action itself. Both are recorded the same way: `Authorized` records that
/// the user took the close action in trusted UI, and not whether a question was shown.
fn apply_project_close_confirmation(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
) {
    // Review 695 Required 1: cleared unconditionally, first, before any
    // of the work below -- so this notice always describes *this*
    // close, never one from earlier in the session. `status_bar`
    // renders every frame regardless of route, which is exactly why
    // `save_all_notice`'s own "never cleared" precedent does not
    // transfer here: that notice renders only inside
    // `surface::editor::view`, a route that disappears along with the
    // project that raised it, so leaving it set costs nothing there.
    // This one has no such route to disappear with it, so a later
    // clean, confirmed close must self-correct the line rather than
    // leave a now-false claim standing for the rest of the session.
    state.containment_notice = None;

    let operation_id = tekstide_core::domain::AuditOperationId::new_uuid();
    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);

    if let Some(store) = audit_store.as_mut() {
        tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
            .record_safe_close_authorized(project_id.clone(), operation_id.clone());
    }

    // RFC-066 D1: nothing live is terminated until the close is known to be going ahead.
    // A project blocked *only* by its own live processes (or not blocked at all) is the
    // one case termination is what makes the close succeed -- any *other* reason already
    // means refusal regardless of what happens to a terminal, so nothing is terminated to
    // find that out.
    let pre_assessment = state.app_shell.state().assess_project_close(&project_id);
    let (terminal_session_confirmation, closed) =
        if close_assessment_blocked_by_more_than_running_processes(&pre_assessment) {
            // D11 (review 501), and the containment-watch decision's own
            // extension of the same rule: nothing was terminated, so
            // there is nothing here to have confirmed or to notify
            // about either -- `NothingToCheck`, not a hopeful `Confirmed`.
            // `closed` is `false` on this branch, and the producer maps a close that
            // did not complete to `Failed` whatever the check found (RFC-079 D2), so
            // the audit record does not depend on this value here -- but the value is
            // also correct on its own, where a hopeful default is not: the same shape
            // review 490's own data-loss defect came from.
            (TerminalSessionConfirmation::NothingToCheck, false)
        } else {
            let terminal_session_confirmation =
                terminate_project_live_work(state, &project_id, &mut audit_store);
            let assessment = state.app_shell.state_mut().close_project(&project_id);
            let closed = matches!(
                assessment,
                Ok(tekstide_core::close::CloseAssessment::SafeToClose)
            );
            (terminal_session_confirmation, closed)
        };

    if let Some(store) = audit_store.as_mut() {
        tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
            .record_safe_close_decision(
                project_id.clone(),
                // RFC-079 D2: the three-state value and whether the close completed go to
                // the producer as they are -- no `for_audit_record() && closed` collapse
                // to a bool here, which is what recorded a close with nothing to check as
                // `Failed`. The mapping to an outcome, including a close that did not
                // complete, is core's (`safe_close_closed_outcome`).
                tekstide_core::audit::SafeCloseDecision::Closed {
                    operation_id,
                    terminal_session: terminal_session_confirmation,
                    close_completed: closed,
                },
            );
    }

    // Containment watch (2026-11-18): raised only when the close actually
    // went through and at least one live terminal was checked and could
    // not be confirmed empty -- never on a refused close (nothing was
    // terminated) and never on the vacuous "nothing to check" case
    // (`containment_notice_warranted`'s own doc).
    //
    // **Why this combination has no integration test, checked rather
    // than assumed untestable.** `closed` becomes `true` only once
    // `close_project`'s own fresh `assess_project_close` re-check finds
    // nothing blocking -- which requires every terminal
    // `terminate_project_live_work`'s loop touched to have already
    // transitioned out of `terminal_status_is_active` (`mark_terminal_exited`/
    // `transition_terminal_status`, both gated on `outcome` being
    // `Some`). Every way to reach `NotConfirmed` *except* "signalled,
    // produced a real outcome, but the final re-enumeration still found
    // a survivor" (no live pane; `request_terminate` returning `Err`)
    // skips that transition, so the terminal stays active and the
    // close is refused before this line runs. The one way that does
    // transition it requires a real process surviving `SIGKILL` through
    // its own grace period -- a genuine OS-level race this project's
    // own `test-process-leak.md` already treats as intermittent at the
    // layer below this one, not something a fast unit test can force
    // deterministically. Covered instead at the two boundaries that
    // *are* deterministic: `containment_notice_warranted`'s
    // own exhaustive unit test, and the vacuous case this decision was
    // written to fix.
    //
    // **That exclusion is a property of `close_project`'s own fresh
    // re-assessment, one layer away -- not of this function (review 695
    // accepted-section note).** If a future slice stops letting a
    // pane-less active terminal block a close, the benign cases named
    // above start reaching `closed == true` un-transitioned, and this
    // whole comment's reasoning needs rechecking rather than assumed
    // still true.
    if closed && containment_notice_warranted(terminal_session_confirmation) {
        state.containment_notice = Some(ContainmentNotice);
    }

    if closed {
        // Closing the project drops its watch owner: its watches and its event
        // stream go with it (RFC-026 R6, by ownership).
        state.project_watches.remove(&project_id);
        // RFC-082 slice A: the same, for the confirmed close.
        state.mimlys.forget_project(&project_id);
        remove_project_recovery_records_best_effort(&project_id);
        finish_project_close_navigation(state);
    }
    // If the close is refused (a dirty file, a pending approval or a review-ready
    // change), nothing live was ever touched (D1, directly above) and the project stays
    // open. The modal is already closed (`Message::ModalActivate`'s own
    // `state.modal.take()`), so this is a known, disclosed limitation -- the user sees
    // the project still present, not a silently-eaten close -- rather than a forced
    // bypass of the assessment, which §6 explicitly forbids. **RFC-066 Amendment 1
    // (D10): the audit record above still unconditionally claims `Closed`, including on
    // this refused path -- not fixed here, PR-066-B's own job.**
}

/// RFC-066 D1: whether `assessment` blocks for any reason other than a live process --
/// the one reason `apply_project_close_confirmation`'s own termination step can resolve.
/// A project blocked *only* by running processes (or not blocked at all) is the case it
/// may still terminate something for; any other reason (a dirty file, a pending approval,
/// a review-ready change, or a provider-state problem it cannot even enumerate) must
/// refuse before touching anything live, since terminating would not change that answer.
/// `UnsupportedOrUnknown` is treated as blocked, the same conservative reading
/// `attempt_close_project_tab` already gives it (leaves the project untouched rather than
/// guessing at reasons that were never computed).
fn close_assessment_blocked_by_more_than_running_processes(
    assessment: &tekstide_core::close::CloseAssessment,
) -> bool {
    match assessment {
        tekstide_core::close::CloseAssessment::SafeToClose => false,
        tekstide_core::close::CloseAssessment::NeedsConfirmation { reasons } => {
            reasons.iter().any(close_reason_blocks)
        }
        tekstide_core::close::CloseAssessment::UnsupportedOrUnknown { .. } => true,
    }
}

/// **The one test of whether a close reason blocks the close.** Every reason but a live process
/// does: confirming ends a process, and ends nothing else (RFC-066 D1). The check above and the
/// blocked dialog's *"Blocked by:"* line both use this function, so the dialog can list only what
/// the predicate blocks on, and the two cannot drift apart (review 752, item 1).
fn close_reason_blocks(reason: &tekstide_core::close::CloseReason) -> bool {
    reason.code != tekstide_core::close::CloseReasonCode::RunningProcess
}

/// RFC-043 PR-043-C: the one place `terminate_project_live_work` reads
/// a `request_terminate` call's own events, factored out so it is
/// checkable directly against a synthetic `Vec<TerminalRuntimeEvent>`
/// rather than only through a real, spawned process. Returns `outcome`
/// (`None` if `request_terminate` produced no `Terminated` event at
/// all) and `confirmed`, read from `SessionConfirmedEmpty`'s own field
/// -- **not** derived from `outcome`'s variant, which is exactly the
/// bug this factoring exists to make impossible to reintroduce by
/// accident. `confirmed` defaults to `false`, never a hopeful `true`,
/// if `SessionConfirmedEmpty` is somehow absent (D3's own honesty rule,
/// applied at this layer too); in practice `request_terminate` always
/// pushes it immediately before `Terminated` on every return path, so
/// this default is a floor, not a case this crate expects to hit.
fn terminated_outcome_and_session_confirmation(
    events: Vec<TerminalRuntimeEvent>,
) -> (Option<TerminationOutcome>, bool) {
    let mut outcome = None;
    let mut confirmed = false;
    for event in events {
        match event {
            TerminalRuntimeEvent::Terminated { outcome: o, .. } => outcome = Some(o),
            TerminalRuntimeEvent::SessionConfirmedEmpty { confirmed: c, .. } => confirmed = c,
            _ => {}
        }
    }
    (outcome, confirmed)
}

/// Whether a close's [`TerminalSessionConfirmation`] should raise [`ContainmentNotice`] --
/// exactly the one case the containment-watch decision (`release-checklist.md`, 2026-11-18)
/// names: "a session we tried to empty had survivors, or could not be ruled empty." Never on
/// `NothingToCheck` (the decision's own "do not fire on the benign cases" -- a project with no
/// live terminal was never promised anything to confirm) and never on `Confirmed`.
///
/// **The type itself lives in `tekstide_core::audit` (RFC-079 D2), defined once and used
/// here, not mirrored.** It used to be defined in this file, with a `for_audit_record() ->
/// bool` that collapsed the three states one call before the audit record was written; that
/// collapse is what recorded a close with nothing to check as `Failed`. The audit mapping
/// is now core's job (`safe_close_closed_outcome`), over the three states, so there is no
/// bool left here to collapse them into. Exhaustive, no wildcard: a fourth state must decide
/// here whether it notifies.
fn containment_notice_warranted(confirmation: TerminalSessionConfirmation) -> bool {
    match confirmation {
        TerminalSessionConfirmation::NotConfirmed => true,
        TerminalSessionConfirmation::NothingToCheck | TerminalSessionConfirmation::Confirmed => {
            false
        }
    }
}

/// §6's own step 2, generalized to every terminal `assess_project_close`
/// already counts as live -- both a plain terminal
/// (`terminal_status_is_active` directly) and one an agent run owns (an
/// active run with no active terminal of its own is the other half of
/// `running_processes`' computation) end up retired before step 3 runs.
/// `live_terminal_ids` is a snapshot taken once, before any mutation --
/// the same reason every other multi-step orchestration in this module
/// reads its work list up front rather than re-deriving it mid-loop.
///
/// **RFC-043 PR-043-C: returns the real, session-wide observation now,
/// not an inference from the leader's own outcome.** Before this slice,
/// this returned whether every terminated terminal's own outcome variant
/// (`Exited`/`TerminatedBySignal`/`KilledAfterTimeout`, not
/// `OrphanedUnknown`/`Failed`) looked like confirmation -- a fact about
/// the *leader's own process group*, which said nothing about a
/// backgrounded job (`cmd &`) surviving in a sibling group inside the
/// same session. `request_terminate` now signals and re-enumerates the
/// whole *session* (RFC-043 D1/D2), and
/// [`TerminalRuntimeEvent::SessionConfirmedEmpty`]'s own `confirmed`
/// field is D3's real, independent re-scan of it, taken immediately
/// before `request_terminate` returns -- this function reads that field
/// directly (`terminated_outcome_and_session_confirmation`) instead of
/// re-deriving an approximation of it from `outcome`. See
/// `SafeCloseDecision::Closed`'s own doc for what still sits outside the
/// claim: only a process that left the session entirely (`setsid`; a
/// `nohup` or `disown` job stays in the session and is ended), not a
/// surviving in-session backgrounded job any more. That is a limit of
/// the close, not an opt-out it offers (RFC-043, *Decided 2026-12-07*).
///
/// **Returns [`TerminalSessionConfirmation`], not a bare `bool`**
/// (containment-watch decision, 2026-11-18): see that type's own doc
/// for the defect this closes.
fn terminate_project_live_work(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
    audit_store: &mut Option<tekstide_core::audit::AuditStore>,
) -> TerminalSessionConfirmation {
    let Some(project) = state.app_shell.state().project(project_id) else {
        return TerminalSessionConfirmation::NothingToCheck;
    };
    let live_terminal_ids: Vec<TerminalId> = project
        .terminal_sessions()
        .iter()
        .filter(|terminal| tekstide_core::project::terminal_status_is_active(terminal.status()))
        .map(|terminal| terminal.id.clone())
        .collect();

    // Containment watch (2026-11-18): `any_checked` is what the old,
    // single `bool` accumulator could not express -- a project whose
    // only live work is an active agent run with no terminal of its
    // own (`running_processes`, `project/session.rs`) opens this
    // function with `live_terminal_ids` empty, so the loop below never
    // runs. The old accumulator's hopeful `true` default then read as
    // "checked, and confirmed empty" for a close that checked nothing
    // at all. `any_checked` makes that case its own answer
    // (`TerminalSessionConfirmation::NothingToCheck`) instead of
    // silently reusing `Confirmed`'s.
    let mut any_checked = false;
    let mut all_confirmed = true;
    for terminal_id in live_terminal_ids {
        any_checked = true;
        let Some(pane_index) = state
            .terminal_panes
            .iter()
            .position(|pane| pane.terminal_id() == &terminal_id)
        else {
            // No live pane for a terminal the project still lists as
            // active -- cannot terminate a process this crate holds no
            // handle to; not confirmed, but not fatal to the rest of the
            // close either.
            all_confirmed = false;
            continue;
        };
        let mut pane = state.terminal_panes.remove(pane_index);

        let request = TerminationRequest {
            source: TerminationRequestSource::ProjectClose,
            reason: BoundedRuntimeSummary::new("project closed with live work"),
        };
        let (outcome, session_confirmed) = match pane.request_terminate(
            request,
            PROJECT_CLOSE_SIGTERM_TIMEOUT,
            PROJECT_CLOSE_SIGKILL_TIMEOUT,
        ) {
            Ok(events) => terminated_outcome_and_session_confirmation(events),
            Err(_) => (None, false),
        };
        let Some(outcome) = outcome else {
            all_confirmed = false;
            continue;
        };
        all_confirmed &= session_confirmed;

        let owning_agent_run_id = state
            .app_shell
            .state()
            .project(project_id)
            .and_then(|project| {
                project
                    .agent_runs()
                    .iter()
                    .find(|run| run.terminal_id.as_ref() == Some(&terminal_id))
                    .map(|run| run.id.clone())
            });
        if let Some(agent_run_id) = owning_agent_run_id {
            apply_agent_terminal_outcome_and_record(
                state,
                project_id,
                &agent_run_id,
                &terminal_id,
                &outcome,
                audit_store,
            );
        } else if let Some(project) = state.app_shell.state_mut().project_mut(project_id) {
            // Mirrors `record_terminal_exit`'s own outcome mapping for a
            // plain terminal: a clean exit records the real exit code,
            // anything else transitions to `Failed` via the more general
            // status API -- the session bar stops lying either way.
            //
            // 2026-11-10: and mirrors that function's own 2026-11-10
            // correction too, for the identical reason stated there --
            // `CommittedToExit` is pulled out of the wildcard
            // deliberately, not left for it to render as "failed."
            //
            // Review 668: and mirrors that site's own follow-up too --
            // the wildcard itself is gone, written out as
            // `TerminatedBySignal | KilledAfterTimeout | OrphanedUnknown
            // | Failed`, so a future variant fails to compile here
            // instead of silently joining "failed."
            let _ = match &outcome {
                TerminationOutcome::Exited { exit_status } => {
                    project.mark_terminal_exited(&terminal_id, Some(*exit_status))
                }
                TerminationOutcome::CommittedToExit { .. } => {
                    project.mark_terminal_exited(&terminal_id, None)
                }
                TerminationOutcome::TerminatedBySignal { .. }
                | TerminationOutcome::KilledAfterTimeout { .. }
                | TerminationOutcome::OrphanedUnknown { .. }
                | TerminationOutcome::Failed { .. } => {
                    project.transition_terminal_status(&terminal_id, TerminalStatus::Failed)
                }
            };
            // RFC-030 PR-030-B, review 411 R-a: the same trigger
            // `record_terminal_exit`'s own plain-terminal branch now has,
            // for consistency across every site where a managed process
            // belonging to this project ends -- even though this project
            // is itself closing and the result will very likely land on
            // a `project_mut` that no longer finds anything (a silent
            // no-op, the same shape `Message::GitSummaryComputed`'s
            // handler already tolerates).
            trigger_git_summary_refresh(&mut state.app_shell, project_id);
        }

        if let Some(store) = audit_store.as_mut() {
            tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
                .record_plain_terminal_terminated(project_id.clone(), terminal_id, &outcome);
        }
    }

    if !any_checked {
        TerminalSessionConfirmation::NothingToCheck
    } else if all_confirmed {
        TerminalSessionConfirmation::Confirmed
    } else {
        TerminalSessionConfirmation::NotConfirmed
    }
}

/// After a close actually removed the project: if no project is active
/// any more, the board is the only sensible place left to show (an
/// `ActiveProjectWorkspace` route with no active project renders
/// nothing meaningful) -- `go_to_project_board` already exists for
/// exactly this. If a different project became active (`close_project`'s
/// own `remove_active_project_session` picks `projects().first()`),
/// leave the route as it is: closing a background tab must not yank the
/// user away from whatever they were doing, and closing the active tab
/// naturally shows whichever project took its place, the same "closing
/// the active tab lands you on the next one" convention every tab strip
/// already has.
fn finish_project_close_navigation(state: &mut State) {
    if state.app_shell.state().active_project_id().is_none() {
        go_to_project_board(state);
    } else {
        ensure_explorer_scanned(state);
    }
}

/// RFC-038 PR-038-A/B: the Project Board's path field, in both the
/// places it can appear. Mirrors the shape
/// [`handle_editor_key`]/[`handle_trust_settings_key`] already establish
/// for their own `MainArea` zones -- a no-op guard, then a direct match
/// on the key -- but has no `active_project()` to check: the empty-board
/// case is exactly the state that exists *because* there is none, and
/// the populated-board case (PR-038-B) is deliberately independent of
/// which project, if any, is active.
fn handle_project_board_path_field_key(state: &mut State, key: &input::KeyPress) -> Task<Message> {
    if !path_field_is_showing(state) {
        return Task::none();
    }
    match &key.key {
        keyboard::Key::Character(typed) => {
            // RFC-028 D9: `.command()`, not `.control()` -- see
            // `run_report.rs`'s own `field_key`, the identical pattern.
            if key.modifiers.command() && typed.as_ref() == "v" {
                return iced::clipboard::read().map(Message::PathFieldPasteResolved);
            }
            if !key.modifiers.command() && !key.modifiers.alt() {
                push_to_path_field(state, typed);
            }
        }
        keyboard::Key::Named(keyboard::key::Named::Space) => {
            push_to_path_field(state, " ");
        }
        keyboard::Key::Named(keyboard::key::Named::Backspace) => {
            let mut chars: Vec<char> = state.path_field.chars().collect();
            chars.pop();
            state.path_field = chars.into_iter().collect();
        }
        keyboard::Key::Named(keyboard::key::Named::Enter) => {
            attempt_open_project_from_path_field(state);
        }
        // RFC-038 PR-038-B: only meaningful when the field was *asked*
        // for (`Ctrl+Alt+O`) rather than being the empty board's own
        // permanent fixture -- there is nothing else on an empty board
        // for `Escape` to reveal by dismissing the field, so it is a
        // no-op there, matching every other MainArea handler's own
        // "guard, then act" shape rather than a special case here.
        keyboard::Key::Named(keyboard::key::Named::Escape) if state.path_field_requested => {
            state.path_field_requested = false;
            state.path_field.clear();
            state.path_field_notice = None;
        }
        _ => {}
    }
    Task::none()
}

/// The one place `state.path_field` grows, from either source (typing a
/// character, or [`Message::PathFieldPasteResolved`]'s pasted content) --
/// so [`MAX_PATH_FIELD_CHARS`] is enforced exactly once, the same
/// "one bounding point, not two" shape `attempt_paste_into_terminal`'s
/// own `MAX_PASTE_BYTES` cap uses for terminal paste. Silently stops
/// accepting more once the cap is hit, rather than truncating and
/// continuing -- a path this long has already left "someone typed a
/// real path" and entered "something is wrong," and continuing to
/// accumulate would trade one bound for a different one.
fn push_to_path_field(state: &mut State, text: &str) {
    let remaining = MAX_PATH_FIELD_CHARS.saturating_sub(state.path_field.chars().count());
    if remaining == 0 {
        return;
    }
    state.path_field.extend(text.chars().take(remaining));
}

/// RFC-038 PR-038-A: `Enter`'s real handler, and the field's second
/// (only other) call to `add_project_from_path` alongside `main.rs`'s
/// own -- see `what-a-path-field-must-not-trust.md` §5 and
/// `add_project_from_path_is_called_exactly_once_from_main_rs_and_nowhere_else`'s
/// updated allow-list. Mirrors `apply_workspace_trust_grant`'s own
/// direct-audit-write shape (`open_real_audit_store` +
/// `AuditCoordinator::new` + the one producer call) rather than reusing
/// `main.rs`'s `open_cli_project_path_and_record`: that helper's own
/// caller (`boot()`) `eprintln!`s and exits on `Err`, which
/// `what-a-path-field-must-not-trust.md` §2 says is catastrophic here --
/// a typo must never close the application. This function's failure
/// path renders instead, and the application keeps running either way.
/// **RFC-038 PR-038-D finding, fixed here retroactively**: a typed path
/// matching a recent project's canonical root inherits that project's
/// *cached* trust (`AppState::add_project_session`) with nothing to
/// confirm it against the durable audit store -- the same gap
/// [`reopen_recent_project`]'s own doc explains fixing at its own,
/// newer call site. A user who once granted trust to a project, closed
/// it, then retyped its exact path here got `Trusted` back with no
/// re-verification. [`verify_restored_trust`] closes it: the same
/// demotion pass `State::new` already runs once at boot.
fn attempt_open_project_from_path_field(state: &mut State) {
    state.path_field_notice = None;
    state.project_open_blocked_notice = None;
    let path = state.path_field.clone();

    let Some(state_root) = open_real_recovery_state_root() else {
        // RFC-058: see `reopen_recent_project`'s own identical fallback.
        match state.app_shell.add_project_from_path(&path) {
            Ok(tekstide_core::app::AddProjectOutcome::Added(project_id)) => {
                finish_opening_path_field_project(state, project_id);
            }
            Ok(tekstide_core::app::AddProjectOutcome::FocusedExisting(_)) => {
                state.path_field.clear();
                state.path_field_requested = false;
            }
            Err(error) => {
                state.path_field_notice = Some(PathFieldError::from_validation_error(&error));
            }
        }
        return;
    };

    match state
        .app_shell
        .add_project_from_path_protected(&path, &state_root)
    {
        Ok(tekstide_core::app::ProjectOpenOutcome::Added(project_id)) => {
            finish_opening_path_field_project(state, project_id);
        }
        Ok(tekstide_core::app::ProjectOpenOutcome::FocusedExisting(_)) => {
            // Same as `open_cli_project_path_and_record`'s own
            // `FocusedExisting` arm: nothing new happened, so no record.
            state.path_field.clear();
            state.path_field_requested = false;
        }
        // RFC-058 D8: deliberately does not clear `path_field` either --
        // same reasoning as the `Err` arm below, a refused attempt is
        // exactly what the user needs to see, not have silently wiped.
        Ok(tekstide_core::app::ProjectOpenOutcome::Blocked { holder_pid, .. }) => {
            log_project_open_blocked(holder_pid);
            state.project_open_blocked_notice = Some(ProjectOpenBlockedNotice { holder_pid });
        }
        Err(error) => {
            // Deliberately does not clear `path_field`: a rejected path
            // is exactly what the user needs to see and correct, not
            // have silently wiped out from under them.
            state.path_field_notice = Some(PathFieldError::from_validation_error(&error));
        }
    }
}

/// The `Added` arm [`attempt_open_project_from_path_field`] shares with
/// no other call site -- its own `path_field` cleanup is specific to the
/// field this attempt came from, unlike [`finish_opening_reopened_project`]'s.
fn finish_opening_path_field_project(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
) {
    record_new_project_added(state, project_id.clone());
    reconcile_project_watch(state, &project_id);
    verify_restored_trust(&mut state.app_shell, &mut state.audit_health);
    apply_configured_project_settings(&mut state.app_shell, &state.configuration);
    load_earlier_transcripts_for_opened_project(state, &project_id);
    trigger_git_summary_refresh(&mut state.app_shell, &project_id);
    // RFC-027 PR-027-C, Amendment 1: a typed path reaching a project with
    // recovery records is as much a reopen as the board's own row is.
    offer_recovery_for_opened_project(state, &project_id);
    state.path_field.clear();
    state.path_field_requested = false;
}

/// [`attempt_open_project_from_path_field`]'s own audit write -- same
/// shape `main.rs`'s `record_project_added_if_possible` uses
/// (best-effort: a failed audit write must never turn a real,
/// already-successful project add into a visible failure), reached
/// directly rather than through that private `main.rs` function, since
/// `shell.rs` already owns this exact `open_real_audit_store` +
/// `AuditCoordinator::new` shape for every other GUI-triggered producer
/// (`apply_workspace_trust_grant`, `revoke_workspace_trust`).
/// The shared audit write behind both of this crate's non-CLI
/// `add_project_from_path` call sites (the path field,
/// `attempt_open_project_from_path_field`, and the folder browser,
/// `choose_current_browsed_directory`) -- same shape `main.rs`'s
/// `record_project_added_if_possible` uses (best-effort: a failed audit
/// write must never turn a real, already-successful project add into a
/// visible failure), reached directly rather than through that private
/// `main.rs` function, since `shell.rs` already owns this exact
/// `open_real_audit_store` + `AuditCoordinator::new` shape for every
/// other GUI-triggered producer (`apply_workspace_trust_grant`,
/// `revoke_workspace_trust`).
fn record_new_project_added(state: &mut State, project_id: tekstide_core::project::ProjectId) {
    let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    else {
        return;
    };
    let _ = tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
        .record_project_added(project_id);
}

/// RFC-038 PR-038-G: opens the folder browser, at `$HOME` (falling back
/// to the filesystem root -- see [`starting_browse_directory`]). Both
/// `Ctrl+Alt+B` and the real "Browse..." button call this, so a
/// keyboard user and a mouse user reach the exact same setup, not two
/// independently-maintained copies of it.
///
/// If even the fallback somehow fails to scan (a pathological
/// environment with no readable filesystem root at all), this is a
/// silent no-op -- the same "nothing sensible to do" precedent
/// `attempt_terminal_launch`'s own "no active project" branch already
/// sets, rather than opening a modal with nothing real to show.
fn open_folder_browser(state: &mut State) {
    // RFC-040 PR-040-B: see `reopen_recent_project`'s own doc. Harmless
    // to the `Ctrl+Alt+B` keyboard route this function also serves, for
    // the same reason `switch_to_project_tab`'s guard is.
    if state.modal.is_some() {
        return;
    }
    let start = starting_browse_directory();
    if let Ok(scan) = tekstide_core::project::root::browse_directory(
        &start,
        &tekstide_core::project::root::FileExplorerScanPolicy::linux_mvp(),
    ) {
        state.modal = Some(ModalContent::FolderBrowser(FolderBrowserModal {
            scan,
            highlight: 0,
            navigate_failed: None,
            open_error: None,
        }));
    }
}

/// RFC-040 PR-040-C: `Message::OpenHelpButtonPressed`'s handler, and the
/// same function the keyboard accelerator's `RoutedInput::Shell` arm
/// now calls too -- the same "one setup, two routes to it" shape
/// `open_folder_browser` just above already established. The guard is
/// a genuine no-op for the keyboard path (`non_modal_subscription`
/// already keeps `RoutedInput::Shell` from firing while a modal is
/// open), not a behaviour change for it -- see that call site's own
/// doc.
fn open_help(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state.modal = Some(ModalContent::Help);
}

/// `$HOME`, falling back to the filesystem root if unset or not a real,
/// readable directory -- the same `std::env::var_os("HOME")` convention
/// `tekstide-core`'s own config/profile/recent-project-store code
/// already uses (`config/path.rs`, `agent/profile.rs`,
/// `recent/store.rs`), read directly here since this crate has
/// no shared home-directory helper of its own yet to reuse.
fn starting_browse_directory() -> std::path::PathBuf {
    std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .filter(|home| home.is_dir())
        .unwrap_or_else(|| std::path::PathBuf::from("/"))
}

/// RFC-038 PR-038-G: `Space`'s real handler -- commits
/// `scan.current_dir` (the directory currently being *shown*, not
/// whichever row is highlighted) as the new project, through the exact
/// same `add_project_from_path` entry point every other route uses.
/// Mirrors [`attempt_open_project_from_path_field`]'s own shape: never
/// exits, never touches core's canonicalisation/symlink logic directly
/// (`what-a-path-field-must-not-trust.md` §6 applies unchanged -- a
/// directory found by browsing is untrusted exactly as a typed one is),
/// and a failure is recorded on the modal rather than closing it, so
/// the user can back out or try another folder.
/// **RFC-038 PR-038-D finding, fixed here retroactively**: see
/// `attempt_open_project_from_path_field`'s own doc comment for the
/// same gap and the same fix -- a browsed path matching a recent
/// project's canonical root inherited cached trust with no audit-store
/// confirmation, which this call site shared before this fix.
fn choose_current_browsed_directory(state: &mut State) {
    let Some(ModalContent::FolderBrowser(modal)) = state.modal.as_mut() else {
        return;
    };
    modal.open_error = None;
    // 743 round 4: only the latest action's result shows. A leftover from an
    // earlier `Enter`, pinned under *Current:*, would read as the current
    // folder having failed to open.
    modal.navigate_failed = None;
    let path = modal.scan.current_dir.clone();

    let Some(state_root) = open_real_recovery_state_root() else {
        // RFC-058: see `reopen_recent_project`'s own identical fallback.
        match state.app_shell.add_project_from_path(&path) {
            Ok(tekstide_core::app::AddProjectOutcome::Added(project_id)) => {
                finish_opening_browsed_project(state, project_id);
            }
            Ok(tekstide_core::app::AddProjectOutcome::FocusedExisting(_)) => {
                state.modal = None;
            }
            Err(error) => {
                if let Some(ModalContent::FolderBrowser(modal)) = state.modal.as_mut() {
                    modal.open_error = Some(PathFieldError::from_validation_error(&error));
                }
            }
        }
        return;
    };

    match state
        .app_shell
        .add_project_from_path_protected(&path, &state_root)
    {
        Ok(tekstide_core::app::ProjectOpenOutcome::Added(project_id)) => {
            finish_opening_browsed_project(state, project_id);
        }
        Ok(tekstide_core::app::ProjectOpenOutcome::FocusedExisting(_)) => {
            state.modal = None;
        }
        // RFC-058 D8: a second instance does not open a duplicate. The
        // modal closes (there is nothing further to browse for) and the
        // same shared notice the other two real open call sites use
        // reports it, once the modal that would otherwise cover it is
        // gone.
        Ok(tekstide_core::app::ProjectOpenOutcome::Blocked { holder_pid, .. }) => {
            state.modal = None;
            log_project_open_blocked(holder_pid);
            state.project_open_blocked_notice = Some(ProjectOpenBlockedNotice { holder_pid });
        }
        Err(error) => {
            if let Some(ModalContent::FolderBrowser(modal)) = state.modal.as_mut() {
                modal.open_error = Some(PathFieldError::from_validation_error(&error));
            }
        }
    }
}

/// The `Added` arm [`choose_current_browsed_directory`] shares with no
/// other call site -- its own modal-close-before-recovery-offer ordering
/// is specific to this call site's own `state.modal.is_some()` guard
/// dependency, unlike the other two real open call sites' own helpers.
fn finish_opening_browsed_project(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
) {
    record_new_project_added(state, project_id.clone());
    reconcile_project_watch(state, &project_id);
    verify_restored_trust(&mut state.app_shell, &mut state.audit_health);
    apply_configured_project_settings(&mut state.app_shell, &state.configuration);
    load_earlier_transcripts_for_opened_project(state, &project_id);
    trigger_git_summary_refresh(&mut state.app_shell, &project_id);
    state.modal = None;
    // RFC-027 PR-027-C, Amendment 1: after clearing the folder browser's own
    // modal, never before -- `offer_recovery_for_opened_project`'s own
    // `state.modal.is_some()` guard must see the slot empty, the same ordering
    // reason every other modal-opening call in this file already respects.
    offer_recovery_for_opened_project(state, &project_id);
}

/// RFC-038 PR-038-G: `Enter`'s real handler for the folder browser --
/// navigates into the highlighted row (`Parent` or a subdirectory),
/// re-scanning at the new location. Distinct from
/// [`choose_current_browsed_directory`] (`Space`): this never calls
/// `add_project_from_path` and never closes the modal -- it only moves
/// where the browser is looking.
///
/// A failed navigation (permission changed, directory removed, racing
/// the earlier scan) leaves `scan`/`highlight` at the last good state
/// and sets `navigate_failed` instead -- the same "keep the last good
/// state, render the failure alongside it" shape `PathFieldError`
/// already established.
fn navigate_folder_browser(modal: &mut FolderBrowserModal) {
    // 743 round 4: only the latest action's result shows. An earlier `Space`
    // failure is not this action's, and would sit under *Current:* as if it were.
    modal.open_error = None;
    let rows = crate::surface::explorer::visible_browse_rows(&modal.scan);
    let Some(row) = rows.get(modal.highlight) else {
        return;
    };
    let target = match row {
        crate::surface::explorer::BrowseRow::Parent => modal.scan.parent_dir.clone(),
        crate::surface::explorer::BrowseRow::Node(node) => Some(node.path.clone()),
    };
    let Some(target) = target else {
        return;
    };

    match tekstide_core::project::root::browse_directory(
        &target,
        &tekstide_core::project::root::FileExplorerScanPolicy::linux_mvp(),
    ) {
        Ok(new_scan) => {
            modal.scan = new_scan;
            modal.highlight = 0;
            modal.navigate_failed = None;
        }
        Err(_) => {
            modal.navigate_failed = Some(target);
        }
    }
}

/// Shared between [`handle_approval_history_key`]'s Enter handling and
/// [`approval_history_entry_view`]'s own control-vs-plain-text decision
/// -- one definition of "live," not two that could drift apart.
fn approval_request_is_live(
    request: &tekstide_core::domain::ApprovalRequest,
    is_expired: bool,
) -> bool {
    request.decision == tekstide_core::domain::ApprovalDecision::Pending && !is_expired
}

/// RFC-019 PR-019-D: `Ctrl+S`'s real handler. status-mapping-honesty-fixes
/// (response 196) amended this function's own scope boundary to correct
/// it: it used to re-read `ProjectContentStatus::Conflict` off
/// `workspace.status()` after the save call returned, coupling the
/// shell to however core happened to *summarise* the failure rather than
/// to the failure itself -- which is exactly why fixing `save_active_document`'s
/// own status-mapping defect (Fix 2) broke this function. The reason a
/// save failed is already on the value the call returns
/// (`ProjectContentError::Save(error)` carries `error.decision()`), so
/// this reads it directly. Any other failure is left to `editor::view`'s
/// own `chrome_line`/state rendering (`TextDocumentState::SaveError`),
/// the same "rendered by the surface, not a second notice" shape
/// `terminal_launch_notice` deliberately does *not* use here.
fn attempt_save_active_document(state: &mut State) {
    let result = state.app_shell.save_active_project_text_document();
    if matches!(result, Ok(tekstide_core::content::SaveDecision::Saved)) {
        // RFC-027 D11, measurement 6: the record's reason just ended, successful save
        // included even when nothing was actually rewritten (a clean document still
        // counts as "saved" -- RFC-065 review 477's own lesson, and the same reason this
        // slice's own periodic tick never wrote one for a clean document in the first
        // place).
        remove_active_document_recovery_record_best_effort(state);
    }
    let Err(tekstide_core::project::ProjectContentError::Save(error)) = result else {
        return;
    };
    if error.decision() != tekstide_core::content::SaveDecision::BlockedExternalChange {
        return;
    }
    open_external_change_dialog_for_active_document(state);
}

/// RFC-027 D11: the active document's own recovery record, removed the moment its save
/// succeeds. Reads the relative path from the active document itself rather than from
/// `result`, since `SaveDecision` does not carry a path and a save never changes which
/// document is active.
fn remove_active_document_recovery_record_best_effort(state: &State) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(document) = project.content_workspace().active_document() else {
        return;
    };
    let Some(state_root) = open_real_recovery_state_root() else {
        return;
    };
    let _ = tekstide_core::recovery::remove_recovery_record(
        &state_root,
        project.id().as_str(),
        &document.target().selected_relative_path,
    );
}

/// RFC-026, release 0.29.0: the dialog [`attempt_save_active_document`]'s own
/// `BlockedExternalChange` arm opens, factored out so it is also reachable directly --
/// a user-driven reload, not only one discovered by trying to save and having it refused.
///
/// No status guard here: a real save attempt must still open this for every
/// `BlockedExternalChange`, including a deleted file (`ExternalDeleted`), the same "never
/// silent" behaviour it always had -- this function fixes nothing about that path. The direct
/// Reload button is the only new caller, and its own visibility (`editor::view`, shown only
/// for `ExternalChanged`/`Conflict`) is the guard for it, the same trust `editor-save-button`'s
/// handler already places in its own render condition rather than re-checking it here.
fn open_external_change_dialog_for_active_document(state: &mut State) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(document) = project.content_workspace().active_document() else {
        return;
    };
    // RFC-019 PR-019-E: a `BlockedExternalChange` refusal covers both a
    // genuine conflict (local edits would be lost) and a clean document
    // that merely changed on disk (nothing would be lost) --
    // `TextDocument::save()` already computed which one this is
    // (`block_external_change`'s own `if self.is_dirty()` branch), so
    // this reads `document.state()` rather than re-deriving it.
    let had_local_edits = document.state() == tekstide_core::content::TextDocumentState::Conflict;
    let relative_path = document.target().selected_relative_path.clone();
    state.modal = Some(ModalContent::ExternalChange(ExternalChangeModal {
        relative_path,
        had_local_edits,
        focus: ExternalChangeButton::Dismiss,
    }));
}

/// RFC-040 PR-040-C: `Message::SaveActiveDocumentButtonPressed`'s
/// handler -- not shared with the keyboard arm the way
/// `launch_terminal_in_active_project` is, since `attempt_save_active_document`
/// is already a standalone function with no route/mode change to
/// duplicate; this just adds the guard a real click needs and did not
/// have before (see `reopen_recent_project`'s own doc).
fn save_active_document_button_pressed(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    attempt_save_active_document(state);
}

/// RFC-076 D1/D5: the real effect of all six scale actions --
/// `update`'s `Shell` arm calls this with the one step (or
/// `tekstide_core::interface_scale::INTERFACE_SCALE_RESET`) each chord
/// names. Updates `state.interface_scale` unconditionally (there is
/// nothing to refuse: every caller passes one of six fixed, known-good
/// values, never user text), then persists it best-effort through
/// [`resolve_agent_run_state_dir`] -- reused rather than a second
/// `AppStatePathProvider::default_for_host()` resolution written fresh,
/// per that function's own doc on why every state-writing call site in
/// this crate should share it: free test isolation, not only
/// deduplication. **A write failure changes nothing about this session**
/// -- the scale still applies immediately either way; only next
/// launch's own starting value is at risk, and `load_interface_scale`'s
/// own "any problem at all degrades to the reset value" rule already
/// covers that.
///
/// **Review 659's own required item: the failure is no longer
/// invisible.** `state.interface_scale_save_failed` is updated from the
/// real `Result`, not left at whatever it was -- a failure sets it, a
/// *success* clears it, so a transient problem (a full disk that frees
/// up) stops being reported the moment a later press actually saves.
/// `project_board_interface_scale_notifications` is what a user sees
/// for this; this function is only ever the writer of the flag, never
/// its reader.
fn set_interface_scale(state: &mut State, scale: f32) {
    state.interface_scale = scale;
    let saved = resolve_agent_run_state_dir().is_some_and(|state_dir| {
        tekstide_core::interface_scale::save_interface_scale(&state_dir, scale).is_ok()
    });
    state.interface_scale_save_failed = !saved;
}

/// RFC-076 PR-076-C, D4's own amendment: `Message::CycleInterfaceScaleButtonPressed`'s
/// handler -- the top bar's own "Text size" button. Advances to the next entry of
/// [`tekstide_core::interface_scale::INTERFACE_SCALE_STEPS`], **clamped at the largest
/// step, never wrapping back to the smallest** (response 660's own required correction:
/// wrapping would make the one button that exists to make text larger occasionally make it
/// smaller instead, at the exact moment a reader pressed it because they could not read the
/// screen -- the one population this control cannot assume will read its own label closely
/// enough to notice). "Reset" (below) is the only way back to the default from here, which
/// is the model a reader already has: *bigger*, and a separate, explicit *back to normal*.
/// A scale that is not exactly one of the five steps (never true in practice -- every
/// writer is this function or [`reset_interface_scale_button_pressed`], and both always
/// assign one of the five constants or
/// [`tekstide_core::interface_scale::INTERFACE_SCALE_RESET`] verbatim, never a derived
/// float) starts at the smallest step rather than panicking on a position that does not
/// exist.
fn cycle_interface_scale_button_pressed(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    use tekstide_core::interface_scale::{INTERFACE_SCALE_RESET, INTERFACE_SCALE_STEPS};
    let current_index = INTERFACE_SCALE_STEPS
        .iter()
        .position(|&step| step == state.interface_scale());
    let next_scale = match current_index {
        Some(index) => INTERFACE_SCALE_STEPS[(index + 1).min(INTERFACE_SCALE_STEPS.len() - 1)],
        // PR-076-C2: unreachable in production now that `load_interface_scale` itself
        // rejects any scale off the table -- every writer, loader included, only ever
        // hands `state.interface_scale()` a member of `INTERFACE_SCALE_STEPS` or
        // `INTERFACE_SCALE_RESET`. Kept because a total `match` on a value from
        // another crate is still the right shape, but defended: landing on the reset
        // value, never `INTERFACE_SCALE_STEPS[0]`, so even this dead path cannot make
        // the one "make text larger" button make text smaller instead.
        None => INTERFACE_SCALE_RESET,
    };
    set_interface_scale(state, next_scale);
}

/// RFC-076 PR-076-C: `Message::ResetInterfaceScaleButtonPressed`'s handler -- the same
/// top-bar control's own "Reset" affordance, beside the cycle button above. Unlike that
/// button, this targets one specific, named value, the same one `Ctrl+Alt+0`
/// (`NavigationAction::ResetInterfaceScale`) does -- which is what lets that action's own
/// `control_coverage` entry read `VisibleControl` rather than `KeyboardOnly`.
fn reset_interface_scale_button_pressed(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    set_interface_scale(state, tekstide_core::interface_scale::INTERFACE_SCALE_RESET);
}

/// RFC-065 PR-065-D, D6: new work, not a loop around
/// [`attempt_save_active_document`] -- unlike that function, this never auto-opens the
/// external-change dialog for the active document specifically: with several documents in
/// play, the save-all notice this stores (shown in the editor's own chrome, naming every
/// document that was not written and why) is the "never silent" mechanism here, not a modal
/// that can speak for only one of them.
fn save_all_documents_button_pressed(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let outcome = state.app_shell.save_all_active_project_text_documents();
    // RFC-027 D11: every document this save-all actually succeeded on (RFC-065's own
    // `succeeded()` -- a clean document counts, and already has no record to remove,
    // per `remove_recovery_record`'s own "missing is not an error") has its recovery
    // record removed the same moment `attempt_save_active_document` would for one.
    if let Some(project_id) = state
        .app_shell
        .state()
        .active_project()
        .map(|project| project.id().clone())
        && let Some(state_root) = open_real_recovery_state_root()
    {
        for document_outcome in &outcome.outcomes {
            if document_outcome.succeeded() {
                let _ = tekstide_core::recovery::remove_recovery_record(
                    &state_root,
                    project_id.as_str(),
                    &document_outcome.relative_path,
                );
            }
        }
    }
    state.save_all_notice = Some(outcome);
}

/// RFC-057 D3: `Ctrl+Z`. Pops the active document's most recent undo
/// entry and applies its inverse through the same two-step
/// `replace_active_project_text`/`set_active_project_cursor` shape
/// `handle_editor_key` already uses for an ordinary edit -- undo is not a
/// third way of writing to a document, it is the same one, with
/// `apply_undo`'s own text/cursor in place of `apply_edit_key`'s. A
/// no-op, not an error, when there is no active document or nothing to
/// undo (`undo_active_project_document` returning `Ok(None)`).
fn attempt_undo_active_document(state: &mut State) {
    // Review 778 (F27): only a document that is shown. Anywhere else the chord does nothing, and
    // nothing is drawn; the keystroke still does not reach a terminal (that is F29).
    if !editor_is_shown(state) {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(document) = project.content_workspace().active_document() else {
        return;
    };
    let text = document.text().to_string();
    let Ok(Some(operation)) = state.app_shell.undo_active_project_document() else {
        return;
    };
    let result = crate::surface::editor::apply_undo(&text, &operation);
    let _ = state.app_shell.replace_active_project_text(result.text);
    let _ = state.app_shell.set_active_project_cursor(result.cursor);
    settle_editor_viewport(state);
}

/// The mirror of [`attempt_undo_active_document`], for `Ctrl+Shift+Z`.
fn attempt_redo_active_document(state: &mut State) {
    // Review 778 (F27): only a document that is shown. Anywhere else the chord does nothing, and
    // nothing is drawn; the keystroke still does not reach a terminal (that is F29).
    if !editor_is_shown(state) {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(document) = project.content_workspace().active_document() else {
        return;
    };
    let text = document.text().to_string();
    let Ok(Some(operation)) = state.app_shell.redo_active_project_document() else {
        return;
    };
    let result = crate::surface::editor::apply_redo(&text, &operation);
    let _ = state.app_shell.replace_active_project_text(result.text);
    let _ = state.app_shell.set_active_project_cursor(result.cursor);
    settle_editor_viewport(state);
}

/// Terminal launch UX handoff: the real `Ctrl+Alt+T` path, calling
/// [`launch_terminal`] once for `VisibleSlot::Primary` -- a fresh launch
/// always becomes the new `Primary` (bumping whichever session held it
/// to `Hidden`, `assign_terminal_visible_slot`'s own existing behaviour)
/// so the user can type into it immediately, matching
/// [`active_terminal_focus`]'s "only `Primary` receives keystrokes"
/// rule. Rooted in the **real project directory**, not a scratch temp
/// dir -- unlike the diagnostic demo/measurement paths, a terminal a
/// user actually asked for must open where their project is.
///
/// No active project is a silent no-op (`Ok(())`, nothing pushed),
/// matching every other `AppCommand`'s existing precedent
/// (`OpenActiveProjectWorkspace`, `ToggleActiveProjectMode`) -- not a
/// refusal worth a typed notice, since there is nothing yet to refuse.
fn attempt_terminal_launch(state: &mut State) -> Result<(), TerminalLaunchRefusal> {
    let Some(project) = state.app_shell.state().active_project() else {
        return Ok(());
    };
    let project_id = project.id().clone();
    let root = project.canonical_root_path().clone();

    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
    // Review 700's required fix: the real, user-facing launch always
    // uses `FailClosed` -- `root` is a project's own canonical path,
    // already validated by `app.rs` under that same policy, so this is
    // the right default rather than an accident of sharing
    // `launch_terminal` with the demo-seed caller below, which does not
    // have that guarantee.
    let mut pane = launch_terminal(
        &mut state.app_shell,
        project_id,
        "terminal",
        root,
        tekstide_core::project::root::SymlinkPolicy::FailClosed,
        tekstide_core::domain::VisibleSlot::Primary,
        audit_store.as_mut(),
        &mut state.audit_health,
    )?;
    pane.set_scrollback_lines(state.configuration.scrollback_lines());
    state.terminal_panes.push(pane);
    // Response 243's required fix: size the freshly launched pane
    // immediately from whatever geometry is already known, rather than
    // leaving it at the launch-time default until the next live resize.
    apply_terminal_geometry(state);
    Ok(())
}

/// RFC-040 PR-040-C: `Message::LaunchTerminalButtonPressed`'s handler,
/// and the same function the keyboard accelerator's `RoutedInput::Shell`
/// arm now calls too -- the terminal launch UX handoff's own real I/O
/// (`attempt_terminal_launch`) alongside the route/mode change, in one
/// place, the same "one setup, two routes to it" shape `open_folder_browser`
/// already established. See `reopen_recent_project`'s own doc for why
/// the guard exists alongside `opaque`'s layout capture.
fn launch_terminal_in_active_project(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let launching_in = state.app_shell.state().active_project_id().cloned();
    if let Some(project_id) = &launching_in {
        state.notices.clear_terminal_launch(project_id);
    }
    if let Err(refusal) = attempt_terminal_launch(state)
        && let Some(project_id) = launching_in
    {
        state.notices.set_terminal_launch(project_id, refusal);
    }
    state.app_shell.dispatch(AppCommand::LaunchTerminal);
    ensure_explorer_scanned(state);
}

/// **The one path a refused paste takes**, for every way a paste is refused: the audit record
/// (`record_paste_blocked`, written as for any block) and the refusal shown to the user. Called by
/// `TerminalPasteResolved`'s `Block` arm (whatever `TerminalInputPolicy::evaluate` decided) and by a
/// confirmed paste whose terminal no longer has the keyboard ([`activate_current_modal`], review 783,
/// F36), so the two cannot differ.
///
/// Review 776, round 2: a refusal for a **changed target** is answered where the user is looking, the
/// terminal shown when the paste resolves: the person to answer is whoever pressed paste, and the
/// terminal they pasted into has just stopped being the one in front of them. With none shown, it is
/// the one the paste was addressed to. Every other reason is about the addressed terminal.
///
/// **Review 783, F35: the `unwrap_or_else` default is reachable.** `evaluate` now returns
/// `WrongTerminal` when it is given **no** active terminal (it fails closed), and
/// `notices::shown_terminal` is `None` while the route draws no terminal (the Project Board, the audit
/// view) or the project is not in Terminal mode. So a paste asked for in the workspace and resolved
/// after a chord to the board is refused **on the terminal it was addressed to**. **The user sees it
/// there, when they return to that terminal**, and it stays by `notices`' own rule: until that
/// terminal's session has ended or is gone (`remove_ended`), or the next paste attempt replaces it
/// (`attempt_paste_into_terminal` clears the shown terminal's).
fn block_a_paste(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
    target: TerminalId,
    reason: tekstide_core::runtime::terminal::TerminalInputDecisionReason,
) {
    let mut audit_store =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
    if let Some(store) = audit_store.as_mut() {
        let _ = tekstide_core::audit::AuditCoordinator::new(store, &mut state.audit_health)
            .record_paste_blocked(project_id, target.clone());
    }
    let belongs_to = if matches!(
        reason,
        tekstide_core::runtime::terminal::TerminalInputDecisionReason::WrongTerminal
    ) {
        notices::shown_terminal(state).unwrap_or_else(|| target.clone())
    } else {
        target.clone()
    };
    state
        .notices
        .set_terminal_paste(belongs_to, TerminalPasteRefusal::Blocked(reason));
}

/// RFC-018 PR-018-B: the one production call site for
/// `TerminalPane::write_input`. Both `RoutedInput::Terminal` (typed
/// keystrokes) and `Message::TerminalPasteResolved` (paste, once
/// `evaluate` has decided `Allow`) call this rather than writing
/// directly, so `state.modal.is_none()` is checked in exactly one
/// place -- `pr-018-b-paste-ingress.md`'s own warning against the
/// alternative: "two arms, two guards, and the second one drifts."
///
/// Defense in depth, not the modal-exclusivity boundary itself:
/// `non_modal_subscription` structurally cannot produce
/// `RoutedInput::Terminal` while a modal is open (see `input`'s module
/// doc), and the paste path re-derives `TerminalTrustedUiState` from
/// `state.modal` fresh before `evaluate` is ever called. Checked here
/// anyway, at the one place bytes would actually reach a PTY, rather
/// than trusting either upstream property alone -- ablated in
/// `shell::tests`.
fn write_terminal_input(state: &mut State, target: &TerminalId, bytes: &[u8]) -> bool {
    if state.modal.is_some() {
        return false;
    }
    let Some(pane) = state
        .terminal_panes
        .iter_mut()
        .find(|pane| pane.terminal_id() == target)
    else {
        return false;
    };
    pane.write_input(bytes);
    true
}

/// RFC-018 PR-018-B: `Ctrl+Shift+V`'s handler. `iced` has no synchronous
/// clipboard access, so the policy decision cannot be made here -- this
/// function's only job is identifying *which* terminal the paste
/// targets before the async round trip starts. No active project or no
/// terminal currently focused is a silent no-op: there is nothing to
/// address a paste to, the same "no active project" precedent
/// `attempt_terminal_launch` already sets, and reading the clipboard at
/// all when there is nowhere to paste would be pointless I/O.
fn attempt_paste_into_terminal(state: &mut State) -> Task<Message> {
    if let Some(shown) = notices::shown_terminal(state) {
        state.notices.clear_terminal_paste(&shown);
    }
    let Some(target) = active_terminal_focus(state) else {
        return Task::none();
    };
    iced::clipboard::read().map(move |content| Message::TerminalPasteResolved {
        target: target.clone(),
        content,
    })
}

/// RFC-018 PR-018-B: clipboard content is untrusted, arbitrary-length,
/// and attacker-influenced (`implementation-handoff.md` "things that
/// will bite") -- bounded here, before `TerminalInputPolicy::evaluate`
/// ever sees it, so a multi-megabyte clipboard cannot become an
/// unbounded PTY write. Not a classification decision (that stays
/// `evaluate`'s alone): a raw resource bound on what gets read at all.
///
/// **256 KiB, reasoned on paste's own terms (response 169 non-blocking:
/// the previous version reused `read_available_bounded_for`'s 64 KiB
/// cap, which is not itself a settled number -- `future-work.md` names
/// it as needing a real block/grow/drop-and-report decision -- so
/// borrowing it tied paste sizing to a number already slated to
/// change).** A paste into an interactive shell is a command, a
/// heredoc, a short script, or a config snippet a user is inspecting or
/// editing -- not a document or a log file, which belong in an editor,
/// not a PTY. 256 KiB is generous for any of those (many multiples of a
/// realistic shell script) while still bounding what a single keypress
/// can commit to writing.
///
/// **Refuses rather than truncates (response 169 Required).** A cap
/// applied by truncating before classification lets truncation change
/// the classification itself, and silently writes a prefix of what the
/// user actually copied -- see `Message::TerminalPasteResolved`'s
/// handler for the full reasoning. `evaluate` must see the paste's
/// real, complete bytes, never a prefix, so content over the cap is
/// refused whole rather than shortened.
const MAX_PASTE_BYTES: usize = 256 * 1024;

/// `None` if `content` exceeds [`MAX_PASTE_BYTES`] -- the caller must
/// refuse the whole paste, not write (or preview) a truncated prefix of
/// it. Returns the real `String`, not bytes: `evaluate` takes `&[u8]`
/// via `.as_bytes()`, but PR-018-C's confirmation dialog needs the
/// `String` itself (for its preview and, on Accept, for the exact bytes
/// it writes), and keeping one owned value rather than converting back
/// and forth avoids a second, possibly-diverging copy of "what the user
/// pasted."
fn content_within_bound(content: Option<String>) -> Option<String> {
    let content = content.unwrap_or_default();
    if content.len() > MAX_PASTE_BYTES {
        None
    } else {
        Some(content)
    }
}

/// RFC-018 PR-018-C, Open Question 2 answered: **preview**, not only
/// describe. RFC-018 itself frames preview as "more useful," to be
/// decided once escaping is in place -- it now is
/// (`text_safety::quote_untrusted`), so the choice is about usefulness
/// rather than risk, as the RFC asked. Bounded to 500 characters
/// (`str::chars`, never a raw byte index -- see
/// `paste_confirmation_modal_view`'s doc comment for why truncation
/// happens on the raw content, before escaping) -- enough to recognise
/// a real command, heredoc, or config snippet at a glance without
/// rendering a fixed-size dialog around up to 256 KiB of content.
const PASTE_PREVIEW_CHAR_LIMIT: usize = 500;

/// RFC-018 PR-018-B/PR-018-C: the one place `state.modal` becomes a
/// `TerminalTrustedUiState` -- kept singular per
/// `pr-018-b-paste-ingress.md` ("keep that derivation in one
/// function... when RFC-022's approval dialog arrives it becomes a
/// second contributor to the same state"). Now that PR-018-C's real
/// paste dialog exists, it maps to `PasteConfirmationActive` --
/// distinguished from the `TEKSTIDE_LAYER_DEMO` placeholder, which still
/// maps to `SecurityDialogActive`, the most generic of the five
/// variants, since it represents no real dialog kind of its own.
/// Revisit again when RFC-022's approval dialog becomes a third
/// contributor.
fn trusted_ui_state(state: &State) -> TerminalTrustedUiState {
    match &state.modal {
        None => TerminalTrustedUiState::Inactive,
        Some(ModalContent::PasteConfirmation(_)) => TerminalTrustedUiState::PasteConfirmationActive,
        // RFC-019 PR-019-D: the external-change conflict dialog is not a
        // terminal-input concern at all -- it falls into the same
        // generic bucket `LayerDemo` does, for the same reason: neither
        // represents a real *terminal-paste* dialog kind of its own. It
        // still must map to something other than `Inactive`, though --
        // modal exclusivity (this state's only real consumer today)
        // needs every open modal to read as active, not just the two
        // paste-specific ones.
        // RFC-022 PR-022-E: the third contributor this doc comment
        // anticipated -- `ApprovalActive` was already a dedicated
        // variant, defined by RFC-021 ahead of this dialog actually
        // existing.
        Some(ModalContent::Approval(_)) => TerminalTrustedUiState::ApprovalActive,
        // RFC-032: the trust-grant dialog falls into the same generic
        // bucket `LayerDemo`/`ExternalChange` already share -- it is not
        // a terminal-paste concern any more than those are, but modal
        // exclusivity still needs it to read as active, not `Inactive`.
        // RFC-033 PR-033-C: the purge-confirmation dialog falls into the
        // same generic bucket, for the same reason `TrustGrant` does.
        // RFC-038 PR-038-C: the Help modal falls into the same generic
        // bucket -- not a terminal-paste concern, but modal exclusivity
        // still needs it to read as active while it is open.
        Some(ModalContent::LayerDemo { .. })
        | Some(ModalContent::ExternalChange(_))
        | Some(ModalContent::TrustGrant(_))
        | Some(ModalContent::TranscriptPurge(_))
        // RFC-059 PR-059-C: same generic bucket, same reason as
        // `TranscriptPurge` above.
        | Some(ModalContent::AuditPurge(_))
        | Some(ModalContent::Help)
        // RFC-038 PR-038-G: same generic bucket, same reason.
        | Some(ModalContent::FolderBrowser(_))
        // RFC-039 PR-039-C: same generic bucket, same reason -- not a
        // terminal-paste concern, but modal exclusivity still needs it
        // to read as active while it is open.
        | Some(ModalContent::ProjectClose(_))
        // RFC-081: same generic bucket, same reason.
        | Some(ModalContent::Quit(_))
        // RFC-045 PR-045-C: same generic bucket, same reason --
        // neither confirmation is a terminal-paste concern, and
        // both must read as active so modal exclusivity holds
        // while they are open.
        | Some(ModalContent::ConfiguredProfileFirstUse(_))
        | Some(ModalContent::ConfigurationReload(_))
        // RFC-027 PR-027-C: same generic bucket, same reason -- not a terminal-paste
        // concern, but modal exclusivity still needs it to read as active while it is
        // open.
        | Some(ModalContent::RecoveryOffer(_))
        // RFC-083 T3: same generic bucket, same reason.
        | Some(ModalContent::ThemePicker(_))
        // RFC-082 slice A: same generic bucket, same reason.
        | Some(ModalContent::Mimlys(_)) => {
            TerminalTrustedUiState::SecurityDialogActive
        }
    }
}

/// RFC-018 PR-018-B: a paste that did not reach the PTY, and why -- a
/// typed answer the shell can render, matching `TerminalLaunchRefusal`'s
/// own "the user pressed a key and is owed a visible answer" shape.
/// Deliberately cannot represent `Allow`: constructed only at the two
/// call sites that produce one (`update`'s `TerminalPasteResolved`
/// handler), so a successful paste can never accidentally be stored as
/// a notice -- the same "make the invalid state unrepresentable" shape
/// `ModalAbsent` and `VerifiedCwd` already use. **No longer represents
/// `RequiresConfirmation`** (PR-018-C): that decision now opens the real
/// dialog instead of being forced into a block.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TerminalPasteRefusal {
    Blocked(TerminalInputDecisionReason),
    /// Response 169 Required: content over [`MAX_PASTE_BYTES`] is
    /// refused whole, before `evaluate` is ever called -- not a
    /// `TerminalInputDecision` at all, so it has no reason code this
    /// variant could carry.
    TooLarge,
}

/// A compile-time literal symbol, not the displayed word -- the words
/// live in `en.ftl`'s `terminal-paste-refused` select expression, the
/// same division of labour `terminal_launch_refusal_symbol` already
/// uses.
fn terminal_paste_refusal_symbol(refusal: &TerminalPasteRefusal) -> &'static str {
    match refusal {
        TerminalPasteRefusal::TooLarge => "too-large",
        TerminalPasteRefusal::Blocked(reason) => match reason {
            TerminalInputDecisionReason::ControlContainingPasteBlocked => "control",
            TerminalInputDecisionReason::WrongProject
            | TerminalInputDecisionReason::WrongTerminal => "wrong-target",
            TerminalInputDecisionReason::PasteBlockedByTrustedUi(_) => "trusted-ui",
            // Structurally unreachable through `evaluate` today -- this
            // reason is only ever attached to `RequiresConfirmation`,
            // never `Block`. Kept as an explicit arm rather than a
            // wildcard so a future change to `evaluate` that did pair
            // it with `Block` would force a deliberate choice here,
            // not inherit one silently.
            TerminalInputDecisionReason::MultilinePasteRequiresConfirmation => "multiline",
        },
    }
}

fn terminal_paste_refusal_text(catalog: &Catalog, refusal: &TerminalPasteRefusal) -> String {
    catalog.get_with_args(
        "terminal-paste-refused",
        &CatalogArgs::new().trusted_symbol("reason", terminal_paste_refusal_symbol(refusal)),
    )
}

/// RFC-017 PR-017-E: launches real, filtered PTY sessions for Terminal
/// Mode's main area to render, gated behind `TEKSTIDE_TERMINAL_DEMO` --
/// the same env-gated-demo convention as `TEKSTIDE_LAYER_DEMO`/
/// `TEKSTIDE_MEASURE_CRITERION`. Three scratch, temp-dir sessions are
/// launched -- `Primary`, `Secondary` (matching
/// `visible_terminal_limit`'s default of 2, and `TerminalPanePolicy`'s
/// own `max_visible_panes`), and one deliberately assigned `Hidden` from
/// the start so the hidden-session decision this slice makes
/// (`surface::terminal`'s module doc: retained in memory, still polled)
/// has something real to demonstrate.
///
/// **Terminal launch UX handoff: now a thin caller of [`launch_terminal`]**,
/// the same function `attempt_terminal_launch`'s real `Ctrl+Alt+T` path
/// calls -- "the demo becomes a caller that launches N terminals through
/// the same function a keybinding calls," not a second construction
/// path for PTY-backed sessions (the exact shape PR-017-B/C spent two
/// slices proving absent).
///
/// Requires an active project (a CLI project-path argument); returns an
/// empty `Vec` (silently -- this is a diagnostic path, not a
/// user-facing feature) otherwise, if the env var is unset, or if a
/// given pane's launch/registration is refused.
///
/// The store itself is opened here, after both early-return gates,
/// rather than unconditionally in `State::new` -- response 152
/// Required 1: an unconditional open creates the database file (schema
/// and all) on every launch regardless of this env var, which is
/// exactly the claim the README's privacy section exists to get right.
/// `open_real_audit_store` returning `None` (no writable state root) is
/// a no-op, the same "checked but usually harmless to skip" shape the
/// demo gate itself already uses.
fn launch_terminal_demo_panes(
    app_shell: &mut ApplicationShell,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) -> Vec<crate::surface::terminal::TerminalPane> {
    if std::env::var("TEKSTIDE_TERMINAL_DEMO").is_err() {
        return Vec::new();
    }
    let Some(project_id) = app_shell.state().active_project_id().cloned() else {
        return Vec::new();
    };

    let mut audit_store = open_audit_store_recording_failure(app_shell, audit_health);
    let mut panes = Vec::new();
    for (index, slot) in [
        tekstide_core::domain::VisibleSlot::Primary,
        tekstide_core::domain::VisibleSlot::Secondary,
        tekstide_core::domain::VisibleSlot::Hidden,
    ]
    .into_iter()
    .enumerate()
    {
        let root = std::env::temp_dir().join(format!(
            "tekstide-terminal-demo-{}-{index}",
            std::process::id()
        ));
        if std::fs::create_dir_all(&root).is_err() {
            continue;
        }
        // Review 700's required fix: `root` here is a fresh `$TMPDIR`
        // scratch directory, reached through a symlink on macOS --
        // `AllowCanonicalTarget`, not the real launch's `FailClosed`.
        let Ok(pane) = launch_terminal(
            app_shell,
            project_id.clone(),
            format!("terminal demo {}", index + 1),
            root,
            tekstide_core::project::root::SymlinkPolicy::AllowCanonicalTarget,
            slot,
            audit_store.as_mut(),
            audit_health,
        ) else {
            continue;
        };
        panes.push(pane);
    }
    panes
}

/// RFC-020 closeout (review response 322 Required): the change review
/// surface's own evidence gap was "the populated surface has never
/// been seen" -- driving a full real agent run (subprocess, socket,
/// approval dialog) through raw GUI automation to get one screenshot
/// would be exactly the fragile orchestration review request 322
/// already disclosed avoiding for the automated test. This calls the
/// same three real production functions
/// [`attempt_generated_change_detection`] calls at a real agent run's
/// exit -- `capture_filesystem_baseline`, `detect_filesystem_changes`,
/// `add_detected_generated_change_set` -- against one real file this
/// seeds into the real project root, with no `agent_run_id` (`None`):
/// honest, since no agent run produced this write, not a fabricated
/// `Strong` association. Gated behind `TEKSTIDE_CHANGESET_DEMO`, the
/// same env-gated-demo *convention* as `TEKSTIDE_LAYER_DEMO`/
/// `TEKSTIDE_TERMINAL_DEMO` -- **not the same effect, and that
/// difference matters** (review response 323 Required): neither of
/// those two touches the filesystem at all; this one **writes
/// `tekstide-changeset-demo.txt` into the real, user-owned project root
/// and never removes it**, on every launch the variable is set for,
/// against whatever project happens to be open. Detection has to see a
/// change *in the project* to produce anything real, so writing there
/// is inherent to what this demo proves, not incidental -- but that is
/// a reason the write is necessary, not a reason to describe it as
/// filesystem-inert like its two siblings. Requires an active project;
/// best-effort (an absent project or a write failure is silently
/// skipped, the same "diagnostic path, not a user-facing feature" shape
/// those two use) -- but unlike those two, do not set this in a shell
/// profile or a CI environment and leave it set.
fn seed_change_review_demo_data(
    app_shell: &mut ApplicationShell,
) -> Option<(
    tekstide_core::domain::ChangeSetId,
    tekstide_core::project::DetectedChanges,
)> {
    if std::env::var("TEKSTIDE_CHANGESET_DEMO").is_err() {
        return None;
    }
    seed_change_review_demo_change_set(app_shell)
}

/// The env check and the seeding itself are two functions, not one --
/// this one takes no env dependency, the same "constructed directly ...
/// so these tests do not depend on an env var for determinism"
/// discipline `state_with_two_visible_and_one_hidden_pane` already
/// established for `TEKSTIDE_TERMINAL_DEMO`'s own shape:
/// `std::env::var` is process-global and races against
/// concurrently-running tests that also construct a `State`.
///
/// **RFC-041 D1**: returns `(ChangeSetId, DetectedChanges)` on success
/// so `State::new` can seed `state.detected_changes_by_change_set` with
/// it -- this function only ever has an `&mut ApplicationShell`, not the
/// `State` that field lives on (`State::new` is still assembling `Self`
/// at this call site), so it hands the pair back rather than reaching
/// for state that does not exist yet. Without this, the demo seed's own
/// `ChangeSet` would predate RFC-041's retention entirely, and content
/// preview would always show "no longer available" for a demo-seeded
/// change set specifically -- confirmed live before this fix, not
/// assumed.
fn seed_change_review_demo_change_set(
    app_shell: &mut ApplicationShell,
) -> Option<(
    tekstide_core::domain::ChangeSetId,
    tekstide_core::project::DetectedChanges,
)> {
    let detector =
        tekstide_core::project::GeneratedChangeDetector::new(generated_change_detection_policy());
    let (baseline, demo_file) = app_shell.state().active_project().map(|project| {
        (
            detector.capture_filesystem_baseline(&project.root_location()),
            project
                .canonical_root_path()
                .join("tekstide-changeset-demo.txt"),
        )
    })?;
    std::fs::write(
        &demo_file,
        b"Seeded by TEKSTIDE_CHANGESET_DEMO for RFC-020 evidence -- not a real agent run.\n",
    )
    .ok()?;
    let detected = app_shell
        .state()
        .active_project()
        .map(|project| detector.detect_filesystem_changes(&project.root_location(), &baseline))?;
    let change_set_id = app_shell
        .state_mut()
        .add_detected_generated_change_set(
            &baseline,
            &detected,
            None,
            "Seeded by TEKSTIDE_CHANGESET_DEMO (RFC-020 evidence, not a real agent run)",
        )
        .ok()
        .flatten()?;
    Some((change_set_id, detected))
}

/// RFC-017 PR-017-G: the background output flood for the `TerminalFlood`
/// measurement criterion -- **bounded by wall-clock time, not an
/// unbounded `while true`** loop. The RFC-014 spike crate's own
/// `send_flood_script_once` (`tekstide-gui-spike`, deleted 2026-08-04 --
/// see
/// `rfcs/handoffs/014-desktop-gui-substrate-and-terminal-rendering/spike-crate-deletion.md`;
/// superseded, RFC-014 PR-014-E's C3 precedent) backgrounds an infinite
/// loop that only ever stops if something kills it; RFC-017's own review
/// gate asks for "bounded
/// background output" specifically, so this loop instead computes its
/// own end time once and checks the wall clock only every 2,000
/// iterations, self-terminating after 30 seconds -- response 154's "to
/// tighten" note: an earlier 120s bound was disclosed-but-avoidable
/// margin (a stray reparented-to-init process on the owner's machine
/// for up to two minutes past an early exit); 30s is still generous
/// over RFC-014/RFC-015's own C2/C4 precedent (1,100 repeats at a 15ms
/// pace finished in ~17 seconds) without ever needing this process to
/// kill it.
///
/// **Response 155's own finding, fixed here: the first version checked
/// `$(date +%s)` in the loop *condition*, so every single output line
/// cost a `fork`+`exec` of `date`.** Measured at 121.7 KiB/s -- 173×
/// below the same loop's throughput with the per-iteration fork
/// removed (20.6 MiB/s, verified by the reviewer) -- never exceeding
/// the 64KiB read cap per 5ms poll window, so no backpressure, no
/// chunk-boundary stress: a trickle much closer to idle than to flood,
/// under a script whose own name said otherwise. Checking the clock
/// only every 2,000 iterations keeps the `date` cost negligible while
/// still bounding real duration close to 30s (worst case, a few
/// thousand extra lines past the bound before the next check; harmless
/// -- the bound exists to avoid an indefinite process, not to be exact
/// to the millisecond). Backgrounded (`&`) so the shell stays
/// interactive for the measured keystrokes written into the same pty
/// concurrently.
const FLOOD_SCRIPT: &str = "i=0; end=$(( $(date +%s) + 30 )); \
    while :; do \
    printf 'tekstide-flood-%08d-filler-filler-filler-filler-filler\\n' \"$i\"; \
    i=$((i+1)); \
    [ $((i % 2000)) -eq 0 ] && [ \"$(date +%s)\" -ge \"$end\" ] && break; \
    done &\n";

/// RFC-017 PR-017-G: launches exactly one live, filtered PTY terminal
/// pane for the `TerminalFlood` criterion (or for
/// `TEKSTIDE_TERMINAL_FLOOD_DEMO`'s non-contamination control, the same
/// scenario with measurement deliberately absent -- see `State::new`),
/// registers it with `tekstide-core` and switches the active project
/// into `ProjectMode::TerminalImmersion` (the real `AppCommand`, not a
/// shell-local shortcut -- `ProjectSession::new` always starts in
/// `Content`, so dispatching `ToggleActiveProjectMode` once is enough)
/// so the pane genuinely renders every `view()` cycle exactly as a real
/// interactive session would, then starts [`FLOOD_SCRIPT`] with one real
/// `write_input` call before returning.
///
/// Deliberately separate from [`launch_terminal_demo_panes`] (see
/// `State::new`'s call site for why) and requires an active project --
/// **panics** rather than silently measuring nothing if one is missing,
/// since running this scenario with no real pane to write into would
/// otherwise produce samples (or a control run) that look real but
/// measure a no-op; the operator error (forgetting the CLI project-path
/// argument) should be loud, not a quietly meaningless log file.
fn launch_measurement_terminal_pane(
    app_shell: &mut ApplicationShell,
) -> Vec<crate::surface::terminal::TerminalPane> {
    let project_id = app_shell.state().active_project_id().cloned().expect(
        "TEKSTIDE_MEASURE_CRITERION=terminal_flood / TEKSTIDE_TERMINAL_FLOOD_DEMO requires an \
         active project -- pass a project path on the CLI",
    );
    let root = std::env::temp_dir().join(format!(
        "tekstide-terminal-flood-measure-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root)
        .expect("must be able to create a scratch directory for the measurement terminal");
    // Review 700's required fix: `root` is a fresh `$TMPDIR` scratch
    // directory, reached through a symlink on macOS -- the one caller
    // this policy exists for.
    let (mut pane, session) = crate::surface::terminal::TerminalPane::launch(
        project_id,
        "terminal flood measurement",
        root,
        std::path::PathBuf::from("/bin/sh"),
        tekstide_core::project::root::SymlinkPolicy::AllowCanonicalTarget,
    )
    .expect("must be able to launch a real shell for the measurement terminal");
    let terminal_id = session.id.clone();
    app_shell
        .state_mut()
        .attach_terminal_session(session)
        .expect("a freshly launched session must attach cleanly");
    app_shell
        .state_mut()
        .assign_terminal_visible_slot(&terminal_id, tekstide_core::domain::VisibleSlot::Primary)
        .expect("the sole measurement pane must be assignable to Primary");
    app_shell.dispatch(tekstide_core::command::AppCommand::ToggleActiveProjectMode);
    // RFC-017 Amendment 1, PR-A1-D: `TEKSTIDE_TERMINAL_FLOOD_QUIET` skips
    // starting `FLOOD_SCRIPT` -- a diagnostic-only, checked-but-usually-
    // absent toggle (same shape as every other measurement env var here)
    // for a zero-contention baseline against the same pane-launch/
    // dispatch/instrumentation path a real flood run uses, so an
    // elevated figure under flood can be attributed to the flood itself
    // rather than argued from the flood run's numbers alone.
    if std::env::var("TEKSTIDE_TERMINAL_FLOOD_QUIET").is_err() {
        pane.write_input(FLOOD_SCRIPT.as_bytes());
    }
    vec![pane]
}

/// RFC-047 PR-047-A: why the store did not open, preserved rather than
/// collapsed into the same `None` every other reason produces. This is
/// the seam D1-D4 need: `AuditStoreErrorReason::RecoveryIncomplete`
/// means the application was already inside a known, safe recovery when
/// it stopped (D1's branch), and every other reason is a candidate for
/// `recover()`'s own quarantine-and-restart (D2's branch) -- a caller
/// that only sees `None` cannot tell those apart.
///
/// `Environment` is not itself an `AuditStoreErrorReason` -- no
/// `HOME`/`XDG_STATE_HOME`, or the directory could not be created, both
/// fail before `AuditStore::open` is ever reached, so there is no real
/// reason from that enum to report. Mapped to
/// [`tekstide_core::audit::AuditStoreErrorReason::Path`] wherever
/// `AuditHealth` needs one (its own `last_failure` field is typed to
/// that enum specifically) -- the closest existing meaning, not a new
/// one invented for this.
///
/// `Store` carries its own `AuditStoragePath`, added in RFC-047
/// PR-047-B -- `AuditStoreOpenFailure` was PR-047-A's own seam and
/// carried only the reason, which was enough to *report* a failure but
/// not enough to *act* on one: D1/D2 need the exact same path
/// `AuditStore::open` just failed against to retry with `resume()`/
/// `recover()`.
#[derive(Debug)]
pub(crate) enum AuditStoreOpenFailure {
    Environment,
    Store {
        storage_path: tekstide_core::audit::AuditStoragePath,
        reason: tekstide_core::audit::AuditStoreErrorReason,
    },
}

/// RFC-017 PR-017-F, return type widened by RFC-047 PR-047-A: resolves
/// and opens the real, durable audit store at
/// `<tekstide-state-root>/audit/` -- `<tekstide-state-root>` is the
/// exact same directory `main.rs`'s `RecentProjectStore` already
/// resolves (`AppStatePathProvider::default_for_host`), reused rather than
/// independently re-derived, per RFC-013's own diagram ("one resolution,
/// two consumers," `AppStatePathProvider::state_dir`'s own doc comment).
///
/// **This function itself stays fail-silent** -- callers decide what to
/// do with an [`AuditStoreOpenFailure`]; nothing here blocks the app
/// from starting, and nothing here is noisy. See
/// [`open_audit_store_recording_failure`] for the seam that records and
/// diagnoses a failure -- every production call site should go through
/// that one, not this one directly, so a failure is never silently
/// dropped again.
///
/// audit-store-test-isolation handoff: the real resolution above is
/// [`resolve_audit_state_dir`]'s `#[cfg(not(test))]` branch only -- a
/// `#[cfg(test)]` build never compiles a path to
/// `AppStatePathProvider::default_for_host()` from this function at all,
/// see that function's own `#[cfg(test)]` branch.
pub(crate) fn open_real_audit_store(
    app_shell: &ApplicationShell,
) -> Result<tekstide_core::audit::AuditStore, AuditStoreOpenFailure> {
    let state_dir = resolve_audit_state_dir().ok_or(AuditStoreOpenFailure::Environment)?;
    let project_roots = app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.canonical_root_path().clone())
        .collect();
    open_audit_store(&state_dir, project_roots)
}

/// RFC-047 PR-047-A/B: the seam every production call site goes
/// through -- unchanged signature since PR-047-A, per that slice's own
/// design, so this upgrade needed no call-site changes at all. Records
/// onto the `AuditHealth` this session has been accumulating (not a
/// fresh instance dropped immediately after, which is what all fourteen
/// call sites did before PR-047-A), and writes one diagnostic line,
/// unconditional, not gated behind `cfg!(debug_assertions)` the way
/// `i18n`'s own `log_missing_key` gates its own, since a release build
/// is exactly where a real user hits this.
///
/// **PR-047-B: a failure is no longer just recorded, it is acted on.**
/// `AuditStoreErrorReason::RecoveryIncomplete` retries with `resume()`
/// (D1); every other reason tries `recover()` (D2) -- `recover()`'s own
/// diagnostic guard refuses anything not actually diagnosed corrupt, so
/// attempting it for a merely transient failure (a lock contention, a
/// momentary I/O error) costs an extra, safely-refused call rather than
/// doing anything wrong. A fully successful recovery (store reopened
/// *and* its own `AuditStoreRecovery` durable record confirmed written)
/// resets `health` to `Healthy` and records the one-time disclosure
/// (`AuditHealth::last_recovery`) D2 requires; a recovery that leaves
/// the record unwritten, or fails outright, leaves `health` `Degraded`
/// rather than reporting success (per the required test of that exact
/// name).
///
/// **"Once per session" (D1's own phrasing) falls out for free**: a
/// successful recovery leaves a genuinely working store on disk, so the
/// very next call's own first `AuditStore::open` attempt just succeeds
/// -- there is no separate "already tried this session" flag to
/// maintain or get stale.
///
/// Returns `Option`, matching every call site's own existing
/// control-flow shape (`let Some(store) = ... else { return }` and
/// `if let Some(store) = ...` both still compile unchanged) -- true
/// again this slice, now covering the recovered case too: a caller
/// that only wants "do I have a store" needs no changes to keep working
/// with a resumed or recovered one.
/// RFC-045 PR-045-B, D1: boot's own configuration load, and the whole
/// of what `tekstide` does with a configuration file at startup.
///
/// **Never refuses to start, and never exits.** A path that cannot be
/// resolved is a diagnostic, exactly like a file that cannot be parsed:
/// RFC-023 decided a typo must not become a denial of service, and a
/// missing `$HOME` is not a better reason to refuse than a missing
/// bracket. The caller is `boot()`, and it calls this **before** opening
/// CLI project paths so D6's `agent_run_limit` applies to them.
///
/// D8's `default_profile` is resolved here into a real `AiCliProfile`
/// through `to_ai_cli_profile` — and goes no further in this slice. The
/// launch path still uses `default_for_host()`; nothing
/// configuration-defined executes before PR-045-C's confirmation exists.
/// `parse_and_validate` has already refused a `default_profile` naming
/// a profile the file does not define (D8, PR-045-A), so the lookup
/// here cannot silently fall back to the built-in profile for a name
/// the user did write.
pub(crate) fn load_configuration_at_boot(
    provider: Result<
        tekstide_core::config::ConfigPathProvider,
        tekstide_core::config::ConfigPathError,
    >,
) -> ConfigurationState {
    let storage_path =
        provider.and_then(|provider| tekstide_core::config::ConfigPathResolver.resolve(&provider));
    let storage_path = match storage_path {
        Ok(storage_path) => storage_path,
        Err(_) => {
            return ConfigurationState {
                store: None,
                diagnostic: Some(ConfigurationProblem {
                    diagnostic: tekstide_core::config::ConfigDiagnostic {
                        path: None,
                        key: "<config-path>".to_owned(),
                        location: None,
                        message: "the configuration directory could not be resolved",
                    },
                    when: ConfigurationProblemWhen::AtStartup,
                }),
                warnings: Vec::new(),
                fallbacks: Vec::new(),
                keybinding_policy: tekstide_core::navigation::KeybindingPolicy::linux_mvp(),
                theme: Theme::default(),
                system_theme: system_theme::SystemThemeState::default(),
                default_profile: None,
                confirmed_config_profiles: std::collections::BTreeSet::new(),
                pending_reload: None,
            };
        }
    };

    let (mut store, mut report) =
        tekstide_core::config::ConfigStore::load(storage_path.config_file().to_path_buf());
    // RFC-083 T4, slice C: under `base = "system"` (and only then) the first view is the theme the
    // system last gave, as remembered; any problem with the file is dark, as without it. Under a named
    // theme the file is not even read.
    let mut system_theme_state = system_theme::SystemThemeState::default();
    if store.current().theme.choice == tekstide_core::config::ThemeChoice::System
        && let Some(directory) = resolve_agent_run_state_dir()
    {
        system_theme_state.remembered =
            tekstide_core::system_theme_state::load_remembered_system_theme(&directory);
        if system_theme_state.remembered == Some(tekstide_core::config::BuiltInTheme::Light) {
            (store, report) = tekstide_core::config::ConfigStore::load_resolving(
                storage_path.config_file().to_path_buf(),
                tekstide_core::config::BuiltInTheme::Light,
            );
        }
    }
    let default_profile = store
        .current()
        .agent
        .default_profile
        .as_ref()
        .and_then(|id| {
            store
                .current()
                .agent
                .profiles
                .get(id)
                .map(|configured| tekstide_core::config::to_ai_cli_profile(id, configured))
        });
    let keybinding_policy = keybinding_policy_for(&store);
    let mut fallbacks = report.fallbacks;
    let theme = appearance_in_force(&store, &mut fallbacks, crate::theme::installed_family);
    ConfigurationState {
        store: Some(store),
        diagnostic: report.diagnostic.map(|diagnostic| ConfigurationProblem {
            diagnostic,
            when: ConfigurationProblemWhen::AtStartup,
        }),
        warnings: report.warnings,
        fallbacks,
        keybinding_policy,
        theme,
        system_theme: system_theme_state,
        default_profile,
        confirmed_config_profiles: std::collections::BTreeSet::new(),
        pending_reload: None,
    }
}

/// **RFC-054 PR-054-B: the look a loaded configuration puts in force.**
///
/// Colours and sizes arrive already validated (contrast at D5, bounds at D6 --
/// `parse_and_validate` hands over only what met them). What only this side can
/// know is whether the configured family is **installed**: `installed_family`
/// asks the renderer's own font database, and a name it does not answer to is a
/// [`tekstide_core::config::FallbackReason::FamilyUnavailable`] on the board with
/// the default face standing. `lookup` is a parameter so that answer can be tested without
/// depending on which fonts a machine has.
fn appearance_in_force(
    store: &tekstide_core::config::ConfigStore,
    fallbacks: &mut Vec<tekstide_core::config::SettingFallback>,
    lookup: impl Fn(&str) -> Option<&'static str>,
) -> Theme {
    let document = store.current();
    let family = document.font.family.as_deref().and_then(|name| {
        let found = lookup(name);
        if found.is_none() {
            fallbacks.push(tekstide_core::config::SettingFallback {
                theme: None,
                setting: "font.family".to_owned(),
                reason: tekstide_core::config::FallbackReason::FamilyUnavailable,
            });
        }
        found
    });
    Theme::from_settings(&document.theme, &document.font, family)
}

/// RFC-054 PR-054-A: the policy a loaded configuration puts in force. The
/// accepted rebinds are already validated (`parse_and_validate` ran the same
/// `with_overrides`), so this refuses nothing; running it again is what makes a
/// `Reserved` chord unrebindable however the document got here.
fn keybinding_policy_for(
    store: &tekstide_core::config::ConfigStore,
) -> tekstide_core::navigation::KeybindingPolicy {
    tekstide_core::navigation::KeybindingPolicy::linux_mvp()
        .with_overrides(&store.current().keybindings.overrides)
        .policy
}

/// RFC-045 PR-045-B, D6: the configured `agent_run_limit` reaches a
/// real project's own `ProjectResourceLimits`.
///
/// Called at every point a project becomes open — boot's CLI arguments
/// and each of the three mid-session routes — rather than once, because
/// "projects opened after load" (RFC-023 §Hot Reload's *new tasks*) is
/// a per-project event, not a startup one. The same shape
/// `verify_restored_trust` already has, and for the same reason: there
/// is no single place every project passes through.
///
/// Leaves the project's other two limits exactly as they are: the file
/// has no key for either, and writing a whole `ProjectResourceLimits`
/// from a document that knows one field would silently reset the other
/// two to whatever this function happened to think they were.
fn apply_configured_project_settings(
    app_shell: &mut ApplicationShell,
    configuration: &ConfigurationState,
) {
    // RFC-055 D7: the explorer setting reaches every open project, whatever
    // else is or is not configured -- so it is applied before the early return
    // that the limit's absence used to be.
    apply_show_ignored(app_shell, configuration.explorer_show_ignored());
    let Some(agent_run_limit) = configuration.agent_run_limit() else {
        return;
    };
    let project_ids: Vec<_> = app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect();
    for project_id in project_ids {
        if let Some(project) = app_shell.state_mut().project_mut(&project_id) {
            let mut limits = project.resource_limits();
            limits.agent_run_limit = Some(agent_run_limit);
            project.set_resource_limits(limits);
        }
    }
}

/// RFC-055 D7: `explorer.show_ignored` onto every open project's explorer tree.
fn apply_show_ignored(app_shell: &mut ApplicationShell, show_ignored: bool) {
    let project_ids: Vec<_> = app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect();
    for project_id in project_ids {
        if let Some(project) = app_shell.state_mut().project_mut(&project_id) {
            project.set_explorer_show_ignored(show_ignored);
        }
    }
}

pub(crate) fn open_audit_store_recording_failure(
    app_shell: &ApplicationShell,
    health: &mut tekstide_core::audit::AuditHealth,
) -> Option<tekstide_core::audit::AuditStore> {
    match open_real_audit_store(app_shell) {
        // RFC-047 PR-047-D, §3.2 rule 1: the one branch that used to
        // touch nothing at all -- an ordinary successful open must
        // clear a prior *open* failure (a transient `Busy`/environment
        // failure does not degrade the rest of the session once the
        // store opens again), while leaving any real, current *write*
        // failure exactly as it was (a successful open does not cure a
        // failed write).
        Ok(store) => {
            health.clear_open_failure();
            Some(store)
        }
        Err(AuditStoreOpenFailure::Environment) => {
            let reason = tekstide_core::audit::AuditStoreErrorReason::Path;
            health.record_open_failure(reason);
            eprintln!(
                "[audit] the audit store did not open ({reason:?}) -- this session's \
                 actions will not be recorded until it recovers"
            );
            None
        }
        Err(AuditStoreOpenFailure::Store {
            storage_path,
            reason,
        }) => {
            let recovery = tekstide_core::audit::AuditRecovery;
            let outcome =
                if reason == tekstide_core::audit::AuditStoreErrorReason::RecoveryIncomplete {
                    recovery.resume_and_reopen(storage_path)
                } else {
                    recovery.recover_and_reopen(storage_path, reason)
                };
            apply_recovery_outcome(outcome, reason, health)
        }
    }
}

/// RFC-047 PR-047-B response 358 R2: split out of
/// [`open_audit_store_recording_failure`] so a test can drive this half
/// -- the part that decides what an [`tekstide_core::audit::AuditRecoveryOutcome`]
/// means for [`tekstide_core::audit::AuditHealth`] and the board -- against an
/// outcome built by the `test-support` seam
/// (`tekstide_core::audit::recover_and_reopen_forcing_unrecorded_event_for_test`,
/// a free function re-exported from `audit::recovery` only under
/// `#[cfg(any(test, feature = "test-support"))]` -- not linkable from a
/// plain `cargo doc` build, and not a method on `AuditRecovery`), which is
/// the only way to reach
/// `recovery_event_recorded: false` on a *successful* recovery from outside
/// `tekstide-core` (see that function's own doc comment for why). Production
/// calls this with a real [`tekstide_core::audit::AuditRecoveryOutcome`]; the
/// R2 test calls it with the same real match arms fed a forced value.
fn apply_recovery_outcome(
    outcome: tekstide_core::audit::AuditRecoveryOutcome,
    reason: tekstide_core::audit::AuditStoreErrorReason,
    health: &mut tekstide_core::audit::AuditHealth,
) -> Option<tekstide_core::audit::AuditStore> {
    match outcome {
        tekstide_core::audit::AuditRecoveryOutcome::Resumed {
            store,
            recovery_event_recorded,
        } => {
            // RFC-047 PR-047-B response 358 R1, §3.1: the
            // disclosure is unconditional -- the resume really
            // happened regardless of whether recording that it
            // happened also succeeded. Only `status` depends on
            // `recovery_event_recorded`.
            health.record_recovery(tekstide_core::audit::AuditRecoveryDisclosure::Resumed);
            // RFC-047 PR-047-D: the store reopened either way, so the
            // *open* side always clears here -- what's conditional is
            // only whether the recovery record's own *write* also
            // succeeded.
            health.clear_open_failure();
            if recovery_event_recorded {
                health.clear_write_failure();
                eprintln!(
                    "[audit] an interrupted migration was resumed; the audit store is \
                     usable again"
                );
            } else {
                health.record_write_failure(reason);
                eprintln!(
                    "[audit] the interrupted migration was resumed, but recording that \
                     it happened failed -- still degraded"
                );
            }
            Some(store)
        }
        tekstide_core::audit::AuditRecoveryOutcome::Recovered {
            store,
            quarantine_dir,
            recovery_event_recorded,
        } => {
            // Same unconditional-disclosure shape as `Resumed`
            // above: the quarantine already happened on disk:
            // failing to attest it here would not undo it, only
            // hide it (§3.1).
            health.record_recovery(tekstide_core::audit::AuditRecoveryDisclosure::Recovered {
                quarantine_dir: quarantine_dir.clone(),
            });
            // Same reasoning as the `Resumed` arm above: the store
            // reopened, so the open side clears unconditionally; only
            // the recovery record's own write is conditional.
            health.clear_open_failure();
            if recovery_event_recorded {
                health.clear_write_failure();
                eprintln!(
                    "[audit] the audit store was unreadable; the old one was moved to \
                     {quarantine_dir:?} and a fresh one started"
                );
            } else {
                health.record_write_failure(reason);
                eprintln!(
                    "[audit] the audit store was unreadable and a fresh one was started \
                     at {quarantine_dir:?}, but recording that it happened failed -- \
                     still degraded"
                );
            }
            Some(store)
        }
        tekstide_core::audit::AuditRecoveryOutcome::Failed(failed_reason) => {
            health.record_open_failure(failed_reason);
            eprintln!(
                "[audit] the audit store did not open ({failed_reason:?}) and could not \
                 be recovered -- this session's actions will not be recorded"
            );
            None
        }
    }
}

#[cfg(not(test))]
fn resolve_audit_state_dir() -> Option<std::path::PathBuf> {
    let path_provider =
        tekstide_core::project::recent::AppStatePathProvider::default_for_host().ok()?;
    Some(path_provider.state_dir().to_path_buf())
}

/// The only source of a state directory `open_real_audit_store` can see
/// in a test build. There is no fallback to
/// `AppStatePathProvider::default_for_host()` compiled into this function
/// at all, so the real, developer-owned `$XDG_STATE_HOME`/`$HOME` is
/// structurally unreachable from *any* test in this crate -- not merely
/// the 23 call sites that read from a store, but every one of the
/// ~20 production write call sites inside [`update`] too, which turned
/// out to be reachable from most of this file's ~440 tests, not just
/// the 23 -- discovered by this handoff's own first full-suite run
/// against the initial, opt-in-only version of this seam (444 tests, 58
/// unrelated failures, every one a `resolve_audit_state_dir` panic from
/// a test that had never called [`test_audit_state_dir`] because it had
/// no reason to think it needed to).
///
/// **Every thread gets its own isolated store automatically** -- lazily
/// created (`fresh_default_test_audit_state_dir`) the first time this
/// function runs on a given thread, then memoized in the same
/// thread-local [`test_audit_state_dir`] can also set explicitly. This
/// is what actually satisfies "prevent, do not merely redirect" for the
/// whole suite rather than only the sites someone remembered to name --
/// the twenty-fourth test, and the four-hundred-and-fortieth, need no
/// per-test wiring to be safe, because there is no unwired state left to
/// fall back to the real directory from.
///
/// A thread-local, not a process-global (an env var, a `static Mutex`),
/// because the default `cargo test` harness runs each `#[test]` fn on
/// its own freshly spawned OS thread: state set or generated inside one
/// test's body can never be observed by another test running
/// concurrently, so the whole suite can run with no cross-test
/// synchronisation and no serialisation.
///
/// **Belt and suspenders**: whichever path filled the thread-local --
/// the lazy default or an explicit [`test_audit_state_dir`] override --
/// the resolved directory is checked against the real one
/// (`AppStatePathProvider::default_for_host`, when resolvable) and this
/// panics loudly, naming both paths, if they ever coincide. In ordinary
/// operation this can never fire (a fresh temp directory or an
/// explicitly test-supplied one is never the developer's real state
/// root). Confirmed live, not vacuous, by hand while writing this check:
/// temporarily commented out the `assert_not_the_real_audit_state_dir`
/// call below, pointed a temporary test at the real, resolved directory
/// via [`test_audit_state_dir`], and `open_real_audit_store` silently
/// returned a store opened against it; restored the call, re-ran the
/// same test, and it panicked naming both paths. Removed before
/// committing, not left as a standing ablation, matching this file's
/// own convention (see `opening_a_project_through_the_real_field_...`'s
/// comment for the same "confirmed by hand, then restored" shape).
#[cfg(test)]
fn resolve_audit_state_dir() -> Option<std::path::PathBuf> {
    let dir = TEST_AUDIT_STATE_DIR.with(|cell| {
        let mut cell = cell.borrow_mut();
        if let Some(dir) = cell.as_ref() {
            return dir.path.clone();
        }
        let dir = fresh_default_test_audit_state_dir();
        std::fs::create_dir_all(&dir)
            .expect("a fresh temp directory for a test's own audit store must be creatable");
        *cell = Some(TestStateDir::owned(dir.clone()));
        dir
    });
    assert_not_the_real_audit_state_dir(&dir);
    Some(dir)
}

#[cfg(test)]
fn fresh_default_test_audit_state_dir() -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "tekstide-audit-test-default-{}-{sequence}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ))
}

#[cfg(test)]
fn assert_not_the_real_audit_state_dir(dir: &std::path::Path) {
    if let Ok(real_provider) =
        tekstide_core::project::recent::AppStatePathProvider::default_for_host()
    {
        assert_ne!(
            dir,
            real_provider.state_dir(),
            "open_real_audit_store resolved the real, developer-owned audit state directory \
             ({dir:?}) inside a test build. See rfcs/handoffs/audit-store-test-isolation.md."
        );
    }
}

#[cfg(test)]
thread_local! {
    static TEST_AUDIT_STATE_DIR: std::cell::RefCell<Option<TestStateDir>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII handle for [`test_audit_state_dir`] -- clears the override on
/// drop so a panicking test still leaves its thread's thread-local
/// clean (moot for correctness, since each `#[test]` fn gets a fresh
/// thread with fresh thread-local storage either way, but cheap and
/// keeps the guard's own drop from doing nothing surprising).
#[cfg(test)]
pub(crate) struct TestAuditStateDirGuard {
    _private: (),
}

#[cfg(test)]
impl Drop for TestAuditStateDirGuard {
    fn drop(&mut self) {
        TEST_AUDIT_STATE_DIR.with(|cell| *cell.borrow_mut() = None);
    }
}

/// Sets this thread's [`open_real_audit_store`] override to `dir` for
/// the returned guard's lifetime -- names a specific, inspectable
/// directory for the 23 call sites that actually read records back out
/// (`temp_audit_state_dir`'s own shape), rather than relying on the
/// unnamed default [`resolve_audit_state_dir`] otherwise generates for
/// every other test. Not what makes those 23 sites *safe* -- the
/// automatic default already does that for every test in this crate --
/// only what makes their own store's directory a known, nameable one.
/// Panics if called twice on the same thread without dropping the first
/// guard -- nesting is not a shape any test here needs, and silently
/// letting the second call win would hide a test that forgot to hold
/// onto its first guard.
#[cfg(test)]
pub(crate) fn test_audit_state_dir(dir: &std::path::Path) -> TestAuditStateDirGuard {
    TEST_AUDIT_STATE_DIR.with(|cell| {
        let mut cell = cell.borrow_mut();
        assert!(
            cell.is_none(),
            "test_audit_state_dir called twice on the same thread without dropping the first \
             guard -- nesting is not supported"
        );
        *cell = Some(TestStateDir::named(dir.to_path_buf()));
    });
    TestAuditStateDirGuard { _private: () }
}

/// RFC-032 PR-032-C, response 245: the audit store, not the
/// user-writable recent-projects cache, is authoritative for trust.
/// `AppState::add_project_session` (`tekstide-core`) optimistically
/// restores `Trusted` from that cache on reopen (PR-032-B) -- anything
/// that can write the cache file could otherwise mark a project trusted
/// with no corresponding `TrustGrant` in the durable record. This
/// confirms every currently-`Trusted` project against a real, applied
/// grant and demotes the ones the store does not confirm
/// (`ProjectSession::deny_unverified_trust`, no `AuditEvent` -- see its
/// own doc for why).
///
/// **Opens the audit store only when there is something to verify**
/// (`trusted_project_ids` non-empty) -- the same "ordinary use does not
/// create this file" discipline [`open_real_audit_store`]'s own doc
/// documents for `launch_terminal_demo_panes`. This is never a *new*
/// reason to create the file: a project can only be cached `Trusted` if
/// `grant_project_trust` ran for it at some point, and that call
/// already created the store itself (`append_required`'s own write) --
/// so by the time this function would open it, it already exists.
///
/// **Fails closed on a store that will not even open** -- an
/// unreadable, corrupt, or (implausibly, given the point above) missing
/// store must not be treated as silent confirmation; every currently-
/// `Trusted` project is demoted in that case, the same as one the store
/// opens but genuinely has no record for.
/// RFC-047 PR-047-A: `audit_health` records why, if the "fails closed"
/// branch below fires -- routed through
/// [`open_audit_store_recording_failure`] via a closure rather than
/// changing [`verify_restored_trust_against`]'s own signature, so that
/// function's existing test-injection contract (a bare
/// `FnOnce(&ApplicationShell) -> Option<AuditStore>`) is untouched.
fn verify_restored_trust(
    app_shell: &mut ApplicationShell,
    audit_health: &mut tekstide_core::audit::AuditHealth,
) {
    verify_restored_trust_against(app_shell, |app_shell| {
        open_audit_store_recording_failure(app_shell, audit_health)
    });
}

/// Factored out from [`verify_restored_trust`], the same reason
/// [`open_audit_store`] is factored out from [`open_real_audit_store`]:
/// so a test can supply a real, temp-dir-backed store instead of the
/// real `XDG_STATE_HOME`/`HOME`-resolved one, without duplicating this
/// function's own demotion logic against a mock.
fn verify_restored_trust_against(
    app_shell: &mut ApplicationShell,
    open_store: impl FnOnce(&ApplicationShell) -> Option<tekstide_core::audit::AuditStore>,
) {
    let trusted_project_ids: Vec<_> = app_shell
        .state()
        .projects()
        .iter()
        .filter(|project| project.trust_state() == tekstide_core::project::WorkspaceTrust::Trusted)
        .map(tekstide_core::project::ProjectSession::id)
        .cloned()
        .collect();
    if trusted_project_ids.is_empty() {
        return;
    }

    let Some(store) = open_store(app_shell) else {
        for project_id in &trusted_project_ids {
            if let Some(project) = app_shell.state_mut().project_mut(project_id) {
                project.deny_unverified_trust();
            }
        }
        return;
    };

    for project_id in &trusted_project_ids {
        let confirmed = store.has_applied_trust_grant(project_id).unwrap_or(false);
        if !confirmed && let Some(project) = app_shell.state_mut().project_mut(project_id) {
            project.deny_unverified_trust();
        }
    }
}

/// Factored out from [`open_real_audit_store`] so tests can open a
/// real, file-backed store against a deterministic temp directory
/// instead of the real `XDG_STATE_HOME`/`HOME`-resolved one -- the same
/// reason `RecentProjectStore::new` takes an already-resolved
/// `AppStatePathProvider` rather than resolving it itself.
fn open_audit_store(
    state_dir: &std::path::Path,
    project_roots: Vec<std::path::PathBuf>,
) -> Result<tekstide_core::audit::AuditStore, AuditStoreOpenFailure> {
    std::fs::create_dir_all(state_dir).map_err(|_| AuditStoreOpenFailure::Environment)?;
    let request = tekstide_core::audit::AuditPathRequest::new(state_dir, project_roots);
    let storage_path = tekstide_core::audit::AuditPathResolver
        .resolve(request)
        .map_err(|_| AuditStoreOpenFailure::Environment)?;
    tekstide_core::audit::AuditStore::open(storage_path.clone()).map_err(|error| {
        AuditStoreOpenFailure::Store {
            storage_path,
            reason: error.reason,
        }
    })
}

/// RFC-017 Amendment 1, PR-A1-C: one [`Subscription`] per pane currently
/// tracked in `state.terminal_panes`, replacing the fixed 50ms
/// `terminal_poll_subscription` this amendment removes. Added to the
/// real subscription tree by [`subscription`] under the same "only when
/// panes exist" condition the old tick used, so this changes nothing
/// about `subscription`'s reviewed non-modal/modal routing for any
/// normal run beyond what drives `poll`/`check_exit`.
///
/// A pane whose `wake_notifier()` fails (`eventfd(2)` resource
/// exhaustion, `TerminalPane::wake_notifier`'s own doc) is silently
/// excluded here rather than surfaced as an error -- that pane simply
/// stops receiving event-driven wakes until something else (a future
/// wake, if the failure was transient and a later `subscription()` call
/// succeeds) restores it; there is no rendering/UX surface for this
/// slice to report it on (out of scope, per the amendment's own text),
/// and failing the whole subscription tree over one pane's `eventfd`
/// would take every other tracked pane down with it.
fn terminal_wake_subscriptions(
    panes: &[crate::surface::terminal::TerminalPane],
) -> Vec<Subscription<Message>> {
    panes
        .iter()
        .filter_map(|pane| {
            pane.wake_notifier()
                .ok()
                .map(|notifier| terminal_wake_subscription(pane.terminal_id().clone(), notifier))
        })
        .collect()
}

/// RFC-081 D7: the stream of quit requests a menu item makes. `Subscription::run` identifies it by
/// the function, so `iced` keeps one across every rebuild of `subscription`. Opening the channel is
/// what makes [`crate::quit_request::request`] report `Delivered`; if this stream is not running,
/// or has ended, the request is not delivered and the menu item falls back to `terminate:`.
fn quit_request_stream() -> impl iced::futures::Stream<Item = Message> + use<> {
    use iced::futures::StreamExt;
    crate::quit_request::open().map(|()| Message::QuitRequested)
}

/// One pane's own wake subscription, keyed by its `TerminalId` so
/// `iced` recognises the same pane across `subscription()` rebuilds and
/// reuses the already-running bridging thread rather than spawning a
/// new one each time -- `terminal_bridge_thread_count_is_stable_across_many_view_rebuilds`
/// (in `shell::tests`) proves this rather than assuming `Subscription::run_with`'s
/// documented dedup behaviour holds here unverified.
fn terminal_wake_subscription(
    terminal_id: tekstide_core::domain::TerminalId,
    notifier: tekstide_core::runtime::terminal::WakeNotifier,
) -> Subscription<Message> {
    Subscription::run_with(
        TerminalWakeSource {
            terminal_id,
            notifier,
        },
        terminal_wake_stream,
    )
}

/// `Subscription::run_with`'s own identity data. **`Hash` is
/// hand-written, not derived, and deliberately ignores `notifier`**:
/// `subscription()` builds a fresh `TerminalWakeSource` (with a freshly
/// duplicated `eventfd`) on every rebuild, but only the *first* one for
/// a given `terminal_id` should ever reach [`terminal_wake_stream`] --
/// `iced` decides that by comparing hashes across rebuilds, so if the
/// notifier's own fd number were part of the hash, every rebuild would
/// look like a brand new subscription and spawn a brand new bridging
/// thread. Every later, redundant `TerminalWakeSource` for an
/// already-running `terminal_id` is simply dropped once built (closing
/// its own duplicated fd harmlessly) without its `notifier` ever being
/// used -- a few wasted `dup`/`close` syscalls per rebuild, not a
/// leaked thread.
struct TerminalWakeSource {
    terminal_id: tekstide_core::domain::TerminalId,
    notifier: tekstide_core::runtime::terminal::WakeNotifier,
}

impl std::hash::Hash for TerminalWakeSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.terminal_id.hash(state);
    }
}

/// The bridging stream itself: spawns one dedicated OS thread that
/// blocks on [`tekstide_core::runtime::terminal::WakeNotifier::block_until_woken`]
/// (a real `poll(2)` park, not a timer) and forwards exactly the terminal's own id into `iced`'s
/// async world each time -- **response 205's first constraint**: the
/// message carries a `TerminalId` and nothing else, never bytes, so
/// terminal content can never become `Debug`-formattable or `Clone`-able
/// through `Message`, and P2's "one consumer" property does not depend
/// on `iced`'s own internal queueing.
///
/// The async block itself does no blocking work -- it only keeps the
/// stream alive (`std::future::pending`) while the real work happens on
/// the spawned thread, matching the pattern `iced_futures`'s own
/// `Subscription::run` documentation shows for bridging a synchronous
/// worker into an async `Stream`.
fn terminal_wake_stream(
    source: &TerminalWakeSource,
) -> impl iced::futures::Stream<Item = Message> + use<> {
    let terminal_id = source.terminal_id.clone();
    let notifier = source.notifier.try_clone();
    iced::stream::channel(1, async move |mut output| {
        let Ok(notifier) = notifier else {
            // Duplicating an already-open eventfd should not fail in
            // practice; if it somehow does, this pane just never wakes
            // again through this stream -- no data was lost (nothing
            // was read), only the event-driven trigger for this one
            // pane, same degradation as `terminal_wake_subscriptions`'s
            // own `wake_notifier()` failure case.
            std::future::pending::<()>().await;
            return;
        };
        std::thread::spawn(move || {
            loop {
                let more_coming = notifier.block_until_woken();
                let send_result = iced::futures::executor::block_on(
                    output.send(Message::TerminalWoke(terminal_id.clone())),
                );
                if send_result.is_err() || !more_coming {
                    return;
                }
            }
        });
        std::future::pending::<()>().await;
    })
}

/// RFC-058 D9/D10: one project this process holds the lock for, same
/// shape as [`terminal_wake_subscription`] -- a dedicated OS thread
/// blocks on a real `accept(2)` (never a timer), and forwards exactly
/// [`Message::ProjectAttentionRequested`] into `iced`'s async world each
/// time a knock arrives, looping for as long as the subscription itself
/// is offered (unlike the one-shot Git-summary stream below: a project
/// can be knocked at any number of times while it stays open).
fn attention_listener_subscription(
    project_id: tekstide_core::project::ProjectId,
    listener: std::os::unix::net::UnixListener,
) -> Subscription<Message> {
    Subscription::run_with(
        AttentionListenerSource {
            project_id,
            listener,
        },
        attention_listener_stream,
    )
}

/// `Subscription::run_with`'s own identity data. **`Hash` is
/// hand-written, not derived, and deliberately ignores `listener`** --
/// the identical reasoning [`TerminalWakeSource`]'s own doc comment
/// gives for `notifier`: `subscription()` builds a fresh, freshly
/// `try_clone`d listener for a given `project_id` on every rebuild, and
/// only the *first* one for that id should ever reach
/// [`attention_listener_stream`]. Every later, redundant source for an
/// already-running `project_id` is simply dropped once built (closing
/// its own duplicated fd harmlessly) without its `listener` ever being
/// used.
struct AttentionListenerSource {
    project_id: tekstide_core::project::ProjectId,
    listener: std::os::unix::net::UnixListener,
}

impl std::hash::Hash for AttentionListenerSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.project_id.hash(state);
    }
}

/// The bridging stream itself. `Message::ProjectAttentionRequested`
/// carries no `project_id` (its own doc comment says why: one window,
/// not one per project) -- so unlike [`terminal_wake_stream`], nothing
/// here needs to clone anything out of `source` into the message itself,
/// only to keep accepting on the same listener.
fn attention_listener_stream(
    source: &AttentionListenerSource,
) -> impl iced::futures::Stream<Item = Message> + use<> {
    let listener = source.listener.try_clone();
    iced::stream::channel(1, async move |mut output| {
        let Ok(listener) = listener else {
            // Duplicating an already-bound listener should not fail in
            // practice; if it somehow does, this project just never
            // reports a knock through this stream again -- D9's own
            // best-effort framing, degraded one step further rather than
            // a panic or a lost project.
            std::future::pending::<()>().await;
            return;
        };
        std::thread::spawn(move || {
            loop {
                if listener.accept().is_err() {
                    return;
                }
                let send_result = iced::futures::executor::block_on(
                    output.send(Message::ProjectAttentionRequested),
                );
                if send_result.is_err() {
                    return;
                }
            }
        });
        std::future::pending::<()>().await;
    })
}

/// RFC-030 PR-030-B, review 410: one project's background Git evaluation
/// (`compute_summary`), same shape as [`terminal_wake_subscription`] --
/// a dedicated OS thread does the real (blocking: subprocess spawns,
/// filesystem reads) work; the async block only keeps the stream alive.
/// **One-shot, not a loop**: unlike a terminal pane's wake stream, this
/// thread sends exactly one message and returns. `subscription()` only
/// includes this for a project whose `git_summary_refresh_in_flight()` is
/// `true`; once `Message::GitSummaryComputed` clears that flag, the next
/// rebuild stops offering it and `iced` lets the (already-finished)
/// subscription drop.
fn git_summary_subscription(
    project_id: tekstide_core::project::ProjectId,
    repository_root: std::path::PathBuf,
) -> Subscription<Message> {
    Subscription::run_with(
        GitSummarySource {
            project_id,
            repository_root,
        },
        git_summary_stream,
    )
}

/// RFC-026 D10 (review 456, decision (a)): one open project's watch owner and the
/// generation that identifies its subscription.
struct ProjectWatch {
    generation: u64,
    watcher: tekstide_core::project::ProjectWatcher,
    /// RFC-026 D8, widened by RFC-065 PR-065-B: every open document (not only the active
    /// one -- a single `bool` could name only one) whose own file a notice named, or every
    /// open document if events may have been lost. The next drain tick asks each one
    /// whether it changed on disk, through
    /// `ProjectSession::refresh_text_document_by_canonical_path`.
    touched_documents: Vec<std::path::PathBuf>,
}

/// Brings one open project's watches to its desired set (RFC-026 D1, D7). Called only
/// on a trigger, never per frame: each call asks the filesystem whether every desired
/// directory still exists, so a hundred expanded folders is a hundred stat calls. The
/// triggers are a folder toggle, a scan finishing, a document opening, and a project
/// opening. The owner is created here on first use, so a project is watched from the
/// moment it is opened. The admission refusals go to the owner, which keeps them for a
/// log; nothing reads them yet, and none is shown (C3).
fn reconcile_project_watch(state: &mut State, project_id: &tekstide_core::project::ProjectId) {
    let Some(project) = state.app_shell.state().project(project_id) else {
        return;
    };
    let (desired, refused) = project.watched_directories();
    if !state.project_watches.contains_key(project_id) {
        state.watch_generation += 1;
        let generation = state.watch_generation;
        state.project_watches.insert(
            project_id.clone(),
            ProjectWatch {
                generation,
                watcher: tekstide_core::project::ProjectWatcher::open(),
                touched_documents: Vec::new(),
            },
        );
    }
    if let Some(watch) = state.project_watches.get_mut(project_id) {
        watch.watcher.reconcile(&desired, refused);
    }
}

/// RFC-026 D3, B2 step 3: one notice from a project's watcher, recorded into its batcher.
/// A notice whose generation is not the project's current one is from a watcher that has
/// since closed, and is dropped. The feed itself is in
/// [`tekstide_core::watch::ProjectWatcher::record_changed_paths`],
/// which records only directories the project watches.
fn record_project_watch_notice(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
    generation: u64,
    notice: tekstide_core::project::WatchNotice,
) {
    // RFC-065 PR-065-B: every open document's own canonical path, not only the active
    // one's -- a notice naming a background document's file must reach that document too.
    let open_document_paths: Vec<std::path::PathBuf> = state
        .app_shell
        .state()
        .project(project_id)
        .map(|project| {
            project
                .content_workspace()
                .open_documents()
                .map(|document| document.target().canonical_path.clone())
                .collect()
        })
        .unwrap_or_default();
    let Some(watch) = state.project_watches.get_mut(project_id) else {
        return;
    };
    if watch.generation != generation {
        return;
    }
    let now = std::time::Instant::now();
    match notice {
        // RFC-028 D2, review 650: a `Changed` notice does two independent things, and
        // `tekstide-core`'s own
        // `a_real_content_change_travels_through_record_changed_paths_to_a_scan_request`
        // (`watch/tests.rs`) pins only the second arm below. This arm --
        // whether an open document's own path lands in `touched_documents` -- is pinned
        // here, in this crate, end to end through `drain_project_watches`'s own refresh,
        // by `shell::tests::an_external_change_to_the_open_document_reaches_it_without_a_silent_reload`
        // and `an_external_change_to_a_background_open_document_reaches_it_too`. Ablated
        // by hand (this `if` forced to `false`) during review 650: both go red on the
        // document's resulting state (`Opened`/`Clean`, not `ExternalChanged`), not merely
        // on an assertion about this field. If this loop's own condition changes, one of
        // those two tests should go red with it; if neither does, the test has stopped
        // covering this arm.
        tekstide_core::project::WatchNotice::Changed(paths) => {
            for path in &open_document_paths {
                if paths.contains(path) && !watch.touched_documents.contains(path) {
                    watch.touched_documents.push(path.clone());
                }
            }
            watch.watcher.record_changed_paths(&paths, now);
        }
        tekstide_core::project::WatchNotice::Failed => {
            // Events may have been lost, so every open document is asked about its own
            // file too.
            for path in open_document_paths {
                if !watch.touched_documents.contains(&path) {
                    watch.touched_documents.push(path);
                }
            }
            watch.watcher.record_all_watched(now);
        }
    }
}

/// RFC-026 D3, B2 step 3: turns every window that has closed into an explorer scan request
/// for its folder. A folder the explorer does not show asks for nothing
/// ([`tekstide_core::project::ProjectSession::request_explorer_rescan`]); the scan itself
/// runs on the explorer's own worker, so the render thread does no scan here.
fn drain_project_watches(state: &mut State) {
    let now = std::time::Instant::now();
    let mut due = Vec::new();
    for (project_id, watch) in state.project_watches.iter_mut() {
        for request in watch.watcher.drain_due(now) {
            due.push((project_id.clone(), request.directory));
        }
    }
    for (project_id, directory) in due {
        if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
            project.request_explorer_rescan(&directory);
        }
    }
    // RFC-026 D8, widened by RFC-065 PR-065-B: every open document named by a notice is
    // asked once per tick, not only the active one. The core's refresh keeps each
    // document's own text: a changed file marks it, a deleted one reports itself, and
    // nothing is reloaded.
    let touched: Vec<(tekstide_core::project::ProjectId, Vec<std::path::PathBuf>)> = state
        .project_watches
        .iter_mut()
        .filter_map(|(project_id, watch)| {
            let paths = std::mem::take(&mut watch.touched_documents);
            (!paths.is_empty()).then(|| (project_id.clone(), paths))
        })
        .collect();
    for (project_id, paths) in touched {
        if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
            for path in paths {
                let _ = project.refresh_text_document_by_canonical_path(&path);
            }
        }
    }
}

/// RFC-026 D10, B2 step 2: one project's watch event stream, the shape
/// [`explorer_scan_subscription`] uses. A dedicated OS thread blocks on the platform's
/// events and forwards one wake per event; nothing blocks the render thread, and the
/// async block only keeps the stream alive.
fn project_watch_subscription(
    project_id: tekstide_core::project::ProjectId,
    generation: u64,
    events: tekstide_core::project::WatchEventsSlot,
) -> Subscription<Message> {
    Subscription::run_with(
        ProjectWatchSource {
            project_id,
            generation,
            events,
        },
        project_watch_stream,
    )
}

/// Identity is (project, generation): a reopened project is a new generation and so a
/// new subscription, and a rebuild of `subscription()` does not start a second thread.
/// The receiver is not hashable, so it is left out of the identity. `events` is a slot,
/// not the receiver: the stream takes the receiver once, so a stream built a second time
/// for the same identity has nothing to wait on and does nothing.
struct ProjectWatchSource {
    project_id: tekstide_core::project::ProjectId,
    generation: u64,
    events: tekstide_core::project::WatchEventsSlot,
}

impl std::hash::Hash for ProjectWatchSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.project_id.hash(state);
        self.generation.hash(state);
    }
}

fn project_watch_stream(
    source: &ProjectWatchSource,
) -> impl iced::futures::Stream<Item = Message> + use<> {
    let project_id = source.project_id.clone();
    let generation = source.generation;
    let slot = source.events.clone();
    iced::stream::channel(1, async move |mut output| {
        let Some(mut events) = slot.take() else {
            std::future::pending::<()>().await;
            return;
        };
        std::thread::spawn(move || {
            // `wait_for_notice` returns `None` once the project's owner is dropped, which
            // is the project closing; the thread then ends rather than waiting forever.
            while let Some(notice) = events.wait_for_notice() {
                let sent =
                    iced::futures::executor::block_on(output.send(Message::ProjectWatchNotice {
                        project_id: project_id.clone(),
                        generation,
                        notice,
                    }));
                if sent.is_err() {
                    return;
                }
            }
        });
        std::future::pending::<()>().await;
    })
}

/// RFC-052 PR-052-B: one directory scan on a dedicated OS thread, the shape
/// [`git_summary_subscription`] uses: the blocking work happens on a thread
/// the render loop never waits for, the async block only keeps the stream
/// alive, and the subscription sends exactly one message. Its identity is
/// (project, directory, generation): a directory re-requested after a
/// result is a new generation and so a new worker, and a rebuild of
/// `subscription()` while one is in flight does not start a second.
fn explorer_scan_subscription(
    project_id: tekstide_core::project::ProjectId,
    request: tekstide_core::project::ExplorerScanRequest,
) -> Subscription<Message> {
    Subscription::run_with(
        ExplorerScanSource {
            project_id,
            request,
        },
        explorer_scan_stream,
    )
}

struct ExplorerScanSource {
    project_id: tekstide_core::project::ProjectId,
    request: tekstide_core::project::ExplorerScanRequest,
}

impl std::hash::Hash for ExplorerScanSource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.project_id.hash(state);
        self.request.path().hash(state);
        self.request.generation().hash(state);
    }
}

fn explorer_scan_stream(
    source: &ExplorerScanSource,
) -> impl iced::futures::Stream<Item = Message> + use<> {
    let project_id = source.project_id.clone();
    let request = source.request.clone();
    iced::stream::channel(1, async move |mut output| {
        std::thread::spawn(move || {
            let completed = request.run();
            let _ = iced::futures::executor::block_on(output.send(Message::ExplorerScanFinished {
                project_id,
                completed,
            }));
        });
        std::future::pending::<()>().await;
    })
}

/// `Subscription::run_with`'s identity data, hashed on `project_id` alone
/// (not `repository_root`, which cannot meaningfully change for a live
/// project session) -- the same "hand-written `Hash`, only the identity
/// that must dedup across rebuilds" shape [`TerminalWakeSource`] uses,
/// and for the same reason: only the *first* `GitSummarySource` for a
/// given project, across repeated `subscription()` rebuilds while the
/// evaluation is still in flight, should ever reach [`git_summary_stream`].
struct GitSummarySource {
    project_id: tekstide_core::project::ProjectId,
    repository_root: std::path::PathBuf,
}

impl std::hash::Hash for GitSummarySource {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.project_id.hash(state);
    }
}

fn git_summary_stream(
    source: &GitSummarySource,
) -> impl iced::futures::Stream<Item = Message> + use<> {
    let project_id = source.project_id.clone();
    let repository_root = source.repository_root.clone();
    iced::stream::channel(1, async move |mut output| {
        std::thread::spawn(move || {
            let summary = tekstide_core::runtime::git::compute_summary(&repository_root);
            let _ = iced::futures::executor::block_on(output.send(Message::GitSummaryComputed {
                project_id,
                summary,
            }));
        });
        std::future::pending::<()>().await;
    })
}

/// `OpenProjectBoard` and, since PR-015-E, `ToggleProjectMode` map to
/// existing `AppCommand`s. `LaunchTerminal` is the terminal-launch-UX
/// handoff's addition -- its `AppCommand` arm only handles the
/// route/mode half; `update`'s `Shell(shell_input)` handler special-
/// cases this one action to also perform the real spawn (I/O
/// `tekstide-core::shell::dispatch` cannot do). `OpenCommandPalette` has
/// a real, reserved binding (`KeybindingPolicy::linux_mvp()`) but no
/// command palette feature exists yet to dispatch to; every other
/// `NavigationAction` has no default binding at all until RFC-023
/// supplies one. Not a placeholder -- an honest reflection of what is
/// real right now.
fn app_command_for(action: NavigationAction) -> Option<AppCommand> {
    match action {
        NavigationAction::OpenProjectBoard => Some(AppCommand::OpenProjectBoard),
        // RFC-038 PR-038-B: the second-project case -- `Ctrl+Alt+O` needs
        // exactly the same route change `OpenProjectBoard` above does,
        // just on a populated board. **Was** special-cased entirely
        // outside this function (`update`'s `Shell` arm dispatching
        // `AppCommand::OpenProjectBoard` directly) because routing it
        // through this `Some` branch also triggers `ensure_explorer_
        // scanned` right after `dispatch`, and that function's own
        // navigating scan method used to unconditionally flip `route`
        // back to `ActiveProjectWorkspace`, undoing the very route
        // change this action exists to make. **Restored to the normal
        // path by PR-038-F**: `ensure_explorer_scanned` now calls a
        // scan-only entry point that touches no route at all, so the
        // failure mode this special case existed to dodge no longer
        // exists -- `ctrl_alt_o_opens_a_second_project_through_real_keys_on_a_populated_board`'s
        // own `route()` assertion is what proves it, and what an
        // ablation back to the navigating method fails against
        // (`ensure_explorer_scanned`'s own doc has the full account).
        // `update`'s `Shell` arm still sets `state.path_field_requested`
        // separately -- that part is shell-local UI state with no core
        // equivalent, not a route/mode change `dispatch` can express.
        NavigationAction::OpenProjectEntryField => Some(AppCommand::OpenProjectBoard),
        NavigationAction::ToggleProjectMode => Some(AppCommand::ToggleActiveProjectMode),
        NavigationAction::LaunchTerminal => Some(AppCommand::LaunchTerminal),
        // RFC-022 PR-022-D: mirrors `LaunchTerminal` -- the actual launch
        // (profile resolution, validation, PTY spawn, registration) is
        // real I/O and lives in `update`'s `Shell` arm, dispatched
        // alongside this command rather than inside it, the same split
        // `LaunchTerminal` already uses.
        NavigationAction::LaunchAgentRun => Some(AppCommand::LaunchAgentRun),
        // RFC-039 PR-039-B: not `Some(AppCommand::...)` -- no single core
        // command can express "switch to the next project", since
        // *which* project that is depends on `AppState::projects()`'s
        // own current order and the currently active id, both
        // shell-layer computations with no route/mode `AppCommand` to
        // carry them. `update`'s `Shell` arm special-cases it directly
        // (`cycle_to_next_active_project`), the same "no core route/mode
        // change through this path" shape `PasteIntoTerminal`/
        // `SaveActiveDocument` already use, just for a different reason
        // (theirs need real I/O this function has no room to attempt;
        // this one needs a target id core cannot compute for itself).
        NavigationAction::SwitchActiveProject => None,
        // RFC-022 PR-022-D: the route to an already-running run's detail
        // view -- no I/O, so no `update` special-case is needed the way
        // `LaunchAgentRun` above needs one.
        NavigationAction::OpenCurrentAgentRunDetail => Some(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::AgentRunDetail,
        )),
        // RFC-022 PR-022-E: the same shape as `OpenCurrentAgentRunDetail`
        // immediately above -- no I/O, so no `update` special-case is
        // needed. `ProjectOpenSurface::ApprovalHistory`'s own doc comment
        // explains why this is the *first* `open_surface`-conditional
        // branch `view()` has ever had (response 233 Finding: all seven
        // variants were previously set and never read anywhere).
        NavigationAction::OpenApprovalHistory => Some(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::ApprovalHistory,
        )),
        // RFC-082 slice A: the same shape -- no I/O: opening the surface runs nothing.
        NavigationAction::OpenMimlys => Some(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::Mimlys,
        )),
        // RFC-032: the second real `open_surface`-conditional dispatch,
        // the same "no I/O, no `update` special-case" shape as
        // `OpenApprovalHistory` immediately above -- granting/revoking
        // themselves are the I/O, dispatched from controls *within* the
        // `TrustSettings` surface (`Message::OpenTrustGrantDialog`/
        // `Message::RevokeWorkspaceTrust`), not from opening the surface.
        NavigationAction::OpenTrustSettings => Some(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::TrustSettings,
        )),
        // RFC-020, the change review surface: the same "no I/O, no
        // `update` special-case" shape as `OpenApprovalHistory`/
        // `OpenTrustSettings` above -- this surface only ever reads
        // `ProjectSession::change_sets()`, already populated by
        // `attempt_generated_change_detection` at agent-run exit, so
        // opening it is a pure route/mode change.
        NavigationAction::OpenDiffReview => Some(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::DiffReview,
        )),
        // RFC-059 D7: the route change itself goes through this normal
        // `Some(command)` branch -- `update_message`'s own `else if
        // command == AppCommand::OpenAuditView` arm is what adds the
        // real I/O (the first page), the same split `LaunchTerminal`/
        // `LaunchAgentRun` already use.
        NavigationAction::OpenAuditView => Some(AppCommand::OpenAuditView),
        // RFC-018 PR-018-B: paste needs no core route/mode change --
        // `update`'s `Shell` arm special-cases it directly, the same
        // shape `LaunchTerminal` uses for the half of its own work that
        // isn't a `dispatch`-able command either.
        NavigationAction::PasteIntoTerminal
        // RFC-019 PR-019-D: save needs no core route/mode change either --
        // `update`'s `Shell` arm special-cases it directly, the same shape
        // `PasteIntoTerminal` uses above.
        | NavigationAction::SaveActiveDocument
        // RFC-057 D3: undo/redo need no core route/mode change either --
        // `update`'s `Shell` arm special-cases both directly, the same
        // shape `SaveActiveDocument` uses above.
        | NavigationAction::UndoActiveDocument
        | NavigationAction::RedoActiveDocument
        // RFC-038 PR-038-C: opening a modal is shell-local UI state
        // (`state.modal`), never part of `tekstide-core`'s `AppState`/
        // `AppRoute` model -- there is no `AppCommand` for it, the same
        // reason `OpenTrustGrantDialog`/`OpenTranscriptPurgeDialog` are
        // dedicated `Message` variants rather than `NavigationAction`s
        // routed through this function. `update`'s `Shell` arm sets
        // `state.modal` directly.
        | NavigationAction::OpenHelp
        // RFC-038 PR-038-G: same reason as `OpenHelp` immediately
        // above -- opening the folder-browser modal is shell-local UI
        // state, not a core route/mode change.
        | NavigationAction::OpenFolderBrowser
        // RFC-045 PR-045-C, D5: re-reading a file and possibly opening a
        // confirmation modal is shell-local work on `State`'s own
        // `ConfigurationState`, not a core route or mode change --
        // `update`'s `Shell` arm calls `reload_configuration` directly,
        // the same shape `OpenHelp`/`OpenFolderBrowser` above use.
        | NavigationAction::ReloadConfiguration
        // RFC-083 T3: opening the picker is shell-local UI state, the same reason as `OpenHelp`.
        | NavigationAction::OpenThemePicker
        | NavigationAction::OpenCommandPalette
        // Review 771: the same reason as `SwitchActiveProject`, just below -- `update`'s `Shell`
        // arm special-cases both (`cycle_terminal_session`).
        | NavigationAction::NextTerminal
        | NavigationAction::PreviousTerminal
        | NavigationAction::OpenSafeCloseDialog => None,
        // RFC-065 PR-065-C: the same reason `SwitchActiveProject` above
        // is `None` -- "cycle to the next open document" has no route
        // or mode to carry; the open set's own current order and active
        // index are shell-layer-reachable through `ApplicationShell`,
        // not through a core route/mode `AppCommand`. `update`'s `Shell`
        // arm special-cases it directly (`cycle_to_next_open_document`),
        // the same shape.
        NavigationAction::SwitchActiveDocument => None,
        // RFC-065 PR-065-D: the same reason `SaveActiveDocument` above is `None` -- a real
        // write to disk, so `update`'s `Shell` arm special-cases it directly
        // (`save_all_documents_button_pressed`) rather than through a route/mode `AppCommand`.
        NavigationAction::SaveAllDocuments => None,
        // RFC-076 D1, PR-076-B: no core route or mode changes -- the
        // whole-UI scale is shell-local `State` (`interface_scale`), the
        // same reason `SwitchActiveProject`/`SwitchActiveDocument` above
        // are `None`. `update`'s `Shell` arm special-cases all six
        // directly (`set_interface_scale`), persisting the new value
        // through `tekstide_core::interface_scale::save_interface_scale`
        // rather than through any `AppCommand`.
        NavigationAction::SetInterfaceScaleToStep1
        | NavigationAction::SetInterfaceScaleToStep2
        | NavigationAction::SetInterfaceScaleToStep3
        | NavigationAction::SetInterfaceScaleToStep4
        | NavigationAction::SetInterfaceScaleToStep5
        | NavigationAction::ResetInterfaceScale => None,
    }
}

/// The check `pr-015-c-input-routing.md` requires before a `TextStream`
/// may be delivered: "a stale or cross-project id is dropped, not
/// best-effort delivered." **Gets its first real caller this slice**:
/// PR-017-D left this `#[allow(dead_code)]` because its demo pane was
/// deliberately not registered as a `TerminalSession` on the real active
/// project. RFC-017 PR-017-E's demo panes are (`launch_terminal_demo_panes`),
/// so this now-real, core-backed check is what actually gates delivery
/// in `update`. Proven directly against `ApplicationShell` fixtures in
/// `shell::tests`.
pub(crate) fn terminal_stream_targets_a_live_terminal(
    app_shell: &ApplicationShell,
    stream: &TextStream,
) -> bool {
    app_shell
        .state()
        .active_project()
        .and_then(|project| project.terminal_session(stream.target()))
        .is_some()
}

/// RFC-018 PR-018-G: the full-window dimming layer behind whatever modal
/// is open. Applied to the same `center(modal_view)` container `opaque`
/// already wraps -- not a second widget, not a second input-capturing
/// surface. `center` already fills `Length::Fill` (the whole window), so
/// `opaque`'s existing click-capture bounds are already full-window;
/// adding a background colour to that same container changes nothing
/// about what captures input, only what is drawn. This is deliberate:
/// `SubscriptionMode::for_modal` plus the `is_none()` guard at the write
/// site is the one mechanism that actually protects the user (see
/// `subscription`'s own doc comment below) -- the scrim must stay
/// additive cosmetics on top of it, never a second one.
///
/// Full-window, chrome included, is the whole argument: the spatial tell
/// PR-018-E's evidence work found broken was content-dependent because
/// the *pasted content* controlled the dialog's size. A scrim covering
/// only the content region would reproduce that exact weakness --
/// unlike pasted content, the attacker does not control the window size,
/// so this must cover area a terminal pane structurally cannot draw
/// into (the session bar, the window margin) for the content-independence
/// argument to hold at all.
fn modal_scrim_style(
    theme: crate::theme::Theme,
) -> impl Fn(&crate::theme::AppTheme) -> container::Style {
    move |_base_theme: &crate::theme::AppTheme| container::Style {
        background: Some(Background::Color(theme.scrim())),
        ..container::Style::default()
    }
}

/// RFC-053 D3: the window's three bands. The bars take the height they
/// need and the content area takes **all of what is left** -- so a status
/// bar that wraps to three lines shrinks the content area by exactly its
/// extra height, because the layout engine says so, not because a constant
/// was subtracted. Generic over `Renderer` so
/// `a_taller_status_bar_shrinks_the_content_area_by_exactly_the_difference`
/// (`shell/tests.rs`) can drive this exact function with `iced`'s null
/// renderer, the technique [`assemble_change_review_layout`] established.
fn assemble_window_layout<'a, Renderer>(
    top_bar: Element<'a, Message, crate::theme::AppTheme, Renderer>,
    content: Element<'a, Message, crate::theme::AppTheme, Renderer>,
    status_bar: Element<'a, Message, crate::theme::AppTheme, Renderer>,
) -> Element<'a, Message, crate::theme::AppTheme, Renderer>
where
    Renderer: iced::advanced::text::Renderer + 'a,
{
    iced::widget::column![top_bar, content, status_bar]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view(state: &State) -> Element<'_, Message> {
    let base: Element<'_, Message> =
        assemble_window_layout(top_bar(state), content_area(state), status_bar(state));

    if let Some(modal) = &state.modal {
        let modal_view = match modal {
            ModalContent::LayerDemo { focus } => layer_composition_demo_modal(state, *focus),
            ModalContent::PasteConfirmation(paste_modal) => {
                paste_confirmation_modal_view(state, paste_modal)
            }
            ModalContent::ExternalChange(external_change_modal) => {
                external_change_modal_view(state, external_change_modal)
            }
            ModalContent::Approval(dialog) => approval_dialog_view(state, dialog),
            ModalContent::TrustGrant(modal) => trust_grant_dialog_view(state, modal),
            ModalContent::TranscriptPurge(modal) => transcript_purge_dialog_view(state, modal),
            ModalContent::AuditPurge(modal) => audit_view::purge_dialog_view(state, modal),
            ModalContent::Help => help_modal_view(state),
            ModalContent::FolderBrowser(modal) => folder_browser_modal_view(state, modal),
            ModalContent::ProjectClose(modal) => project_close_dialog_view(state, modal),
            ModalContent::Quit(modal) => quit_dialog_view(state, modal),
            ModalContent::ConfiguredProfileFirstUse(modal) => {
                configured_profile_dialog_view(state, modal)
            }
            ModalContent::ConfigurationReload(modal) => {
                configuration_reload_dialog_view(state, modal)
            }
            ModalContent::RecoveryOffer(modal) => recovery_offer_modal_view(state, modal),
            ModalContent::ThemePicker(modal) => theme_picker::view(state, modal),
            ModalContent::Mimlys(modal) => mimlys::modal_view(state, modal),
        };
        let scrim = center(modal_view).style(modal_scrim_style(state.theme));
        stack![base, opaque(scrim)].into()
    } else {
        base
    }
}

/// RFC-083 T4: the question the window asks at startup, whose reply is the system's answer.
pub(crate) fn ask_system_theme() -> Task<Message> {
    system_theme::ask()
}

/// Structural proof this module cannot bypass modal exclusivity for the
/// *call*: `route_non_modal_input` needs an `input::ModalAbsent`,
/// obtainable only by checking `state.modal` itself -- there is no other
/// way to reach [`non_modal_subscription`]. See `input`'s module doc for
/// why deleting this `match` is a compile error, not a behaviour change.
///
/// **What that alone does not prove** (response 130 Required 1): actual
/// exclusivity -- that `SurfaceInput`/`TextStream` are never produced
/// while a modal is shown -- also depends on `iced` tearing down the
/// non-modal subscription (and the `ModalAbsent` it captured, which is
/// `Copy` and therefore can outlive the instant it was checked) the
/// moment this function starts returning [`input::SubscriptionMode::Modal`]
/// instead. That is a real dependency on `iced`'s subscription-rebuild
/// lifecycle, not a second type-level guarantee -- named here rather
/// than left implicit, and `input::SubscriptionMode::for_modal` is
/// tested directly (`shell::tests`) so at least the branch this function
/// picks is asserted, even though the framework half is not.
pub fn subscription(state: &State) -> Subscription<Message> {
    // RFC-081 D1: with `exit_on_close_request(false)` (`main`), a close request is this message and
    // nothing else, so it is listened for **in every mode**, a measurement run included: a window
    // that cannot be closed is a worse bug than one that asks.
    let close_requests = iced::window::close_requests().map(Message::WindowCloseRequested);
    // RFC-081 D7: the macOS `Cmd+Q` request, listened for in every mode for the same reason. On
    // every other platform nothing sends on it, and listening costs one idle task.
    let quit_requests = Subscription::run(quit_request_stream);
    // Checked first, ahead of modal/non-modal routing entirely: a
    // measurement run is a special, bounded, self-terminating mode (see
    // `measurement`'s module doc), never part of ordinary interactive
    // use -- `state.measurement` is `None` unless the env var is set, so
    // this branch changes nothing about PR-015-C's reviewed structure
    // for any normal run.
    //
    // RFC-017 PR-017-G: `TerminalFlood` also needs its one live pane
    // polled during the run -- otherwise its background flood would be
    // written into a pty nothing ever reads, and the contention this
    // criterion exists to measure (poll's PTY-read/VTE-processing cost
    // competing with input handling on the same executor) would never
    // happen. Batched in exactly like the non-measurement path below
    // does for `state.terminal_panes`, rather than a second copy of that
    // condition living only inside `measurement_subscription`.
    if let Some(measurement) = &state.measurement {
        let measurement_routing = Subscription::batch([
            measurement_subscription(measurement.criterion()),
            close_requests,
            quit_requests,
        ]);
        return if state.terminal_panes.is_empty() {
            measurement_routing
        } else {
            let mut subscriptions = terminal_wake_subscriptions(&state.terminal_panes);
            subscriptions.push(measurement_routing);
            Subscription::batch(subscriptions)
        };
    }

    let routing = match input::SubscriptionMode::for_modal(&state.modal) {
        input::SubscriptionMode::NonModal(proof) => non_modal_subscription(
            proof,
            state.focus,
            active_terminal_focus(state),
            state.configuration.keybinding_policy.clone(),
        )
        .map(Message::Input),
        // RFC-082 slice A: the *Start* dialog takes typed text, which no other modal's key map can.
        input::SubscriptionMode::Modal if mimlys::modal_takes_text(state) => {
            keyboard::listen().filter_map(mimlys::text_modal_key_message)
        }
        input::SubscriptionMode::Modal => modal_subscription(),
    };

    let mut subscriptions: Vec<Subscription<Message>> = vec![close_requests, quit_requests];
    // RFC-083 T4: the system's light or dark setting, listened for in every ordinary run.
    subscriptions.push(system_theme::changes());

    // RFC-058 D9: learned once; stops being offered the moment
    // `Message::WindowOpened` sets it, the same "checked but usually
    // absent" shape every subscription below already uses -- this one is
    // absent after the first frame or two of any real session, not
    // merely usually.
    if state.window_id.is_none() {
        subscriptions.push(iced::window::open_events().map(Message::WindowOpened));
    }

    // Review 650 round 3: the same "checked but usually absent" shape as `window_id` above,
    // but permanently absent after the one event that matters rather than merely absent for a
    // normal session's own duration -- `measurement`'s own `Criterion::Startup` arm
    // (`measurement_subscription`, above) already proves subscribing to `frames()` only until
    // the first tick is safe; this is that same reasoning applied outside the measurement
    // branch, for every ordinary run, not only a measurement one.
    if !state.first_frame_reported {
        subscriptions.push(iced::window::frames().map(|_| Message::FirstFramePresented));
    }

    // RFC-017 PR-017-C: only added when a demo pane exists (the env var
    // was set), so this changes nothing about the routing above for any
    // normal run -- the same "checked but usually absent" shape the
    // measurement branch above already uses.
    //
    if !state.terminal_panes.is_empty() {
        subscriptions.extend(terminal_wake_subscriptions(&state.terminal_panes));
    }
    // RFC-022 PR-022-E ("the arrival model"): polled regardless of modal
    // state -- a new proposal must still enter the queue while a
    // *different* modal is open (it just cannot promote until that modal
    // closes, per `evaluate_promotion`'s own guard), the same "keeps
    // running underneath modal exclusivity" shape terminal output
    // already has. Only added when there is something to poll, the same
    // "checked but usually absent" precedent the two branches above use.
    if !state.approval_channels.is_empty() {
        subscriptions
            .push(iced::time::every(APPROVAL_POLL_INTERVAL).map(|_| Message::ApprovalPollTick));
    }
    // RFC-056 PR-056-B, D9: only while some open project has a launched
    // run, the same "checked but usually absent" shape as the branches
    // above. A restored run changes only through its setters, which write
    // at once.
    if state
        .app_shell
        .state()
        .projects()
        .iter()
        .any(|project| !project.agent_runs().is_empty())
    {
        subscriptions.push(iced::time::every(RUN_RECORD_INTERVAL).map(|_| Message::RunRecordTick));
    }
    // RFC-027 D15/D7: only while persistence is on and some open project actually has a
    // dirty document -- the same "checked but usually absent" shape as the branch above;
    // an idle, all-clean session (or one with the setting off) costs nothing.
    if state.configuration.recovery_persist_unsaved_buffers()
        && state
            .app_shell
            .state()
            .projects()
            .iter()
            .any(|project| project.content_workspace().dirty_file_count() > 0)
    {
        subscriptions.push(
            iced::time::every(RECOVERY_PERSIST_INTERVAL).map(|_| Message::RecoveryPersistTick),
        );
    }
    // RFC-030 PR-030-B, review 410: one subscription per project with a
    // Git evaluation in flight -- `begin_git_summary_refresh` sets the
    // flag; this is what actually spawns the background read for it, and
    // stops offering it once `Message::GitSummaryComputed` clears the
    // flag back to `false`. The same "checked but usually absent" shape
    // as the branches above: most rebuilds have nothing in flight.
    for project in state.app_shell.state().projects() {
        if project.git_summary_refresh_in_flight() {
            subscriptions.push(git_summary_subscription(
                project.id().clone(),
                project.canonical_root_path().clone(),
            ));
        }
    }
    // RFC-052 PR-052-B: one worker per explorer scan in flight, the same
    // "checked but usually absent" shape. `ensure_explorer_scanned` and a
    // folder toggle only *mark* a scan pending; this is what runs it, off the
    // render thread, and it stops being offered once
    // `Message::ExplorerScanFinished` applies the result.
    for project in state.app_shell.state().projects() {
        for request in project.explorer_scan_requests() {
            subscriptions.push(explorer_scan_subscription(project.id().clone(), request));
        }
    }
    // RFC-026 D10, B2 step 2: one long-lived subscription per open project whose
    // watcher started. It is offered for as long as the project's owner exists, so
    // closing the project (which removes the owner) is what ends it.
    for (project_id, watch) in &state.project_watches {
        if let Some(events) = watch.watcher.events() {
            subscriptions.push(project_watch_subscription(
                project_id.clone(),
                watch.generation,
                events,
            ));
        }
    }
    // RFC-058 D9/D10: one long-lived subscription per open project this
    // process actually holds the lock for (and therefore has an
    // attention listener bound for) -- `None` for a project opened
    // unprotected under `CannotDecide` (D5), the same "nothing to
    // subscribe to" absence every other per-project loop above already
    // tolerates. Offered for as long as the project stays open, same
    // shape as the watch subscription just above.
    for project in state.app_shell.state().projects() {
        if let Some(listener) = state
            .app_shell
            .state()
            .try_clone_attention_listener(project.id())
        {
            subscriptions.push(attention_listener_subscription(
                project.id().clone(),
                listener,
            ));
        }
    }
    // RFC-026 D3, B2 step 3: a tick at the batching window, offered only while some
    // directory is waiting on its window to close. Drains what has closed; stops being
    // offered once nothing is pending, so an idle project costs nothing.
    if state
        .project_watches
        .values()
        .any(|watch| watch.watcher.has_pending_scans())
    {
        subscriptions.push(
            iced::time::every(tekstide_core::project::SCAN_WINDOW).map(|_| Message::WatchDrainTick),
        );
    }
    // RFC-082 slice A: the follow tick exists only while some task is followed; with nothing
    // followed no process runs and nothing wakes.
    if state.mimlys.follows_anything() {
        subscriptions.push(iced::time::every(mimlys::FOLLOW_INTERVAL).map(|_| Message::MimlysTick));
    }
    if subscriptions.is_empty() {
        routing
    } else {
        subscriptions.push(routing);
        Subscription::batch(subscriptions)
    }
}

/// `Startup` reuses the RFC-014 spike's exact mechanism (subscribe
/// `frames()`, record the first one, exit) -- safe here specifically
/// because the process exits immediately after, so there is no
/// *sustained* redraw-forcing during any real interactive session for
/// it to contaminate. `Typing` never subscribes to `frames()` at all --
/// see `measurement`'s module doc for why -- and instead pairs a
/// measurement-only keyboard listener with a periodic tick used solely
/// to detect "target sample count reached, time to self-exit."
fn measurement_subscription(criterion: measurement::Criterion) -> Subscription<Message> {
    match criterion {
        measurement::Criterion::Startup => iced::window::frames().map(Message::MeasurementFrame),
        measurement::Criterion::Typing => {
            measured_key_subscription(Message::MeasuredKey as fn(std::time::Instant) -> Message)
        }
        // RFC-015 PR-015-E: identical shape to `Typing`'s arm -- the same
        // measurement key, the same self-terminating tick -- differing
        // only in which `Message` variant (and therefore which `update`
        // handler) the keystroke produces. See `measured_key_subscription`.
        measurement::Criterion::ModeSwitch => measured_key_subscription(
            Message::MeasuredModeSwitch as fn(std::time::Instant) -> Message,
        ),
        // RFC-017 PR-017-G: same shape again; `subscription` additionally
        // batches in `terminal_poll_subscription()` for this criterion
        // (see `subscription`'s own doc) so the concurrent flood this
        // criterion's one pane is running actually gets polled during
        // the run, not just written into and left unread.
        measurement::Criterion::TerminalFlood => measured_key_subscription(
            Message::MeasuredTerminalInput as fn(std::time::Instant) -> Message,
        ),
    }
}

/// Shared by `Typing` and `ModeSwitch`: a measurement-only keyboard
/// listener for [`measurement::MEASURED_KEY_CHARACTER`], paired with the
/// periodic self-exit tick. Parameterized on which `Message` variant to
/// produce so the two criteria's `update` handlers stay distinct (one
/// appends to a synthetic document, the other dispatches a real
/// `AppCommand`) without duplicating this subscription's shape twice.
fn measured_key_subscription(
    to_message: fn(std::time::Instant) -> Message,
) -> Subscription<Message> {
    Subscription::batch([
        keyboard::listen()
            .with(to_message)
            .filter_map(|(to_message, event)| match event {
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Character(ref character),
                    ..
                } if character.as_str() == measurement::MEASURED_KEY_CHARACTER => {
                    Some(to_message(std::time::Instant::now()))
                }
                _ => None,
            }),
        iced::time::every(std::time::Duration::from_millis(100)).map(|_| Message::MeasurementTick),
    ])
}

/// RFC-017 PR-017-D/E: a terminal is "focused" for input-routing
/// purposes exactly when `FocusZone::MainArea` is focused *and* the
/// active project is in `TerminalImmersion` mode, matching
/// `main_area_view`'s own substitution condition. **Review 782 (F34): and the route
/// is `ActiveProjectWorkspace`: the route is part of *drawn*.** `main_area_view`, which draws
/// the terminal, is reached only from `active_project_workspace_view`; on the Project
/// Board and the audit view the main area is another screen, and a project left in
/// Terminal mode under it must not take what is typed there (it would be typed into a
/// shell the user cannot see, and `Enter` would run it). Outside that, `None`:
/// a hidden or content-mode pane must not receive keystrokes just
/// because it happens to exist.
///
/// **Which of up to two visible panes, decided this slice**: the one
/// holding `VisibleSlot::Primary`. Multiple visible panes competing for
/// one keyboard-input target is a real question this slice does not
/// have a UI feature (a per-pane click-to-focus, a cycle keybinding) to
/// answer against yet -- picking `Primary` as the sole input target is
/// a deliberate, narrower scope than "solve pane-to-pane input focus,"
/// consistent with `visible_terminal_limit`'s own model where `Primary`
/// is the first slot. Revisit if/when a feature needs the `Secondary`
/// pane to receive keystrokes too.
fn active_terminal_focus(state: &State) -> Option<tekstide_core::domain::TerminalId> {
    if state.focus != FocusZone::MainArea {
        return None;
    }
    // Review 782 (F34): an exhaustive match, no wildcard, as the key arms have: a new route fails to
    // compile here until someone says whether it draws a terminal.
    match state.app_shell.route() {
        AppRoute::ActiveProjectWorkspace => {}
        AppRoute::ProjectBoard | AppRoute::AuditView => return None,
    }
    let mode = state
        .app_shell
        .state()
        .active_project()
        .map(tekstide_core::project::ProjectSession::mode);
    if mode != Some(ProjectMode::TerminalImmersion) {
        return None;
    }
    active_project_terminal_sessions(state)
        .iter()
        .find(|session| session.visible_slot() == tekstide_core::domain::VisibleSlot::Primary)
        .map(|session| session.id.clone())
}

/// RFC-083 F9: the terminal whose cursor is drawn as a filled block -- the one that has the keyboard.
///
/// This is [`active_terminal_focus`] **and no dialog open**. The two differ on purpose, and only here:
/// input routing already refuses a keystroke while a dialog is open (`write_terminal_input` checks
/// `state.modal`), so [`active_terminal_focus`] keeps answering "which terminal would receive keys if
/// nothing were in front of it" and must not change. The cursor answers "where do the keys go *now*":
/// with a dialog open they go to the dialog, and a filled block would tell the user their typing is
/// reaching the terminal when it is not. The review 757 round 2 order.
fn terminal_with_the_keyboard(state: &State) -> Option<tekstide_core::domain::TerminalId> {
    if state.modal.is_some() {
        return None;
    }
    active_terminal_focus(state)
}

/// The real active project's registered terminal sessions -- visible
/// and hidden alike, in registration order. Factored out since both
/// [`active_terminal_focus`] and [`terminal_workspace_view`] need it,
/// and neither should cache a second copy of what `tekstide-core`
/// already owns.
fn active_project_terminal_sessions(state: &State) -> &[tekstide_core::domain::TerminalSession] {
    state
        .app_shell
        .state()
        .active_project()
        .map(tekstide_core::project::ProjectSession::terminal_sessions)
        .unwrap_or(&[])
}

fn non_modal_subscription(
    proof: input::ModalAbsent,
    focus: FocusZone,
    terminal_focus: Option<tekstide_core::domain::TerminalId>,
    policy: KeybindingPolicy,
) -> Subscription<RoutedInput> {
    // `.filter_map`'s closure must be non-capturing (`iced` panics
    // otherwise: "cannot capture external variables"). `.with(...)`
    // threads `proof`/`focus`/`terminal_focus` in through the closure's
    // own parameter instead of a capture, which is why `ModalAbsent` and
    // `FocusZone` both derive `Hash` -- `.with` requires it to detect
    // whether the subscription's identity changed across rebuilds.
    // `TerminalId` derives `Hash` too, so a real value here changes
    // nothing about that requirement.
    keyboard::listen()
        .with((proof, focus, terminal_focus, policy))
        .filter_map(|((proof, focus, terminal_focus, policy), event)| {
            let press = key_press_from_event(event)?;
            Some(input::route_non_modal_input(
                proof,
                &policy,
                focus,
                terminal_focus.as_ref(),
                press,
            ))
        })
}

fn modal_subscription() -> Subscription<Message> {
    keyboard::listen().filter_map(modal_key_message)
}

/// The one key map for every open modal. A named function, not a closure, so
/// that each mapping is a unit-testable fact (RFC-081 work order, 743).
fn modal_key_message(event: keyboard::Event) -> Option<Message> {
    match event {
        // RFC-081 work order, 743: scroll a modal's body. `Up`/`Down` keep their
        // meaning in every modal (focus, or the highlighted row), so the Page
        // keys and `Home`/`End` are the ones that scroll.
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::PageUp),
            ..
        } => Some(Message::ModalScroll(ModalScrollKey::PageUp)),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::PageDown),
            ..
        } => Some(Message::ModalScroll(ModalScrollKey::PageDown)),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Home),
            ..
        } => Some(Message::ModalScroll(ModalScrollKey::Home)),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::End),
            ..
        } => Some(Message::ModalScroll(ModalScrollKey::End)),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Tab),
            modifiers,
            ..
        } if modifiers.shift() => Some(Message::ModalFocusPrevious),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Tab),
            ..
        } => Some(Message::ModalFocusNext),
        // RFC-038 PR-038-G: `Up`/`Down` alias `Tab`/`Shift+Tab` --
        // harmless for every existing modal (a small, Tab-cycled button
        // set has no reason to also respond to arrow keys, but nothing
        // stops it from doing so identically), and the folder browser's
        // own list navigation is what actually needs them; no modal-
        // specific dispatch lives here, matching every other message
        // this function already produces unconditionally.
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowUp),
            ..
        } => Some(Message::ModalFocusPrevious),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
            ..
        } => Some(Message::ModalFocusNext),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Enter),
            ..
        } => Some(Message::ModalActivate),
        // RFC-038 PR-038-G: `Space` -- distinct from `Enter`
        // (`ModalActivate`, which navigates *into* the highlighted
        // row): this commits the folder currently being *shown*. Every
        // modal but the folder browser ignores it, the same "produced
        // unconditionally, each modal's own handler decides" shape
        // every message above already has.
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Space),
            ..
        } => Some(Message::FolderBrowserChooseCurrentDirectory),
        keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Escape),
            ..
        } => Some(Message::ModalDismiss),
        _ => None,
    }
}

fn key_press_from_event(event: keyboard::Event) -> Option<input::KeyPress> {
    match event {
        keyboard::Event::KeyPressed { key, modifiers, .. } => {
            Some(input::KeyPress { key, modifiers })
        }
        _ => None,
    }
}

/// Owned, `Copy` colour values rather than a borrowed `&Theme`, so this
/// helper's return type needs no lifetime capture at all -- simpler than
/// reasoning about RPIT capture rules for a borrow that would otherwise
/// need to outlive the returned closure.
fn chrome_style(
    background: iced::Color,
    foreground: iced::Color,
    border: iced::Color,
) -> impl Fn(&crate::theme::AppTheme) -> container::Style {
    move |_base_theme: &crate::theme::AppTheme| container::Style {
        background: Some(Background::Color(background)),
        text_color: Some(foreground),
        border: Border {
            color: border,
            width: 1.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// RFC-039 D1: the project tab strip lives in this existing chrome,
/// composed here alongside the title rather than as a fourth top-level
/// row -- `view()`'s own `column![top_bar, content_area, status_bar]`
/// already runs in every mode, Terminal Immersion included, so nothing
/// new needs to be threaded through that composition for the strip to
/// survive every route/mode the title already does.
///
/// **RFC-057 D10 (owner-requested, relayed review 438)**: two rows, not
/// three -- the title and the global actions share the top row
/// ([`top_bar_title_and_actions_row`]), the project tab strip sits alone
/// below it. `container(content)`'s own chrome (padding, background,
/// border) is unchanged; only what `content` stacks changed.
fn top_bar(state: &State) -> Element<'_, Message> {
    let content = column![
        top_bar_title_and_actions_row(state),
        project_tab_strip(state),
    ]
    .spacing(6);

    container(content)
        .width(Length::Fill)
        .padding(8)
        .style(chrome_style(
            state.theme.surface_elevated(),
            state.theme.foreground(),
            state.theme.border_default(),
        ))
        .into()
}

/// RFC-040 PR-040-C, D2: two global actions, always in the chrome
/// rather than a toolbar or palette. `Help` is shown always -- the
/// keyboard reference applies with or without a project. `Trust
/// Settings` is shown only with an active project: a decision, not a
/// default, since there is nothing to configure trust *for* at the
/// Project Board. Compare `LaunchAgentRunButtonPressed`'s own
/// always-shown, refusal-based choice on `trust_settings_view` -- that
/// button's precondition (an active project) already always holds by
/// construction of where it lives; this one's does not, since `top_bar`
/// renders on every route.
///
/// RFC-059 D7 adds a third, also always shown: the audit store is
/// app-wide, so "Audit" has the same no-active-project-required shape
/// `Help` already does, not `Trust Settings`'s own conditional one.
/// Factored out of [`top_bar_title_and_actions_row`] for the same
/// testability reason [`main_area_label`]/`sidebar_label` already are
/// (the latter no longer exists under that name) -- an `Element` is not
/// directly inspectable, so the decision itself is a plain function a
/// test can call.
fn top_bar_offers_trust_settings(state: &State) -> bool {
    state.app_shell.state().active_project().is_some()
}

/// RFC-057 D10: the title, then the same two global actions this row
/// always carried -- **the actions row now carries the title**, per the
/// owner's own wording for the split (review 438), rather than the title
/// sitting in a row of its own above it. Which actions show and when is
/// unchanged ([`top_bar_offers_trust_settings`]).
fn top_bar_title_and_actions_row(state: &State) -> Element<'_, Message> {
    let mut actions: Vec<Element<'_, Message>> = vec![
        text(state.window_title())
            .size(state.theme.font_size_heading())
            .into(),
    ];
    // RFC-076 PR-076-C, D4's own amendment: the text-size control, placed first among
    // the action buttons -- "visible without a chord" and "reachable on the first
    // screen" are this slice's own acceptance criteria, and a reader who cannot read
    // the window title needs this before Trust Settings, Audit or Help.
    let interface_scale_percent = (state.interface_scale() * 100.0).round() as i64;
    actions.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get_with_args(
                "top-bar-text-size-button",
                &CatalogArgs::new().number("percent", interface_scale_percent),
            ))
            .size(state.theme.font_size_body()),
        )
        .on_press(Message::CycleInterfaceScaleButtonPressed)
        .into(),
    );
    actions.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("top-bar-text-size-reset-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::ResetInterfaceScaleButtonPressed)
        .into(),
    );
    if top_bar_offers_trust_settings(state) {
        actions.push(
            crate::theme::button(
                state.theme,
                text(state.catalog.get("top-bar-trust-settings-button"))
                    .size(state.theme.font_size_body()),
            )
            .on_press(Message::OpenTrustSettingsButtonPressed)
            .into(),
        );
    }
    actions.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("top-bar-audit-button")).size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenAuditViewButtonPressed)
        .into(),
    );
    actions.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("top-bar-help-button")).size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenHelpButtonPressed)
        .into(),
    );
    row(actions).spacing(8).into()
}

/// RFC-039 D1/PR-039-B: the project tab strip -- one real, clickable
/// `iced::widget::button` per open project (in `AppState::projects()`'s
/// own order), plus a permanent leftmost "Projects" button (workflow 5,
/// always present, even with no project open -- unlike PR-039-A's own
/// per-project tabs, which simply have nothing to render for). Both
/// mouse- and keyboard-operable: a click dispatches directly
/// (`Message::SwitchActiveProjectTabPressed`/`GoToProjectBoardTabPressed`);
/// `FocusZone::TabStrip`'s own `Left`/`Right` + `Enter` navigation
/// (`handle_tab_strip_key`) reaches the exact same [`switch_to_project_tab`]/
/// [`go_to_project_board`] either way, so a mouse user and a keyboard
/// user converge on the same setup, the same shape every other
/// button-plus-accelerator control in this crate already establishes.
///
/// **Two independent visual channels, deliberately not one** (response
/// 306's own required correction to PR-039-A, which had used the same
/// pair for both): *focus* -- `FocusZone::TabStrip`'s own keyboard
/// cursor, `tab_strip_highlight` -- keeps `zone_style`'s border
/// treatment and `focus_marker`'s `"> "` prefix, **unchanged**, since
/// focus indication must stay one consistent language across the whole
/// shell. *Active* -- which project is actually current -- moves to a
/// background-fill channel (`tab_active_style`) plus its own distinct
/// textual marker (`"\u{25CF} "` active / `"\u{25CB} "` inactive,
/// [`tab_marker`]), so a tab that is both focused and highlighted *and*
/// active (the common case) shows both signals at once, legibly,
/// instead of one meaning silently overwriting the other.
fn project_tab_strip(state: &State) -> Element<'_, Message> {
    let projects = state.app_shell.state().projects();
    let active_id = state.app_shell.state().active_project_id();
    let strip_focused = state.focus == FocusZone::TabStrip;
    let highlight = state.tab_strip_highlight.min(projects.len());

    let home_active = state.app_shell.route() == tekstide_core::route::AppRoute::ProjectBoard;
    let home_focused = strip_focused && highlight == 0;
    let home_button = crate::theme::button(
        state.theme,
        text(home_tab_label(&state.catalog, home_active, home_focused))
            .size(state.theme.font_size_body()),
    )
    .padding(6)
    .style(tab_inner_button_style(state.theme))
    .on_press(Message::GoToProjectBoardTabPressed);
    let home_tab =
        container(home_button).style(tab_container_style(state.theme, home_focused, home_active));

    let mut tabs: Vec<Element<'_, Message>> = vec![home_tab.into()];
    tabs.extend(projects.iter().enumerate().map(|(index, project)| {
        let active = Some(project.id()) == active_id;
        let focused = strip_focused && highlight == index + 1;
        // RFC-039 PR-039-C: `×` has to be a sibling button, not nested
        // inside the switch button -- `iced` does not support one
        // interactive widget inside another. The shared border/fill
        // (`tab_container_style`) moves to the wrapping `container` so
        // both buttons read as one tab, not two separately-outlined
        // boxes; each inner `button` itself is transparent
        // (`tab_inner_button_style`), the same "container draws the
        // chrome, buttons draw only their own content" split
        // `surface::board::row_view`'s "Open" button already
        // establishes for its own row.
        let switch_button = crate::theme::button(
            state.theme,
            text(project_tab_label(project, active, focused)).size(state.theme.font_size_body()),
        )
        .padding(6)
        .style(tab_inner_button_style(state.theme))
        .on_press(Message::SwitchActiveProjectTabPressed(project.id().clone()));
        let close_button = crate::theme::button(
            state.theme,
            text(state.catalog.get("project-tab-strip-close")).size(state.theme.font_size_body()),
        )
        .padding([6, 10])
        .style(tab_inner_button_style(state.theme))
        .on_press(Message::CloseProjectTabPressed(project.id().clone()));

        container(row![switch_button, close_button])
            .style(tab_container_style(state.theme, focused, active))
            .into()
    }));

    row(tabs).spacing(4).into()
}

/// **Two independent visual channels** (see [`project_tab_strip`]'s own
/// doc for the full reasoning): border colour/width for `focused` --
/// the same `border_focused`/`border_default` and `2.0`/`1.0` values
/// `zone_style` itself uses, not reused directly only because `iced`
/// gives `container`/`button` distinct `Style` types with no shared
/// trait between them -- and background fill for `active`. A project
/// that is both, the common case, shows both without either
/// overwriting the other.
///
/// RFC-039 PR-039-C: moved from a `button::Style` to a `container::Style`
/// -- a project tab is now two sibling buttons (switch, `×`), not one,
/// so the border/fill has to live on the wrapping `container` both share
/// rather than on either button alone; see [`project_tab_strip`]'s own
/// doc for why the buttons cannot nest.
fn tab_container_style(
    theme: Theme,
    focused: bool,
    active: bool,
) -> impl Fn(&crate::theme::AppTheme) -> container::Style {
    move |_base_theme: &crate::theme::AppTheme| container::Style {
        background: Some(Background::Color(if active {
            theme.surface_elevated()
        } else {
            theme.background()
        })),
        text_color: Some(theme.foreground()),
        border: Border {
            color: if focused {
                theme.border_focused()
            } else {
                theme.border_default()
            },
            width: if focused { 2.0 } else { 1.0 },
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// RFC-039 PR-039-C: the tab strip's own buttons draw no chrome of their
/// own -- [`tab_container_style`] above draws the shared border/fill on
/// the wrapping `container`, so a button styled with its own border or
/// background here would draw a second, redundant box around itself
/// (or, for the two-button project tab, two separate boxes where one is
/// wanted).
fn tab_inner_button_style(
    theme: Theme,
) -> impl Fn(&crate::theme::AppTheme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |_base_theme: &crate::theme::AppTheme, _status: iced::widget::button::Status| {
        iced::widget::button::Style {
            background: None,
            text_color: theme.foreground(),
            border: Border {
                color: iced::Color::TRANSPARENT,
                width: 0.0,
                radius: 0.0.into(),
            },
            ..iced::widget::button::Style::default()
        }
    }
}

/// The active-project marker, textually independent of [`focus_marker`]
/// -- `"\u{25CF} "` (a filled circle) for the active project, `"\u{25CB} "`
/// (a hollow one) otherwise, so a screen or terminal that cannot render
/// colour still shows which channel means what: `focus_marker`'s `"> "`/
/// `"  "` prefix for keyboard focus, this one for which project is
/// actually active. Composed with `focus_marker` by its one caller
/// ([`project_tab_label`]) -- never used alone, there is always a focus
/// state to render alongside an active one, and never by
/// [`home_tab_label`], which is not a project and does not get this
/// symbol (response 307).
fn tab_marker(focused: bool, active: bool) -> String {
    let active_symbol = if active { '\u{25CF}' } else { '\u{25CB}' };
    format!("{}{active_symbol} ", focus_marker(focused))
}

/// The strip's own bound -- shorter than
/// [`MAX_PATH_FIELD_ERROR_DISPLAY_CHARS`] (a single notice's own
/// embedded path) since several of these render side by side in one
/// fixed-width row; one long name must not push the rest of the strip
/// off-screen. Truncate-then-escape, the same order
/// `path_field_error_text` already establishes and for the same reason:
/// escaping expands text (a marker is several characters), so
/// truncating after escaping could cut one in half.
const MAX_TAB_NAME_DISPLAY_CHARS: usize = 24;

/// A project tab's own rendered label -- the marker plus the escaped,
/// bounded display name -- factored out from [`project_tab_strip`] for
/// the same testability reason every other rendered-string function in
/// this crate already is: the rendered string, not the `Element` tree.
/// `project.display_name()` is filesystem-derived and untrusted
/// (RFC-016), the same discipline `board::row_lines` already applies to
/// the identical field on the Project Board -- this is trusted chrome
/// (the top bar), not the RFC-016 terminal-grid exception, so escaping
/// is required here too
/// (`what-closing-a-project-must-not-lose.md` §5, D3).
pub(crate) fn project_tab_label(
    project: &tekstide_core::project::ProjectSession,
    active: bool,
    focused: bool,
) -> String {
    let raw_name = project.display_name();
    let mut truncated: String = raw_name.chars().take(MAX_TAB_NAME_DISPLAY_CHARS).collect();
    if raw_name.chars().count() > MAX_TAB_NAME_DISPLAY_CHARS {
        truncated.push('\u{2026}');
    }
    let quoted = tekstide_core::text_safety::quote_untrusted(&truncated);
    format!("{}{quoted}", tab_marker(focused, active))
}

/// The permanent leftmost "Projects" tab's own label -- trusted,
/// catalog-driven text (D1's own workflow 5 name), not filesystem-
/// derived, so unlike [`project_tab_label`] it is never escaped: there
/// is nothing untrusted in it to escape.
///
/// Deliberately never carries [`tab_marker`]'s `"\u{25CF}"`/`"\u{25CB}"`
/// pair (response 307): that symbol's one meaning everywhere else in the
/// strip is "this is `AppState::active_project_id()`", a fact about a
/// project session the home tab is not.
///
/// Response 308's own follow-on finding: dropping that symbol left
/// "you are on the board" carried by `tab_active_style`'s background
/// fill alone (no function of that name exists any more; likely folded
/// into `tab_container_style`/`tab_inner_button_style` since, not
/// re-derived here) -- a colour-only channel (`border` there varies with
/// `focused`, not `active`), and measured well under the 3:1 WCAG 2.1
/// SC 1.4.11 floor this project has already corrected twice (`0.11.0`'s
/// unfocused-pane border, `0.12.0`'s modal scrim). Square brackets
/// around the name when `active` is the second, non-colour channel --
/// a shape distinct from `tab_marker`'s own vocabulary, so it cannot be
/// misread as a second active project, and legible with no colour at
/// all, same as [`focus_marker`].
pub(crate) fn home_tab_label(catalog: &Catalog, active: bool, focused: bool) -> String {
    let name = catalog.get("project-tab-strip-home");
    let name = if active { format!("[{name}]") } else { name };
    format!("{}{name}", focus_marker(focused))
}

/// The route symbol `status_bar_summary` selects on -- a compile-time
/// literal per `AppRoute` variant, not runtime-derived text, so it is
/// exactly what `CatalogArgs::trusted_symbol` is for.
fn route_symbol(route: AppRoute) -> &'static str {
    match route {
        AppRoute::ProjectBoard => "project-board",
        AppRoute::ActiveProjectWorkspace => "active-project-workspace",
        AppRoute::AuditView => "audit-view",
    }
}

/// The status bar's text, factored out from [`status_bar`] so it is
/// directly testable without going through `iced`'s `Element` tree.
/// Response 132 Required: this count must agree with the number of rows
/// the Project Board actually renders, or the first thing a user sees
/// is chrome disagreeing with the surface directly below it. Counting
/// `state.app_shell.state().projects().len()` (open sessions only) was
/// correct in PR-015-B, when no board existed to disagree with it --
/// PR-015-D's board deliberately also lists recent-but-not-open
/// projects (RFC-005's model), so the two collections are different
/// sizes in general. Using `project_board().rows.len()` here is the
/// same computation `surface::board::view` renders from, not a second,
/// independently-arrived-at count that could drift again.
pub(crate) fn status_bar_summary(state: &State) -> String {
    let project_count = state.app_shell.project_board().rows.len();
    state.catalog.get_with_args(
        "status-bar-summary",
        &CatalogArgs::new()
            .trusted_symbol("route", route_symbol(state.app_shell.route()))
            .number("count", project_count as u32),
    )
}

/// RFC-025 D5, PR-025-B, REQ-NOTIFY-002: the active project's own
/// status-bar fields -- trust state, Git state, and REQ-NOTIFY-003's
/// actionable labels for running, failed and awaiting-approval sessions.
/// `Vec::new()` when there is no active project: every one of these is a
/// fact about one project, and the migrated board notifications
/// (`project_board_notifications`) are the Project Board route's own
/// surface, not this one.
///
/// **Trust state and Git state are unconditional** once a project is
/// active -- a project always has some trust state, and Git state
/// ([`git_state_fields`]) always renders *something*, real data or the
/// honest "not available" (D5), never a silent absence.
/// **Running, failed and pending-approval labels are each absent at
/// zero** (REQ-NOTIFY-003), read straight from `ProjectRuntimeSummary`
/// -- never recounted, and never a bare number.
fn active_project_status_fields(state: &State) -> Vec<String> {
    let Some(project) = state.app_shell.state().active_project() else {
        return Vec::new();
    };
    let summary = project.runtime_summary();
    let mut fields = vec![state.catalog.get_with_args(
        "status-bar-trust-state",
        &CatalogArgs::new().trusted_symbol("state", trust_symbol(project.trust_state())),
    )];
    fields.extend(git_state_fields(&state.catalog, project.git_summary()));
    if summary.running_processes > 0 {
        fields.push(state.catalog.get_with_args(
            "status-bar-running-sessions",
            &CatalogArgs::new().number("count", summary.running_processes),
        ));
    }
    if summary.failed_processes > 0 {
        fields.push(state.catalog.get_with_args(
            "status-bar-failed-sessions",
            &CatalogArgs::new().number("count", summary.failed_processes),
        ));
    }
    if summary.pending_approvals > 0 {
        fields.push(state.catalog.get_with_args(
            "status-bar-pending-approvals",
            &CatalogArgs::new().number("count", summary.pending_approvals),
        ));
    }
    // mimlys's own requests, in a field of their own and never added into the one above: those
    // are Tekstide's proposals, these are mimlys's. `None` when `[mimlys]` is not set.
    if let Some(waiting) = summary.mimlys_waiting
        && waiting > 0
    {
        fields.push(state.catalog.get_with_args(
            "status-bar-mimlys-waiting",
            &CatalogArgs::new().number("count", waiting),
        ));
    }
    fields
}

/// RFC-030 PR-030-B, REQ-GIT-002: turns one project's `ProjectGitSummary`
/// into the status bar's Git field(s). `Known` is the only branch that can
/// produce more than one field, matching the running/failed/pending
/// labels' own "one fact, one field, absent when it has nothing to add"
/// shape above -- `changed_file_count`/`ahead_count`/`behind_count` are
/// each `None` for a gate outcome that only vouched for the branch
/// (`AcceptedBranchOnly`), so they are simply not pushed, the same as a
/// zero session count is not pushed. `Unavailable`/`NotImplemented`/
/// `Unknown` render identically -- an implementation detail of *why*
/// nothing is known yet, never surfaced as three different user-facing
/// claims.
fn git_state_fields(
    catalog: &Catalog,
    summary: &tekstide_core::project::ProjectGitSummary,
) -> Vec<String> {
    let tekstide_core::project::ProjectGitDisplayStatus::Known {
        branch_name,
        changed_file_count,
        ahead_count,
        behind_count,
    } = summary.display_status()
    else {
        return vec![catalog.get("status-bar-git-not-available")];
    };

    let mut fields = vec![match branch_name {
        Some(name) => catalog.get_with_args(
            "status-bar-git-branch",
            &CatalogArgs::new().untrusted(
                "branch",
                &tekstide_core::text_safety::quote_untrusted(&name),
            ),
        ),
        None => catalog.get("status-bar-git-detached"),
    }];
    if let Some(count) = changed_file_count
        && count > 0
    {
        fields.push(catalog.get_with_args(
            "status-bar-git-changed-files",
            &CatalogArgs::new().number("count", count),
        ));
    }
    if let Some(count) = ahead_count
        && count > 0
    {
        fields.push(catalog.get_with_args(
            "status-bar-git-ahead",
            &CatalogArgs::new().number("count", count),
        ));
    }
    if let Some(count) = behind_count
        && count > 0
    {
        fields.push(catalog.get_with_args(
            "status-bar-git-behind",
            &CatalogArgs::new().number("count", count),
        ));
    }
    fields
}

/// The symbolic literal-variant name `status-bar-trust-state` selects on --
/// the same "compile-time symbol, not runtime-derived text" shape
/// [`route_symbol`] and `attention_symbol` (`surface/board.rs`) already use,
/// rather than `WorkspaceTrust::label()`'s raw English (`project_board.rs`'s
/// own `trust_label` field), which bypasses the catalog entirely.
fn trust_symbol(trust: tekstide_core::project::WorkspaceTrust) -> &'static str {
    match trust {
        tekstide_core::project::WorkspaceTrust::Unknown => "unknown",
        tekstide_core::project::WorkspaceTrust::Restricted => "restricted",
        tekstide_core::project::WorkspaceTrust::Trusted => "trusted",
        tekstide_core::project::WorkspaceTrust::Revoked => "revoked",
    }
}

/// The summary, the active project's own fields, and the keyboard hint,
/// on one `row!` -- RFC-025 PR-025-B's fields are pushed onto the same
/// row, not a new one. **The bar may wrap** (at 520px it takes three
/// lines) and that is allowed: RFC-053 D3 chose measuring over eliding,
/// because `REQ-NOTIFY-002` names five fields and dropping one to protect
/// a constant is how a surface starts lying. This comment used to say a
/// second line "would silently shrink every PTY" because a formula
/// subtracted this bar's height as a constant; nothing subtracts it now.
/// [`assemble_window_layout`] gives the bar the height it needs and
/// [`terminal_workspace_content_size`] reads the size the layout engine
/// then left the panes -- the invariant is a property of the layout, not a
/// sentence about it.
/// RFC-028 D9, corrected review 650: names the real accelerator for this host -- both
/// modifiers, not only the primary one. Factored out of [`status_bar`], the same reason
/// [`status_bar_summary`] already is: a real macOS capture caught this string still
/// printing the hybrid `"⌘+Alt+P"` (one modifier respelled, one not), the exact defect
/// `Chord::display_spelling` exists to prevent everywhere else -- this call site never
/// went through it, having been built from `$primary` alone before
/// `alt_modifier_label`/`shift_modifier_label` existed, and a hardcoded literal inside
/// the Fluent message itself (`locales/en.ftl`) is exactly the kind of thing no Rust-side
/// test can see without rendering the real catalog lookup, directly testable here.
pub(crate) fn status_bar_key_hint(state: &State) -> String {
    state.catalog.get_with_args(
        "status-bar-key-hint",
        &CatalogArgs::new()
            .trusted_symbol(
                "primary",
                tekstide_core::navigation::Chord::primary_modifier_label(),
            )
            .trusted_symbol(
                "alt",
                tekstide_core::navigation::Chord::alt_modifier_label(),
            ),
    )
}

fn status_bar(state: &State) -> Element<'_, Message> {
    let mut items =
        row![text(status_bar_summary(state)).size(state.theme.font_size_status())].spacing(16);
    if let Some(field) = containment_notice_status_field(state) {
        items = items.push(text(field).size(state.theme.font_size_status()));
    }
    for field in active_project_status_fields(state) {
        items = items.push(text(field).size(state.theme.font_size_status()));
    }
    items = items.push(text(status_bar_key_hint(state)).size(state.theme.font_size_status()));

    // RFC-053 D3: a field that does not fit moves to the next line **whole**
    // (`Row::wrap`), never squeezed until a word is cut. Measured at 520px:
    // a plain `row!` left "Ctrl+Alt+P" with its `P` past the edge.
    let items = items.wrap().vertical_spacing(2);

    container(items)
        .width(Length::Fill)
        .padding(6)
        .style(chrome_style(
            state.theme.surface_elevated(),
            state.theme.foreground(),
            state.theme.border_default(),
        ))
        .into()
}

/// The containment watch's product decision (`release-checklist.md`,
/// 2026-11-18): [`State::containment_notice`]'s own rendering, placed
/// in [`status_bar`] rather than among [`active_project_status_fields`]
/// or the migrated board notifications
/// (`project_board_notifications`) -- both of those are project-scoped
/// (absent with no active project, or shown only on the Project Board
/// route), and by the time this notice is known the project tab that
/// raised it is already gone, with a still-open *other* project
/// possibly being what the view routes to next. `status_bar` renders
/// on every frame regardless of route, which is what a notice this
/// decision requires the user to actually see needs.
fn containment_notice_status_field(state: &State) -> Option<String> {
    state
        .containment_notice
        .map(|_notice| state.catalog.get("status-bar-containment-not-confirmed"))
}

// --- RFC-025: one model for every board notification -----------------------
//
// Four RFCs (047, 045, 050/051, 049) each added their own notice to the
// project board, concatenated at one call site in a fixed order, each
// deciding locally how long its notice lives. This slice gives them one type.

/// RFC-025 D1, §3: the closed set of two lifetimes a notification may carry,
/// and no third. `until acknowledged` is deliberately absent (D1, acceptance):
/// nothing in this slice produces it, and a lifetime with no producer is the
/// dormant-capability shape RFC-036 closed. It returns with the first notice
/// that needs it, together with the acknowledging action.
///
/// **Not a label chosen after the fact — a property of how the notice is
/// computed.** A `WhileConditionHolds` notice is read fresh from live,
/// continuously-updated state at every render, so it disappears the instant
/// its condition is no longer true. A `ForTheStartItHappened` notice is
/// computed once, at the moment it names, and held fixed on `State`
/// regardless of what live state does afterward. Migrating a notice under the
/// wrong lifetime means implementing it with the wrong one of those two
/// patterns, and for the one notice here where the patterns produce different
/// answers, an existing test already catches it:
/// `the_reset_notice_keeps_the_boot_figure_after_the_live_one_changes`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum NotificationLifetime {
    WhileConditionHolds,
    ForTheStartItHappened,
}

/// RFC-025 D7: the four kinds this slice migrates, **ranked by declaration
/// order** — `derive(Ord)` on a fieldless enum orders variants by the order
/// they are written below, which is deliberately the same fixed order the
/// four producers already concatenated in at their one call site. A notice's
/// position on the board is therefore a property of its kind, not of which
/// producer's condition happened to be true first this render — proven by
/// `notifications_render_in_kind_order_regardless_of_insertion_order`, which
/// builds a `Vec<Notification>` in a scrambled order and checks the sort
/// recovers this one.
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub(crate) enum NotificationKind {
    AuditHealth,
    Configuration,
    RecentProjectListRepair,
    TranscriptRetention,
    /// RFC-056 D7: a run's record was set aside.
    RunRecordSetAside,
    /// RFC-076 D1, review 659's own required item: `interface-scale.json`
    /// failed to write. Last in declaration order -- the lowest render
    /// priority of the six -- because losing this preference costs one
    /// keypress to restore, never unsaved work or a security-relevant
    /// fact, so it must never visually compete with a notice that does.
    InterfaceScalePersistenceFailed,
}

/// RFC-025 D1: one model for every board notification — scope, kind, the text
/// it renders, and a lifetime from [`NotificationLifetime`]'s closed set of
/// two. The type makes a third lifetime, and a kind out of its declared
/// order, both impossible to construct.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Notification {
    /// D1: the project this notice is about, or `None` for a global one.
    /// Every notice this slice migrates is global; REQ-PROJ-006's per-project
    /// notice is a later producer's to add, the same "returns when something
    /// needs it" discipline D1 already applies to the third lifetime.
    scope: Option<tekstide_core::project::ProjectId>,
    kind: NotificationKind,
    text: String,
    lifetime: NotificationLifetime,
}

/// RFC-025 D7: notifications render in **kind order**, never insertion order.
/// A stable sort, so within one kind (today, at most one notification per
/// kind reaches this point) nothing about call order matters; the property
/// this exists for is *between* kinds, so a notice cannot move under the
/// reader between frames just because a different combination of conditions
/// happened to be true.
fn ordered_by_kind(mut notifications: Vec<Notification>) -> Vec<Notification> {
    notifications.sort_by_key(|notification| notification.kind);
    notifications
}

/// RFC-025 D2/D7: **the one place notifications reach the board.** Collects
/// all six producers (RFC-076 D1 adds the sixth,
/// `project_board_interface_scale_notifications`), in whatever order their
/// own conditions happened to resolve, and hands back the deterministic,
/// kind-ordered result. This is what `content_area`'s `ProjectBoard` arm
/// renders; it never calls a `*_lines` function directly (grepped — the only
/// remaining callers of those are the tests each notice's own RFC already
/// wrote, which this migration's whole acceptance is that it does not have
/// to touch).
fn project_board_notifications(state: &State) -> Vec<Notification> {
    let mut notifications = project_board_audit_notifications(state);
    notifications.extend(project_board_configuration_notifications(state));
    notifications.extend(project_board_recent_projects_reset_notifications(state));
    notifications.extend(project_board_transcript_cleanup_notifications(state));
    notifications.extend(project_board_run_record_notifications(state));
    notifications.extend(project_board_interface_scale_notifications(state));
    ordered_by_kind(notifications)
}

/// RFC-047 PR-047-B, D3: the project board's own extra line(s), on top
/// of the per-project runtime summary `surface::board::row_lines`
/// already renders -- kept out of that function deliberately (its own
/// module doc: it renders only what `ProjectBoardViewModel` hands it,
/// a `tekstide-core` type change away from carrying a session-wide
/// concept like audit health at all) and composed here instead, the
/// same "shell.rs supplies data, the surface renders" split this crate
/// already uses for `terminal_launch_notice` and its own text helpers.
///
/// **Empty when healthy and nothing has ever been recovered this
/// session** -- §2 of the risk document's own rule, checked by
/// `project_board_audit_lines_is_empty_when_healthy_and_never_recovered`
/// with its own ablation, not merely intended.
///
/// RFC-025 PR-025-A: **the real producer**, read fresh from `state.audit_health`
/// every call — nothing here is ever snapshotted, which is what makes
/// `NotificationLifetime::WhileConditionHolds` the honest tag for all three
/// lines it can emit. `project_board_audit_lines` below is a thin projection
/// kept only so this notice's own existing tests keep calling it, unmodified,
/// exactly as §1 requires.
fn project_board_audit_notifications(state: &State) -> Vec<Notification> {
    let mut notifications = Vec::new();
    let degraded = state.audit_health.status() == tekstide_core::audit::AuditHealthStatus::Degraded;
    let recovered_this_session = state.audit_health.last_recovery().is_some();
    let notify = |text: String| Notification {
        scope: None,
        kind: NotificationKind::AuditHealth,
        text,
        lifetime: NotificationLifetime::WhileConditionHolds,
    };

    // RFC-047 PR-047-B response 358 R1, §3.1: "not recording" is false
    // whenever a recovery already returned a working store -- what
    // failed there is recording the recovery *itself*, not the store's
    // own ability to record from here on. Degraded and disclosed are
    // independent facts, but the *wording* still has to pick the
    // accurate line for whichever combination is true, not concatenate
    // both and let the reader reconcile "not recording" against a
    // "recovered" line sitting right next to it.
    if degraded {
        if recovered_this_session {
            notifications.push(notify(
                state
                    .catalog
                    .get("project-board-audit-recovery-not-confirmed"),
            ));
        } else {
            notifications.push(notify(state.catalog.get("project-board-audit-degraded")));
        }
    }
    match state.audit_health.last_recovery() {
        Some(tekstide_core::audit::AuditRecoveryDisclosure::Resumed) => {
            notifications.push(notify(
                state.catalog.get("project-board-audit-recovered-resumed"),
            ));
        }
        Some(tekstide_core::audit::AuditRecoveryDisclosure::Recovered { quarantine_dir }) => {
            let path =
                tekstide_core::text_safety::quote_untrusted(&quarantine_dir.display().to_string());
            notifications.push(notify(state.catalog.get_with_args(
                "project-board-audit-recovered-quarantined",
                &CatalogArgs::new().untrusted("path", &path),
            )));
        }
        None => {}
    }

    // RFC-047 PR-047-D, §3.2 rule 3: independent of the present-tense
    // line above -- shown whenever a failure happened this session,
    // even after `status()` has returned to `Healthy`. Rule 3 is what
    // makes rule 1 (status clears on the success that cures it) safe:
    // without this line, clearing `status` would hide the very fact
    // this RFC exists to surface.
    //
    // Response 365 required R1, §4.1: `failure_count` counts *record
    // write attempts* (each `record_open_failure`/`record_write_failure`
    // call), not user actions -- a single action that makes several
    // best-effort writes (closing a project with several terminals, for
    // one) can increment this several times for itself alone. The
    // catalog string says "records", matching what this variable
    // actually counts, not "actions".
    let failure_count = state.audit_health.failure_count();
    if failure_count > 0 {
        notifications.push(notify(state.catalog.get_with_args(
            "project-board-audit-history",
            &CatalogArgs::new().number("count", failure_count),
        )));
    }

    notifications
}

#[cfg(test)]
fn project_board_audit_lines(state: &State) -> Vec<String> {
    project_board_audit_notifications(state)
        .into_iter()
        .map(|notification| notification.text)
        .collect()
}

/// RFC-045 PR-045-B, D1 and §6 of the risk document: **which of three
/// things is true of the user's configuration file**, on the project
/// board, absent when nothing is wrong.
///
/// §6 names three states and they are genuinely different, so this
/// renders one line per state rather than one line that tries to cover
/// them: **ignored** (a diagnostic — the file exists and was not used,
/// compiled defaults are in force), and **loaded with warnings** (the
/// file was used, and some of what it says does nothing). The third,
/// *loaded with changes pending confirmation*, arrives with PR-045-C's
/// reload; there is no way to reach it in this slice, so nothing here
/// pretends to render it.
///
/// **The warnings line names a key, and that is a requirement rather
/// than a courtesy** (response 376). Since PR-045-A the parser refuses
/// keys it cannot deliver and *warns* only about keys it has never
/// heard of — so a typo (`defualt_profile = "x"`) loads fine, does
/// nothing, and this line is the only thing that will ever tell the
/// user. A count would say "something you wrote was ignored" without
/// saying what, which is §1's failure shape wearing a number.
///
/// Absent when clean, per RFC-047 §2 and D3's own precedent: a
/// permanent "configuration: fine" line is how a surface stops being
/// read.
/// RFC-051 D5: what happened to the recent-project list on **this start**, when
/// something did. Two outcomes, and a user must not have to infer which:
/// **recovered** from the last saved copy, or **reset** with nothing to recover.
///
/// Absent on a normal start, per RFC-047 D3's rule that a surface shows only
/// when degraded.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct RecentProjectListRepair {
    kind: RecentProjectListRepairKind,
    moved_to: Option<std::path::PathBuf>,
    /// Bytes under `transcripts/` **as they were at boot** (response 394, F1).
    /// The notice stays on the board all session, and the live figure refreshes
    /// after every load and purge, so rendering the live one would let
    /// "transcripts from before this start" count transcripts this session
    /// wrote. Snapshotted once, in `State::with_recent_project_list_repair`.
    transcript_bytes_at_boot: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RecentProjectListRepairKind {
    /// The list came back from `recent-projects.json.bak`, **with its ids** — so
    /// trust can still be re-verified and transcripts still belong to their
    /// projects. Nothing was lost, and the user is told anyway: their state file
    /// was damaged, which can recur.
    Recovered,
    /// There was nothing to recover from. This is RFC-050 PR-050-C's case, and
    /// keeps its sentence about earlier transcripts remaining on disk.
    Reset,
}

/// RFC-051 D6′: the shell **renders** the store's outcome and sequences nothing.
/// `Loaded` — which covers a first start with no file at all — says nothing.
pub(crate) fn recent_project_list_repair_from(
    outcome: &tekstide_core::project::recent::RecentProjectLoadOutcome,
) -> Option<RecentProjectListRepair> {
    use tekstide_core::project::recent::RecentProjectLoadOutcome;
    let (kind, moved_to) = match outcome {
        RecentProjectLoadOutcome::Loaded => return None,
        RecentProjectLoadOutcome::Recovered { moved_to, .. } => {
            (RecentProjectListRepairKind::Recovered, moved_to.clone())
        }
        RecentProjectLoadOutcome::Reset { moved_to, .. } => {
            (RecentProjectListRepairKind::Reset, moved_to.clone())
        }
    };
    Some(RecentProjectListRepair {
        kind,
        moved_to,
        transcript_bytes_at_boot: 0,
    })
}

/// The owner's rule (2026-09-13): whenever transcripts stop belonging to any
/// project, say what happened and where the files are, at the next moment the
/// user can see it. Absent on every other start.
///
/// RFC-025 PR-025-A: the real producer. `state.recent_project_list_repair` is
/// computed **exactly once**, at boot (`State::with_recent_project_list_repair`),
/// and never recomputed during the session — the one notice among the four
/// where `NotificationLifetime::ForTheStartItHappened` names a real,
/// observable difference from the other three's `WhileConditionHolds`. Reading
/// this from anything live instead (the disk figure, in particular) is exactly
/// the ablation `the_reset_notice_keeps_the_boot_figure_after_the_live_one_changes`
/// exists to catch. `project_board_recent_projects_reset_lines` below is a
/// thin projection, kept only so this notice's own existing tests keep calling
/// it, unmodified.
fn project_board_recent_projects_reset_notifications(state: &State) -> Vec<Notification> {
    let Some(reset) = &state.recent_project_list_repair else {
        return Vec::new();
    };
    let transcripts = resolve_agent_run_state_dir()
        .map(|state_root| state_root.join("transcripts").display().to_string())
        .unwrap_or_default();
    let transcripts = tekstide_core::text_safety::quote_untrusted(&transcripts);
    let notify = |text: String| Notification {
        scope: None,
        kind: NotificationKind::RecentProjectListRepair,
        text,
        lifetime: NotificationLifetime::ForTheStartItHappened,
    };
    // RFC-051 D5/§5: **recovered** and **reset with nothing to recover** are
    // different sentences, and this line is where a user learns which happened.
    // The recovered form replaces the reset one rather than joining it.
    if reset.kind == RecentProjectListRepairKind::Recovered {
        let mut notifications = vec![notify(
            state.catalog.get("project-board-recent-projects-recovered"),
        )];
        if let Some(moved_to) = &reset.moved_to {
            let moved_to =
                tekstide_core::text_safety::quote_untrusted(&moved_to.display().to_string());
            notifications.push(notify(state.catalog.get_with_args(
                "project-board-recent-projects-reset-moved",
                &CatalogArgs::new().untrusted("path", &moved_to),
            )));
        }
        return notifications;
    }
    let mut notifications = vec![notify(
        state.catalog.get("project-board-recent-projects-reset"),
    )];
    // Response 394 (F1): the boot snapshot, not the live figure -- and no
    // sentence about transcripts at all when there were none, rather than a
    // "0 bytes in ..." line that gives the user a path to nothing.
    if reset.transcript_bytes_at_boot > 0 {
        notifications.push(notify(
            state.catalog.get_with_args(
                "project-board-recent-projects-reset-transcripts",
                &CatalogArgs::new()
                    .number("bytes", reset.transcript_bytes_at_boot)
                    .untrusted("path", &transcripts),
            ),
        ));
    }
    if let Some(moved_to) = &reset.moved_to {
        let moved_to = tekstide_core::text_safety::quote_untrusted(&moved_to.display().to_string());
        notifications.push(notify(state.catalog.get_with_args(
            "project-board-recent-projects-reset-moved",
            &CatalogArgs::new().untrusted("path", &moved_to),
        )));
    }
    notifications
}

#[cfg(test)]
fn project_board_recent_projects_reset_lines(state: &State) -> Vec<String> {
    project_board_recent_projects_reset_notifications(state)
        .into_iter()
        .map(|notification| notification.text)
        .collect()
}

/// RFC-049, response 385: **policy removals are told to the user**, on the
/// board they read at every project open — not left to the audit store, which
/// nobody reads, and not to a visible `Expired` state, which the cleanup's
/// mark-and-purge-in-one-pass means nobody ever sees.
///
/// Two separate lines, because they have different remedies: what was removed,
/// and — distinctly — that a deletion **failed**. A file that cannot be deleted
/// goes on stopping the budget pass at every trigger until someone looks at it,
/// which is nothing like a budget relieved exactly as intended.
///
/// Empty when the last cleanup removed nothing and failed at nothing.
///
/// RFC-025 PR-025-A: the real producer. `state.transcript_cleanup_notice` is
/// overwritten at **every** cleanup trigger (`run_transcript_retention_cleanup`,
/// called at project open and at launch preflight) — read fresh here, never
/// snapshotted once, which is what makes `WhileConditionHolds` the honest tag:
/// the board reflects the most recent cleanup, not the first one this session,
/// proven by `the_retention_notice_reflects_the_most_recent_cleanup_not_the_first`.
/// `project_board_transcript_cleanup_lines` below is a thin projection, kept
/// only so this notice's own existing tests keep calling it, unmodified.
fn project_board_transcript_cleanup_notifications(state: &State) -> Vec<Notification> {
    let Some(notice) = &state.transcript_cleanup_notice else {
        return Vec::new();
    };
    let notify = |text: String| Notification {
        scope: None,
        kind: NotificationKind::TranscriptRetention,
        text,
        lifetime: NotificationLifetime::WhileConditionHolds,
    };
    let mut notifications = Vec::new();
    if notice.removed_transcripts > 0 {
        notifications.push(notify(
            state.catalog.get_with_args(
                "project-board-transcript-policy-removal",
                &CatalogArgs::new()
                    .number("count", notice.removed_transcripts)
                    .number("bytes", notice.removed_bytes),
            ),
        ));
    }
    if notice.a_deletion_failed {
        notifications.push(notify(
            state
                .catalog
                .get("project-board-transcript-policy-deletion-failed"),
        ));
    }
    notifications
}

/// RFC-056 D7: a run record that could not be read is moved aside and **the
/// board says one was**, so a run that appears as a transcript with no run is
/// not left unexplained. Read fresh from the open projects every call: the
/// counts are this session's own and never reset, which is what makes
/// `WhileConditionHolds` the honest tag.
fn project_board_run_record_notifications(state: &State) -> Vec<Notification> {
    let mut total = tekstide_core::project::RunRecordsSetAside::default();
    for project in state.app_shell.state().projects() {
        let counts = project.run_records_set_aside();
        total.unreadable += counts.unreadable;
        total.unknown_version += counts.unknown_version;
        total.left_in_place += counts.left_in_place;
    }
    let notify = |key: &str, count: u64| Notification {
        scope: None,
        kind: NotificationKind::RunRecordSetAside,
        text: state
            .catalog
            .get_with_args(key, &CatalogArgs::new().number("count", count)),
        lifetime: NotificationLifetime::WhileConditionHolds,
    };
    let mut notifications = Vec::new();
    if total.unreadable > 0 {
        notifications.push(notify(
            "project-board-run-record-set-aside",
            total.unreadable,
        ));
    }
    if total.unknown_version > 0 {
        notifications.push(notify(
            "project-board-run-record-set-aside-newer",
            total.unknown_version,
        ));
    }
    if total.left_in_place > 0 {
        notifications.push(notify(
            "project-board-run-record-left-in-place",
            total.left_in_place,
        ));
    }
    notifications
}

/// RFC-076 D1, review 659's own required item: the one visible trace of a
/// failed `interface-scale.json` write. Read fresh from
/// `state.interface_scale_save_failed` every call -- the next successful
/// save clears the flag, so this disappears the moment the problem does,
/// never held past the condition it names. `WhileConditionHolds` is the
/// honest tag for exactly that reason.
fn project_board_interface_scale_notifications(state: &State) -> Vec<Notification> {
    if !state.interface_scale_save_failed {
        return Vec::new();
    }
    vec![Notification {
        scope: None,
        kind: NotificationKind::InterfaceScalePersistenceFailed,
        text: state
            .catalog
            .get("project-board-interface-scale-save-failed"),
        lifetime: NotificationLifetime::WhileConditionHolds,
    }]
}

#[cfg(test)]
fn project_board_transcript_cleanup_lines(state: &State) -> Vec<String> {
    project_board_transcript_cleanup_notifications(state)
        .into_iter()
        .map(|notification| notification.text)
        .collect()
}

/// RFC-050 PR-050-C (D6′): bytes of transcripts no open or recent project
/// claims, and where they are. After a reset this is every transcript the user
/// has, so it states the fact without implying the user did something or that
/// anything is dangerous. `None` when there are none.
fn trust_settings_unclaimed_transcripts_line(state: &State) -> Option<String> {
    let bytes = state.transcript_disk_usage.unclaimed_bytes;
    if bytes == 0 {
        return None;
    }
    let transcripts = resolve_agent_run_state_dir()?.join("transcripts");
    let transcripts =
        tekstide_core::text_safety::quote_untrusted(&transcripts.display().to_string());
    Some(
        state.catalog.get_with_args(
            "trust-settings-unclaimed-transcripts",
            &CatalogArgs::new()
                .number("bytes", bytes)
                .untrusted("path", &transcripts),
        ),
    )
}

/// RFC-025 PR-025-A: the real producer, read fresh from `state.configuration`
/// every call — which a `Ctrl+Alt+C` reload can replace mid-session, so
/// `WhileConditionHolds` is the honest tag. `project_board_configuration_lines`
/// below is a thin projection, kept only so this notice's own existing tests
/// keep calling it, unmodified.
fn project_board_configuration_notifications(state: &State) -> Vec<Notification> {
    let mut notifications = Vec::new();
    let notify = |text: String| Notification {
        scope: None,
        kind: NotificationKind::Configuration,
        text,
        lifetime: NotificationLifetime::WhileConditionHolds,
    };

    if let Some(problem) = &state.configuration.diagnostic {
        let key = tekstide_core::text_safety::quote_untrusted(&problem.diagnostic.key);
        let line = match problem.when {
            ConfigurationProblemWhen::AtStartup => "project-board-configuration-ignored",
            ConfigurationProblemWhen::AtReload => "project-board-configuration-reload-ignored",
        };
        notifications.push(notify(
            state
                .catalog
                .get_with_args(line, &CatalogArgs::new().untrusted("key", &key)),
        ));
    }

    // Each warned key gets its own line. A file with several unknown
    // keys is a file whose author mistyped several things, and naming
    // one while silently dropping the rest would be the same defect one
    // layer down. Bounded already: `ConfigWarning::key` is escaped and
    // length-capped by the parser (`bound_key_segment`), which is why
    // this can render file-derived text at all.
    for warning in &state.configuration.warnings {
        let key = tekstide_core::text_safety::quote_untrusted(&warning.key);
        notifications.push(notify(state.catalog.get_with_args(
            "project-board-configuration-unknown-key",
            &CatalogArgs::new().untrusted("key", &key),
        )));
    }

    // RFC-083 T4: `"system"` in force without the system having given the theme: a status, not a
    // refused setting, so it is not a fallback and has no reason.
    if let Some(text) = system_theme::board_line(state) {
        notifications.push(notify(text));
    }

    // RFC-054 D4: each setting that fell back, by name, with the reason. The
    // setting name is built from names this crate defines, and is escaped
    // anyway (§6); the reason is a closed set rendered from the catalog, so a
    // configured value is never echoed.
    for fallback in &state.configuration.fallbacks {
        notifications.push(notify(configuration_fallback_text(
            &state.catalog,
            fallback,
        )));
    }

    notifications
}

/// One line of the board's account of a setting that fell back.
pub(crate) fn configuration_fallback_text(
    catalog: &Catalog,
    fallback: &tekstide_core::config::SettingFallback,
) -> String {
    use tekstide_core::config::{
        BuiltInTheme, ColourError, ContrastFor, FallbackReason, FamilyError, ThemeRole,
    };
    use tekstide_core::navigation::{ChordError, KeybindingStatus};

    // What kind of value the setting takes decides which sentence a
    // `NotAString` gets: a chord, a colour and a family are written differently.
    let not_a_string = if fallback.setting.starts_with("theme.") {
        "not-a-string-colour"
    } else if fallback.setting.starts_with("font.") {
        "not-a-string-family"
    } else {
        "not-a-string"
    };
    let (reason, other): (&'static str, Option<&'static str>) = match fallback.reason {
        FallbackReason::NotAString => (not_a_string, None),
        FallbackReason::BadChord(error) => (
            match error {
                ChordError::Empty => "chord-empty",
                ChordError::UnknownPart => "chord-unknown-part",
                ChordError::RepeatedModifier => "chord-repeated-modifier",
                ChordError::NoSingleKey => "chord-no-single-key",
                ChordError::KeyNotRebindable => "chord-key-not-rebindable",
                ChordError::NoCtrlOrAlt => "chord-no-ctrl-or-alt",
                ChordError::ShiftWithDigit => "chord-shift-digit",
            },
            None,
        ),
        FallbackReason::NotRebindable(KeybindingStatus::Reserved) => {
            ("not-rebindable-reserved", None)
        }
        FallbackReason::NotRebindable(_) => ("not-rebindable-dead", None),
        FallbackReason::ReservedChord { held_by } => {
            ("reserved-chord", Some(held_by.config_name()))
        }
        FallbackReason::Collision { with } => ("collision", Some(with.config_name())),
        FallbackReason::BadColour(ColourError::Malformed) => ("colour-malformed", None),
        FallbackReason::BadColour(ColourError::AlphaNotAllowed) => {
            ("colour-alpha-not-allowed", None)
        }
        FallbackReason::LowContrast {
            against, purpose, ..
        } => (
            // **RFC-083 T2.** Under high contrast the four rules hold 7:1 and 4.5:1, and the sentence
            // says so (the number it quotes is the theme's, not dark's). Dark and light keep today's four.
            match (fallback.theme == Some(BuiltInTheme::HighContrast), purpose) {
                (false, ContrastFor::Text) => "low-contrast",
                (false, ContrastFor::FocusIndicator) => "low-contrast-focus",
                (false, ContrastFor::ScrollbarHandle) => "low-contrast-scrollbar",
                (false, ContrastFor::DialogBorder) => "low-contrast-dialog-border",
                (true, ContrastFor::Text) => "low-contrast-high-contrast",
                (true, ContrastFor::FocusIndicator) => "low-contrast-focus-high-contrast",
                (true, ContrastFor::ScrollbarHandle) => "low-contrast-scrollbar-high-contrast",
                (true, ContrastFor::DialogBorder) => "low-contrast-dialog-border-high-contrast",
            },
            Some(match against {
                ThemeRole::Background => "theme.background",
                ThemeRole::Foreground => "theme.foreground",
                ThemeRole::Accent => "theme.accent",
                ThemeRole::BorderDefault => "theme.border_default",
                ThemeRole::BorderFocused => "theme.border_focused",
                ThemeRole::SurfaceElevated => "theme.surface_elevated",
                ThemeRole::Scrim => "theme.scrim",
                ThemeRole::ScrollbarHandle => "theme.scrollbar_handle",
            }),
        ),
        FallbackReason::NotANumber => ("not-a-number", None),
        FallbackReason::NotAWholeNumber => ("not-a-whole-number", None),
        FallbackReason::NotABoolean => ("not-a-boolean", None),
        // Reduced, not refused: these two are told with their own sentence.
        FallbackReason::ScrimTooOpaque => ("scrim-too-opaque", None),
        FallbackReason::ScrollbackAboveCap => ("scrollback-above-cap", None),
        FallbackReason::SizeOutOfRange => ("size-out-of-range", None),
        FallbackReason::BadFamily(FamilyError::Empty) => ("family-empty", None),
        FallbackReason::BadFamily(FamilyError::TooLong) => ("family-too-long", None),
        FallbackReason::BadFamily(FamilyError::ForbiddenCharacter) => {
            ("family-forbidden-character", None)
        }
        FallbackReason::FamilyUnavailable => ("family-unavailable", None),
        // The word that was written is not here to echo: the sentence names the three choices.
        FallbackReason::ThemeBaseUnknown => ("theme-base-unknown", None),
    };
    // The measured ratio, as three digits (`4.49`): a number the user can act
    // on, quoted by the catalog rather than localised by it.
    let (whole, tenths, hundredths) = match fallback.reason {
        FallbackReason::LowContrast { ratio, .. } => ratio.digits(),
        _ => (0, 0, 0),
    };
    let setting = tekstide_core::text_safety::quote_untrusted(&fallback.setting);
    // A value that was **reduced to its limit** is still in force, so it does not
    // say "its default stands"; it has its own message and its own limit.
    let (message, limit) = match fallback.reason {
        FallbackReason::ScrimTooOpaque => (
            "project-board-configuration-clamped",
            (tekstide_core::config::MAX_SCRIM_ALPHA * 100.0).round() as u32,
        ),
        FallbackReason::ScrollbackAboveCap => (
            "project-board-configuration-clamped",
            tekstide_core::config::MAX_SCROLLBACK_LINES as u32,
        ),
        _ => ("project-board-configuration-fallback", 0),
    };
    catalog.get_with_args(
        message,
        &CatalogArgs::new()
            .untrusted("setting", &setting)
            // **RFC-083 T2.** The head of the eight color keys names the theme whose color stands
            // ("the light theme's color stands"); every other setting keeps "its default stands".
            .trusted_symbol(
                "theme",
                fallback.theme.map_or("none", BuiltInTheme::config_name),
            )
            .trusted_symbol("reason", reason)
            .trusted_symbol("other", other.unwrap_or(""))
            .number("ratio_whole", whole)
            .number("ratio_tenths", tenths)
            .number("ratio_hundredths", hundredths)
            .number("limit", limit)
            .number("min", tekstide_core::config::MIN_FONT_SIZE_PX as u32)
            .number("max", tekstide_core::config::MAX_FONT_SIZE_PX as u32)
            .number(
                "max_family_chars",
                tekstide_core::config::MAX_FONT_FAMILY_CHARS as u32,
            ),
    )
}

#[cfg(test)]
fn project_board_configuration_lines(state: &State) -> Vec<String> {
    project_board_configuration_notifications(state)
        .into_iter()
        .map(|notification| notification.text)
        .collect()
}

/// RFC-047 PR-047-C, D4: the agent-launch half of "say it before the
/// click" -- `trust_grant_dialog_body`'s `degraded` parameter is the
/// trust-grant half. Unlike D3's board line, this is scoped to one
/// specific action's own control rather than a session-wide summary,
/// so it lives next to [`trust_settings_view`]'s launch button, not on
/// the project board.
///
/// `None` whenever `AuditHealth::status()` is not `Degraded` -- §2/§5 of
/// the risk document: absent when healthy, and it must not appear to
/// warn about anything other than the one fact it states.
fn agent_run_launch_audit_notice(state: &State) -> Option<String> {
    (state.audit_health.status() == tekstide_core::audit::AuditHealthStatus::Degraded).then(|| {
        state
            .catalog
            .get("trust-settings-launch-agent-run-degraded-notice")
    })
}

/// RFC-049 D4′ (response 397): **the pre-click surface a launch actually has.**
///
/// D4′ said "the existing launch confirmation", but a `Ctrl+Alt+A` launch on the
/// compiled default profile opens no dialog at all. What every launch does have
/// is this: the Trust Settings launch button, where RFC-047 D4 already puts
/// *"This run will not be recorded…"*. The same surface, for the same reason.
///
/// **It states what is true now, not a promise about the click.** A launch runs
/// the cleanup first, so a budget over its limit here may be under it by the
/// time the run starts; the wording says so rather than claiming the run will
/// certainly go unrecorded. `None` when no budget is over its limit.
///
/// A launch from a keybinding elsewhere still has no pre-click notice — exactly
/// where RFC-047 leaves the audit one — and the run's own detail says why
/// afterwards.
fn agent_run_launch_transcript_budget_notice(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
) -> Option<String> {
    transcript_local_data_summary_for(state, project)
        .budget_pressure
        .map(|_| {
            state
                .catalog
                .get("trust-settings-launch-agent-run-transcript-budget-notice")
        })
}

/// The exact lines `content_area` renders above the board, in order --
/// factored out so review 517's own required fix holds: a test asserting
/// on this function's own return value is asserting on what the view
/// actually composes, not on a catalog string in isolation that a later
/// edit could leave behind while the rendered line changed around it.
///
/// RFC-025 D2/D7: `project_board_notifications` is the one place that
/// builds and orders the `Vec<Notification>`; this extracts the text.
/// RFC-058 D8/D9 adds the most recent blocked-open attempt, if any --
/// outside the `Notification` model (neither of its two lifetimes fit a
/// one-shot action outcome; see `State::project_open_blocked_notice`'s
/// own doc comment), so spliced in here rather than forced into a system
/// built for two different, specifically named shapes. Leads the list:
/// it is about the action the user on this screen just took.
fn project_board_lines(state: &State) -> Vec<String> {
    let mut lines: Vec<String> = project_board_notifications(state)
        .into_iter()
        .map(|notification| notification.text)
        .collect();
    if state.project_open_blocked_notice.is_some() {
        lines.insert(0, state.catalog.get("project-board-open-blocked"));
    }
    lines
}

fn content_area(state: &State) -> Element<'_, Message> {
    let content: Element<'_, Message> = if state.is_measuring_typing() {
        typing_measurement_view(state)
    } else {
        match state.app_shell.route() {
            AppRoute::ProjectBoard => {
                // Owned, not borrowed: this `String` is freshly computed
                // per render (the same "notice computed by `shell.rs`,
                // rendered by the surface" division
                // `terminal_launch_refusal_text` already uses), and
                // `board::view`'s returned `Element` must not outlive a
                // function-local borrow.
                let path_field_notice_text: Option<String> = state
                    .path_field_notice
                    .map(|error| path_field_error_text(&state.catalog, &state.path_field, error));
                let board = crate::surface::board::view(
                    &state.app_shell.project_board(),
                    &state.catalog,
                    &state.theme,
                    &state.path_field,
                    path_field_notice_text,
                    state.path_field_requested,
                    Message::OpenFolderBrowserButtonPressed,
                    state.project_board_row_highlight,
                    Message::ReopenRecentProjectRowPressed,
                );
                let board_lines = project_board_lines(state);
                if board_lines.is_empty() {
                    board
                } else {
                    let mut items = column![board].spacing(4);
                    for line in board_lines {
                        items = items.push(text(line).size(state.theme.font_size_status()));
                    }
                    items.into()
                }
            }
            AppRoute::ActiveProjectWorkspace => active_project_workspace_view(state),
            AppRoute::AuditView => audit_view::view(state),
        }
    };

    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(
            move |_base_theme: &crate::theme::AppTheme| container::Style {
                background: Some(Background::Color(state.theme.background())),
                text_color: Some(state.theme.foreground()),
                ..container::Style::default()
            },
        )
        .into()
}

/// RFC-015 PR-015-E: the sidebar/main-area scaffolding RFC-017 (terminal),
/// RFC-019 (editor/explorer), and RFC-020 (diff/review) plug real content
/// into. Both zones are catalog-driven placeholders today -- `surface.rs`'s
/// contract stays concrete methods, not a `trait Surface`, because a
/// second implementor still gives nothing to generalise from (unchanged
/// from PR-015-D's reasoning; this slice adds a second *zone*, not a
/// second surface implementation).
fn active_project_workspace_view(state: &State) -> Element<'_, Message> {
    let mode = state
        .app_shell
        .state()
        .active_project()
        .map(tekstide_core::project::ProjectSession::mode);

    row![sidebar_view(state), main_area_view(state, mode)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Style for a focusable content-area zone (sidebar, main area):
/// `NFR-UX-002` forbids a colour-only status, so `focused` changes two
/// channels at once -- border colour (`Theme::border_focused`) and
/// border width -- never colour alone. Callers additionally prefix their
/// own text with the same `"> "`/`"  "` marker `shell.rs`'s modal
/// buttons already use, a third, purely textual channel.
fn zone_style(theme: Theme, focused: bool) -> impl Fn(&crate::theme::AppTheme) -> container::Style {
    move |_base_theme: &crate::theme::AppTheme| container::Style {
        background: Some(Background::Color(theme.background())),
        text_color: Some(theme.foreground()),
        border: Border {
            color: if focused {
                theme.border_focused()
            } else {
                theme.border_default()
            },
            width: if focused { 2.0 } else { 1.0 },
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// Focus marker matching the modal's own convention
/// (`layer_composition_demo_modal`'s `button_line`) -- a textual channel
/// independent of colour or border width, so the indicator survives even
/// if a future theme makes the two border widths visually similar.
fn focus_marker(focused: bool) -> &'static str {
    if focused { "> " } else { "  " }
}

/// The catalog key [`main_area_label`]/[`main_area_view`] select on for a
/// given `mode` -- `None` (no active project) should not be reachable
/// while routed to `ActiveProjectWorkspace` (core guards every
/// transition into this route on an active project existing), but the
/// fallback is Content Mode's placeholder rather than a panic, matching
/// this crate's "fail visible" convention.
fn main_area_key(mode: Option<ProjectMode>) -> &'static str {
    match mode {
        None | Some(ProjectMode::Content) => "main-area-content-mode-placeholder",
        Some(ProjectMode::TerminalImmersion) => "main-area-terminal-mode-placeholder",
    }
}

/// Factored out from [`main_area_view`] for the same reason as
/// `sidebar_label` (no function of that name exists any more).
pub(crate) fn main_area_label(state: &State, mode: Option<ProjectMode>) -> String {
    let focused = state.focus == FocusZone::MainArea;
    format!(
        "{}{}",
        focus_marker(focused),
        state.catalog.get(main_area_key(mode))
    )
}

/// RFC-067 D1: the explorer renders whenever a project is active, in
/// either mode -- the sidebar is no longer a second thing the mode
/// toggle governs. The mode match this function used to open on is
/// gone; what is left to decide is only whether a project is active at
/// all, the same "nothing to show" case every other active-project
/// accessor in this crate already has (`active_project()` returning
/// `None` while routed to `ActiveProjectWorkspace` is not reachable in
/// practice -- the route itself guards it -- so the empty fallback below
/// exists for the type, not for a user ever to see it).
/// The sidebar's width. Was 220; the explorer is monospaced (PR-052-C), which
/// is wider per character, so it gets room for about thirty columns.
const SIDEBAR_WIDTH: f32 = 300.0;

fn sidebar_view(state: &State) -> Element<'_, Message> {
    let focused = state.focus == FocusZone::Sidebar;
    let content: Element<'_, Message> = match state.app_shell.state().active_project() {
        Some(project) => {
            // RFC-065 PR-065-B: every open document's own path, not just the
            // active one's -- see `RowContext::open_paths`'s own doc.
            let open_paths: Vec<std::path::PathBuf> = project
                .content_workspace()
                .open_documents()
                .map(|document| document.target().selected_relative_path.clone())
                .collect();
            crate::surface::explorer::view(
                project.content_workspace().explorer_tree(),
                project.content_workspace().explorer_status(),
                crate::surface::explorer::ExplorerCursor {
                    highlight: state.explorer_highlight,
                    top: state.explorer_top,
                    capacity: explorer_window_capacity(state),
                    watch_stopped: active_watch_stopped(state),
                },
                &state.catalog,
                &state.theme,
                crate::surface::explorer::RowContext {
                    git_summary: Some(project.git_summary()),
                    open_paths: &open_paths,
                },
            )
        }
        None => column![].into(),
    };
    // RFC-052 PR-052-B: the sidebar's own size is measured, not computed --
    // the window holds as many rows as the layout engine says fit.
    crate::surface::frame::MeasureSize::new(
        container(content)
            .width(Length::Fixed(SIDEBAR_WIDTH))
            .height(Length::Fill)
            .padding(16)
            .style(zone_style(state.theme, focused)),
        Message::ExplorerViewportMeasured,
    )
    .into()
}

fn main_area_view(state: &State, mode: Option<ProjectMode>) -> Element<'_, Message> {
    let focused = state.focus == FocusZone::MainArea;
    // RFC-017 PR-017-E: `launch_terminal_demo_panes` returns an empty
    // `Vec` for every normal run (`TEKSTIDE_TERMINAL_DEMO` unset), so
    // this substitutes nothing for the reviewed placeholder outside the
    // env-gated demo path -- the same shape `state.is_measuring_typing()`'s
    // substitution in `content_area` already uses. The pane renders the
    // emulator grid as data (RFC-016's exception); the session bar is
    // real chrome (RFC-016's boundary becomes live here for the first
    // time) and proves nothing about trusted-UI separation (RFC-018's
    // job).
    let content: Element<'_, Message> = match (mode, state.terminal_panes.is_empty()) {
        (Some(ProjectMode::TerminalImmersion), false) => terminal_workspace_view(state),
        // RFC-040 PR-040-C: `terminal_workspace_view` is never called
        // with zero panes (its own caller guard above already excludes
        // that case), so the very first terminal in a project needed
        // its own arm here -- otherwise the "+ New Terminal" button
        // this slice adds would only ever appear once a terminal already
        // exists, never for the launch that creates the first one.
        (Some(ProjectMode::TerminalImmersion), true) => empty_terminal_workspace_view(state),
        // RFC-019 PR-019-C: real content, the same shape the
        // `TerminalImmersion` arm above already established for its own
        // mode -- substitute the placeholder with a real surface rather
        // than adding a third rendering path.
        (Some(ProjectMode::Content), _) => content_mode_view(state),
        _ => column![text(main_area_label(state, mode)).size(state.theme.font_size_body())]
            .spacing(6)
            .into(),
    };
    // RFC-040 PR-040-C, D2: "mode switching... on the workspace" -- one
    // real, clickable control above whichever mode's own content is
    // showing, present in both (unlike `terminal_workspace_view`'s own
    // session bar or the editor's own "Save" button, which are each
    // specific to one mode). `None` (no active project) renders nothing
    // here -- there is no mode to switch with nothing open.
    let body: Element<'_, Message> = match mode {
        Some(current) => column![mode_toggle_row(state, current), content]
            .spacing(8)
            .height(Length::Fill)
            .into(),
        None => content,
    };
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(16)
        .style(zone_style(state.theme, focused))
        .into()
}

/// RFC-040 PR-040-C: `Ctrl+Alt+M`'s real, clickable equivalent -- both
/// converge on [`toggle_active_project_mode`]. The label names the
/// mode a click switches *to*, matching the trust-grant/purge dialogs'
/// own "the button says what happens, not what state you're in"
/// convention.
fn mode_toggle_row(state: &State, mode: ProjectMode) -> Element<'_, Message> {
    let label_key = match mode {
        ProjectMode::Content => "main-area-switch-to-terminal-button",
        ProjectMode::TerminalImmersion => "main-area-switch-to-content-button",
    };
    crate::theme::button(
        state.theme,
        text(state.catalog.get(label_key)).size(state.theme.font_size_body()),
    )
    .on_press(Message::ToggleProjectModeButtonPressed)
    .into()
}

/// Response 233: `ProjectMode::Content`'s dispatch on
/// `ProjectSession::open_surface()` -- the **first** `open_surface`-
/// conditional branch this crate has ever had. Every one of
/// `ProjectOpenSurface`'s seven other variants (including
/// `AgentRunDetail`, despite `OpenCurrentAgentRunDetail` having a real
/// `AppCommand` dispatch since PR-022-D) was, until this response, set
/// and never read anywhere in this crate outside tests -- `view()` only
/// ever branched on `ProjectMode`. Confirmed directly
/// (`grep -rn "open_surface()" crates/tekstide/src`, no non-test
/// matches) before writing this function, not assumed.
///
/// The six still-dormant variants all fall to today's behaviour (the
/// plain editor view, unconditional on `open_surface` exactly as it
/// always has been) -- building only `ApprovalHistory`'s real arm is
/// the intended scope of this response, not building six more surfaces
/// to prove the mechanism works for one.
///
/// **Response 235**: originally written as its own exhaustive match
/// naming all seven dormant variants individually, so a new variant
/// failed to compile here until someone decided what it renders. Moved
/// that exhaustiveness into one predicate instead (now
/// [`surface_draws_editor`], review 779), shared
/// with [`handle_editor_key`] -- the same review found that this
/// function's own exhaustive match had no mechanism keeping
/// `handle_editor_key`'s separate, hand-written exclusion in agreement
/// with it, and a fix that updated only one of the two (which is
/// exactly what happened earlier in that response) would have silently
/// reintroduced a hidden document absorbing keystrokes the next time a
/// dormant surface gets a real render arm. One exhaustive predicate,
/// not two lists that can drift apart.
fn content_mode_view(state: &State) -> Element<'_, Message> {
    let open_surface = state
        .app_shell
        .state()
        .active_project()
        .map(tekstide_core::project::ProjectSession::open_surface);
    match open_surface {
        // RFC-032: the second real `open_surface`-conditional arm, after
        // `ApprovalHistory` -- `surface_draws_editor` still decides
        // *whether* a surface is one of these (response 235's one
        // predicate, unchanged); this inner match decides *which* one.
        Some(ProjectOpenSurface::TrustSettings) => trust_settings_view(state),
        // PR-020-B report surface: its own explicit arm, the same shape
        // `TrustSettings` above already uses, rather than falling into
        // the generic `!surface_draws_editor` arm below -- that arm
        // is `approval_history_view`'s own, not a dispatch over which
        // non-editor surface applies, so a second surface joining that
        // classification would have silently rendered as the wrong one.
        Some(ProjectOpenSurface::AgentRunDetail) => agent_run_detail_view(state),
        // RFC-020, the change review surface: its own explicit arm, the
        // same reason `AgentRunDetail` above has one rather than falling
        // into the generic `!surface_draws_editor` arm below.
        Some(ProjectOpenSurface::DiffReview) => change_review_view(state),
        // RFC-082 slice A: the mimlys surface.
        Some(ProjectOpenSurface::Mimlys) => mimlys::view(state),
        Some(surface) if !surface_draws_editor(surface) => approval_history_view(state),
        Some(_) | None => content_mode_editor_view(state),
    }
}

/// Does this surface **draw the editor**, and with it the active document's text? **The one
/// predicate** for three questions: where the editor is drawn ([`content_mode_view`]'s last arms,
/// which draw the editor for exactly these, the other surfaces having an arm of their own above),
/// where undo and redo act ([`editor_is_shown`], review 778, F27), and where a typed key reaches a
/// document ([`handle_editor_key`], review 779, F30). Response 235 had a second predicate for the
/// third question that said `true` for `TrustSettings` (which draws Trust Settings, not the
/// document); it is gone. Exhaustive, so a new `ProjectOpenSurface` fails to compile here until
/// someone says what it draws.
fn surface_draws_editor(surface: ProjectOpenSurface) -> bool {
    match surface {
        ProjectOpenSurface::ProjectDashboard
        | ProjectOpenSurface::TextEditor
        | ProjectOpenSurface::GitStatus
        | ProjectOpenSurface::HandoffReport => true,
        ProjectOpenSurface::ApprovalHistory
        | ProjectOpenSurface::AgentRunDetail
        | ProjectOpenSurface::DiffReview
        | ProjectOpenSurface::TrustSettings
        | ProjectOpenSurface::Mimlys => false,
    }
}

/// Review 781 (F33): **the focus zones a route draws, decided once.** `ActiveProjectWorkspace` draws the
/// sidebar (`active_project_workspace_view`), the main area and the tab strip; the board and the audit
/// view draw the main area and the tab strip (`content_area`'s other arms, and `top_bar`'s
/// `project_tab_strip`, which is drawn on every route). Exhaustive on the route, no wildcard: a new route
/// fails to compile here until someone says which zones it draws. In the cycle's order (`FocusZone::next`).
fn drawn_focus_zones(route: AppRoute) -> &'static [FocusZone] {
    match route {
        AppRoute::ActiveProjectWorkspace => {
            &[FocusZone::MainArea, FocusZone::Sidebar, FocusZone::TabStrip]
        }
        AppRoute::ProjectBoard | AppRoute::AuditView => &[FocusZone::MainArea, FocusZone::TabStrip],
    }
}

fn focus_zone_is_drawn(route: AppRoute, zone: FocusZone) -> bool {
    drawn_focus_zones(route).contains(&zone)
}

/// Review 781 (F33): where `Tab` (`forward`) or `Shift+Tab` goes from `from`: the next zone in
/// `FocusZone`'s order that the route draws. The main area is drawn on every route, so the search ends.
fn next_drawn_focus_zone(route: AppRoute, from: FocusZone, forward: bool) -> FocusZone {
    let mut zone = from;
    for _ in 0..drawn_focus_zones(route).len() + 1 {
        zone = if forward {
            zone.next()
        } else {
            zone.previous()
        };
        if focus_zone_is_drawn(route, zone) {
            return zone;
        }
    }
    FocusZone::MainArea
}

/// Review 781 (F33): **the one place focus is put back** when the route changed to one that does not draw
/// the focused zone: to the main area. Called by `update` after every message, so every route change
/// (a chord, a click, a tab, a close, a reopen; in `tekstide-core` or here) passes through it.
fn settle_focus(state: &mut State) {
    if !focus_zone_is_drawn(state.app_shell.route(), state.focus) {
        state.focus = FocusZone::MainArea;
    }
}

/// Review 778 (F27): **is the active project's document on the screen right now?** The route is the
/// active project's workspace, the project is in Content mode, and its open surface draws the editor.
/// Undo and redo change a document only while this holds: a chord must not change text the user
/// cannot see. Reads in-memory state only. **Review 780 (F31): this keeps its route**, because undo
/// and redo are reached from outside `update`'s `MainArea` arm (the chord routing), which is where a
/// typed key's route is decided; the typed-key path asks [`project_draws_editor`] alone.
fn editor_is_shown(state: &State) -> bool {
    state.app_shell.route() == AppRoute::ActiveProjectWorkspace
        && state
            .app_shell
            .state()
            .active_project()
            .is_some_and(project_draws_editor)
}

/// Review 780 (F31): the project-side half of "the editor is drawn": Content mode and an open
/// surface that draws the editor. The route is the other half, asked once by whoever calls this
/// ([`editor_is_shown`] for the chords, `update`'s `MainArea` arm for typed keys).
fn project_draws_editor(project: &tekstide_core::project::ProjectSession) -> bool {
    project.mode() == ProjectMode::Content && surface_draws_editor(project.open_surface())
}

/// RFC-019 PR-019-C: `ProjectMode::Content`'s real content, the
/// analogue of [`terminal_workspace_view`] for the other mode. Always
/// renders *something* real -- `surface::editor::view` itself handles
/// "no document open yet" and "the last open attempt failed" -- falling
/// back to the plain placeholder only when there is no active project at
/// all to read a content workspace from (should not be reachable while
/// routed to `ActiveProjectWorkspace`, the same `None` case
/// `main_area_key` already documents).
fn content_mode_editor_view(state: &State) -> Element<'_, Message> {
    let workspace = state
        .app_shell
        .state()
        .active_project()
        .map(tekstide_core::project::ProjectSession::content_workspace);
    match workspace {
        Some(workspace) => crate::surface::editor::view(
            workspace.active_document(),
            crate::surface::editor::EditorWorkspaceState {
                status: workspace.status(),
                save_all_notice: state.save_all_notice.as_ref(),
                recovery_persist_refusals: &state.recovery_persist_refusals,
            },
            &state.catalog,
            &state.theme,
            crate::surface::editor::EditorActions {
                on_save: Message::SaveActiveDocumentButtonPressed,
                on_reload: Message::ReloadActiveDocumentButtonPressed,
                on_save_all: Message::SaveAllDocumentsButtonPressed,
            },
            crate::surface::editor::EditorWindow {
                rows: editor_window_capacity(state),
                columns: editor_column_capacity(state),
            },
            Message::EditorViewportMeasured,
        ),
        None => text(main_area_label(state, Some(ProjectMode::Content))).into(),
    }
}

/// RFC-017 PR-017-E: the session bar (real chrome, `theme`-sourced
/// colours) above a split view of up to two *visible* panes' grids,
/// ordered `Primary` before `Secondary`. The split itself is decided
/// from the real, measured width `iced::widget::responsive` provides at
/// layout time -- not a fraction of the window -- via
/// `surface::terminal::layout_class_for`; a `Narrow` classification
/// shows only the `Primary` pane rather than rendering a clipped
/// two-column split (see `surface::terminal::layout`'s module doc for
/// why the refusal threshold is a full pane's worth of real columns).
/// RFC-040 PR-040-C: `Ctrl+Alt+T`'s real, clickable equivalent -- both
/// converge on [`launch_terminal_in_active_project`]. Shared between
/// [`terminal_workspace_view`] (at least one pane already exists) and
/// [`empty_terminal_workspace_view`] (none do yet), so the button reads
/// identically in both.
fn launch_terminal_button(state: &State) -> Element<'_, Message> {
    crate::theme::button(
        state.theme,
        text(state.catalog.get("terminal-workspace-launch-button"))
            .size(state.theme.font_size_body()),
    )
    .on_press(Message::LaunchTerminalButtonPressed)
    .into()
}

/// RFC-040 PR-040-C: the very first terminal in a project -- reached
/// with `mode == TerminalImmersion` and `state.terminal_panes.is_empty()`,
/// the one case [`terminal_workspace_view`]'s own caller guard excludes.
/// Without this arm the "+ New Terminal" button would only ever appear
/// once a terminal already existed, never for the launch that creates
/// the first one.
/// Terminal launch UX handoff / RFC-022 PR-022-D: "the user pressed a
/// key (or clicked a button) and is owed a visible answer" -- factored
/// out so both [`terminal_workspace_view`] (at least one pane already
/// exists) and [`empty_terminal_workspace_view`] (RFC-040 PR-040-C: none
/// do yet, the one case where a refused *first* launch has nowhere else
/// to land) show the identical three notices, rather than the empty
/// case silently dropping them -- a refusal a user cannot see is the
/// same "Add Project" defect this whole arc began with. Independent of
/// each other: a launch notice and a paste notice can never both be
/// relevant to the same keypress, but nothing prevents a paste notice
/// surviving from an earlier attempt while a later, unrelated launch
/// notice also exists, so all three render rather than one silently
/// winning.
fn terminal_launch_notice_rows(state: &State) -> Vec<Element<'_, Message>> {
    let mut rows = Vec::new();
    // Review 776: each line is drawn only for what it is about -- the project shown, and, for a
    // paste, the terminal shown.
    let Some(project_id) = state.app_shell.state().active_project_id() else {
        return rows;
    };
    if let Some(refusal) = state.notices.terminal_launch(project_id) {
        rows.push(
            text(terminal_launch_refusal_text(&state.catalog, refusal))
                .size(state.theme.font_size_body())
                .into(),
        );
    }
    if let Some(refusal) =
        notices::shown_terminal(state).and_then(|terminal| state.notices.terminal_paste(&terminal))
    {
        rows.push(
            text(terminal_paste_refusal_text(&state.catalog, refusal))
                .size(state.theme.font_size_body())
                .into(),
        );
    }
    if let Some(refusal) = state.notices.agent_run_launch(project_id) {
        rows.push(
            text(agent_run_launch_refusal_text(&state.catalog, refusal))
                .size(state.theme.font_size_body())
                .into(),
        );
    }
    rows
}

fn empty_terminal_workspace_view(state: &State) -> Element<'_, Message> {
    let mut rows = terminal_launch_notice_rows(state);
    rows.push(
        text(main_area_label(state, Some(ProjectMode::TerminalImmersion)))
            .size(state.theme.font_size_body())
            .into(),
    );
    rows.push(launch_terminal_button(state));
    // RFC-053 D3: the region exists before the first pane does, so the
    // number that sizes the first terminal is already known when it is
    // launched (it is re-measured, once, when the session bar appears).
    rows.push(panes_region(column![].into()));
    column(rows)
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn terminal_workspace_view(state: &State) -> Element<'_, Message> {
    let font_size = state.theme.font_size_body();
    let theme = state.theme;
    let sessions = active_project_terminal_sessions(state);

    let notice_rows = terminal_launch_notice_rows(state);

    let entries: Vec<crate::surface::terminal::session_bar::SessionBarEntry> = sessions
        .iter()
        .enumerate()
        .map(
            |(index, session)| crate::surface::terminal::session_bar::SessionBarEntry {
                id: session.id.clone(),
                number: (index + 1) as u32,
                slot: session.visible_slot(),
                status: session.status(),
            },
        )
        .collect();
    let bar = crate::surface::terminal::session_bar::view(
        theme,
        &state.catalog,
        &entries,
        Message::TerminalSessionPressed,
    );

    let mut visible_sessions: Vec<&tekstide_core::domain::TerminalSession> = sessions
        .iter()
        .filter(|session| session.visible_slot() != tekstide_core::domain::VisibleSlot::Hidden)
        .collect();
    visible_sessions.sort_by_key(|session| match session.visible_slot() {
        tekstide_core::domain::VisibleSlot::Primary => 0,
        tekstide_core::domain::VisibleSlot::Secondary => 1,
        tekstide_core::domain::VisibleSlot::Hidden => 2,
    });
    let visible_panes: Vec<&crate::surface::terminal::TerminalPane> = visible_sessions
        .into_iter()
        .filter_map(|session| {
            state
                .terminal_panes
                .iter()
                .find(|pane| pane.terminal_id() == &session.id)
        })
        .collect();

    // Terminal resize handoff (response 242): the split decision reads
    // the same width `apply_terminal_geometry` uses to drive the real
    // resize, rather than a second, `responsive`-measured width of its
    // own -- one source, not two that could disagree about whether a
    // two-pane split fits. Falls back to `Wide` (both panes shown) when
    // `state.panes_region` is still `None` (before the first layout that
    // contains the region) -- the launch-time default already renders this
    // way, and this only matters for the first frame or two.
    let panes_view: Element<'_, Message> = if visible_panes.is_empty() {
        column![].into()
    } else {
        let class = terminal_workspace_content_size(state)
            .map(|(panes_width, _panes_height)| {
                crate::surface::terminal::layout_class_for(panes_width, font_size)
            })
            .unwrap_or(tekstide_core::navigation::TerminalLayoutClass::Wide);
        // RFC-083 F9: the terminal that has the keyboard draws its cursor as a filled block, any other
        // as a hollow box. "Has the keyboard" is where the keys go now: the focus input routing uses,
        // and not while a dialog is open (see `terminal_with_the_keyboard`).
        let keyboard = terminal_with_the_keyboard(state);
        let shown: Vec<&crate::surface::terminal::TerminalPane> = match class {
            tekstide_core::navigation::TerminalLayoutClass::Wide => visible_panes,
            tekstide_core::navigation::TerminalLayoutClass::Narrow => {
                visible_panes.into_iter().take(1).collect()
            }
        };
        row(shown
            .into_iter()
            .map(|pane| {
                crate::surface::terminal::view(
                    pane,
                    font_size,
                    keyboard.as_ref() == Some(pane.terminal_id()),
                    state.theme.terminal_palette(),
                )
            })
            .collect::<Vec<Element<'_, Message>>>())
        .spacing(8)
        .into()
    };

    let mut rows: Vec<Element<'_, Message>> = notice_rows;
    rows.push(bar);
    rows.push(launch_terminal_button(state));
    rows.push(panes_region(panes_view));
    column(rows)
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// RFC-053 D3: the region the terminal panes occupy -- everything the
/// workspace has left after its own rows -- wrapped so the size the layout
/// engine gives it is what sizes every PTY (`Message::PanesRegionMeasured`).
/// `Fill` in both directions on purpose: the region takes the space that
/// *exists*, independent of how large the panes inside it currently are, so
/// resizing a pane cannot change the number that sizes it (no feedback
/// loop). The chain of `Fill` ancestors -- [`main_area_view`]'s body column,
/// [`terminal_workspace_view`]'s own column -- is what makes "the space
/// that exists" the space left after every row above it.
fn panes_region(panes_view: Element<'_, Message>) -> Element<'_, Message> {
    crate::surface::frame::MeasureSize::new(
        container(panes_view)
            .width(Length::Fill)
            .height(Length::Fill),
        Message::PanesRegionMeasured,
    )
    .into()
}

/// RFC-015 PR-015-F: renders the tail of `state.typing_doc` in a
/// monospace font, matching the RFC-014 spike's own typing-measurement
/// view -- deliberately not a real editor (RFC-019's job), only enough
/// rendering cost to make view-build-cost measurement meaningful against
/// a realistically-sized document. Only ever reached when
/// `state.is_measuring_typing()` is true, i.e. never during normal use.
fn typing_measurement_view(state: &State) -> Element<'_, Message> {
    let visible = tail_lines(&state.typing_doc, 50);
    container(
        column(
            visible
                .lines()
                .map(|line| {
                    text(line.to_string())
                        .size(state.theme.font_size_body())
                        .font(iced::Font::MONOSPACE)
                        .into()
                })
                .collect::<Vec<Element<'_, Message>>>(),
        )
        .spacing(2),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(16)
    .into()
}

pub(crate) fn tail_lines(doc: &str, count: usize) -> String {
    let lines: Vec<&str> = doc.lines().collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

/// RFC-081 work order, 743: the keys that scroll a modal's body.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ModalScrollKey {
    PageUp,
    PageDown,
    Home,
    End,
}

/// The id of every modal's body scroll area (only one modal is open at a time).
const MODAL_BODY_SCROLL_ID: &str = "modal-body";

fn modal_body_scroll_id() -> iced::widget::Id {
    iced::widget::Id::new(MODAL_BODY_SCROLL_ID)
}

/// RFC-081 work order, 743 (ruled in review 743): whether `PageUp`/`PageDown`/
/// `Home`/`End` scroll this modal's body.
///
/// **Not in the folder browser and the recovery offer.** Their `Up`/`Down` move
/// a highlighted row, and the view follows that highlight instead
/// ([`modal_list_follow_fraction`]): scrolling a list away from its highlight
/// would let `Enter` act on a row the user cannot see. Exhaustive on purpose:
/// a new modal has to decide.
fn modal_scrolls_by_keys(modal: &ModalContent) -> bool {
    match modal {
        // RFC-083 T3: three rows and a few lines; `Up`/`Down` move the row shown, and there is
        // nothing to scroll away from it.
        ModalContent::FolderBrowser(_)
        | ModalContent::RecoveryOffer(_)
        | ModalContent::ThemePicker(_) => false,
        ModalContent::LayerDemo { .. }
        | ModalContent::PasteConfirmation(_)
        | ModalContent::ExternalChange(_)
        | ModalContent::Approval(_)
        | ModalContent::TrustGrant(_)
        | ModalContent::ConfiguredProfileFirstUse(_)
        | ModalContent::ConfigurationReload(_)
        | ModalContent::TranscriptPurge(_)
        | ModalContent::AuditPurge(_)
        | ModalContent::Help
        | ModalContent::ProjectClose(_)
        | ModalContent::Quit(_)
        // RFC-082 slice A: a card is long (an argument may be a hundred thousand characters), and
        // nothing in a mimlys dialog moves a highlighted row.
        | ModalContent::Mimlys(_) => true,
    }
}

/// How far `PageUp`/`PageDown` move: the visible height less a tenth, so the
/// last line of one page is still on the next.
fn modal_page_scroll_amount(viewport_height: f32) -> f32 {
    (viewport_height * 0.9).max(1.0)
}

/// The `Task` that carries one scroll key out. `Home`/`End` snap to the ends;
/// the page keys move by the scroll area's own visible height, which only the
/// widget tree knows, so they run as a small operation on it.
fn modal_scroll_task(key: ModalScrollKey) -> Task<Message> {
    let id = modal_body_scroll_id();
    match key {
        ModalScrollKey::Home => iced::widget::operation::snap_to(
            id,
            iced::widget::scrollable::RelativeOffset {
                x: None,
                y: Some(0.0),
            },
        ),
        ModalScrollKey::End => iced::widget::operation::snap_to(
            id,
            iced::widget::scrollable::RelativeOffset {
                x: None,
                y: Some(1.0),
            },
        ),
        ModalScrollKey::PageUp => iced::advanced::widget::operate(ModalPageScroll {
            target: id,
            direction: -1.0,
        }),
        ModalScrollKey::PageDown => iced::advanced::widget::operate(ModalPageScroll {
            target: id,
            direction: 1.0,
        }),
    }
}

/// Scrolls the modal body by one page, `direction` -1.0 (up) or 1.0 (down).
struct ModalPageScroll {
    target: iced::widget::Id,
    direction: f32,
}

impl<T> iced::advanced::widget::Operation<T> for ModalPageScroll {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation<T>)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&iced::widget::Id>,
        bounds: iced::Rectangle,
        content_bounds: iced::Rectangle,
        _translation: iced::Vector,
        state: &mut dyn iced::advanced::widget::operation::Scrollable,
    ) {
        if Some(&self.target) == id {
            state.scroll_by(
                iced::advanced::widget::operation::scrollable::AbsoluteOffset {
                    x: 0.0,
                    y: self.direction * modal_page_scroll_amount(bounds.height),
                },
                bounds,
                content_bounds,
            );
        }
    }
}

/// Where a list modal's highlight is: `(highlight, rows, folder)`. The folder
/// is part of it so that entering one (highlight back to 0, different rows) is
/// a move too.
type ModalListPosition = (usize, usize, Option<std::path::PathBuf>);

fn modal_list_position(state: &State) -> Option<ModalListPosition> {
    match state.modal.as_ref()? {
        ModalContent::FolderBrowser(modal) => Some((
            modal.highlight,
            crate::surface::explorer::visible_browse_rows(&modal.scan).len(),
            Some(modal.scan.current_dir.clone()),
        )),
        ModalContent::RecoveryOffer(modal) => Some((modal.highlight, modal.items.len(), None)),
        _ => None,
    }
}

/// RFC-081 work order, 743: **the view follows the highlight** in the two list
/// modals. Where to snap the body so the highlighted row is whole in view:
/// `index / (count - 1)` of the way down. Exact when the rows are of equal
/// height; the title and the *Current:* line above the rows shift it, and the
/// row is still whole as long as the visible height is at least the header
/// plus one row. `None` when nothing moved (a mouse-wheel scroll is left
/// alone) or when there is one row or none.
fn modal_list_follow_fraction(
    before: &Option<ModalListPosition>,
    after: &Option<ModalListPosition>,
) -> Option<f32> {
    let (highlight, count, _) = after.as_ref()?;
    if before == after {
        return None;
    }
    crate::surface::board::scroll_fraction(*highlight, *count)
}

/// The trusted-chrome dialog box every modal renders inside -- factored
/// out (RFC-018 PR-018-C) so the modals share one styling definition
/// rather than copies that could drift apart. `NFR-UX-002`-relevant
/// distinctions (focus, accept/reject) are the caller's job via the
/// content passed in, never colour alone here.
///
/// **RFC-053 D2: content scrolls; actions never leave the viewport.**
/// `body` scrolls, `footer` (the buttons and the dismiss hint) is laid
/// out *first* by [`crate::surface::frame::PinnedFooter`] and so is inside
/// the window at any size the application can be given -- a modal used to
/// be centred at its natural height and clipped at both ends, which at
/// 760x560 cut the keyboard reference's `Close` and "Escape closes this."
/// off with no scrollbar and no indicator. `Esc` still worked; a pointer
/// user was trapped. The 16px outer padding keeps a full-height dialog
/// off the window edge.
fn modal_dialog_box<'a>(
    state: &'a State,
    body: Element<'a, Message>,
    footer: Element<'a, Message>,
) -> Element<'a, Message> {
    modal_dialog_box_with_header(state, None, body, footer)
}

/// [`modal_dialog_box`] with a **header that never scrolls**: it sits above the
/// scrolling body, outside it. RFC-081 work order, 743 round 2: in the two list
/// modals the view follows the highlight, so anything inside the scrollable
/// (the folder browser's *Current:* line, the recovery offer's no-undo notice)
/// would scroll out of sight the moment the highlight went down the list. The
/// body takes the height the header leaves.
fn modal_dialog_box_with_header<'a>(
    state: &'a State,
    header: Option<Element<'a, Message>>,
    body: Element<'a, Message>,
    footer: Element<'a, Message>,
) -> Element<'a, Message> {
    // The scrollbar is embedded with spacing, not overlaid: an overlaid
    // bar covered the last characters of the longest line ("...open
    // projec|t)"), i.e. it hid content in the act of offering to reveal it.
    let body = scrollable(body)
        .style(crate::theme::scrollable_style(state.theme))
        .id(modal_body_scroll_id())
        .width(Length::Shrink)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().spacing(8),
        ));
    let body: Element<'a, Message> = match header {
        Some(header) => column![header, body].spacing(6).into(),
        None => body.into(),
    };
    // RFC-081 work order, 743: one more hint line, in the modals whose body the
    // keys scroll -- never in the two list modals, where the keys are unmapped.
    let footer: Element<'a, Message> = if state.modal.as_ref().is_some_and(modal_scrolls_by_keys) {
        column![
            footer,
            text(state.catalog.get("modal-hint-scroll")).size(state.theme.font_size_status()),
        ]
        .spacing(MODAL_SECTION_SPACING_PX)
        .into()
    } else {
        footer
    };
    let boxed = container(crate::surface::frame::PinnedFooter::new(
        body,
        footer,
        MODAL_SECTION_SPACING_PX,
    ))
    .padding(20)
    .style(
        move |_base_theme: &crate::theme::AppTheme| container::Style {
            background: Some(Background::Color(state.theme.surface_elevated())),
            text_color: Some(state.theme.foreground()),
            border: Border {
                color: state.theme.accent(),
                width: 2.0,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        },
    );
    container(boxed).padding(16).into()
}

/// The modal builders that assemble one `Vec` of lines whose **last
/// `footer_len` entries are the actions** (buttons, then the dismiss
/// hint, if any) -- every one of them but the two `column!`-built ones.
/// Splits at that point so [`modal_dialog_box`] can pin the footer.
fn modal_dialog_box_split<'a>(
    state: &'a State,
    mut lines: Vec<Element<'a, Message>>,
    footer_len: usize,
) -> Element<'a, Message> {
    let footer = lines.split_off(lines.len().saturating_sub(footer_len));
    modal_dialog_box(
        state,
        column(lines).spacing(MODAL_SECTION_SPACING_PX).into(),
        column(footer).spacing(MODAL_SECTION_SPACING_PX).into(),
    )
}

/// Spacing between a modal's title/body lines, and between its body and
/// its pinned footer.
const MODAL_SECTION_SPACING_PX: f32 = 10.0;

/// Width of the binding column, so descriptions line up -- the same
/// reasoning `board.rs`'s own `KEYBOARD_HELP_BINDING_COLUMN_PX` used before
/// this list moved here (RFC-038 PR-038-C, RFC-039's second principle:
/// reference material does not live on a working surface).
///
/// **In ems, not pixels (RFC-054 PR-054-C).** It was a fixed 110 px, which fit
/// `Ctrl+Shift+V` at the shipped size and shipped face and let the widest
/// binding run into its own description the moment a user chose a larger size or
/// a wider family -- found by the live capture, not by a test. Nine ems holds the
/// longest chord in the widest face measured (DejaVu Serif, 8.2 ems) and scales
/// with the configured size.
///
/// **Review 771: twelve ems.** `Ctrl+Alt+PageDown` is seventeen characters where
/// `Ctrl+Shift+V` was twelve, and at nine ems it measured 144.15 px against a 144.00 px column
/// in the shipped face. The widest face's 8.2 ems for twelve characters scales to about 11.6
/// for seventeen; twelve holds that with a margin, and the column still scales with the size.
const HELP_MODAL_BINDING_COLUMN_EMS: f32 = 12.0;

fn help_modal_binding_column_px(theme: &Theme) -> f32 {
    HELP_MODAL_BINDING_COLUMN_EMS * theme.font_size_body()
}

/// RFC-038 PR-038-C: the keyboard reference, reachable from anywhere via
/// `Ctrl+Alt+K` -- replaces the Project Board's own former keyboard list
/// (`board.rs`'s `keyboard_help_view`, deleted this slice). Derives from
/// `keyboard_help::keyboard_help_lines`, the one place `KeybindingPolicy`
/// becomes user-facing text -- not a second, hand-written list. No
/// buttons: `ModalFocusNext`/`ModalFocusPrevious`/`ModalActivate` are all
/// no-ops against `ModalContent::Help` (see that variant's own doc);
/// only `Escape` does anything, and `ModalDismiss`'s handler is already
/// generic.
fn help_modal_view(state: &State) -> Element<'_, Message> {
    let mut lines = column![
        text(state.catalog.get("help-dialog-title")).size(state.theme.font_size_heading()),
    ]
    .spacing(6);

    // `binding` is a `&'static str` from the policy (trusted, fixed-set,
    // not filesystem-derived); `description` comes from the catalog --
    // the same "neither is untrusted" reasoning `board.rs`'s own
    // (now-deleted) `keyboard_help_view` stated for this exact loop.
    for line in crate::keyboard_help::keyboard_help_lines(
        &state.catalog,
        &state.configuration.keybinding_policy,
    ) {
        lines = lines.push(
            row![
                text(line.binding)
                    .size(state.theme.font_size_body())
                    .width(Length::Fixed(help_modal_binding_column_px(&state.theme))),
                text(line.description).size(state.theme.font_size_body()),
            ]
            .spacing(8),
        );
    }

    // RFC-044 D2/PR-044-C: the surface-grouped section, generated from
    // `SURFACE_ACTION_ORDER`/`surface_action_entry` -- the same loop
    // shape as the global list above, one heading row per surface
    // rather than a per-line column. No key hint is added to any
    // control's own label anywhere else in this crate; this list is
    // the one place bindings and controls are named together, per D2's
    // own explicit requirement.
    for group in crate::keyboard_help::surface_action_help_lines(&state.catalog) {
        lines = lines.push(text(group.heading).size(state.theme.font_size_body()));
        for line in group.lines {
            lines = lines.push(
                row![
                    text(line.binding)
                        .size(state.theme.font_size_body())
                        .width(Length::Fixed(help_modal_binding_column_px(&state.theme))),
                    text(line.description).size(state.theme.font_size_body()),
                ]
                .spacing(8),
            );
        }
    }

    // RFC-040 PR-040-B: this modal's own real, clickable close control
    // -- no decision to make (unlike every other modal here), so it
    // dispatches `ModalDismiss` directly, the same message `Escape`
    // already sends.
    let footer = column![
        crate::theme::button(
            state.theme,
            text(state.catalog.get("help-dialog-close")).size(state.theme.font_size_body())
        )
        .on_press(Message::ModalDismiss),
        text(state.catalog.get("help-dialog-hint")).size(state.theme.font_size_status()),
    ]
    .spacing(MODAL_SECTION_SPACING_PX);

    modal_dialog_box(state, lines.into(), footer.into())
}

/// RFC-038 PR-038-G: the folder browser's own modal chrome (title,
/// notices, hint) around [`crate::surface::explorer::browse_view`]'s
/// rendering of the scan itself -- the same "surface renders the data,
/// `shell.rs` composes the modal around it" split [`help_modal_view`]
/// already uses for `keyboard_help_lines`.
fn folder_browser_modal_view<'a>(
    state: &'a State,
    modal: &'a FolderBrowserModal,
) -> Element<'a, Message> {
    // 743 rounds 2 and 3: the header is outside the scrollable and never
    // scrolls: the title, the *Current:* line (the folder `Space` chooses), and
    // the two notices that report what `Enter` or `Space` just did. At the bottom
    // of a long list an error would be out of sight, and a folder that failed to
    // open would look as if it had opened. What scrolls is the rows and the
    // notices about the rows (empty, truncated).
    let (current_line, list) = crate::surface::explorer::browse_view(
        &modal.scan,
        modal.highlight,
        &state.catalog,
        &state.theme,
        Message::FolderBrowserRowPressed,
    );
    let mut header = column![
        text(state.catalog.get("browse-dialog-title")).size(state.theme.font_size_heading()),
        current_line,
    ]
    .spacing(6);

    if let Some(failed) = &modal.navigate_failed {
        header = header.push(
            text(folder_browser_navigate_error_text(&state.catalog, failed))
                .size(state.theme.font_size_body()),
        );
    }
    // `path_field_error_text` reused as-is (see its own doc comment):
    // the same `add_project_from_path` call, the same failure shapes,
    // the same bound-then-escape discipline -- `modal.scan.current_dir`
    // is the exact path that was just handed to it.
    if let Some(error) = modal.open_error {
        let notice = path_field_error_text(
            &state.catalog,
            &modal.scan.current_dir.display().to_string(),
            error,
        );
        header = header.push(text(notice).size(state.theme.font_size_body()));
    }

    // RFC-040 PR-040-B: `Space`'s own real, clickable equivalent --
    // dispatches the literal same message `Space` already sends
    // (`choose_current_browsed_directory`, `Message::
    // FolderBrowserChooseCurrentDirectory`'s own handler), not a
    // second, parallel commit path.
    let footer = column![
        crate::theme::button(
            state.theme,
            text(state.catalog.get("browse-dialog-choose-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::FolderBrowserChooseCurrentDirectory),
        text(state.catalog.get("browse-dialog-hint")).size(state.theme.font_size_status()),
    ]
    .spacing(MODAL_SECTION_SPACING_PX);

    modal_dialog_box_with_header(state, Some(header.into()), list, footer.into())
}

/// RFC-027 PR-027-C: the restart offer -- see [`ModalContent::RecoveryOffer`]'s own doc
/// for why `Enter`/a row click recovers and keeps the modal open rather than closing it
/// like most dialogs here. `row_outcome_symbol`/`row_text` are free functions, not
/// inlined, so the escaping and symbol-selection they do is directly testable without
/// going through `iced`'s `Element` tree -- the same split `external_change_dialog_body`
/// and `paste_preview` already use.
fn recovery_offer_modal_view<'a>(
    state: &'a State,
    modal: &'a RecoveryOfferModal,
) -> Element<'a, Message> {
    let [title, no_undo_notice] =
        recovery_offer_header_lines(&state.catalog, &modal.project_display_name);

    // 743 round 2: the title and the no-undo notice are the header, outside the
    // scrollable, so following the highlight down a long list never hides them.
    let header = column![
        text(title).size(state.theme.font_size_heading()),
        text(no_undo_notice).size(state.theme.font_size_body()),
    ]
    .spacing(6);
    let mut lines = column![].spacing(6);

    for (index, item) in modal.items.iter().enumerate() {
        let marker = if index == modal.highlight { "> " } else { "  " };
        let row_text = recovery_offer_row_text(&state.catalog, item);
        lines = lines.push(
            crate::theme::button(
                state.theme,
                text(format!("{marker}{row_text}")).size(state.theme.font_size_body()),
            )
            .on_press(Message::RecoveryOfferRowPressed(index)),
        );
    }

    let footer = column![
        crate::theme::button(
            state.theme,
            text(state.catalog.get("recovery-offer-done-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::ModalDismiss),
        text(state.catalog.get("recovery-offer-hint")).size(state.theme.font_size_status()),
    ]
    .spacing(MODAL_SECTION_SPACING_PX);

    modal_dialog_box_with_header(state, Some(header.into()), lines.into(), footer.into())
}

/// RFC-027 PR-027-C, D3/§3 row 10: the modal's own two header lines, factored out for the
/// identical testability reason [`recovery_offer_row_text`] already is -- review 491's
/// own remaining required item ("prove the notice renders, not only that the catalog key
/// resolves") is what this split exists to let a test answer directly: the i18n
/// enforcement suite already proves `recovery-offer-no-undo-notice` resolves to real
/// text; this function is what proves `recovery_offer_modal_view` actually places that
/// resolved text where the user sees it, rather than only being wired as dead code no
/// render call reaches. `[String; 2]` rather than a tuple: both lines are the same type,
/// always exactly two, always in this order.
fn recovery_offer_header_lines(catalog: &Catalog, project_display_name: &str) -> [String; 2] {
    let project = tekstide_core::text_safety::quote_untrusted(project_display_name);
    let title = catalog.get_with_args(
        "recovery-offer-title",
        &CatalogArgs::new().untrusted("project", &project),
    );
    let no_undo_notice = catalog.get("recovery-offer-no-undo-notice");
    [title, no_undo_notice]
}

/// Factored out of [`recovery_offer_modal_view`] for the same testability reason
/// [`external_change_dialog_body`]/[`paste_preview`] already are: the escaping and the
/// outcome-symbol selection are the properties worth proving directly, not only through
/// `iced`'s own `Element` tree.
fn recovery_offer_row_text(catalog: &Catalog, item: &RecoveryOfferItem) -> String {
    let path =
        tekstide_core::text_safety::quote_untrusted(&item.relative_path.display().to_string());
    let outcome = match &item.outcome {
        None => "pending",
        Some(RecoveryOfferOutcome::Recovered) => "recovered",
        Some(RecoveryOfferOutcome::RecoveredAsConflict) => "conflict",
        Some(RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::AlreadyOpen)) => {
            "already-open"
        }
        Some(RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::OpenSetAtLimit)) => {
            "at-limit"
        }
        Some(RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::Other)) => "other",
    };
    catalog.get_with_args(
        "recovery-offer-row",
        &CatalogArgs::new()
            .untrusted("path", &path)
            .trusted_symbol("outcome", outcome),
    )
}

fn layer_composition_demo_modal(state: &State, focus: ModalButton) -> Element<'_, Message> {
    // RFC-040 PR-040-B: neither button here has ever had a real
    // decision to record (this modal's own doc: "still scaffolding"),
    // and `activate_current_modal`'s own catch-all arm treats
    // `Enter` on either target identically to `Escape` -- so both
    // buttons dispatch `ModalDismiss` directly, the literal same
    // message the keyboard path already sends, rather than adding a
    // click message that would just call the same no-op.
    let button_line = |target: ModalButton, label_key: &str| {
        let marker = if focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::ModalDismiss)
    };

    modal_dialog_box(
        state,
        column![
            text(state.catalog.get("layer-demo-modal-title")).size(state.theme.font_size_heading()),
            text(state.catalog.get("layer-demo-modal-body")).size(state.theme.font_size_body()),
        ]
        .spacing(MODAL_SECTION_SPACING_PX)
        .into(),
        column![
            button_line(ModalButton::Acknowledge, "layer-demo-modal-acknowledge"),
            button_line(ModalButton::Dismiss, "layer-demo-modal-dismiss"),
            text(state.catalog.get("layer-demo-modal-dismiss-hint"))
                .size(state.theme.font_size_status()),
        ]
        .spacing(MODAL_SECTION_SPACING_PX)
        .into(),
    )
}

/// RFC-018 PR-018-C: the real paste confirmation dialog. The preview is
/// untrusted text in trusted chrome -- RFC-016's grid exception does
/// not reach it -- so it goes through `text_safety::quote_untrusted`
/// exactly like `surface::board::row_lines`'s project-name rendering,
/// truncated to [`PASTE_PREVIEW_CHAR_LIMIT`] *characters before*
/// escaping (never after: slicing an already-escaped, isolate-wrapped
/// string could separate the isolate marks from the content they wrap,
/// which `text_safety`'s own `DisplayText` doc comment warns against).
/// The escaped preview text and whether it was truncated -- factored
/// out from [`paste_confirmation_modal_view`] so both are directly
/// testable without going through `iced`'s `Element` tree, the same
/// shape `surface::board::row_lines` and `shell::status_bar_summary`
/// already use. Truncates the **raw** content to
/// [`PASTE_PREVIEW_CHAR_LIMIT`] characters before escaping, never
/// after: slicing an already-escaped, isolate-wrapped `DisplayText`
/// could separate the isolate marks from the content they wrap, which
/// that type's own doc comment warns against.
pub(crate) fn paste_preview(content: &str) -> (String, bool) {
    let preview_source: String = content.chars().take(PASTE_PREVIEW_CHAR_LIMIT).collect();
    let truncated = preview_source.chars().count() < content.chars().count();
    let preview = tekstide_core::text_safety::quote_untrusted(&preview_source);
    (preview.as_str().to_string(), truncated)
}

fn paste_confirmation_modal_view<'a>(
    state: &'a State,
    modal: &'a PasteConfirmationModal,
) -> Element<'a, Message> {
    // RFC-040 PR-040-B: `Accept` dispatches its own click message
    // (`activate_current_modal` makes the real decision, same as
    // `Enter`); `Reject` dispatches `ModalDismiss` directly -- the same
    // message `Escape` already sends, since this dialog's own
    // `ModalActivate` arm treats any focus but `Accept` identically to
    // dismissal.
    let button_line = |target: PasteConfirmButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let (preview, truncated) = paste_preview(&modal.content);

    let mut lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("paste-confirm-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(state.catalog.get_with_args(
            "paste-confirm-dialog-body",
            &CatalogArgs::new().number("line_count", modal.line_count as u32),
        ))
        .size(state.theme.font_size_body())
        .into(),
        text(preview).size(state.theme.font_size_body()).into(),
    ];
    if truncated {
        lines.push(
            text(state.catalog.get("paste-confirm-dialog-preview-truncated"))
                .size(state.theme.font_size_status())
                .into(),
        );
    }
    lines.push(
        button_line(
            PasteConfirmButton::Accept,
            "paste-confirm-dialog-accept",
            Message::PasteConfirmAcceptPressed,
        )
        .into(),
    );
    lines.push(
        button_line(
            PasteConfirmButton::Reject,
            "paste-confirm-dialog-reject",
            Message::ModalDismiss,
        )
        .into(),
    );
    lines.push(
        text(state.catalog.get("paste-confirm-dialog-hint"))
            .size(state.theme.font_size_status())
            .into(),
    );

    modal_dialog_box_split(state, lines, 3)
}

/// RFC-019 PR-019-D: the real external-change conflict dialog. The path
/// is attacker-influenced chrome, escaped the same way `chrome_line`'s
/// header path is -- this dialog names the same file that header
/// already showed escaped, so it must not reintroduce the raw form here.
/// RFC-019 PR-019-D: `relative_path` is the same attacker-influenced
/// class as `chrome_line`'s own path -- escaped the same way, before it
/// reaches the catalog. Factored out so the escaping property is
/// directly testable without going through `iced`'s `Element` tree, the
/// same shape `chrome_line`/`paste_preview` already use.
pub(crate) fn external_change_dialog_body(
    catalog: &Catalog,
    relative_path: &std::path::Path,
    had_local_edits: bool,
) -> String {
    let path = tekstide_core::text_safety::quote_untrusted(&relative_path.display().to_string());
    let reason = if had_local_edits {
        "conflict"
    } else {
        "external-changed"
    };
    catalog.get_with_args(
        "external-change-dialog-body",
        &CatalogArgs::new()
            .untrusted("path", &path)
            .trusted_symbol("reason", reason),
    )
}

/// RFC-022 PR-022-E ("the arrival model"): registers a freshly bound
/// approval channel for polling -- the one production call site for
/// `ApprovalChannelEndpoint::serve_concurrently` (response 227's found
/// defect: the endpoint used to be silently dropped before anything
/// could call this). `serve_concurrently`'s accept loop holds only a
/// `Weak` reference internally (see that method's own doc comment in
/// `tekstide-core`) and explicitly drops the strong `Arc` it is handed --
/// a caller-retained clone is required for the endpoint, and therefore
/// the bound socket, to stay alive at all. An earlier version of this
/// function passed a bare temporary `Arc::new(endpoint)` straight into
/// `serve_concurrently` and kept no clone, so the strong count hit zero
/// the instant this function returned: `ApprovalChannelEndpoint::drop`
/// ran immediately, removing the real socket special file and closing
/// the listener before the accept-loop thread's first `accept()` call, a
/// real adapter's `connect()` losing the resulting race every time
/// (`ENOENT`). `endpoint` below is that missing caller-retained clone,
/// stored on `ApprovalChannelServing` for the whole serving lifetime;
/// dropping the returned `ServeShutdown` is what tears the accept loop --
/// and eventually this `Arc`'s strong count -- down.
fn register_approval_channel(
    state: &mut State,
    project_id: tekstide_core::project::ProjectId,
    agent_run_id: tekstide_core::domain::AgentRunId,
    verified_cwd: tekstide_core::agent::VerifiedCwd,
    project_root: std::path::PathBuf,
    state_root: std::path::PathBuf,
    endpoint: tekstide_core::approval::ApprovalChannelEndpoint,
) {
    let endpoint = std::sync::Arc::new(endpoint);
    // The clone handed to `serve_concurrently` is consumed and downgraded
    // to a `Weak` internally; `endpoint` itself is the caller-retained
    // strong reference `serve_concurrently`'s contract requires, stored
    // below on `ApprovalChannelServing` for the serving's whole lifetime.
    let (receiver, shutdown) = std::sync::Arc::clone(&endpoint).serve_concurrently();
    state.approval_channels.push(ApprovalChannelServing {
        project_id,
        agent_run_id,
        verified_cwd,
        project_root,
        state_root,
        receiver,
        endpoint,
        shutdown,
    });
}

/// RFC-022 PR-022-E ("the arrival model"): `Message::ApprovalPollTick`'s
/// handler -- drains every open channel's receiver (non-blocking;
/// `try_recv` never waits for a proposal that has not arrived), feeds
/// each accepted proposal through the real coordinator, mirrors the
/// result into the owning `ProjectSession`, sweeps every still-`Pending`
/// request for expiry, and finally re-evaluates promotion once (an
/// arrival is exactly the "point-in-time predicate" case
/// `should_promote_to_modal` was always meant to answer, not only the
/// modal-close/project-switch re-evaluation cases response 227 added).
fn poll_approval_channels(state: &mut State) {
    // RFC-022 PR-022-E: `.retain` would drop a serving the moment its
    // receiver reports `Disconnected` -- but a disconnected receiver
    // (the adapter's own listen loop exited, or `ServeShutdown` fired)
    // says nothing about whether *already-accepted* proposals on that
    // run are still individually live; each one answers that for itself
    // via `AcceptedProposal::is_connection_still_open`, checked in the
    // expiry sweep below. So a disconnected serving is only dropped from
    // this list (stops being polled for *new* proposals); it does not
    // touch anything already in the coordinator's own map.
    let mut still_open = Vec::with_capacity(state.approval_channels.len());
    for serving in std::mem::take(&mut state.approval_channels) {
        let mut accepted_this_tick = Vec::new();
        loop {
            match serving.receiver.try_recv() {
                Ok(Ok(accepted)) => accepted_this_tick.push(accepted),
                // A connection that failed authentication -- already
                // logged/rejected server-side (`accept_proposal`'s own
                // fail-closed-without-a-dialog design); nothing further
                // for this GUI to do with it.
                Ok(Err(_channel_error)) => {}
                Err(
                    std::sync::mpsc::TryRecvError::Empty
                    | std::sync::mpsc::TryRecvError::Disconnected,
                ) => {
                    break;
                }
            }
        }
        let disconnected = matches!(
            serving.receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        );
        for accepted in accepted_this_tick {
            receive_approval_proposal(state, &serving, accepted);
        }
        if !disconnected {
            still_open.push(serving);
        }
    }
    state.approval_channels = still_open;

    sweep_expired_approvals(state);
    evaluate_promotion(state);
}

/// RFC-022 PR-022-E: feeds one accepted proposal through the real
/// `ApprovalCoordinator`, mirroring a `Created` result into the owning
/// `ProjectSession` (`add_approval_request`) and recording the
/// `ApprovalId` -> `ProposalId` bridge (`ApprovalDialog`'s own doc
/// comment explains why that bridge has to live here). `DuplicateRejected`/
/// `QueueLimitExceeded` need no mirroring: the coordinator already
/// dropped the connection and created nothing to mirror. `verified_cwd`/
/// `project_root`/`state_root` come from `serving` -- captured once, at
/// launch time (`register_approval_channel`), since `VerifiedCwd` has no
/// public constructor accepting an arbitrary path (the only way to
/// obtain one is `AgentRunLaunchValidator::validate`, which runs once,
/// not on every proposal a long-lived agent run's adapter later sends).
fn receive_approval_proposal(
    state: &mut State,
    serving: &ApprovalChannelServing,
    accepted: tekstide_core::approval::AcceptedProposal,
) {
    let Some(project) = state
        .app_shell
        .state()
        .project(&serving.project_id)
        .cloned()
    else {
        return;
    };
    let limits = tekstide_core::approval::ApprovalQueueLimits {
        per_agent_run: project.resource_limits().agent_run_approval_limit,
        per_project: project.resource_limits().approval_request_limit,
    };
    let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    else {
        // RFC-022 PR-022-E: `receive_proposal` requires a real
        // `AuditCoordinator` to call at all -- the same "no store, no
        // action" degraded mode `decide_approval` also accepts, for the
        // same reason. This specific proposal is lost, not retried
        // (`try_recv` already removed it from the channel before this
        // function was called) -- rare (state-dir-unavailable) and
        // already an accepted degraded mode elsewhere in this crate; not
        // solved further in this slice.
        return;
    };
    let mut audit =
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health);
    let proposal_id = accepted.proposal.proposal_id().clone();
    let outcome = state.approval_coordinator.receive_proposal(
        serving.project_id.clone(),
        serving.agent_run_id.clone(),
        &serving.verified_cwd,
        &serving.project_root,
        &serving.state_root,
        accepted,
        limits,
        &mut audit,
    );
    let tekstide_core::approval::ReceiveOutcome::Created { request, .. } = outcome else {
        return;
    };
    let approval_id = request.id.clone();
    state.approval_proposal_ids.insert(approval_id, proposal_id);
    if let Some(project) = state.app_shell.state_mut().project_mut(&serving.project_id)
        && let Ok(Some(evicted_id)) = project.add_approval_request(*request)
    {
        // Response 228 Required 2: `approval_history_limit` eviction just
        // removed `evicted_id` from `ProjectSession` to make room for the
        // one just inserted above -- the bridge entry for it is now
        // unreachable from anywhere real (nothing decides or sweeps an
        // entry that no longer exists), so it is pruned here rather than
        // left to grow unbounded for the life of the session.
        state.approval_proposal_ids.remove(&evicted_id);
    }
}

/// RFC-022 PR-022-E ("the arrival model"): every still-`Pending`,
/// not-yet-marked-expired request across every open project is checked
/// against the real coordinator (`is_still_answerable` -- the
/// authoritative liveness check `AcceptedProposal::is_connection_still_open`
/// backs) and marked expired the moment its connection is found closed.
/// This is what keeps "visibly unanswerable" honest: without this sweep,
/// a request could sit `Pending`, its adapter long gone, indistinguishable
/// from one still genuinely awaiting a decision.
fn sweep_expired_approvals(state: &mut State) {
    let project_ids: Vec<_> = state
        .app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect();
    for project_id in project_ids {
        let Some(project) = state.app_shell.state().project(&project_id) else {
            continue;
        };
        let newly_expired: Vec<_> = project
            .approval_requests()
            .iter()
            .filter(|request| {
                request.decision == tekstide_core::domain::ApprovalDecision::Pending
                    && !project.expired_approval_ids().contains(&request.id)
            })
            .filter_map(|request| {
                let agent_run_id = request.agent_run_id.clone()?;
                let proposal_id = state.approval_proposal_ids.get(&request.id)?.clone();
                Some((request.id.clone(), agent_run_id, proposal_id))
            })
            .filter(|(_, agent_run_id, proposal_id)| {
                !state
                    .approval_coordinator
                    .is_still_answerable(agent_run_id, proposal_id)
            })
            .map(|(approval_id, ..)| approval_id)
            .collect();
        if newly_expired.is_empty() {
            continue;
        }
        if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
            for approval_id in newly_expired {
                let _ = project.mark_approval_expired(&approval_id);
            }
        }
    }
}

/// RFC-022 PR-022-E ("the arrival model"), response 227: **not only
/// called on arrival.** The promotion decision
/// (`approval::should_promote_to_modal`) is a point-in-time predicate,
/// and response 227's own correction was that a point-in-time check
/// alone is incomplete -- a `Destructive` proposal arriving while a
/// *different* modal is open must not be silently downgraded to a
/// `Low`-equivalent "never promotes" outcome just because of arrival
/// timing. So this is called from every place that can flip the
/// predicate from `false` to `true`: a new arrival (`poll_approval_channels`),
/// a modal closing (`ModalActivate`/`ModalDismiss`), and -- **not yet
/// wired, disclosed rather than silently skipped**: an active-project
/// change, since nothing in the shipped GUI currently switches which
/// project is active during a session at all (`AppState::switch_active_project`
/// has no production caller anywhere in this crate; `NavigationAction::SwitchActiveProject`
/// itself maps to no `AppCommand`). The re-evaluation logic below is
/// unconditionally correct regardless of *why* it was called, so wiring
/// a real call site once project-switching exists elsewhere is a one-line
/// addition, not a design question.
///
/// **Oldest qualifying proposal first** (response 227): `approval_requests()`
/// is already insertion-ordered (push-only), so the first entry this
/// scan finds satisfying every guard *is* the oldest.
fn evaluate_promotion(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(candidate) = project
        .approval_requests()
        .iter()
        .find(|request| {
            request.decision == tekstide_core::domain::ApprovalDecision::Pending
                && !project.expired_approval_ids().contains(&request.id)
                && tekstide_core::approval::should_promote_to_modal(request.risk_level, false, true)
        })
        .cloned()
    else {
        return;
    };
    let Some(agent_run_id) = candidate.agent_run_id.clone() else {
        return;
    };
    let Some(proposal_id) = state.approval_proposal_ids.get(&candidate.id).cloned() else {
        return;
    };
    // Re-confirmed against the real, authoritative coordinator rather
    // than trusting `expired_approval_ids` alone -- that set is only as
    // fresh as the last `sweep_expired_approvals` tick, and promoting a
    // request whose adapter gave up moments ago (before the next sweep)
    // would put a dead request in the one place this whole design exists
    // to make trustworthy.
    if !state
        .approval_coordinator
        .is_still_answerable(&agent_run_id, &proposal_id)
    {
        return;
    }
    state.modal = Some(ModalContent::Approval(Box::new(ApprovalDialog {
        request: candidate,
        proposal_id,
        focus: ApprovalDialogButton::Reject,
        ignore_input_until: Some(std::time::Instant::now() + APPROVAL_DIALOG_INPUT_IGNORE_WINDOW),
        not_recorded: false,
    })));
}

/// Response 233: manual open from the `ApprovalHistory` surface --
/// `Message::OpenApprovalHistoryEntry`'s handler. Reuses the exact same
/// `ApprovalDialog` construction [`evaluate_promotion`] uses, but
/// consults none of promotion's own guards
/// (`should_promote_to_modal`'s active-project-only / severity checks):
/// those exist to constrain *automatic interruption* the user did not
/// ask for, and neither reason applies to something the user explicitly
/// opened while already looking at that project's own history -- in
/// fact both are structurally satisfied by that context already (the
/// history surface only ever shows the active project, and a modal
/// covers the surface the user just clicked on).
///
/// **What does still apply, because it is a correctness rule rather
/// than a promotion guard**: never replace an open modal. The user's
/// place in another decision is not this surface's to discard, for the
/// same reason an arriving proposal must not either -- checked first,
/// same as `evaluate_promotion`'s own first line.
fn open_approval_history_entry(state: &mut State, approval_id: &tekstide_core::domain::ApprovalId) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(candidate) = project
        .approval_requests()
        .iter()
        .find(|request| {
            &request.id == approval_id
                && request.decision == tekstide_core::domain::ApprovalDecision::Pending
                && !project.expired_approval_ids().contains(&request.id)
        })
        .cloned()
    else {
        return;
    };
    let Some(agent_run_id) = candidate.agent_run_id.clone() else {
        return;
    };
    let Some(proposal_id) = state.approval_proposal_ids.get(&candidate.id).cloned() else {
        return;
    };
    // Re-confirmed against the real, authoritative coordinator rather
    // than trusting `expired_approval_ids` alone, the same reasoning
    // `evaluate_promotion` uses -- that set is only as fresh as the last
    // `sweep_expired_approvals` tick.
    if !state
        .approval_coordinator
        .is_still_answerable(&agent_run_id, &proposal_id)
    {
        return;
    }
    state.modal = Some(ModalContent::Approval(Box::new(ApprovalDialog {
        request: candidate,
        proposal_id,
        focus: ApprovalDialogButton::Reject,
        ignore_input_until: Some(std::time::Instant::now() + APPROVAL_DIALOG_INPUT_IGNORE_WINDOW),
        not_recorded: false,
    })));
}

/// RFC-022 PR-022-E: `ModalActivate`'s handler for a promoted approval
/// dialog -- sends the real decision through the real coordinator (the
/// same `decide`/`decide_with_edited_argv` "no decision recorded for an
/// undeliverable proposal" guard applies here exactly as it does
/// anywhere else `decide` is called) and mirrors the result into the
/// owning `ProjectSession` so `pending_approvals` reflects it
/// immediately.
fn decide_approval(
    state: &mut State,
    dialog: ApprovalDialog,
    decision: tekstide_core::approval::SimpleDecision,
) {
    let Some(agent_run_id) = dialog.request.agent_run_id.clone() else {
        return;
    };
    let approving = decision == tekstide_core::approval::SimpleDecision::ApprovedOnce;
    let store = open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health);
    // Review 774, U11. **An approval is never sent without its record**; **a reject never waits for
    // one**, as mimlys's card does (review 773): a record that cannot be written must never stop
    // someone from refusing. With no store, an approval is not even attempted (`decide` would
    // refuse it as `AuditBlocked`); a reject goes through `NoAuditStore`, which writes nothing.
    let outcome = match store {
        Some(mut audit_store) => {
            let mut audit = tekstide_core::audit::AuditCoordinator::new(
                &mut audit_store,
                &mut state.audit_health,
            );
            state.approval_coordinator.decide(
                &agent_run_id,
                &dialog.proposal_id,
                decision,
                &mut audit,
            )
        }
        None if approving => {
            keep_approval_dialog_open_unrecorded(state, dialog);
            return;
        }
        None => state.approval_coordinator.decide(
            &agent_run_id,
            &dialog.proposal_id,
            decision,
            &mut tekstide_core::approval::NoAuditStore,
        ),
    };
    finish_approval_decision(state, dialog, outcome);
}

/// What a `decide` outcome does to the shell: mirrors a real decision into the project, and keeps
/// the dialog open, with its line, when an approval could not be recorded.
fn finish_approval_decision(
    state: &mut State,
    dialog: ApprovalDialog,
    outcome: tekstide_core::approval::DecideOutcome,
) {
    let request = match outcome {
        tekstide_core::approval::DecideOutcome::Decided { request, .. } => request,
        // The record of an approval could not be written: nothing was sent, the request is still
        // `Pending`, and the dialog stays so the user is told and can reject or try again.
        tekstide_core::approval::DecideOutcome::AuditBlocked(_) => {
            keep_approval_dialog_open_unrecorded(state, dialog);
            return;
        }
        // `Undeliverable`/`AlreadyDecided`/`NotFound`: the stored request's own decision (still
        // `Pending`, or already final) is the honest state for each -- nothing to mirror.
        // (Review 774 reports what the user sees for the first and the last; it changes nothing.)
        _ => return,
    };
    let project_id = dialog.request.project_id.clone();
    // Response 228 Required 2: a `Decided` outcome is always a real,
    // final decision (`decide` only reaches this arm by actually
    // recording one) -- nothing will ever look up this `ApprovalId`'s
    // `ProposalId` again (`sweep_expired_approvals` only checks still-
    // `Pending` requests), so the bridge entry is pruned here rather
    // than left to outlive its own usefulness for the rest of the
    // session.
    state.approval_proposal_ids.remove(&dialog.request.id);
    if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
        let _ = project.replace_approval_request(request);
    }
}

/// Review 774, U11: puts the approval dialog back, focused as it was, with the line that says an
/// approval was **not sent because it could not be recorded**. The request is still waiting.
fn keep_approval_dialog_open_unrecorded(state: &mut State, mut dialog: ApprovalDialog) {
    dialog.not_recorded = true;
    // Whatever the user presses next is meant: the window that guards a *new* dialog against a
    // keystroke already in flight does not apply to one they have just answered.
    dialog.ignore_input_until = None;
    state.modal = Some(ModalContent::Approval(Box::new(dialog)));
}

/// RFC-032: manual open from the `TrustSettings` surface --
/// `Message::OpenTrustGrantDialog`'s handler. The same "never replace an
/// open modal" correctness rule `open_approval_history_entry` checks
/// first, for the same reason: the user's place in another decision is
/// not this surface's to discard. Captures the active project's paths
/// at open time (`TrustGrantModal`'s own doc explains why), and defaults
/// focus to `Cancel` -- `what-the-trust-dialog-must-say.md` §2, the
/// larger asymmetry than the paste dialog's own default-to-Reject.
fn open_trust_grant_dialog(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    state.modal = Some(ModalContent::TrustGrant(TrustGrantModal {
        project_id: project.id().clone(),
        root_path: project.root_path().clone(),
        canonical_root_path: project.canonical_root_path().clone(),
        focus: TrustGrantButton::Cancel,
    }));
}

/// RFC-032: `ModalActivate`'s handler when a trust-grant dialog's focus
/// is on `Grant` -- the real, audited grant, through
/// `AuditCoordinator::grant_project_trust`'s first production caller.
/// Re-resolves the project by `modal.project_id` rather than assuming
/// the active project is still the same one the dialog was opened
/// against (nothing currently lets the active project change while a
/// modal is open -- modal exclusivity precludes it -- but this does not
/// rely on that holding, the same defensive-lookup shape `decide_approval`
/// already uses for its own project id). A project that has since closed
/// (or the audit store being unavailable) is a silent no-op: there is
/// nothing left to grant trust *to*, matching `decide_approval`'s own
/// "cannot record either way, leave state as it was" precedent.
/// RFC-045 PR-045-C, D4 first use: the deliberate act itself.
///
/// **Order matters and is the point.** The profile joins the session's
/// confirmed set *before* the launch is attempted, so the launch call
/// below finds it confirmed and proceeds. `record_sensitive_config_
/// policy_increase` observes a change that has already been confirmed
/// by the time it is called — its own doc comment says exactly that,
/// and this is the confirmation surface it was waiting for.
///
/// The audit write is best-effort and never gates the launch: RFC-047
/// D4's rule, which RFC-046 D1 already applies to this same action.
/// A broken audit store makes this launch unrecorded, not refused.
fn confirm_and_launch_configured_profile(state: &mut State, modal: &ConfiguredProfileConfirmModal) {
    state
        .configuration
        .confirmed_config_profiles
        .insert(modal.profile_id.clone());

    if let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
            .record_sensitive_config_policy_increase();
    }

    let Some(profile) = state.configuration.default_profile().cloned() else {
        return;
    };
    // RFC-049 D4′: **the decision shown is the decision applied.** The dialog
    // was opened with a budget verdict measured at preflight, and that verdict
    // launches this run — no second cleanup, no re-measurement. Anything else
    // would let a transcript exist for a run the user was told would have none,
    // or the reverse, between the dialog opening and this click.
    let capture_enabled = transcript_capture_enabled_for_active_project(state);
    // Review 771: a refusal here was thrown away (`let _ =`), so a user who had just pressed
    // "Launch it" saw the dialog close and nothing else. It is kept like the refusal of every
    // other launch, and drawn where that one is: `terminal_launch_notice_rows`, at the top of
    // the terminal workspace, which every way of starting a launch has already opened.
    let launching_in = state.app_shell.state().active_project_id().cloned();
    if let Some(project_id) = &launching_in {
        state.notices.clear_agent_run_launch(project_id);
    }
    if let Err(refusal) = attempt_prepared_agent_run_launch(
        state,
        profile,
        open_real_agent_run_state_root(),
        capture_enabled,
        modal.transcript_budget_exhausted,
    ) {
        record_restricted_mode_blocked_if_applicable(state, &refusal);
        if let Some(project_id) = launching_in {
            state.notices.set_agent_run_launch(project_id, refusal);
        }
    }
}

/// RFC-045 PR-045-C, D4 reload: applies the increases the user just
/// confirmed, one field at a time, and records **one**
/// `config_policy_increase` for the act.
///
/// One record per confirming act, not per field: the record carries no
/// field name (D7/§4 — `valid_config_change` forbids it), so writing one
/// per field would produce several indistinguishable records for a
/// single click and say nothing more than one does.
fn apply_pending_configuration_reload(state: &mut State) {
    let Some(pending) = state.configuration.pending_reload.take() else {
        return;
    };
    let Some(store) = state.configuration.store.as_mut() else {
        return;
    };
    for field in &pending.fields {
        store.apply_security_sensitive_field(*field, &pending.candidate);
    }
    // A confirmed profile change re-arms the first-use gate: the same
    // id now names a different executable, and §3's invariant is about
    // the executable, not the name.
    if pending
        .fields
        .contains(&tekstide_core::config::SecuritySensitiveField::AgentProfiles)
    {
        clear_confirmed_configured_profiles(state);
    }
    resolve_configured_default_profile(state);
    // RFC-082 slice A: a confirmed change to `[mimlys]` stops following every task and re-arms the
    // first-use confirmation.
    mimlys::sync_configuration(state);

    if let Some(mut audit_store) =
        open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
            .record_sensitive_config_policy_increase();
    }
}

/// A changed `[agent.profile.*]` table means every previously confirmed
/// id may now name a different executable, so every confirmation this
/// session collected is void. Clearing the whole set rather than
/// diffing: a profile that vanished and came back identical is still an
/// id whose meaning this session cannot vouch for without re-reading the
/// file, and the cost of being wrong is an unconfirmed executable.
fn clear_confirmed_configured_profiles(state: &mut State) {
    state.configuration.confirmed_config_profiles.clear();
}

/// Re-resolves D8's profile from whatever the store now holds — called
/// after a reload applies anything, so `default_profile` never describes
/// a document that is no longer current.
fn resolve_configured_default_profile(state: &mut State) {
    let resolved = state.configuration.store.as_ref().and_then(|store| {
        let document = store.current();
        document.agent.default_profile.as_ref().and_then(|id| {
            document
                .agent
                .profiles
                .get(id)
                .map(|configured| tekstide_core::config::to_ai_cli_profile(id, configured))
        })
    });
    state.configuration.default_profile = resolved;
}

/// RFC-045 PR-045-C, D5 and D4's reload half: `Ctrl+Alt+C`'s handler.
///
/// **RFC-023's asymmetry, applied where the surface finally exists.** A
/// reload holds every security-sensitive change back (`ConfigStore::
/// reload` cannot know which are safe to release). Here each one's
/// direction decides:
///
/// - **Reduce** — tightening — applies immediately and records
///   `_reduce`. RFC-023 is explicit that this direction needs no
///   deliberate act, and `record_sensitive_config_policy_reduce`'s own
///   actor is `AppPolicy`/`PolicyEngine` rather than `User`/`TrustedUi`
///   for exactly that reason.
/// - **Increase** — weakening — waits for [`ModalContent::
///   ConfigurationReload`]'s confirmation.
///
/// Diagnostics and warnings land on D1's board line, unchanged: this
/// replaces the whole `ConfigurationState` report, so a file that was
/// broken and is now fixed stops complaining.
fn reload_configuration(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    reload_configuration_now(state, true);
}

/// The reload itself, without the modal guard: `Ctrl+Alt+C`'s own work. **RFC-083 T3:** the theme
/// picker calls this with its modal taken out of `state.modal`, so what `Enter` does after it writes
/// `base` is this exact reload, not a second one. `true` when the file was read and applied (when
/// `ask_about_increases` is set, a confirmation for a security-sensitive increase may then be open in
/// `state.modal`); `false` when there is no store or the file could not be read, and what was in force
/// stays.
///
/// **`ask_about_increases` is `false` for the picker only (review 763, round 2).** A weakening the
/// file holds back was held back by the reload the file's bytes came from, which asked and was
/// declined, and the picker's write changes `base` alone. Asking again would read as the theme change
/// weakening a security setting. So the increases stay held back, unasked, exactly as they were, and
/// `Ctrl+Alt+C` still asks.
fn reload_configuration_now(state: &mut State, ask_about_increases: bool) -> bool {
    let reloaded = reload_configuration_applying(state, ask_about_increases);
    if reloaded {
        // RFC-083 T4, slice C: what the file now says may be `"system"`, resolved with the latest answer.
        system_theme::remember(state);
    }
    reloaded
}

fn reload_configuration_applying(state: &mut State, ask_about_increases: bool) -> bool {
    let Some(store) = state.configuration.store.as_mut() else {
        return false;
    };
    let outcome = match store.reload() {
        Ok(outcome) => outcome,
        Err(diagnostic) => {
            // The file is now invalid. `reload` left `current` entirely
            // untouched, so what is in force is what was in force
            // before. Recorded as a reload's problem, so the board says
            // "the settings from before stay in force" and not the
            // startup line's "defaults in force", which would be untrue.
            state.configuration.diagnostic = Some(ConfigurationProblem {
                diagnostic,
                when: ConfigurationProblemWhen::AtReload,
            });
            state.configuration.warnings = Vec::new();
            state.configuration.fallbacks = Vec::new();
            return false;
        }
    };
    state.configuration.diagnostic = None;
    state.configuration.warnings = outcome.warnings;
    state.configuration.fallbacks = outcome.fallbacks;
    // RFC-083 T4: the file was read with the latest answer (the store has it, held back or not), so
    // that is the answer in force now.
    state.configuration.system_theme.applied = state.configuration.system_theme.latest;
    // RFC-054 D8: the chords apply live. `reload` already replaced the store's
    // keybindings (a safe field); the policy in force is rebuilt from them,
    // through the same resolution that keeps `Reserved` reserved.
    state.configuration.keybinding_policy = keybinding_policy_for(store);
    // ...and so do the colours, sizes and family (PR-054-B). The view reads
    // `state.theme` every frame, and the UI font is process-global (iced offers
    // no way to change its default font once running), so both are set here.
    let theme = appearance_in_force(
        store,
        &mut state.configuration.fallbacks,
        crate::theme::installed_family,
    );
    state.configuration.theme = theme;
    state.theme = theme;
    // RFC-055 D7: `explorer.show_ignored` applies live, to projects that are
    // already open.
    apply_show_ignored(&mut state.app_shell, store.current().explorer.show_ignored);
    // ...and the scrollback, on panes that already hold output as well as on
    // ones launched later (PR-054-C, D7/D8).
    let scrollback = store.current().terminal.scrollback_lines();
    for pane in &mut state.terminal_panes {
        pane.set_scrollback_lines(scrollback);
    }
    crate::theme::set_ui_font(theme.font());

    let current = store.current().clone();
    let mut increases = Vec::new();
    let mut reduced = Vec::new();
    for field in outcome.pending_security_sensitive_changes {
        match tekstide_core::config::direction(field, &current, &outcome.candidate) {
            tekstide_core::config::SecuritySensitiveDirection::Reduce => {
                store.apply_security_sensitive_field(field, &outcome.candidate);
                reduced.push(field);
            }
            tekstide_core::config::SecuritySensitiveDirection::Increase => increases.push(field),
        }
    }

    if reduced.contains(&tekstide_core::config::SecuritySensitiveField::AgentProfiles) {
        clear_confirmed_configured_profiles(state);
    }
    if !reduced.is_empty() {
        resolve_configured_default_profile(state);
        // RFC-082 slice A: removing `[mimlys]` tightens and applies at once, and stops following
        // every task.
        mimlys::sync_configuration(state);
        if let Some(mut audit_store) =
            open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
        {
            tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
                .record_sensitive_config_policy_reduce();
        }
    }

    if increases.is_empty() {
        // Nothing needs an act, so nothing is held: a reload that only
        // tightened, or changed nothing sensitive at all, is finished.
        state.configuration.pending_reload = None;
        return true;
    }
    if !ask_about_increases {
        // Held back, as the reload leaves them, and not asked about; `pending_reload` is as it was.
        return true;
    }

    state.configuration.pending_reload = Some(PendingConfigurationReload {
        candidate: outcome.candidate,
        fields: increases,
    });
    state.modal = Some(ModalContent::ConfigurationReload(
        ConfigurationReloadConfirmModal {
            // Defaults to declining, the same property every
            // consequential dialog in this crate has.
            focus: ConfiguredProfileButton::Cancel,
        },
    ));
    true
}

fn apply_workspace_trust_grant(state: &mut State, modal: &TrustGrantModal) {
    // RFC-081 work order, 742 round 4: **the grant takes effect whether or not
    // it can be recorded** (RFC-047 D4: unrecorded, not refused), and an
    // unrecorded grant lasts for this session only. "Recorded" means the
    // `Applied` grant row was written.
    let Some(trust_before) = state
        .app_shell
        .state()
        .project(&modal.project_id)
        .map(|project| project.trust_state())
    else {
        return;
    };
    // A new grant starts from nothing: an earlier session-only mark does not
    // survive a recorded one.
    state.session_only_trust.remove(&modal.project_id);
    let recorded =
        match open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health) {
            Some(mut audit_store) => {
                let mut audit = tekstide_core::audit::AuditCoordinator::new(
                    &mut audit_store,
                    &mut state.audit_health,
                );
                state
                    .app_shell
                    .state_mut()
                    .project_mut(&modal.project_id)
                    .is_some_and(|project| {
                        audit.grant_project_trust(project).audit_status
                            == tekstide_core::audit::AuditObservationStatus::Persisted
                    })
            }
            None => {
                if let Some(project) = state.app_shell.state_mut().project_mut(&modal.project_id) {
                    tekstide_core::audit::grant_project_trust_without_a_store(project);
                }
                false
            }
        };
    if !recorded {
        state
            .session_only_trust
            .insert(modal.project_id.clone(), trust_before);
    }
    persist_recent_project_entry(state, &modal.project_id, UnsavedProjectChange::GrantTrust);
    // Review 776: the *"isn't trusted yet"* refusal (review 774, F15) is no longer cleared here.
    // `notices::remove_ended` removes it after this message, for the project that was granted and
    // for no other.
}

/// RFC-081 work order, 742 round 2: the four changes to a project's saved
/// entry that a person makes in Trust Settings, named so that the line telling
/// them one was **not saved** can say which, and what the next start will do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum UnsavedProjectChange {
    GrantTrust,
    /// 742 round 4: the grant took effect for this session but could not be
    /// **recorded**, so the saved entry does not say `Trusted`.
    GrantNotRecorded,
    RevokeTrust,
    DeclineCapture,
    AllowCapture,
}

/// The unsaved changes of one project: at most one of each kind.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct UnsavedProjectChanges {
    trust: Option<UnsavedProjectChange>,
    capture: Option<UnsavedProjectChange>,
}

impl UnsavedProjectChanges {
    fn slot(&mut self, change: UnsavedProjectChange) -> &mut Option<UnsavedProjectChange> {
        if change.is_about_trust() {
            &mut self.trust
        } else {
            &mut self.capture
        }
    }
}

impl UnsavedProjectChange {
    /// The catalog key of the line for this change (`en.ftl`).
    fn catalog_key(self) -> &'static str {
        match self {
            Self::GrantTrust => "trust-settings-grant-not-saved",
            Self::GrantNotRecorded => "trust-settings-grant-not-recorded",
            Self::RevokeTrust => "trust-settings-revoke-not-saved",
            Self::DeclineCapture => "trust-settings-capture-decline-not-saved",
            Self::AllowCapture => "trust-settings-capture-allow-not-saved",
        }
    }

    /// Whether the line belongs under the trust control (`true`) or under the
    /// capture control (`false`).
    fn is_about_trust(self) -> bool {
        matches!(
            self,
            Self::GrantTrust | Self::GrantNotRecorded | Self::RevokeTrust
        )
    }

    /// Whether the change **took effect in the session**: a line about a change
    /// that did not happen would be false. (Since 742 round 4 a grant always
    /// takes effect; this still guards a project that closed, or a change a
    /// later one undid.)
    fn took_effect(self, project: &tekstide_core::project::ProjectSession) -> bool {
        match self {
            Self::GrantTrust | Self::GrantNotRecorded => {
                project.trust_state() == tekstide_core::project::WorkspaceTrust::Trusted
            }
            Self::RevokeTrust => {
                project.trust_state() != tekstide_core::project::WorkspaceTrust::Trusted
            }
            Self::DeclineCapture => project.transcript_capture_declined(),
            Self::AllowCapture => !project.transcript_capture_declined(),
        }
    }
}

/// RFC-081 work order, 742: **a change to a project's saved entry reaches the
/// file the next start restores from** -- a trust grant or revoke, and (round
/// 2) the capture setting. Until 742 the recent-projects list was written once,
/// at boot, so a project granted trust during a session was written down as
/// Restricted at the *next* boot's start and came back Restricted, against the
/// grant dialog's own promise ("this session and every session after"); and
/// the "Decline Future Capture" choice, a privacy setting, was forgotten at
/// every restart.
///
/// It writes **only that project's entry** (`save_project_entry`), read-merged
/// against the file as it is now, so a second running instance's grants and
/// projects are not undone by this session's older list. It saves whatever the
/// project's state **is** after the change, with one exception (742 round 4):
/// **the file says `Trusted` only after a recorded grant**, so a project
/// trusted for this session only (`session_only_trust`) is written with the
/// trust it had before the grant, whatever change caused the save.
///
/// A save that fails never undoes the change: the session stays as granted,
/// revoked, declined or allowed. **The user is told** (`unsaved_project_changes`,
/// shown on Trust Settings) whenever the entry was not written -- no store,
/// `Withheld`, or an error -- and a later successful save of the entry clears
/// the line. An error is also reported on stderr, the same place `boot()`
/// reports its own recent-projects write.
fn persist_recent_project_entry(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
    change: UnsavedProjectChange,
) {
    let Some(mut record) = state.app_shell.state().recent_project_record(project_id) else {
        return;
    };
    // 742 round 4: **the file says `Trusted` only after a recorded grant.** A
    // project trusted for this session only is written with the trust it had
    // before the grant (and the capture choice as it is now), whatever change
    // caused this save.
    let session_only = state
        .session_only_trust
        .get(project_id)
        .copied()
        .filter(|_| record.trust_state == tekstide_core::project::WorkspaceTrust::Trusted);
    if let Some(before) = session_only {
        record.trust_state = before;
    }
    let written = match state.recent_project_store.as_ref() {
        None => false,
        Some(store) => match store.save_project_entry(record) {
            Ok(tekstide_core::project::recent::RecentProjectSave::Written { .. }) => true,
            Ok(tekstide_core::project::recent::RecentProjectSave::Withheld) => false,
            Err(error) => {
                eprintln!(
                    "tekstide: could not save this project's settings for the next start: {error}"
                );
                false
            }
        },
    };
    let took_effect = state
        .app_shell
        .state()
        .project(project_id)
        .is_some_and(|project| change.took_effect(project));
    if written {
        // The entry written carries both settings, so nothing is unsaved.
        state.unsaved_project_changes.remove(project_id);
    } else if took_effect {
        *state
            .unsaved_project_changes
            .entry(project_id.clone())
            .or_default()
            .slot(change) = Some(change);
    }
    // Neither: nothing was written and nothing changed, so a line about an
    // earlier unsaved change is still true and stays.
    if session_only.is_some() {
        // Whether or not the entry was written, the next start opens this
        // project as it was before the grant. This line says so and replaces the
        // not-saved line, which says the same thing for a different reason.
        state
            .unsaved_project_changes
            .entry(project_id.clone())
            .or_default()
            .trust = Some(UnsavedProjectChange::GrantNotRecorded);
    }
}

/// RFC-081 work order, 742 rounds 2 and 3: the lines Trust Settings shows for
/// the active project's unsaved changes: the trust line and the capture line,
/// each the latest of its kind, each text exactly as the catalog has it.
fn trust_settings_unsaved_lines(state: &State) -> (Option<String>, Option<String>) {
    let Some(project) = state.app_shell.state().active_project() else {
        return (None, None);
    };
    let unsaved = state
        .unsaved_project_changes
        .get(project.id())
        .copied()
        .unwrap_or_default();
    let line = |change: Option<UnsavedProjectChange>| {
        change.map(|change| state.catalog.get(change.catalog_key()))
    };
    (line(unsaved.trust), line(unsaved.capture))
}

/// RFC-032: `Message::RevokeWorkspaceTrust`'s handler -- the direct,
/// undialogued path `what-the-trust-dialog-must-say.md` §5 requires for
/// revocation, reached from the same `TrustSettings` surface granting is
/// (comparable navigation depth; the *action* itself is deliberately
/// simpler than granting's two-deliberate-acts dialog, since revoking is
/// the safe direction). `AuditCoordinator::revoke_project_trust`'s first
/// production caller.
fn revoke_workspace_trust(state: &mut State) {
    // RFC-040 PR-040-B: see `reopen_recent_project`'s own doc. Unlike
    // `open_trust_grant_dialog`/`open_transcript_purge_dialog` above,
    // this handler never had a modal guard before -- it does not open a
    // dialog of its own, so the pre-existing "never replace an open
    // modal" reasoning never applied to it, even though the same
    // mouse-exclusivity requirement now does.
    if state.modal.is_some() {
        return;
    }
    let Some(project_id) = state
        .app_shell
        .state()
        .active_project()
        .map(|project| project.id().clone())
    else {
        return;
    };
    // The project is about to be `Revoked`; a session-only mark would only
    // misdescribe it. The saved entry then says what the project is.
    state.session_only_trust.remove(&project_id);
    // RFC-081 work order, 742 round 3: **a revoke always takes effect.** Until
    // now this returned when the audit store would not open, so the button did
    // nothing and the session, the saved list and the next start all kept the
    // trust the user had taken away (since 0.10.0). RFC-047 D4: a broken audit
    // store makes an action unrecorded, not refused -- most of all taking trust
    // away. The open failure is still recorded on `audit_health` by the open.
    match open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health) {
        Some(mut audit_store) => {
            let mut audit = tekstide_core::audit::AuditCoordinator::new(
                &mut audit_store,
                &mut state.audit_health,
            );
            if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
                let _ = audit.revoke_project_trust(project);
            }
        }
        None => {
            if let Some(project) = state.app_shell.state_mut().project_mut(&project_id) {
                tekstide_core::audit::revoke_project_trust_without_a_store(project);
            }
        }
    }
    persist_recent_project_entry(state, &project_id, UnsavedProjectChange::RevokeTrust);
}

/// RFC-033 PR-033-B: `Message::ToggleTranscriptCaptureDeclined`'s
/// handler. No audit store, unlike `revoke_workspace_trust` right
/// above -- `ProjectSession::set_transcript_capture_declined`'s own doc
/// comment states why: the task breakdown names no audit producer for
/// this toggle, only for `transcript_purge` (PR-033-D), and this is the
/// safe direction the same way revocation is.
fn toggle_transcript_capture_declined(state: &mut State) {
    // RFC-040 PR-040-B: see `revoke_workspace_trust`'s own doc, right
    // above -- the same "never had a modal guard because it never
    // opened a dialog" gap. RFC-040 PR-040-D: kept alongside `update`'s
    // own new central guard, not replaced by it -- see
    // `click_message_kind`'s own doc for why (this function is also
    // reachable from `handle_trust_settings_key`'s own `Space` case,
    // which that classification cannot single out from any other
    // `RoutedInput::Surface` message).
    if state.modal.is_some() {
        return;
    }
    let Some(project_id) = state
        .app_shell
        .state()
        .active_project()
        .map(|project| project.id().clone())
    else {
        return;
    };
    let Some(project) = state.app_shell.state_mut().project_mut(&project_id) else {
        return;
    };
    let declined = project.transcript_capture_declined();
    project.set_transcript_capture_declined(!declined);
    // RFC-081 work order, 742 round 2: a privacy setting that was forgotten at
    // every restart (since 0.12.0). Saved the same way a trust change is.
    persist_recent_project_entry(
        state,
        &project_id,
        if declined {
            UnsavedProjectChange::AllowCapture
        } else {
            UnsavedProjectChange::DeclineCapture
        },
    );
}

/// RFC-033 PR-033-C: `TranscriptLocalDataSummary`'s first real caller on
/// this surface (the task breakdown's own description of the gap:
/// "exists and has no caller"). Built from
/// [`tekstide_core::project::ProjectSession::real_retained_transcript_bytes`]
/// / [`tekstide_core::app::AppState::app_wide_retained_transcript_bytes`],
/// **not** `ProjectSession::transcript_local_data_summary` -- that
/// method's own doc comment explains why its `byte_count`-based sum is
/// stale for every real run today, and this surface is read by a user
/// deciding whether to purge, the one place that staleness cannot be
/// silently inherited. `app_retained_bytes`'s own doc states its
/// "currently open projects only" limitation; that limitation
/// propagates into `budget_pressure` here (an app-wide figure computed
/// from an incomplete sum), but `project_retained_bytes` (now real,
/// on-disk bytes) and `project_transcript_count` are exact for the
/// project passed in -- its own `transcripts` list is the complete,
/// authoritative record of which transcripts exist, not a scan of
/// anything that could be missing entries.
/// RFC-030 PR-030-B, review 410 ruling 2 and 4: the Git-evaluation
/// trigger, called from every project-open call site (alongside
/// `verify_restored_trust`/`apply_configured_project_settings`/
/// `load_earlier_transcripts_for_opened_project` -- there is still no
/// single point every newly-opened project passes through, the same
/// reason those three are each their own call at every site) and again
/// from [`apply_agent_terminal_outcome_and_record`] whenever a managed
/// process belonging to the project ends. Only sets the project's own
/// in-flight flag (`ProjectSession::begin_git_summary_refresh`); the
/// actual background read is spawned by `subscription()`
/// (`git_summary_subscription`) on the next rebuild, for every project
/// the flag is true on. A project that has already closed by the time
/// this runs (should not happen at any of today's call sites, but no
/// call site here can prove it never will) is a silent no-op, not an
/// error -- `project_mut` returning `None` is exactly what "nothing to
/// refresh" looks like.
pub(crate) fn trigger_git_summary_refresh(
    app_shell: &mut ApplicationShell,
    project_id: &tekstide_core::project::ProjectId,
) {
    if let Some(project) = app_shell.state_mut().project_mut(project_id) {
        project.begin_git_summary_refresh();
    }
}

/// RFC-050 PR-050-B: what every GUI project-open path does once a project is
/// newly added — load the transcripts earlier runs left for it, then refresh
/// the app-wide figure. Before this, a session knew only transcripts launched
/// since it opened, so purge and the figures missed every earlier run
/// (`0.12.0` through `0.18.0`).
fn load_earlier_transcripts_for_opened_project(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
) {
    load_earlier_transcripts(&mut state.app_shell, project_id);
    refresh_transcript_disk_usage(state);
    // RFC-049 D2, the project-open trigger. **After the load, never before**:
    // before it, this session knows only the transcripts it launched itself, so
    // the cleanup would measure a project's bytes as a fraction of what it
    // really holds — and expire nothing that an earlier run left, which is the
    // whole point of running it here.
    run_transcript_retention_cleanup(state, project_id);
}

/// The load alone, shared with `main.rs`'s command-line open, which runs
/// before `State` exists. The state root comes from
/// [`resolve_agent_run_state_dir`], the split the launch uses, so a test
/// build cannot reach the real state root (RFC-050 §5). It is resolved, not
/// created: a project opened before any run has nothing to load.
pub(crate) fn load_earlier_transcripts(
    app_shell: &mut ApplicationShell,
    project_id: &tekstide_core::project::ProjectId,
) {
    let Some(state_root) = resolve_agent_run_state_dir() else {
        return;
    };
    if let Some(project) = app_shell.state_mut().project_mut(project_id) {
        let _ = project.load_transcripts_from_disk(&state_root);
    }
}

/// RFC-056 PR-056-B, D9: brings every open project's run records up to date.
/// Failures are retried on the next pass, and a run with no run directory
/// gets no record (`RunRecordWrite::NoRunDirectory`).
pub(crate) fn persist_agent_run_records(app_shell: &mut ApplicationShell) {
    let ids = app_shell
        .state()
        .projects()
        .iter()
        .filter(|project| !project.agent_runs().is_empty())
        .map(|project| project.id().clone())
        .collect::<Vec<_>>();
    for id in ids {
        if let Some(project) = app_shell.state_mut().project_mut(&id) {
            let _ = project.persist_agent_run_records();
        }
    }
}

/// RFC-027 PR-027-B, D2/D7/D9: one pass over every open project's own open documents.
/// A dirty document's own record is written (or, D9, refused and named); a clean one's
/// stale record (saved, or undone back to clean) is removed -- `remove_recovery_record`'s
/// own "missing is not an error" means a document that never had one costs one syscall
/// attempt, not a conditional.
pub(crate) fn persist_recovery_records(state: &mut State) {
    state.recovery_persist_refusals = recovery_pass(state).refusals;
}

/// What one pass over every open document's recovery record did (RFC-081 D4 step 1 reads the
/// paths; the periodic tick reads the refusals).
struct RecoveryPass {
    /// `false` when the state directory could not be found: nothing could be written.
    state_root_available: bool,
    refusals: Vec<tekstide_core::recovery::RecoveryPersistRefusal>,
    /// The documents whose record was refused or failed, as absolute paths (the project's root and
    /// the document's path in it).
    refused_paths: Vec<std::path::PathBuf>,
    /// Every document with unsaved changes, as absolute paths.
    dirty_paths: Vec<std::path::PathBuf>,
}

fn recovery_pass(state: &State) -> RecoveryPass {
    let state_root = open_real_recovery_state_root();
    let limits = tekstide_core::recovery::RecoveryRetentionLimits::default_limits();
    let mut refusals = Vec::new();
    let mut refused_paths = Vec::new();
    let mut dirty_paths = Vec::new();

    for project in state.app_shell.state().projects() {
        let project_id = project.id();
        let project_root = project.canonical_root_path();
        let records: Vec<_> = project
            .content_workspace()
            .open_documents()
            .map(|document| {
                let relative_path = document
                    .target()
                    .selected_relative_path
                    .display()
                    .to_string();
                (
                    relative_path,
                    document.is_dirty(),
                    state_root.as_ref().map(|_| recovery_record_for(document)),
                )
            })
            .collect();
        for (relative_path, dirty, record) in records {
            let absolute_path = project_root.join(&relative_path);
            if dirty {
                dirty_paths.push(absolute_path.clone());
            }
            let (Some(root_dir), Some(record)) = (state_root.as_ref(), record) else {
                continue;
            };
            if dirty {
                let result = tekstide_core::recovery::write_recovery_record(
                    root_dir,
                    project_id.as_str(),
                    &record,
                    limits,
                );
                if let Err(error) = result {
                    refusals.push(tekstide_core::recovery::RecoveryPersistRefusal {
                        relative_path,
                        reason: error.into(),
                    });
                    refused_paths.push(absolute_path);
                }
            } else {
                let _ = tekstide_core::recovery::remove_recovery_record(
                    root_dir,
                    project_id.as_str(),
                    std::path::Path::new(&relative_path),
                );
            }
        }
    }
    RecoveryPass {
        state_root_available: state_root.is_some(),
        refusals,
        refused_paths,
        dirty_paths,
    }
}

/// RFC-027 D11, measurement 6: a project's own recovery records go the moment the
/// project closes -- every one of its documents has just stopped being open, the same
/// "its own reason ended" principle D11 states for a saved or recovered buffer. Shares
/// `purge_project_recovery_records` with the explicit Trust Settings purge (D14: one
/// removal path, two triggers) rather than a second one. Best-effort: a project closing
/// successfully must never be undone by a recovery-record removal failing, the same
/// "closing is what already happened" reasoning `state.project_watches.remove` beside it
/// already follows without checking a result either.
fn remove_project_recovery_records_best_effort(project_id: &tekstide_core::project::ProjectId) {
    let Some(state_root) = open_real_recovery_state_root() else {
        return;
    };
    let _ =
        tekstide_core::recovery::purge_project_recovery_records(&state_root, project_id.as_str());
}

/// RFC-027 D2: the buffer's own text, cursor, viewport and the `FileSnapshot` it was
/// opened against -- never the undo/redo stacks (D3; the *offer*, PR-027-C's own job,
/// is what must say a recovered buffer comes back without them).
fn recovery_record_for(
    document: &tekstide_core::content::TextDocument,
) -> tekstide_core::recovery::RecoveryRecord {
    let cursor = document.cursor();
    let viewport = document.viewport();
    let snapshot = document.last_known_snapshot();
    tekstide_core::recovery::RecoveryRecord {
        version: tekstide_core::recovery::RECOVERY_RECORD_VERSION,
        relative_path: document
            .target()
            .selected_relative_path
            .display()
            .to_string(),
        text: document.text().to_owned(),
        cursor_line: cursor.line,
        cursor_column: cursor.column,
        viewport_first_visible_line: viewport.first_visible_line,
        viewport_first_visible_column: viewport.first_visible_column,
        snapshot: tekstide_core::recovery::RecoveryFileSnapshot::from_system_time(
            &snapshot.canonical_path,
            snapshot.modified_at,
            snapshot.len,
        ),
    }
}

/// RFC-027 PR-027-C: `Enter`/a row click's own real handler -- recovers the highlighted
/// item into the open set, makes it visible the same way every other file-open path
/// already does (see `ProjectSession::recover_text_document`'s own doc for why that
/// chain, not a copy of its mode-switching logic, is what this calls), and records what
/// happened on the row itself rather than closing the modal (there is more than one row
/// here, and D4 means every row is its own decision). Already-recovered rows
/// (`outcome.is_some()`) are a no-op: a second `Enter` must not attempt a second recovery
/// against a path already in the open set.
fn recover_highlighted_offer_item(state: &mut State, modal: &mut RecoveryOfferModal) {
    let Some(item) = modal.items.get_mut(modal.highlight) else {
        return;
    };
    if item.outcome.is_some() {
        return;
    }

    let relative_path = item.relative_path.clone();
    let recovered = tekstide_core::content::RecoveredBufferInit {
        text: item.record.text.clone(),
        cursor: tekstide_core::content::TextCursor {
            line: item.record.cursor_line,
            column: item.record.cursor_column,
        },
        viewport: tekstide_core::content::TextViewport {
            first_visible_line: item.record.viewport_first_visible_line,
            first_visible_column: item.record.viewport_first_visible_column,
        },
        recorded_modified_at: item.record.snapshot.modified_at(),
        recorded_len: item.record.snapshot.len,
    };

    let Some(project) = state.app_shell.state_mut().project_mut(&modal.project_id) else {
        return;
    };
    item.outcome = Some(
        match project.recover_text_document(&relative_path, recovered) {
            Ok(()) => {
                // D11: recovering is one of the three triggers that removes a record --
                // immediately, not left for the next persist tick to find a document that no
                // longer needs one.
                if let Some(state_root) = open_real_recovery_state_root() {
                    let _ = tekstide_core::recovery::remove_recovery_record(
                        &state_root,
                        modal.project_id.as_str(),
                        &relative_path,
                    );
                }
                // Visible the moment it is accepted -- the same route every other
                // file-activation path already uses.
                let _ = project.open_text_document(&relative_path);
                // `open_text_document`'s own dedup switch (the path this just took, since
                // `recover_text_document` already placed the entry in the open set) sets
                // `ProjectContentStatus` to a plain `Opened` unconditionally -- it has no
                // reason to know about an individual document's own `Conflict`/`Dirty`
                // state, because every *other* caller of that switch is activating a
                // document nothing just found divergent. This call is what actually
                // re-derives `Conflict`/`ExternalDeleted` through the existing machinery
                // (`refresh_document_by_canonical_path`'s own mapping) -- the real reason
                // `TextDocument::recover` deliberately leaves `last_known_snapshot` unable
                // to match a fresh read when the file was changed or gone (see that
                // constructor's own doc): this refresh is what reads that mismatch back.
                let _ = project.refresh_active_text_document();
                let is_conflict = project
                    .content_workspace()
                    .open_documents()
                    .find(|document| document.target().selected_relative_path == relative_path)
                    .is_some_and(|document| {
                        document.state() == tekstide_core::content::TextDocumentState::Conflict
                    });
                if is_conflict {
                    RecoveryOfferOutcome::RecoveredAsConflict
                } else {
                    RecoveryOfferOutcome::Recovered
                }
            }
            Err(tekstide_core::project::ProjectContentError::RecoveryPathAlreadyOpen {
                ..
            }) => RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::AlreadyOpen),
            Err(tekstide_core::project::ProjectContentError::OpenSetAtLimit { .. }) => {
                RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::OpenSetAtLimit)
            }
            Err(_) => RecoveryOfferOutcome::Refused(RecoveryOfferRefusalReason::Other),
        },
    );
}

/// RFC-027 PR-027-C, Amendment 1: the offer's own trigger is the presence of recovery
/// records for this project -- never the crash marker (D1's own marker-based detection
/// plays no gating role here; see review 489's own restatement of Amendment 1). A clean
/// window close removes the marker and leaves the records, and quitting with unsaved work
/// is unguarded today, so "records, no marker" is the ordinary case this exists for, not
/// a bug. Called at every point a project becomes newly open this session -- the same
/// per-call-site duplication `trigger_git_summary_refresh`/
/// `load_earlier_transcripts_for_opened_project` already use, for the reason
/// `verify_restored_trust`'s own doc gives: there is no single point every newly-opened
/// project passes through (except the CLI-argument path -- see
/// [`offer_recovery_for_open_projects`] for that one).
///
/// Guarded by `state.modal.is_some()`, the same discipline every other modal-opening
/// function in this file already applies -- a project add can land while a different
/// modal is already open (`reopen_recent_project`'s own doc explains why), and this is
/// not the call that should win that collision silently.
fn offer_recovery_for_opened_project(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
) {
    if state.modal.is_some() {
        return;
    }
    let Some(state_root) = open_real_recovery_state_root() else {
        return;
    };
    let records =
        tekstide_core::recovery::read_project_recovery_records(&state_root, project_id.as_str());
    if records.is_empty() {
        return;
    }
    let Some(project) = state.app_shell.state().project(project_id) else {
        return;
    };
    let project_display_name = project.display_name().to_owned();
    let items = records
        .into_iter()
        .map(|(_, record)| RecoveryOfferItem {
            relative_path: std::path::PathBuf::from(&record.relative_path),
            record,
            outcome: None,
        })
        .collect();
    state.modal = Some(ModalContent::RecoveryOffer(RecoveryOfferModal {
        project_id: project_id.clone(),
        project_display_name,
        items,
        highlight: 0,
    }));
}

/// RFC-027 PR-027-C, RFC-049 D2's own shape: the CLI-argument path opens its project
/// before `State` exists, so (like `run_transcript_retention_for_open_projects`/
/// `reconcile_project_watches_for_open_projects` beside it) the offer for one of those
/// projects runs once here, inside the constructor, rather than at a `main.rs` call site a
/// future edit could delete with nothing noticing. Offers at most one project's own
/// records -- the first (in open order) that has any -- since only one modal can be open
/// at a time; a second crashed project opened the same way is offered the next time it is
/// reopened, exactly as any declined offer already is (nothing about declining, or never
/// being reached this run, removes its records).
fn offer_recovery_for_open_projects(state: &mut State) {
    let ids: Vec<_> = state
        .app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect();
    for id in ids {
        if state.modal.is_some() {
            return;
        }
        offer_recovery_for_opened_project(state, &id);
    }
}

/// Bytes under all of `transcripts/`, claimed by the open and recent projects.
fn transcript_disk_usage_for(
    app_shell: &ApplicationShell,
) -> tekstide_core::transcript::TranscriptDiskUsage {
    let Some(state_root) = resolve_agent_run_state_dir() else {
        return tekstide_core::transcript::TranscriptDiskUsage::default();
    };
    let app = app_shell.state();
    let mut claimed = app
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect::<Vec<_>>();
    claimed.extend(
        app.recent_projects()
            .iter()
            .map(|restored| restored.recent_project.project_id.clone()),
    );
    tekstide_core::transcript::scan_transcript_disk_usage(&state_root, &claimed)
}

fn refresh_transcript_disk_usage(state: &mut State) {
    state.transcript_disk_usage = transcript_disk_usage_for(&state.app_shell);
}

/// RFC-049 D2: **one of the two moments retention runs** — this one, plus the
/// agent-run launch preflight. There is no timer, no watcher and no idle sweep,
/// and D2 makes that a decision rather than an omission: a user can predict
/// both moments, and neither happens while they are not looking.
///
/// **The app-wide figure is scanned fresh here, never read from the cache**
/// (RFC-050, response 393). `state.transcript_disk_usage` is refreshed at boot,
/// at each load and after each purge, so at a launch it is already behind every
/// byte written since — and a cleanup that decides on a stale figure either
/// deletes what it need not or leaves a budget it was asked to relieve.
/// `transcript_disk_usage_for` performs the scan; the cached field is only
/// written, at the end, from that same scan.
///
/// Best-effort audit (§4, and RFC-047 D4's rule): a cleanup that already
/// deleted bytes is not undone by an audit store that cannot be opened.
fn run_transcript_retention_cleanup(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
) -> Option<tekstide_core::project::TranscriptRetentionCleanup> {
    let limits = configured_retention_limits(&state.configuration);
    let now = tekstide_core::domain::DomainTimestamp::now_utc();
    let app_wide_bytes = transcript_disk_usage_for(&state.app_shell).total_bytes;

    let cleanup = {
        let project = state.app_shell.state_mut().project_mut(project_id)?;
        // What this project holds is subtracted from the app-wide total, so the
        // remainder is what *other* projects hold — which is the figure
        // `apply_transcript_retention` asks for, and the one it must not
        // relieve by deleting another project's transcripts.
        let other_projects_bytes =
            app_wide_bytes.saturating_sub(project.real_retained_transcript_bytes());
        project.apply_transcript_retention(limits, other_projects_bytes, &now)
    };

    // §4 again, one layer out: a cleanup with nothing to record does not even
    // **open** the audit store. The triggers are every project open and every
    // launch, and opening a store that cannot be opened degrades audit health —
    // so an unconditional open here would make "the policy looked and did
    // nothing" enough to mark a session degraded. Found by an existing test,
    // once the trigger moved into `State::new`.
    if (cleanup.removed_anything() || cleanup.a_deletion_failed())
        && let Some(mut audit_store) =
            open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
    {
        tekstide_core::audit::AuditCoordinator::new(&mut audit_store, &mut state.audit_health)
            .record_transcript_policy_cleanup(project_id.clone(), &cleanup);
    }

    refresh_transcript_disk_usage(state);
    state.transcript_cleanup_notice = TranscriptCleanupNotice::from_cleanup(&cleanup);
    Some(cleanup)
}

/// RFC-048 §4 and D5: **the one place production applies an agent run's terminal
/// outcome.** It applies the outcome and records the ending together, so a later
/// call site cannot take the first half and forget the second — the failure this
/// project has already shipped twice, at the adapter launch site (response 390)
/// and the command-line project open (response 397), and fixed both times by
/// removing the choice rather than adding a test.
///
/// The coordinator does both when this session has the launch's identity and a
/// store to write to. Otherwise the outcome is still applied — a termination is
/// never refused for want of a trail (D4/§3) — and nothing is recorded, which is
/// correct: without a `Started` phase for that operation id the store would
/// refuse a `Terminated` one anyway (D6).
fn apply_agent_terminal_outcome_and_record(
    state: &mut State,
    project_id: &tekstide_core::project::ProjectId,
    agent_run_id: &tekstide_core::domain::AgentRunId,
    terminal_id: &TerminalId,
    outcome: &tekstide_core::runtime::terminal::TerminationOutcome,
    audit_store: &mut Option<tekstide_core::audit::AuditStore>,
) {
    // RFC-030 PR-030-B, review 410 ruling 2: a managed process belonging
    // to this project has just ended -- the moment the application
    // itself knows Git state may have changed since the last read.
    // Unconditional, ahead of either branch below: it applies regardless
    // of whether an audit record could be written, the same "a
    // termination is never refused for want of a trail" reasoning RFC-048
    // already applies to the outcome itself.
    trigger_git_summary_refresh(&mut state.app_shell, project_id);

    let identity = state.audited_agent_runs.get(agent_run_id).cloned();
    if let Some(identity) = identity
        && let Some(store) = audit_store.as_mut()
    {
        let health = &mut state.audit_health;
        if let Some(project) = state.app_shell.state_mut().project_mut(project_id) {
            let _ = tekstide_core::audit::AuditCoordinator::new(store, health)
                .apply_agent_terminal_outcome(project, &identity, outcome);
            return;
        }
    }
    let _ = state
        .app_shell
        .state_mut()
        .apply_agent_terminal_outcome_for_project(project_id, agent_run_id, terminal_id, outcome);
}

/// RFC-026 D1, the project-open trigger for every project already open when `State` is built.
/// Mirrors [`run_transcript_retention_for_open_projects`]: a command-line project reaches this
/// type with its project open, so its root is watched from the start.
fn reconcile_project_watches_for_open_projects(state: &mut State) {
    let open_projects = state
        .app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect::<Vec<_>>();
    for project_id in open_projects {
        reconcile_project_watch(state, &project_id);
    }
}

/// RFC-049 D2: the open trigger for every project that is **already open when
/// `State` is built** — which is how a command-line open arrives, since
/// `main.rs` opens it before this type exists and so never reaches the GUI's
/// `Added` arm.
///
/// Found by the live walkthrough rather than by a test: a two-month-old
/// transcript survived a command-line open, because the only trigger was in the
/// GUI path. The same shape RFC-050 needed for loading, one layer further on.
fn run_transcript_retention_for_open_projects(state: &mut State) {
    let open_projects = state
        .app_shell
        .state()
        .projects()
        .iter()
        .map(|project| project.id().clone())
        .collect::<Vec<_>>();
    for project_id in open_projects {
        run_transcript_retention_cleanup(state, &project_id);
    }
}

/// RFC-049, response 385: **what a policy removal tells the user.** The audit
/// record alone is not disclosure — nobody reads the audit store — and B marks
/// and purges in one pass, so nothing is ever visibly `Expired` either.
///
/// `None` whenever the last cleanup removed nothing and failed at nothing: a
/// standing "the policy looked and did nothing" line is how a surface stops
/// being read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct TranscriptCleanupNotice {
    removed_transcripts: u64,
    removed_bytes: u64,
    /// Reported separately, because the remedies differ (response 385): a file
    /// that could not be deleted can be looked at, and it goes on stopping the
    /// budget pass at every trigger until it is.
    a_deletion_failed: bool,
}

impl TranscriptCleanupNotice {
    fn from_cleanup(cleanup: &tekstide_core::project::TranscriptRetentionCleanup) -> Option<Self> {
        if !cleanup.removed_anything() && !cleanup.a_deletion_failed() {
            return None;
        }
        Some(Self {
            removed_transcripts: cleanup.expired.purged_transcripts
                + cleanup.budget.purged_transcripts,
            removed_bytes: cleanup.expired.bytes_removed + cleanup.budget.bytes_removed,
            a_deletion_failed: cleanup.a_deletion_failed(),
        })
    }
}

/// The containment watch's product decision (`release-checklist.md`,
/// 2026-11-18): the one user-facing surface for a project close that
/// could not confirm every live terminal session it tried to empty was
/// actually empty afterward. See [`State::containment_notice`]'s own
/// doc for why this is app-level rather than project-scoped, and
/// [`TerminalSessionConfirmation`] for the three-way distinction that
/// decides when this is raised.
///
/// **Carries no data on purpose** (containment-watch decision's own
/// constraints): no pids, no command names -- process-table text is
/// untrusted input (`text_safety`'s whole remit), and the fact needs
/// none of it, only that it happened. A marker, not yet a struct with
/// fields nothing fills, the same shape a future count (if one is ever
/// added) would extend rather than replace.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ContainmentNotice;

fn transcript_local_data_summary_for(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
) -> tekstide_core::transcript::TranscriptLocalDataSummary {
    // RFC-050: the app-wide figure covers all of `transcripts/`, closed
    // projects included (D5), from the cache refreshed at load and purge.
    // The count is of transcripts, not of the tombstones purge leaves (§4).
    let app_retained_bytes = state.transcript_disk_usage.total_bytes;
    let retained_transcripts = project
        .transcripts()
        .iter()
        .filter(|transcript| !transcript.is_tombstone())
        .count() as u64;
    tekstide_core::transcript::TranscriptLocalDataSummary::new(
        project.real_retained_transcript_bytes(),
        app_retained_bytes,
        retained_transcripts,
        // RFC-049 D5: the limits in force, not the compiled defaults. See
        // `configured_retention_limits` for why no test can observe this.
        configured_retention_limits(&state.configuration),
    )
}

/// RFC-049 D5 and §5: the retention limits **in force for this session** —
/// `agent_run_default()` with `max_age_days` replaced by the configured value.
///
/// Only `max_age_days` moves, because the file has no key for any other bound
/// (RFC-045 D3′ withdrew `max_agent_transcript_mb_per_run` with the rest).
/// Building the whole struct from a document that knows one field is how the
/// other three would silently acquire this function's opinion of them.
///
/// **One function for both readers.** The launch already replaced this field;
/// the local-data summary still passed the compiled defaults, so since `0.18.0`
/// a user who configured a retention value saw pressure computed against a
/// limit they did not set. Two call sites deriving the same limits separately
/// is how they came to disagree.
///
/// **D5 is implemented and unobservable through the summary** (request 387):
/// `TranscriptLocalDataSummary::budget_pressure` compares only the three byte
/// budgets, none of which is configurable, so no configured value can change
/// anything the summary reports. The fix is still correct — the summary now
/// takes the governing limits, so it stays right when a budget does become
/// configurable — and it is stated here rather than dressed in a test that
/// would be asserting the compiled constants instead.
fn configured_retention_limits(
    configuration: &ConfigurationState,
) -> tekstide_core::transcript::TranscriptRetentionLimits {
    let mut limits = tekstide_core::transcript::TranscriptRetentionLimits::agent_run_default();
    limits.max_age_days = configuration.transcript_retention_days();
    limits
}

/// RFC-033 PR-033-C: `Message::OpenTranscriptPurgeDialog`'s handler --
/// the same "never replace an open modal" rule `open_trust_grant_dialog`
/// checks first, for the same reason. Captures the active project's
/// current retained-transcript count/bytes at open time
/// (`TranscriptPurgeModal`'s own doc explains why), and defaults focus
/// to `Cancel` -- `what-purge-must-remove.md`'s own required framing:
/// deleting is irreversible, so the safe default is not deleting.
fn open_transcript_purge_dialog(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    // RFC-050 PR-050-B: the dialog counts only what purge will delete —
    // neither tombstones nor a found file still being written (response 388).
    // RFC-056 D2, review 438: **runs**, and the bytes of their transcripts and
    // their records — what will go, and never less. Trust Settings' own figure
    // counts transcripts only and says so.
    let (run_count, run_bytes) = project.purgeable_run_data();
    state.modal = Some(ModalContent::TranscriptPurge(TranscriptPurgeModal {
        project_id: project.id().clone(),
        transcript_count: run_count,
        retained_bytes: run_bytes,
        still_being_written: project.transcripts_still_being_written_count(),
        running_run_transcripts: project.purgeable_transcripts_of_running_runs_count(),
        focus: TranscriptPurgeButton::Cancel,
    }));
}

/// RFC-033 PR-033-D, response 279's required fix: `ModalActivate`'s
/// handler when a purge-confirmation dialog's focus is on `Purge` --
/// the real deletion, through `AuditCoordinator::purge_project_transcripts`
/// when the audit store is available, and through
/// `ProjectSession::purge_project_transcripts` directly when it is not
/// (PR-033-C's own original wiring, for that one path). Re-resolves the
/// project by `modal.project_id` rather than assuming the active
/// project is unchanged, the same defensive-lookup shape
/// `apply_workspace_trust_grant`/`revoke_workspace_trust` already use.
///
/// **The purge itself is never gated on the audit store opening.**
/// Response 279 corrected an earlier version of this function that
/// treated `open_real_audit_store` failing as a silent no-op for the
/// whole action, mirroring `revoke_workspace_trust`'s own precedent.
/// That precedent does not transfer: "this cannot be undone" (the
/// confirmation's own wording) describes the *deletion*, not the
/// record, so refusing to delete when the record can't be written does
/// not weaken that promise -- it leaves it unfulfilled, silently, after
/// the user deliberately moved focus off `Cancel` and activated twice.
/// There is also no accountability property being protected here the
/// way there might be for a third-party-facing record: these are the
/// user's own local transcripts and the audit store is local too --
/// anyone able to prevent the store opening could delete the
/// transcripts directly anyway, so refusing the deletion buys nothing
/// and costs the user the thing they asked for. `revoke_workspace_trust`'s
/// own refusal is milder for a reason that does not apply here: trust
/// state is rendered on the same surface, so a silently-failed revoke
/// at least leaves a visible, contradicting "Trusted" label -- deleted
/// bytes have no equivalent tell either way. Not this function's place
/// to fix that one; recorded here only so the asymmetry is not mistaken
/// for a rule.
///
/// **Recording the purge, once the store is open, stays best-effort**
/// (`AuditCoordinator::purge_project_transcripts`'s own
/// `append_observation`) for the same reason as before: the deletion
/// has already happened on the real filesystem by the time the record
/// is built, so a transient write failure for the record alone cannot
/// and does not roll the deletion back. This function now treats
/// "store did not open" and "store opened but the one write failed" as
/// the same case from the deletion's point of view -- delete regardless,
/// record only if and however well the store currently allows.
fn apply_transcript_purge(state: &mut State, modal: &TranscriptPurgeModal) {
    match open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health) {
        Some(mut audit_store) => {
            let mut audit = tekstide_core::audit::AuditCoordinator::new(
                &mut audit_store,
                &mut state.audit_health,
            );
            if let Some(project) = state.app_shell.state_mut().project_mut(&modal.project_id) {
                let _ = audit.purge_project_transcripts(project);
            }
        }
        None => {
            if let Some(project) = state.app_shell.state_mut().project_mut(&modal.project_id) {
                let _ = project.purge_project_transcripts();
            }
        }
    }
    refresh_transcript_disk_usage(state);
    // RFC-027 D14: extends this same purge rather than a second entry point -- a
    // recovery record belongs to the project the same way a transcript does, and this is
    // where a user already goes to make a project's stored data go.
    if let Some(state_root) = open_real_recovery_state_root() {
        let _ = tekstide_core::recovery::purge_project_recovery_records(
            &state_root,
            modal.project_id.as_str(),
        );
    }
}

/// RFC-022 PR-022-E: a compile-time literal symbol for `RiskLevel`, the
/// same `trusted_symbol` division of labour every other symbol-driven
/// Fluent lookup in this file uses -- the words live in `en.ftl`'s
/// `approval-dialog-risk` select expression, not here. `RiskLevel` is
/// Tekstide's own classification output (`approval::risk::classify`).
fn risk_level_symbol(level: tekstide_core::domain::RiskLevel) -> &'static str {
    use tekstide_core::domain::RiskLevel;
    match level {
        RiskLevel::Low => "low",
        RiskLevel::Medium => "medium",
        RiskLevel::High => "high",
        RiskLevel::Destructive => "destructive",
    }
}

/// RFC-022 PR-022-E: the dialog body's escaping, per response 221's
/// corrected split.
///
/// **`display_command` is isolation-wrapped, not re-escaped.**
/// `ApprovalRequest.display_command` is already escaped by the model
/// (`approval::coordinator::display_argv`/`display_entry`, RFC-021
/// response 114/115's own ten-probe suite) -- `quote_untrusted` here
/// only adds the bidi isolation wrap a value needs to embed safely in
/// trusted chrome. Running `escape_untrusted_chars` again on an
/// already-escaped string is a proven no-op: it acts only on control and
/// format characters, and none survive in `display_command` (they were
/// already replaced with `<U+XXXX>` marker text, itself plain ASCII).
/// This is cited, not re-proven -- re-testing it here would test
/// RFC-021, not this slice.
///
/// **`cwd` is escaped here, for the first time.** It arrives on
/// `ApprovalRequest` raw, straight from the adapter's proposal
/// (`domain/approval.rs`) -- response 221 identified it as the actual
/// live attack surface `what-the-dialog-must-not-lie-about.md` §1
/// originally (and wrongly) named `argv` for: a user reads the command
/// carefully but skims the directory to confirm context, which is
/// exactly what a rendering attack targets.
///
/// `environment_summary` is checked and found, not rendered: it is
/// `ApprovalRequest`'s third field response 221 asked about, and it has
/// no writer anywhere in this codebase (`ApprovalRequest::pending` sets
/// it to `None` and nothing since RFC-021 has ever set it to `Some`) --
/// nothing adapter-derived is in it today, so there is nothing to
/// escape or to render.
pub(crate) fn approval_dialog_body(
    catalog: &Catalog,
    request: &tekstide_core::domain::ApprovalRequest,
) -> String {
    let command = tekstide_core::text_safety::quote_untrusted(&request.display_command);
    let cwd = tekstide_core::text_safety::quote_untrusted(&request.cwd.display().to_string());
    catalog.get_with_args(
        "approval-dialog-body",
        &CatalogArgs::new()
            .untrusted("command", &command)
            .untrusted("cwd", &cwd)
            .trusted_symbol("risk", risk_level_symbol(request.risk_level)),
    )
}

/// Called from `view()` as of response 220/227's "the arrival model" --
/// `ModalContent::Approval`'s own render arm.
fn approval_dialog_view<'a>(state: &'a State, dialog: &'a ApprovalDialog) -> Element<'a, Message> {
    // RFC-040 PR-040-B: unlike every other dialog's `button_line`,
    // neither button here is `ModalDismiss`-equivalent (RFC-022
    // PR-022-E: both focus positions are real decisions), so both take
    // their own click message.
    let button_line = |target: ApprovalDialogButton, label_key: &str, on_press: Message| {
        let marker = if dialog.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("approval-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(approval_dialog_body(&state.catalog, &dialog.request))
            .size(state.theme.font_size_body())
            .into(),
        // what-the-dialog-must-not-lie-about.md §2: "the highest-consequence
        // sentence in this RFC" -- rendered as its own line, not folded
        // into the body text above, so it cannot be missed by a reader
        // skimming for the command and cwd alone.
        text(state.catalog.get("approval-dialog-cooperative-notice"))
            .size(state.theme.font_size_body())
            .into(),
        button_line(
            ApprovalDialogButton::ApproveOnce,
            "approval-dialog-approve",
            Message::ApprovalApproveOncePressed,
        )
        .into(),
        button_line(
            ApprovalDialogButton::Reject,
            "approval-dialog-reject",
            Message::ApprovalRejectPressed,
        )
        .into(),
        text(state.catalog.get("approval-dialog-hint"))
            .size(state.theme.font_size_status())
            .into(),
    ];
    let mut lines = lines;
    let mut footer = 3;
    if dialog.not_recorded {
        // Review 774, U11: above the buttons, pinned with them, so it cannot scroll out of sight.
        lines.insert(
            lines.len() - 3,
            text(state.catalog.get("approval-dialog-not-recorded"))
                .size(state.theme.font_size_body())
                .into(),
        );
        footer = 4;
    }

    modal_dialog_box_split(state, lines, footer)
}

/// Response 233: `ProjectOpenSurface::ApprovalHistory`'s real content --
/// every retained `ApprovalRequest` for the active project, decided and
/// expired included (response 231: the constraint is *visibly*
/// unanswerable, and a live-only view would have nothing to be visibly
/// anything). Both non-optional disclosures (retention limit,
/// classifier limitation) render above the list, always, not only when
/// the list is non-empty -- a user who has never seen an expired entry
/// yet still needs to know risk level is inferred, not guaranteed.
///
/// **No bulk approval, no multi-select** (RFC-022's own explicit
/// constraint): each still-live entry gets its own, individual open
/// control; nothing here selects more than one at a time or exposes a
/// "decide all" action of any kind.
/// **Review 771: the trust control has the keyboard whenever the main area does**, and says so
/// with the same `> ` marker a dialog's focused button carries (`trust_grant_dialog_view`), so
/// state is never colour alone. `Tab` reaches it: it moves the shell's focus around its zones
/// (tab strip, sidebar, main area), and with the main area focused on this surface,
/// `handle_trust_settings_key`'s `Enter` has always activated this control -- which nothing on
/// screen said, so only a pointer found it. No dialog being open is the other half: with one in
/// front, the keys go to the dialog (`terminal_with_the_keyboard`'s own reasoning).
fn trust_settings_trust_control_has_focus(state: &State) -> bool {
    state.modal.is_none() && state.focus == FocusZone::MainArea
}

/// The label of "Grant Trust…" (or "Revoke Trust"), with the focus marker when
/// [`trust_settings_trust_control_has_focus`].
fn trust_settings_trust_button_label(state: &State, is_trusted: bool) -> String {
    let label = state.catalog.get(if is_trusted {
        "trust-settings-revoke-button"
    } else {
        "trust-settings-grant-button"
    });
    let marker = if trust_settings_trust_control_has_focus(state) {
        "> "
    } else {
        "  "
    };
    format!("{marker}{label}")
}

/// RFC-032: `ProjectOpenSurface::TrustSettings`'s real view -- the
/// active project's current trust state, and the one control that
/// actually changes it: "Grant" (opens the confirmation dialog) when not
/// `Trusted`, "Revoke" (direct, no dialog) when it is. Never both at
/// once -- there is nothing to grant while already trusted, and nothing
/// to revoke while not.
fn trust_settings_view(state: &State) -> Element<'_, Message> {
    let Some(project) = state.app_shell.state().active_project() else {
        // Unreachable while routed to `ActiveProjectWorkspace`, the same
        // "fail visible, not panic" fallback every other surface here
        // uses for this case.
        return text(state.catalog.get("trust-settings-empty"))
            .size(state.theme.font_size_body())
            .into();
    };

    let trust_state = project.trust_state();
    let is_trusted = trust_state == tekstide_core::project::WorkspaceTrust::Trusted;

    let mut lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("trust-settings-heading"))
            .size(state.theme.font_size_heading())
            .into(),
        text(state.catalog.get_with_args(
            "trust-settings-current-state",
            &CatalogArgs::new().trusted_symbol("state", trust_state_symbol(trust_state)),
        ))
        .size(state.theme.font_size_body())
        .into(),
    ];

    if is_trusted {
        lines.push(
            crate::theme::button(
                state.theme,
                text(trust_settings_trust_button_label(state, true))
                    .size(state.theme.font_size_body()),
            )
            .on_press(Message::RevokeWorkspaceTrust)
            .into(),
        );
    } else {
        lines.push(
            crate::theme::button(
                state.theme,
                text(trust_settings_trust_button_label(state, false))
                    .size(state.theme.font_size_body()),
            )
            .on_press(Message::OpenTrustGrantDialog)
            .into(),
        );
    }
    // RFC-081 work order, 742 round 2: the latest change that did not reach
    // the file, under the control it belongs to.
    let (unsaved_trust_line, unsaved_capture_line) = trust_settings_unsaved_lines(state);
    if let Some(line) = unsaved_trust_line {
        lines.push(text(line).size(state.theme.font_size_body()).into());
    }

    // RFC-033 PR-033-B: always rendered, regardless of `is_trusted` --
    // unlike the trust action above, capture is a per-project
    // preference independent of trust state, not something that only
    // makes sense in one of two mutually exclusive states.
    // `capture_declined_symbol`'s own doc comment explains why this
    // reuses `trusted_symbol` despite the name.
    let capture_declined = project.transcript_capture_declined();
    lines.push(
        text(state.catalog.get_with_args(
            "trust-settings-capture-current-state",
            &CatalogArgs::new().trusted_symbol("state", capture_declined_symbol(capture_declined)),
        ))
        .size(state.theme.font_size_body())
        .into(),
    );
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get(if capture_declined {
                "trust-settings-capture-allow-button"
            } else {
                "trust-settings-capture-decline-button"
            }))
            .size(state.theme.font_size_body()),
        )
        .on_press(Message::ToggleTranscriptCaptureDeclined)
        .into(),
    );
    if let Some(line) = unsaved_capture_line {
        lines.push(text(line).size(state.theme.font_size_body()).into());
    }

    // RFC-033 PR-033-C: `transcript_local_data_summary`'s real caller --
    // a user deciding whether to purge needs to see what is retained
    // first, per the task breakdown. Always rendered, the same
    // "independent of trust state" reasoning the capture row above
    // already applies -- what is retained does not depend on whether
    // the project is currently trusted.
    let summary = transcript_local_data_summary_for(state, project);
    lines.push(
        text(
            state.catalog.get_with_args(
                "trust-settings-retained-transcripts",
                &CatalogArgs::new()
                    .number("count", summary.project_transcript_count)
                    .number("bytes", summary.project_retained_bytes),
            ),
        )
        .size(state.theme.font_size_body())
        .into(),
    );
    // RFC-027 D10: a second line, not folded into the one above -- two different
    // content types collapsed into one count would itself be the §4.1 pattern this
    // project's own review history keeps finding, a number describing something
    // adjacent to what it names.
    if let Some(state_root) = open_real_recovery_state_root() {
        let (recovery_count, recovery_bytes) =
            tekstide_core::recovery::project_recovery_record_bytes(
                &state_root,
                project.id().as_str(),
            );
        lines.push(
            text(
                state.catalog.get_with_args(
                    "trust-settings-retained-recovery-records",
                    &CatalogArgs::new()
                        .number("count", recovery_count)
                        .number("bytes", recovery_bytes),
                ),
            )
            .size(state.theme.font_size_body())
            .into(),
        );
    }
    if let Some(line) = trust_settings_unclaimed_transcripts_line(state) {
        lines.push(text(line).size(state.theme.font_size_body()).into());
    }
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("trust-settings-purge-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenTranscriptPurgeDialog)
        .into(),
    );

    // RFC-047 PR-047-C, D4: rendered immediately above the still-live
    // launch button below -- before the click, not after -- and only
    // while `AuditHealth::status()` is `Degraded`. `agent_run_launch_
    // audit_notice` returns `Option<String>` rather than an `Element`
    // so presence/absence and wording are asserted directly in tests,
    // the same reason `project_board_audit_lines` (D3) returns
    // `Vec<String>` instead of rendering itself.
    if let Some(notice) = agent_run_launch_audit_notice(state) {
        lines.push(text(notice).size(state.theme.font_size_body()).into());
    }
    // RFC-049 D4′ (response 397): the same place, before the same click.
    if let Some(notice) = agent_run_launch_transcript_budget_notice(state, project) {
        lines.push(text(notice).size(state.theme.font_size_body()).into());
    }

    // RFC-040 PR-040-C, D2: "agent run where a trusted project's
    // actions live" -- three more real buttons, always rendered
    // regardless of trust state. `LaunchAgentRunButtonPressed` reuses
    // the exact real-refusal path `Ctrl+Alt+A` already has when
    // untrusted (see `launch_agent_run_in_active_project`'s own doc);
    // the report and history buttons have no precondition of their own
    // to gate on -- each surface's own empty state (RFC-020, RFC-022
    // PR-022-E) already handles "nothing yet" honestly.
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("trust-settings-launch-agent-run-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::LaunchAgentRunButtonPressed)
        .into(),
    );
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("trust-settings-agent-run-report-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenCurrentAgentRunDetailButtonPressed)
        .into(),
    );
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("trust-settings-approval-history-button"))
                .size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenApprovalHistoryButtonPressed)
        .into(),
    );
    // RFC-020, the change review surface: the fourth report-style button
    // hosted here, same reasoning as the other three -- "where a trusted
    // project's actions live." Always shown, same "the surface's own
    // empty state handles nothing-yet honestly" reasoning
    // `OpenCurrentAgentRunDetailButtonPressed`/`OpenApprovalHistoryButtonPressed`
    // already established, not hidden pending a real change set.
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("change-review-open-button")).size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenDiffReviewButtonPressed)
        .into(),
    );
    // RFC-082 slice A: the fifth, for the same reason. Always shown: the surface it opens says
    // *mimlys is not set up* when `[mimlys]` is absent, and opening it runs nothing.
    lines.push(
        crate::theme::button(
            state.theme,
            text(state.catalog.get("mimlys-heading")).size(state.theme.font_size_body()),
        )
        .on_press(Message::OpenMimlysButtonPressed)
        .into(),
    );

    column(lines).spacing(12).into()
}

/// RFC-033 PR-033-B: a compile-time literal symbol for the capture
/// opt-out, the same `trusted_symbol` division of labour
/// `trust_state_symbol`/`risk_level_symbol` already use -- the words
/// live in `en.ftl`'s `trust-settings-capture-current-state` select
/// expression, not here.
fn capture_declined_symbol(declined: bool) -> &'static str {
    if declined { "declined" } else { "enabled" }
}

/// A compile-time literal symbol for `WorkspaceTrust`, the same
/// `trusted_symbol` division of labour `risk_level_symbol` already uses
/// -- the words live in `en.ftl`'s `trust-settings-current-state` select
/// expression, not here.
fn trust_state_symbol(trust: tekstide_core::project::WorkspaceTrust) -> &'static str {
    use tekstide_core::project::WorkspaceTrust;
    match trust {
        WorkspaceTrust::Unknown => "unknown",
        WorkspaceTrust::Restricted => "restricted",
        WorkspaceTrust::Trusted => "trusted",
        WorkspaceTrust::Revoked => "revoked",
    }
}

/// RFC-053 D8: the catalog keys Approval History renders **before** its
/// entries, in order. Caveats follow content: the retention and
/// risk-classification notices are caveats *about entries*, so a surface
/// with no entries says it is empty and stops -- two paragraphs of
/// caveats above "nothing here" was the defect. Factored out so the order
/// is directly testable rather than read off an `Element` tree.
pub(crate) fn approval_history_leading_keys(has_entries: bool) -> Vec<&'static str> {
    if has_entries {
        vec![
            "approval-history-heading",
            "approval-history-retention-notice",
            "approval-history-classifier-notice",
        ]
    } else {
        vec!["approval-history-heading", "approval-history-empty"]
    }
}

fn approval_history_view(state: &State) -> Element<'_, Message> {
    let Some(project) = state.app_shell.state().active_project() else {
        // Unreachable while routed to `ActiveProjectWorkspace` (core
        // guards every transition into this route on an active project
        // existing) -- the same "fail visible, not panic" fallback
        // `main_area_key`'s own doc comment already establishes for the
        // analogous case in `content_mode_editor_view`.
        return text(state.catalog.get("approval-history-empty"))
            .size(state.theme.font_size_body())
            .into();
    };

    let requests = project.approval_requests();
    let mut lines: Vec<Element<'_, Message>> = approval_history_leading_keys(!requests.is_empty())
        .iter()
        .map(|key| {
            let size = if *key == "approval-history-heading" {
                state.theme.font_size_heading()
            } else if *key == "approval-history-empty" {
                state.theme.font_size_body()
            } else {
                state.theme.font_size_status()
            };
            text(state.catalog.get(key)).size(size).into()
        })
        .collect();

    if !requests.is_empty() {
        let highlight = state.approval_history_highlight.min(requests.len() - 1);
        for (index, request) in requests.iter().enumerate() {
            let is_expired = project.expired_approval_ids().contains(&request.id);
            lines.push(approval_history_entry_view(
                state,
                request,
                is_expired,
                index == highlight,
            ));
        }
    }

    scrollable(column(lines).spacing(12))
        .style(crate::theme::scrollable_style(state.theme))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// One retained request's row. Live (`Pending`, not expired) entries
/// get a real control (`Message::OpenApprovalHistoryEntry`) opening the
/// same decision dialog `evaluate_promotion` would; every other state
/// is plain, unclickable text -- there is nothing left to decide about
/// an already-decided or expired entry, and offering a control that
/// cannot work is the same defect RFC-022 names for expiry itself
/// ("visibly unanswerable, not merely fail when acted on"). `highlighted`
/// marks the row `handle_approval_history_key`'s Up/Down currently sits
/// on, with the same `focus_marker` convention (`"> "`/`"  "`) every
/// other keyboard-navigable list and modal in this crate already uses --
/// a textual channel, not colour alone (`NFR-UX-002`).
fn approval_history_entry_view<'a>(
    state: &'a State,
    request: &'a tekstide_core::domain::ApprovalRequest,
    is_expired: bool,
    highlighted: bool,
) -> Element<'a, Message> {
    let body = text(format!(
        "{}{}",
        focus_marker(highlighted),
        approval_history_entry_body(&state.catalog, request, is_expired)
    ))
    .size(state.theme.font_size_status());
    let is_live = approval_request_is_live(request, is_expired);

    let content: Element<'_, Message> = if is_live {
        column![
            body,
            crate::theme::button(
                state.theme,
                text(state.catalog.get("approval-history-entry-open"))
                    .size(state.theme.font_size_status())
            )
            .on_press(Message::OpenApprovalHistoryEntry(request.id.clone())),
        ]
        .spacing(4)
        .into()
    } else {
        column![body].into()
    };

    container(content)
        .width(Length::Fill)
        .padding(8)
        .style(
            move |_base_theme: &crate::theme::AppTheme| container::Style {
                background: Some(Background::Color(state.theme.surface_elevated())),
                text_color: Some(state.theme.foreground()),
                border: Border {
                    color: state.theme.border_default(),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..container::Style::default()
            },
        )
        .into()
}

/// Factored out from [`approval_history_entry_view`] so the actual
/// rendered text (escaping, catalog selection) is directly testable
/// without going through `iced`'s `Element` tree -- the same shape
/// `approval_dialog_body`/`surface::board::row_lines` already use.
pub(crate) fn approval_history_entry_body(
    catalog: &Catalog,
    request: &tekstide_core::domain::ApprovalRequest,
    is_expired: bool,
) -> String {
    let command = tekstide_core::text_safety::quote_untrusted(&request.display_command);
    let cwd = tekstide_core::text_safety::quote_untrusted(&request.cwd.display().to_string());
    catalog.get_with_args(
        "approval-history-entry",
        &CatalogArgs::new()
            .untrusted("command", &command)
            .untrusted("cwd", &cwd)
            .trusted_symbol("risk", risk_level_symbol(request.risk_level))
            .trusted_symbol(
                "state",
                approval_history_entry_state_symbol(request, is_expired),
            ),
    )
}

/// A trusted, compile-time symbol for an entry's decision state.
/// `ApprovalDecision::Pending` alone cannot tell a user whether an
/// entry is still answerable, since RFC-022's own design keeps
/// `decision` at `Pending` even after the connection is gone ("expiry
/// is a connection property, not a decision outcome") -- `is_expired`
/// (from `ProjectSession::expired_approval_ids`) is what actually
/// distinguishes the two, the entire reason this surface exists.
fn approval_history_entry_state_symbol(
    request: &tekstide_core::domain::ApprovalRequest,
    is_expired: bool,
) -> &'static str {
    use tekstide_core::domain::ApprovalDecision;
    match request.decision {
        ApprovalDecision::Pending if is_expired => "expired",
        ApprovalDecision::Pending => "answerable",
        ApprovalDecision::ApprovedOnce => "approved",
        ApprovalDecision::Rejected => "rejected",
        ApprovalDecision::EditedAndApproved => "edited-and-approved",
    }
}

/// RFC-041 D1/D2 -- see `State::change_review_selection`'s own doc
/// comment for the reasoning; this is just the shape.
struct ChangeReviewSelection {
    change_set_id: tekstide_core::domain::ChangeSetId,
    relative_path: std::path::PathBuf,
    baseline: Option<tekstide_core::content::FileSnapshot>,
}

/// RFC-034 D1: the two opinions a user may record about a change set,
/// narrower than `tekstide_core::domain::ReviewState` on purpose --
/// see [`Message::ChangeReviewDecisionButtonPressed`]'s own doc for why
/// a GUI-layer type stands between the wire message and the wider
/// domain enum. [`Self::to_review_state`] is the one, explicit,
/// exhaustive conversion point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChangeReviewDecision {
    Accepted,
    Rejected,
}

impl ChangeReviewDecision {
    fn to_review_state(self) -> tekstide_core::domain::ReviewState {
        match self {
            Self::Accepted => tekstide_core::domain::ReviewState::Accepted,
            Self::Rejected => tekstide_core::domain::ReviewState::Rejected,
        }
    }
}

/// RFC-020, the change review surface (`change-review-surface.md`):
/// `ProjectOpenSurface::DiffReview`'s own real render arm. As of
/// RFC-034 no longer read-only: a change set's `review_state` can be
/// recorded here, in the same `pinned_middle` region as the state line
/// it updates. Renders
/// the most recent change set in the active project, the same
/// "most-recently-launched, no selector" answer `agent_run_detail_view`
/// already gives for the analogous question -- a selector is a second
/// surface with its own navigation decisions this slice is not for.
/// `ChangeSet::default_summary()` is the projection this whole slice was
/// unblocked by (`change-review-surface.md`'s own "the projection is
/// better placed than the RFC's age suggests"): the surface renders
/// distinctions core already makes, not new ones.
///
/// **RFC-041**: each shown file is now a real button (RFC-040's "one
/// setup, two routes" shape, converging with `handle_change_review_key`'s
/// own `Enter` case on [`select_change_review_file`]), and the currently
/// selected one renders its content preview beneath the list --
/// re-evaluated fresh on every call, per [`change_review_content_lines`]'s
/// own doc, never cached in `State`.
fn change_review_view(state: &State) -> Element<'_, Message> {
    let Some(project) = state.app_shell.state().active_project() else {
        // Unreachable while routed to `ActiveProjectWorkspace`, the same
        // "fail visible, not panic" fallback every other surface here
        // uses for this case.
        return text(state.catalog.get("change-review-empty"))
            .size(state.theme.font_size_body())
            .into();
    };
    let Some(change_set) = project.change_sets().last() else {
        return text(state.catalog.get("change-review-no-changes-yet"))
            .size(state.theme.font_size_body())
            .into();
    };
    let summary = change_set.default_summary();

    // RFC-042 D1, **amended** after response 331: the original decision
    // named "framing text" as what belongs in the fixed region, and
    // missed that the frame also held a *variable-length list* (the file
    // rows, up to `DEFAULT_CHANGESET_PATH_SUMMARY_LIMIT`) plus a
    // disclosure that itself wraps to several lines at a narrow width.
    // Pinning that whole mixed region made the label *unreachable*, not
    // merely scrollable-past, on a window shorter than the frame's own
    // (now content-dependent) height -- reproduced live and is the
    // opposite of D1's own purpose. **The amended rule: pin the claims,
    // scroll the lists.** `pinned_top`/`pinned_middle` hold only text
    // Tekstide wrote *about the whole surface* -- one line each,
    // independent of how many files changed or how long any one
    // disclosure wraps to. The file-row list gets its own scroll region,
    // exactly as content already has; a variable-length list never sits
    // in a pinned region.
    let pinned_top: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("change-review-heading"))
            .size(state.theme.font_size_heading())
            .into(),
        // The RFC's own required, non-optional disclosure -- rendered
        // unconditionally, every time this surface renders, not only
        // when a real limitation was actually hit. "Detected changes
        // only, not all changes... this is not a review, an approval,
        // or a claim that a change is safe."
        text(state.catalog.get("change-review-disclosure"))
            .size(state.theme.font_size_status())
            .into(),
        text(change_review_detection_status_line(
            &state.catalog,
            &summary,
        ))
        .size(state.theme.font_size_body())
        .into(),
        text(state.catalog.get_with_args(
            "change-review-file-count",
            &CatalogArgs::new().number("count", summary.changed_file_count as u64),
        ))
        .size(state.theme.font_size_body())
        .into(),
    ];

    let mut file_row_elements: Vec<Element<'_, Message>> = Vec::new();
    for (index, path) in summary.shown_changed_files.iter().enumerate() {
        // RFC-041 PR-041-B, `what-a-content-preview-must-not-claim.md`
        // ("reaching content needs a visible control, not only a
        // keystroke"): a real, clickable button per row -- RFC-040's
        // "one setup, two routes" shape, converging with
        // `handle_change_review_key`'s own `Enter` case on
        // `select_change_review_file`. The "> "/"  " highlight prefix
        // matches `board::highlighted_row_lines`' own convention, the
        // same shape every other keyboard-navigable list in this crate
        // already uses.
        let label = format!(
            "{}{}",
            if index == state.change_review_highlight {
                "> "
            } else {
                "  "
            },
            change_review_file_entry_line(&state.catalog, path)
        );
        file_row_elements.push(
            crate::theme::button(state.theme, text(label).size(state.theme.font_size_body()))
                .on_press(Message::ChangeReviewFileRowPressed(path.clone()))
                .into(),
        );
    }

    let mut pinned_middle: Vec<Element<'_, Message>> = Vec::new();
    // The **display** limit -- distinct from the detection-status line's
    // own **scan** limit above, per the RFC's own required distinction:
    // "a truncated scan is not 'nothing changed.'" Rendered only when
    // real, not as a permanent zero line.
    if let Some(omitted_line) = change_review_omitted_files_line(&state.catalog, &summary) {
        pinned_middle.push(
            text(omitted_line)
                .size(state.theme.font_size_status())
                .into(),
        );
    }
    // RFC-035 PR-035-B, corrected per review response 326: a *third*
    // truncation fact, distinct from both the scan-level one above
    // (`change-review-detection-status`'s own `partial` branch) and the
    // display-level one immediately above this comment.
    // `changed_files_omitted_by_detection` paths were never stored at
    // all -- `max_changed_paths` capped them before this `ChangeSet`
    // existed. Unlike `omitted_changed_file_count`, no larger display
    // limit will ever recover them, and the wording says so; collapsing
    // this into the recoverable count above is exactly the mistake this
    // project has now corrected in the model twice for this same shape
    // of distinction (scan vs. list) and once for this specific one
    // (recoverable vs. not).
    if let Some(detection_omitted_line) =
        change_review_detection_omitted_files_line(&state.catalog, &summary)
    {
        pinned_middle.push(
            text(detection_omitted_line)
                .size(state.theme.font_size_status())
                .into(),
        );
    }

    pinned_middle.push(
        text(change_review_state_line(&state.catalog, &summary))
            .size(state.theme.font_size_status())
            .into(),
    );

    // RFC-034 D1/D4: the decision controls, offered only from
    // `Unreviewed`/`PartiallyAccepted` -- withdrawn the moment a
    // decision is recorded (or a later change set supersedes this one),
    // so the review-state line above is the only thing left to say what
    // happened. `change_review_decision_panel` returns the resolved
    // disclosure text as plain strings -- the same "resolved string, not
    // the `Element` tree" split `ChangeReviewContentPreview` already
    // established for testability -- so the checklist's own required
    // ablation ("remove the sentence, a test fails") has something real
    // to fail: the loop below is a trivial, unconditional conversion
    // with nothing left to decide, so testing the panel's own `lines`
    // directly is testing exactly what reaches the screen.
    if let Some(panel) = change_review_decision_panel(state, project, change_set) {
        for line in panel.lines {
            pinned_middle.push(text(line).size(state.theme.font_size_status()).into());
        }
        pinned_middle.push(
            row![
                crate::theme::button(
                    state.theme,
                    text(state.catalog.get("change-review-accept-button"))
                        .size(state.theme.font_size_body())
                )
                .on_press(Message::ChangeReviewDecisionButtonPressed(
                    ChangeReviewDecision::Accepted
                )),
                crate::theme::button(
                    state.theme,
                    text(state.catalog.get("change-review-reject-button"))
                        .size(state.theme.font_size_body())
                )
                .on_press(Message::ChangeReviewDecisionButtonPressed(
                    ChangeReviewDecision::Rejected
                )),
            ]
            .spacing(8)
            .into(),
        );
    }

    // RFC-041 PR-041-B, restructured by RFC-042 PR-042-A/B: the content
    // preview for whichever row is currently selected, if any -- see
    // `change_review_content_lines`'s own doc for why this is
    // re-evaluated fresh on every render rather than read from anything
    // stored. Chrome (`heading`/`chrome`) joins `pinned_middle` in the
    // **fixed frame**; untrusted `content` renders separately, in its
    // own independently scrolling region (RFC-042 D1, amended) -- see
    // that decision's own words in `042-change-content-legibility.md`:
    // "a claim that qualifies content stays visible for as long as that
    // content is visible."
    let preview = change_review_content_lines(state, project, change_set);
    if let Some(heading) = &preview.heading {
        pinned_middle.push(
            text(heading.clone())
                .size(state.theme.font_size_heading())
                .into(),
        );
    }
    for chrome_line in &preview.chrome {
        pinned_middle.push(
            text(chrome_line.clone())
                .size(state.theme.font_size_body())
                .into(),
        );
    }

    // RFC-042 D2, visible half, closed per response 332 Required 3: the
    // only way to obtain an `Element` for a piece of untrusted file
    // content is `change_review_content::render_content_body`, and its
    // return value is always already inside the bordered container --
    // enforced by a real module boundary (`ChangeReviewContentLine`'s
    // own field and `as_str` are private to that module), not merely by
    // this function's own restraint. `change_review_view` cannot call
    // `.as_str()` on a content line under any name, extracted into any
    // helper, at any distance from this call site -- doing so is a
    // compile error, not a convention.
    let content_body = change_review_content::render_content_body(&preview.content, state.theme);

    assemble_change_review_layout(
        state.theme,
        pinned_top,
        file_row_elements,
        pinned_middle,
        content_body,
    )
}

/// RFC-042 D1, amended after response 331: three independent regions,
/// not two. `pinned_top`/`pinned_middle` are fixed-count text Tekstide
/// wrote about the whole surface -- their combined height cannot grow
/// with how many files changed or how much content was previewed.
/// `file_rows` (up to `DEFAULT_CHANGESET_PATH_SUMMARY_LIMIT`) and
/// `content` (whatever the selected file's own line count is) each get
/// their own, independent scroll region -- neither list can grow the
/// pinned regions' own height or push the other list's scroll region
/// off screen.
///
/// **Generic over `Renderer`**, deliberately, so
/// `change_review_layout_pins_fixed_regions_regardless_of_list_length`
/// (`shell/tests.rs`) can drive this exact function with `()` -- iced's
/// own headless test renderer (`iced_core::renderer::null`) -- and
/// compute a real `layout::Node` tree with no GPU or font backend
/// needed. Response 331 Required 2: "a guard on the property, not the
/// prose... the test must fail when the frame becomes scrollable, and
/// must not fail when the code is merely reformatted." A source-text
/// scan of `change_review_view`'s own body (this function's predecessor)
/// could not tell `scrollable(column![...])` from `scrollable(column(x))`
/// apart, and the reviewer defeated it by exactly that reformatting. This
/// function is called from exactly one production site
/// (`change_review_view`, with `Renderer = iced::Renderer` inferred from
/// its own concrete `Element<'_, Message>` context) -- there is nowhere
/// else a caller could pass `pinned_top`/`pinned_middle` into the wrong
/// slot, because the slots are separate parameters, not positions in a
/// shared `Vec` a future edit could reorder.
fn assemble_change_review_layout<'a, Renderer>(
    theme: Theme,
    pinned_top: Vec<Element<'a, Message, crate::theme::AppTheme, Renderer>>,
    file_rows: Vec<Element<'a, Message, crate::theme::AppTheme, Renderer>>,
    pinned_middle: Vec<Element<'a, Message, crate::theme::AppTheme, Renderer>>,
    content: Element<'a, Message, crate::theme::AppTheme, Renderer>,
) -> Element<'a, Message, crate::theme::AppTheme, Renderer>
where
    Renderer: iced::advanced::text::Renderer + 'a,
{
    iced::widget::column![
        iced::widget::column(pinned_top).spacing(8),
        iced::widget::scrollable(iced::widget::column(file_rows).spacing(8))
            .style(crate::theme::scrollable_style(theme))
            .width(Length::Fill)
            .height(Length::FillPortion(1)),
        iced::widget::column(pinned_middle).spacing(8),
        iced::widget::scrollable(content)
            .style(crate::theme::scrollable_style(theme))
            .width(Length::Fill)
            .height(Length::FillPortion(3)),
    ]
    .spacing(8)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// A compile-time literal symbol for `ChangeDetectionStatus`, the same
/// `trusted_symbol` division of labour `trust_state_symbol` already
/// uses -- the words live in `en.ftl`'s own select expression, not
/// here. `Partial`/`Failed` carry their own payload (`limit`/`reason`),
/// resolved separately below rather than folded into the symbol itself.
fn change_detection_status_symbol(
    status: tekstide_core::domain::ChangeDetectionStatus,
) -> &'static str {
    use tekstide_core::domain::ChangeDetectionStatus;
    match status {
        ChangeDetectionStatus::Complete => "complete",
        ChangeDetectionStatus::Unavailable => "unavailable",
        ChangeDetectionStatus::Unsupported => "unsupported",
        ChangeDetectionStatus::Partial { .. } => "partial",
        ChangeDetectionStatus::Failed { .. } => "failed",
    }
}

/// The same symbol split, for `ChangeDetectionFailureReason` -- only
/// ever read when `detection_status` is `Failed`, so its own resolved
/// text is a second lookup rather than a nested `select`, matching the
/// "one message, one lookup" convention `agent_run_detail_unavailable_key`
/// already established for a different enum.
fn change_detection_failure_reason_key(
    reason: tekstide_core::domain::ChangeDetectionFailureReason,
) -> &'static str {
    use tekstide_core::domain::ChangeDetectionFailureReason;
    match reason {
        ChangeDetectionFailureReason::CrossProjectBaseline => {
            "change-review-detection-failure-cross-project-baseline"
        }
        ChangeDetectionFailureReason::MetadataReadFailed => {
            "change-review-detection-failure-metadata-read-failed"
        }
        ChangeDetectionFailureReason::PathOutsideRoot => {
            "change-review-detection-failure-path-outside-root"
        }
        ChangeDetectionFailureReason::RootUnavailable => {
            "change-review-detection-failure-root-unavailable"
        }
    }
}

/// Factored out of [`change_review_view`] for the same testability
/// reason every other rendered-string helper in this module already
/// is -- the resolved text, not the `Element` tree. `$limit` is real
/// only for `Partial`; Fluent's own select ignores an unused variable
/// in every other branch, the same shape `agent-run-detail-window-full`/
/// `-partial` already rely on for their own unused args.
fn change_review_detection_status_line(
    catalog: &Catalog,
    summary: &tekstide_core::domain::ChangeSetSummary,
) -> String {
    use tekstide_core::domain::ChangeDetectionStatus;
    let limit = match summary.detection_status {
        ChangeDetectionStatus::Partial { limit } => limit,
        _ => 0,
    };
    let status_line = catalog.get_with_args(
        "change-review-detection-status",
        &CatalogArgs::new()
            .trusted_symbol(
                "status",
                change_detection_status_symbol(summary.detection_status),
            )
            .number("limit", limit as u64),
    );
    if let ChangeDetectionStatus::Failed { reason } = summary.detection_status {
        format!(
            "{status_line} ({})",
            catalog.get(change_detection_failure_reason_key(reason))
        )
    } else {
        status_line
    }
}

/// File paths are untrusted -- filesystem-derived, attacker-influenceable
/// -- escaped through `text_safety::quote_untrusted` before they ever
/// reach the catalog, the same discipline `surface::explorer::node_line`
/// already established for a real node name.
fn change_review_file_entry_line(catalog: &Catalog, path: &std::path::Path) -> String {
    let escaped = tekstide_core::text_safety::quote_untrusted(&path.display().to_string());
    catalog.get_with_args(
        "change-review-file-entry",
        &CatalogArgs::new().untrusted("path", &escaped),
    )
}

/// The **display**-level omission -- recoverable, since the paths still
/// exist in the underlying `ChangeSet`, merely past this summary's own
/// `path_limit`. `None` when there is nothing to say, the same
/// "rendered only when real, not as a permanent zero line" shape every
/// other conditional line on this surface uses.
fn change_review_omitted_files_line(
    catalog: &Catalog,
    summary: &tekstide_core::domain::ChangeSetSummary,
) -> Option<String> {
    if summary.omitted_changed_file_count == 0 {
        return None;
    }
    Some(catalog.get_with_args(
        "change-review-omitted-files",
        &CatalogArgs::new().number("count", summary.omitted_changed_file_count as u64),
    ))
}

/// The **detection**-level omission -- unrecoverable, since
/// `max_changed_paths` dropped these paths before the `ChangeSet` ever
/// existed. Review response 326: kept as its own line, its own function,
/// its own catalog key -- never merged with
/// [`change_review_omitted_files_line`]'s count, because a reader who
/// sees one merged number cannot tell which paths are a click away and
/// which are gone.
fn change_review_detection_omitted_files_line(
    catalog: &Catalog,
    summary: &tekstide_core::domain::ChangeSetSummary,
) -> Option<String> {
    if summary.changed_files_omitted_by_detection == 0 {
        return None;
    }
    Some(catalog.get_with_args(
        "change-review-detection-omitted-files",
        &CatalogArgs::new().number("count", summary.changed_files_omitted_by_detection as u64),
    ))
}

fn change_review_state_line(
    catalog: &Catalog,
    summary: &tekstide_core::domain::ChangeSetSummary,
) -> String {
    use tekstide_core::domain::ReviewState;
    let symbol = match summary.review_state {
        ReviewState::Unreviewed => "unreviewed",
        ReviewState::Accepted => "accepted",
        ReviewState::PartiallyAccepted => "partially-accepted",
        ReviewState::Rejected => "rejected",
        ReviewState::Superseded => "superseded",
    };
    catalog.get_with_args(
        "change-review-review-state",
        &CatalogArgs::new().trusted_symbol("state", symbol),
    )
}

/// RFC-020, the change review surface: `Message::OpenDiffReviewButtonPressed`'s
/// handler, and the same function the keyboard accelerator's
/// `RoutedInput::Shell` arm reaches through the generic `Some(command)`
/// branch -- the same "own function, guard added for the click" shape
/// `open_current_agent_run_detail`/`open_approval_history`/
/// `open_trust_settings` already established for the other three
/// `TrustSettings`-hosted buttons PR-040-C built.
fn open_diff_review(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state
        .app_shell
        .dispatch(AppCommand::OpenActiveProjectSurface(
            ProjectOpenSurface::DiffReview,
        ));
    ensure_explorer_scanned(state);
}

/// RFC-059 D7: `Message::OpenAuditViewButtonPressed`'s handler, and the
/// same function the keyboard accelerator's `RoutedInput::Shell` arm
/// reaches -- `AppCommand::OpenAuditView` needs real I/O alongside the
/// route change (the first page, from the real store), the same split
/// `launch_terminal_in_active_project` already uses for `LaunchTerminal`,
/// so this is special-cased in `update_message` rather than reached
/// through the generic `Some(command)` branch that plain `dispatch`
/// alone would be enough for.
fn open_audit_view(state: &mut State) {
    if state.modal.is_some() {
        return;
    }
    state.app_shell.dispatch(AppCommand::OpenAuditView);
    audit_view::open(state);
}

/// RFC-041 PR-041-B: `Message::ChangeReviewFileRowPressed`'s handler,
/// and the same function `handle_change_review_key`'s own `Enter` case
/// reaches -- the "one setup, two routes" shape [`open_diff_review`]
/// above already uses. Performs exactly one real content read, purely
/// to capture whatever `FileSnapshot` baseline it produces (or does
/// not) for [`ChangeReviewSelection::baseline`] to later check
/// staleness against (D2) -- the bytes this read produces are used for
/// nothing and dropped at the end of this function; `change_review_view`
/// reads fresh again on every render it actually needs content for. See
/// `State::change_review_selection`'s own doc for the full reasoning.
fn select_change_review_file(state: &mut State, relative_path: std::path::PathBuf) {
    let Some(project) = state.app_shell.state().active_project() else {
        return;
    };
    let Some(change_set) = project.change_sets().last() else {
        return;
    };
    let change_set_id = change_set.id.clone();
    let baseline = state
        .detected_changes_by_change_set
        .get(&change_set_id)
        .and_then(|detected| {
            let root = project.root_handle();
            tekstide_core::project::read_diff_content(
                detected,
                &root,
                &relative_path,
                tekstide_core::project::DiffPreviewPolicy::default(),
            )
            .ok()
        })
        .and_then(change_review_diff_content_baseline);
    state.change_review_selection = Some(ChangeReviewSelection {
        change_set_id,
        relative_path,
        baseline,
    });
}

/// `Deleted`/`NonFile` never resolved a real file to snapshot (see
/// `DiffContent`'s own doc comment) -- `None` for both, matching
/// exactly what `read_diff_content` itself would produce if asked
/// again for the same path.
fn change_review_diff_content_baseline(
    content: tekstide_core::project::DiffContent,
) -> Option<tekstide_core::content::FileSnapshot> {
    use tekstide_core::project::DiffContent;
    match content {
        DiffContent::Added { baseline, .. }
        | DiffContent::Modified { baseline, .. }
        | DiffContent::NonTextContent { baseline, .. } => Some(baseline),
        DiffContent::Deleted { .. } | DiffContent::NonFile { .. } => None,
    }
}

/// RFC-034 PR-034-B: `Message::ChangeReviewDecisionButtonPressed`'s
/// handler. Records the decision on the most recently created change
/// set -- the same "most-recently-launched, no selector" scoping
/// `change_review_view` itself already uses to decide which
/// `ChangeSet` this whole surface is about. D1's own legality table
/// (`can_transition_review_state`, `tekstide-core`) is the real gate;
/// this function does not re-decide legality -- it is the domain's own
/// job, the same "the domain owns legality, the GUI does not
/// duplicate it" precedent `select_change_review_file` already sets
/// for staleness. An illegal transition is reached only if this
/// surface's own D1/D4 rendering guard (`change_review_decision_controls_offered`)
/// has a bug, since the buttons are never rendered outside
/// `Unreviewed`/`PartiallyAccepted` -- refused silently by
/// `transition_change_set_review_state` rather than asserted against
/// here a second time.
fn record_change_review_decision(state: &mut State, decision: ChangeReviewDecision) {
    let Some(change_set_id) = state
        .app_shell
        .state()
        .active_project()
        .and_then(|project| project.change_sets().last())
        .map(|change_set| change_set.id.clone())
    else {
        return;
    };
    let _ = state
        .app_shell
        .state_mut()
        .transition_active_project_change_set_review_state(
            &change_set_id,
            decision.to_review_state(),
        );
}

/// RFC-034 D1/D4: whether the decision controls (and their own
/// disclosure sentence) render at all. Exactly `Unreviewed` and
/// `PartiallyAccepted` -- the two states `can_transition_review_state`
/// permits `Accepted`/`Rejected` from. Once a decision is recorded
/// (`Accepted`/`Rejected`) or a later change set supersedes this one
/// (`Superseded`), the controls are withdrawn and the review-state line
/// alone carries what happened -- D4's own "say it before the click,
/// withdraw after."
fn change_review_decision_controls_offered(
    review_state: tekstide_core::domain::ReviewState,
) -> bool {
    use tekstide_core::domain::ReviewState;
    matches!(
        review_state,
        ReviewState::Unreviewed | ReviewState::PartiallyAccepted
    )
}

/// RFC-034 D3: reuses `diff_content_is_stale` (RFC-024/041) against
/// whatever file is currently selected for this same change set -- the
/// only per-file baseline this application retains anywhere (a
/// `ChangeSet` itself carries no per-path snapshot; only
/// `ChangeReviewSelection::baseline`, captured once at selection time,
/// does). **Scoping decision, stated plainly rather than left implicit
/// in the code**: this checks whether the *selected file* has moved
/// since it was selected, not literally every file in the change set
/// since detection -- re-scanning the whole tree would be inventing a
/// second, heavier staleness mechanism, which D3 explicitly says not to
/// do. `false` (not stale) whenever nothing is selected, or the
/// selection belongs to a different change set, or the selected path
/// never resolved a real file to snapshot in the first place
/// (`Deleted`/`NonFile`, which carry no baseline) -- there is nothing to
/// have moved in any of those cases.
fn change_review_decision_tree_has_moved(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
    change_set_id: &tekstide_core::domain::ChangeSetId,
) -> bool {
    let Some(selection) = &state.change_review_selection else {
        return false;
    };
    if selection.change_set_id != *change_set_id {
        return false;
    }
    let Some(baseline) = &selection.baseline else {
        return false;
    };
    let root = project.root_handle();
    tekstide_core::project::diff_content_is_stale(baseline, &root, &selection.relative_path)
        .unwrap_or(true)
}

/// RFC-034 D0/D3/D4: everything Tekstide itself says about the decision
/// controls, as plain resolved strings -- the same "resolved string,
/// not the `Element` tree" split every other rendered line on this
/// surface already uses, and specifically the reason this is
/// independently testable without reaching into `iced`'s own widget
/// tree: `change_review_view`'s own conversion of `lines` into
/// `Element`s is one trivial, unconditional loop with nothing left to
/// decide, so a test asserting on `lines` directly is asserting on
/// exactly what reaches the screen. `None` exactly when the controls
/// themselves are not offered (D4) -- there is nothing left to disclose
/// about a click that already happened.
struct ChangeReviewDecisionPanel {
    /// In render order: the D3 stale-tree notice, if the tree has moved
    /// since the current selection was made, followed always by the one
    /// combined D0/D4 notice (session-scoped, final, no file touched --
    /// `what-a-review-decision-must-not-claim.md` §4's own answer to the
    /// disclosure-density question).
    lines: Vec<String>,
}

fn change_review_decision_panel(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
    change_set: &tekstide_core::domain::ChangeSet,
) -> Option<ChangeReviewDecisionPanel> {
    if !change_review_decision_controls_offered(change_set.review_state) {
        return None;
    }
    let mut lines = Vec::new();
    if change_review_decision_tree_has_moved(state, project, &change_set.id) {
        lines.push(state.catalog.get("change-review-decision-stale-tree"));
    }
    lines.push(state.catalog.get("change-review-decision-notice"));
    Some(ChangeReviewDecisionPanel { lines })
}

/// RFC-042 D2, closed per response 332 Required 3: a real module
/// boundary, not a same-module scan. `ChangeReviewContentLine`'s inner
/// field and its `as_str` accessor are private to this module -- only
/// `render_content_body` can read a line's own text, and it always
/// returns the bordered container in the same step. Rendering content
/// outside its container is now a **privacy error**, not a convention
/// a source-scan test hopes to catch: `shell`'s own code (including
/// `change_review_view`) cannot call `.as_str()` on a
/// `ChangeReviewContentLine` at all, by construction, not by
/// enumeration. Response 331's fix (collapsing the un-boxed
/// intermediate `Vec<Element>` into this one function) is still the
/// right shape; this closes the one gap left in it -- `as_str()` being
/// reachable from anywhere in `shell.rs`, which a helper extracted one
/// level away from `change_review_view` (response 332's own
/// demonstration) could still call.
mod change_review_content {
    use super::{Background, Border, Element, Length, Message, column, container, text};

    /// A single line of an **untrusted file's own bytes**, already
    /// escaped by [`tekstide_core::text_safety::quote_untrusted`]. The
    /// only way to build one is [`Self::from_escaped`] -- there is no
    /// public constructor accepting an unescaped `&str`. This is the
    /// same idiom `DisplayText`'s single `quote_untrusted` constructor
    /// and `DiffContent`'s Added/Modified-carried-by-constructor already
    /// use in this codebase.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(super) struct ChangeReviewContentLine(tekstide_core::text_safety::DisplayText);

    impl ChangeReviewContentLine {
        pub(super) fn from_escaped(text: &str) -> Self {
            Self(tekstide_core::text_safety::quote_untrusted(text))
        }

        /// **Test-only escape hatch, explicit at the boundary.** A test
        /// that needs a line's raw escaped text (to assert on escaping,
        /// spoof classification, line-splitting, and so on) says so
        /// here, rather than reaching past the boundary informally the
        /// way production code now cannot. Never compiled outside
        /// `cfg(test)`, so it adds no reachable path in the shipped
        /// binary.
        #[cfg(test)]
        pub(super) fn as_str(&self) -> &str {
            self.0.as_str()
        }
    }

    /// RFC-042 D2, visible half: `content`'s own bytes render only
    /// inside this bordered, visually distinct container -- the same
    /// boxed-card style `approval_history_entry_view` already uses for
    /// a different untrusted-adjacent payload (a proposed command).
    /// **This is the only function that can read a `ChangeReviewContentLine`'s
    /// own text at all** -- it reads the private field directly,
    /// same-module, and returns an already-boxed `Element`; nothing
    /// outside this module can produce an un-boxed content `Element`
    /// under any name, extracted into any helper, at any distance from
    /// `change_review_view`.
    pub(super) fn render_content_body(
        content: &[ChangeReviewContentLine],
        theme: crate::theme::Theme,
    ) -> Element<'static, Message> {
        if content.is_empty() {
            // `Deleted`/`NonFile`/every refusal has no bytes to show,
            // and no container is drawn around nothing.
            return column![].into();
        }
        // `.to_string()` below copies every line's text out -- nothing
        // here borrows `content`, so this function's own output does
        // not need to (and per `DiffContent`'s own move-out-gap
        // precedent in RFC-041, should not) carry a lifetime tied to
        // the caller's local `preview`.
        let content_elements: Vec<Element<'static, Message>> = content
            .iter()
            .map(|content_line| {
                text(content_line.0.as_str().to_string())
                    .size(theme.font_size_body())
                    .into()
            })
            .collect();
        container(column(content_elements).spacing(4))
            .width(Length::Fill)
            .padding(8)
            .style(
                move |_base_theme: &crate::theme::AppTheme| container::Style {
                    background: Some(Background::Color(theme.surface_elevated())),
                    text_color: Some(theme.foreground()),
                    border: Border {
                        color: theme.border_default(),
                        width: 1.0,
                        radius: 4.0.into(),
                    },
                    ..container::Style::default()
                },
            )
            .into()
    }
}
use change_review_content::ChangeReviewContentLine;

/// RFC-059 PR-059-B: the audit view -- a new top-level destination
/// (`AppRoute::AuditView`, D7), not a `ProjectOpenSurface`. Nested here
/// the same way [`change_review_content`] is, rather than a sibling
/// top-level file declared from `main.rs`: this module's whole job is
/// building `Element<'_, Message>`, and `Message` is `shell.rs`'s own
/// type.
mod audit_view {
    use super::{
        AuditPurgeTarget, CatalogArgs, Element, Length, Message, State, column, row, scrollable,
        text,
    };
    use tekstide_core::audit::{
        AuditEventFamily, AuditOutcome, AuditQuery, AuditRecordPage, AuditStoreErrorReason,
        SequencedAuditRecord,
    };
    use tekstide_core::domain::AuditOperationId;
    use tekstide_core::project::{ProjectId, ProjectSession};

    /// A page at a time, never the whole store -- `AuditQuery::limit`'s
    /// own bound (`MAX_AUDIT_QUERY_LIMIT` is 200; this is well under it
    /// so "Load more" stays a real, visible action rather than one
    /// click loading everything).
    const PAGE_LIMIT: u32 = 50;

    /// Every family, in `AuditEventFamily`'s own declaration order --
    /// the filter cycle's own list. Review 530 Required 2: a bare
    /// `const [T; 12]` is not, by itself, forced to grow when a 13th
    /// variant is added -- `[_; 12]` just stays `12`, the exact hazard
    /// PR-059-A's own `chains_for_family` was built to close for the
    /// enumeration test. [`family_cycle_index`]'s own exhaustive match
    /// (no wildcard) is the real compile-time guard: a 13th family fails
    /// *that* to compile. `all_families_cover_every_declared_cycle_
    /// index_exactly_once` (`shell/tests.rs`) is what then forces this
    /// array itself to be extended -- it fails the moment the two
    /// disagree, which is the property this comment used to merely
    /// disclose as a gap (`rfcs/future-work.md`, closed by this fix).
    pub(super) const ALL_FAMILIES: [AuditEventFamily; 13] = [
        AuditEventFamily::ProjectAdded,
        AuditEventFamily::TrustChange,
        AuditEventFamily::CommandApproval,
        AuditEventFamily::ManagedProcessLifecycle,
        AuditEventFamily::PlainTerminalObservation,
        AuditEventFamily::PasteBlocked,
        AuditEventFamily::RestrictedModeBlocked,
        AuditEventFamily::RootAccessBlocked,
        AuditEventFamily::SafeCloseDecision,
        AuditEventFamily::SensitiveConfigChanged,
        AuditEventFamily::TranscriptPurge,
        AuditEventFamily::AuditStoreRecovery,
        AuditEventFamily::Mimlys,
    ];

    /// The outcome filter cycle's own list -- same guard as
    /// [`ALL_FAMILIES`], via [`outcome_cycle_index`].
    pub(super) const ALL_OUTCOMES: [AuditOutcome; 11] = [
        AuditOutcome::Requested,
        AuditOutcome::Authorized,
        AuditOutcome::Applied,
        AuditOutcome::Failed,
        AuditOutcome::Started,
        AuditOutcome::Terminated,
        AuditOutcome::Blocked,
        AuditOutcome::Cancelled,
        AuditOutcome::Completed,
        AuditOutcome::Anomaly,
        AuditOutcome::NothingToConfirm,
    ];

    /// Exhaustive by design (no wildcard) -- the real compile-time guard
    /// [`ALL_FAMILIES`]'s own doc explains. Also what [`cycle_copy`]
    /// actually navigates by, rather than a `position()` scan: the
    /// array and this match agreeing on each family's index is an
    /// invariant `all_families_cover_every_declared_cycle_index_
    /// exactly_once` checks, not merely assumed.
    pub(super) const fn family_cycle_index(family: AuditEventFamily) -> usize {
        match family {
            AuditEventFamily::ProjectAdded => 0,
            AuditEventFamily::TrustChange => 1,
            AuditEventFamily::CommandApproval => 2,
            AuditEventFamily::ManagedProcessLifecycle => 3,
            AuditEventFamily::PlainTerminalObservation => 4,
            AuditEventFamily::PasteBlocked => 5,
            AuditEventFamily::RestrictedModeBlocked => 6,
            AuditEventFamily::RootAccessBlocked => 7,
            AuditEventFamily::SafeCloseDecision => 8,
            AuditEventFamily::SensitiveConfigChanged => 9,
            AuditEventFamily::TranscriptPurge => 10,
            AuditEventFamily::AuditStoreRecovery => 11,
            AuditEventFamily::Mimlys => 12,
        }
    }

    /// The same guard as [`family_cycle_index`], for `AuditOutcome`.
    pub(super) const fn outcome_cycle_index(outcome: AuditOutcome) -> usize {
        match outcome {
            AuditOutcome::Requested => 0,
            AuditOutcome::Authorized => 1,
            AuditOutcome::Applied => 2,
            AuditOutcome::Failed => 3,
            AuditOutcome::Started => 4,
            AuditOutcome::Terminated => 5,
            AuditOutcome::Blocked => 6,
            AuditOutcome::Cancelled => 7,
            AuditOutcome::Completed => 8,
            AuditOutcome::Anomaly => 9,
            AuditOutcome::NothingToConfirm => 10,
        }
    }

    /// RFC-059 D4: filters are exactly [`AuditQuery`]'s own fields --
    /// `project_id`, `family`, `outcome`, `operation_id` -- and nothing
    /// else; there is no free-text field here to search with (§3).
    /// `records`/`next_before_sequence`/`total_matching` are the current
    /// page, replaced wholesale on a filter change or a fresh open,
    /// appended to on "Load more" (D3's own keyset paging, never an
    /// offset).
    #[derive(Debug, Default)]
    pub(super) struct AuditViewState {
        filter_project: Option<ProjectId>,
        filter_family: Option<AuditEventFamily>,
        filter_outcome: Option<AuditOutcome>,
        filter_operation: Option<AuditOperationId>,
        records: Vec<SequencedAuditRecord>,
        next_before_sequence: Option<i64>,
        /// `None` means "unknown," never "zero" -- set from a second,
        /// independent query (`AuditStore::count_matching`) that can
        /// itself fail even when the page query above succeeded. §1:
        /// a bounded page must not imply completeness it cannot
        /// demonstrate, so an unknown total renders its own honest
        /// line (`audit-view-count-unavailable`) rather than silently
        /// treating "unknown" as "nothing omitted."
        total_matching: Option<u64>,
        /// A *query* failure, distinct from `AuditHealth` (which tracks
        /// only open/write, per its own doc) -- §6's other half: the
        /// store can open and accept writes fine and still fail to
        /// answer this view's own read.
        load_error: Option<AuditStoreErrorReason>,
        /// §4: the outcome of the most recently confirmed purge, shown
        /// until the next action on this view (any filter change, a
        /// fresh open, or another purge) replaces or clears it --
        /// `Ok` carries the real `AuditPurgeReceipt` straight from the
        /// `DELETE` (`deleted_record_count`, never a count taken before
        /// or the number of rows the page happened to have listed);
        /// `Err` is a purge whose transaction failed, which must read as
        /// a failure, never as a silent success.
        last_purge: Option<Result<tekstide_core::audit::AuditPurgeReceipt, AuditStoreErrorReason>>,
    }

    impl AuditViewState {
        fn query(&self, before_sequence: Option<i64>) -> AuditQuery {
            AuditQuery {
                project_id: self.filter_project.clone(),
                family: self.filter_family,
                outcome: self.filter_outcome,
                operation_id: self.filter_operation.clone(),
                before_sequence,
                limit: PAGE_LIMIT,
            }
        }

        fn replace_page(&mut self, page: AuditRecordPage, total_matching: Option<u64>) {
            self.records = page.records;
            self.next_before_sequence = page.next_before_sequence;
            self.total_matching = total_matching;
            self.load_error = None;
        }

        fn append_page(&mut self, page: AuditRecordPage) {
            self.records.extend(page.records);
            self.next_before_sequence = page.next_before_sequence;
            self.load_error = None;
        }

        fn fail(&mut self, reason: AuditStoreErrorReason) {
            self.load_error = Some(reason);
        }

        /// Every action on this view other than the purge flow itself
        /// (and `load_more`, an extension of the same look rather than a
        /// new one) clears a prior purge result first -- a receipt from
        /// an earlier purge must not still be showing once the user has
        /// moved on to something else, the same "one-shot, not a
        /// permanent line" property `project_open_blocked_notice`
        /// elsewhere in this crate already has.
        fn clear_purge_notice(&mut self) {
            self.last_purge = None;
        }

        fn record_purge(
            &mut self,
            outcome: Result<tekstide_core::audit::AuditPurgeReceipt, AuditStoreErrorReason>,
        ) {
            self.last_purge = Some(outcome);
        }

        /// Test-only escape hatch, the same explicit-at-the-boundary
        /// shape [`ChangeReviewContentLine::as_str`] already is: builds
        /// a page's worth of state directly, without a real store,
        /// specifically so the bounded-count wording's `omitted > 0` and
        /// `total_matching: None` branches are each reachable without
        /// appending 51+ real records through I/O just to exercise one
        /// `lines` arm.
        #[cfg(test)]
        pub(super) fn set_for_test(
            &mut self,
            records: Vec<SequencedAuditRecord>,
            total_matching: Option<u64>,
        ) {
            self.records = records;
            self.total_matching = total_matching;
            self.load_error = None;
        }

        #[cfg(test)]
        pub(super) fn fail_for_test(&mut self, reason: AuditStoreErrorReason) {
            self.load_error = Some(reason);
        }

        #[cfg(test)]
        pub(super) fn records_for_test(&self) -> &[SequencedAuditRecord] {
            &self.records
        }

        #[cfg(test)]
        pub(super) fn record_purge_for_test(
            &mut self,
            outcome: Result<tekstide_core::audit::AuditPurgeReceipt, AuditStoreErrorReason>,
        ) {
            self.record_purge(outcome);
        }

        #[cfg(test)]
        pub(super) fn last_purge_for_test(
            &self,
        ) -> Option<&Result<tekstide_core::audit::AuditPurgeReceipt, AuditStoreErrorReason>>
        {
            self.last_purge.as_ref()
        }
    }

    /// Navigates by `index_of`, not a `position()` scan -- `index_of` is
    /// always one of [`family_cycle_index`]/[`outcome_cycle_index`], the
    /// real compile-time-exhaustive guard; `all` (always
    /// [`ALL_FAMILIES`]/[`ALL_OUTCOMES`]) agreeing with it on every
    /// entry's own index is an invariant a test checks, not merely
    /// assumed by this function.
    fn cycle_copy<T: Copy + PartialEq>(
        current: Option<T>,
        all: &[T],
        index_of: impl Fn(T) -> usize,
    ) -> Option<T> {
        match current {
            None => all.first().copied(),
            Some(value) => all.get(index_of(value) + 1).copied(),
        }
    }

    fn next_project_filter(current: Option<&ProjectId>, all: &[ProjectId]) -> Option<ProjectId> {
        match current {
            None => all.first().cloned(),
            Some(value) => {
                let position = all.iter().position(|candidate| candidate == value);
                match position {
                    Some(index) if index + 1 < all.len() => Some(all[index + 1].clone()),
                    _ => None,
                }
            }
        }
    }

    pub(super) fn cycle_family(state: &mut State) {
        if state.modal.is_some() {
            return;
        }
        state.audit_view.clear_purge_notice();
        state.audit_view.filter_family = cycle_copy(
            state.audit_view.filter_family,
            &ALL_FAMILIES,
            family_cycle_index,
        );
        reload(state);
    }

    pub(super) fn cycle_outcome(state: &mut State) {
        if state.modal.is_some() {
            return;
        }
        state.audit_view.clear_purge_notice();
        state.audit_view.filter_outcome = cycle_copy(
            state.audit_view.filter_outcome,
            &ALL_OUTCOMES,
            outcome_cycle_index,
        );
        reload(state);
    }

    pub(super) fn cycle_project(state: &mut State) {
        if state.modal.is_some() {
            return;
        }
        state.audit_view.clear_purge_notice();
        let open_projects: Vec<ProjectId> = state
            .app_shell
            .state()
            .projects()
            .iter()
            .map(|project| project.id().clone())
            .collect();
        state.audit_view.filter_project =
            next_project_filter(state.audit_view.filter_project.as_ref(), &open_projects);
        reload(state);
    }

    /// Clears the other three filters, not only setting this one: the
    /// whole point of "view this operation's full chain" is to see
    /// every phase of it, and a leftover family/outcome/project filter
    /// could silently hide the other half of the exact pair this click
    /// exists to show (`AuditStore::append`'s own cross-record
    /// authorization-phase contract, PR-059-A's `qa-evidence.md`).
    pub(super) fn show_operation(state: &mut State, operation_id: AuditOperationId) {
        if state.modal.is_some() {
            return;
        }
        state.audit_view.clear_purge_notice();
        state.audit_view.filter_project = None;
        state.audit_view.filter_family = None;
        state.audit_view.filter_outcome = None;
        state.audit_view.filter_operation = Some(operation_id);
        reload(state);
    }

    pub(super) fn clear_filters(state: &mut State) {
        if state.modal.is_some() {
            return;
        }
        state.audit_view.clear_purge_notice();
        state.audit_view.filter_project = None;
        state.audit_view.filter_family = None;
        state.audit_view.filter_outcome = None;
        state.audit_view.filter_operation = None;
        reload(state);
    }

    /// `open_audit_view`'s own entry point (`shell.rs`'s own root
    /// function, outside this module) -- clears a stale purge notice
    /// before reloading, so returning to this view after leaving it
    /// does not still show a receipt from a purge several navigations
    /// ago. Distinct from [`reload`] itself, which `apply_purge` also
    /// calls to refresh the page right after a purge -- that call must
    /// *not* clear the very notice it just set, so the clearing lives
    /// here, in the one caller that actually means "a fresh look."
    pub(super) fn open(state: &mut State) {
        state.audit_view.clear_purge_notice();
        reload(state);
    }

    /// Opens the real store, runs the current filters' first page plus
    /// the independent total-count query, and replaces whatever page
    /// was showing -- called on first opening the view and after every
    /// filter change, never merged with [`load_more`]'s own
    /// append-only update.
    pub(super) fn reload(state: &mut State) {
        let query = state.audit_view.query(None);
        let Some(store) =
            super::open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
        else {
            // Recorded on `audit_health` already, surfaced through
            // `project_board_audit_notifications` and reused by
            // `lines` below (§6) -- nothing further to set on
            // `audit_view` itself for an *open* failure.
            return;
        };
        match store.query(&query) {
            Ok(page) => {
                let total_matching = store.count_matching(&query).ok();
                state.audit_view.replace_page(page, total_matching);
            }
            Err(error) => state.audit_view.fail(error.reason),
        }
    }

    /// Appends the next page via `before_sequence`, the keyset cursor
    /// `AuditRecordPage::next_before_sequence` already carries -- no
    /// offset path exists beside it (D3). A no-op past the last page.
    pub(super) fn load_more(state: &mut State) {
        if state.modal.is_some() {
            return;
        }
        let Some(before_sequence) = state.audit_view.next_before_sequence else {
            return;
        };
        let query = state.audit_view.query(Some(before_sequence));
        let Some(store) =
            super::open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
        else {
            return;
        };
        match store.query(&query) {
            Ok(page) => state.audit_view.append_page(page),
            Err(error) => state.audit_view.fail(error.reason),
        }
    }

    /// RFC-059 §4/D5: `Message::OpenAuditPurgeDialog`'s handler --
    /// captures `record_count` once, at open time, from
    /// `AuditStore::count_matching` (the same "captured, not re-read"
    /// shape `TranscriptPurgeModal` already uses), scoped to `target`.
    /// Refuses to open rather than show a false count when that query
    /// itself fails -- `0` would read as "nothing to delete," which is
    /// not the same fact as "could not be counted."
    pub(super) fn open_purge_dialog(state: &mut State, target: super::AuditPurgeTarget) {
        if state.modal.is_some() {
            return;
        }
        let project_id = match &target {
            super::AuditPurgeTarget::Project(id) => Some(id.clone()),
            super::AuditPurgeTarget::Global => None,
        };
        // Review 532 Required: captured here, at open time, the same way
        // `record_count` is -- `has_applied_trust_grant` decides trust
        // from the exact rows this purge deletes, so a currently
        // trusted project loses that trust the moment the deleted row
        // is next checked (`verify_restored_trust_against`, on this
        // project's next open).
        let revokes_trust = match &target {
            super::AuditPurgeTarget::Project(id) => {
                state.app_shell.state().project(id).is_some_and(|project| {
                    project.trust_state() == tekstide_core::project::WorkspaceTrust::Trusted
                })
            }
            super::AuditPurgeTarget::Global => false,
        };
        let query = AuditQuery {
            project_id,
            family: None,
            outcome: None,
            operation_id: None,
            before_sequence: None,
            limit: 1,
        };
        let Some(store) =
            super::open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
        else {
            return;
        };
        let Ok(record_count) = store.count_matching(&query) else {
            return;
        };
        state.modal = Some(super::ModalContent::AuditPurge(super::AuditPurgeModal {
            target,
            record_count,
            revokes_trust,
            focus: super::AuditPurgeButton::Cancel,
        }));
    }

    /// RFC-059 §4: `ModalActivate`'s handler when the audit-purge
    /// dialog's focus is on `Purge` -- the real deletion, through
    /// `AuditStore::purge_project_records`/`purge_all_records` directly
    /// (unlike `apply_transcript_purge`, there is no "delete anyway, the
    /// record is merely best-effort" fallback available: the audit store
    /// is both the thing being mutated and the thing that would record
    /// the action, so a failure here must refuse to claim success, not
    /// merely fail to log one). `record_purge` stores the real `Result`
    /// either way -- never a success claimed for a failed transaction
    /// (§4's own "report what it did, not what it intended").
    pub(super) fn apply_purge(state: &mut State, modal: &super::AuditPurgeModal) {
        let Some(mut store) =
            super::open_audit_store_recording_failure(&state.app_shell, &mut state.audit_health)
        else {
            // The open failure is already recorded on `audit_health` and
            // surfaced through `project_board_audit_notifications`
            // (reused by `lines`, §6) -- nothing was deleted, and
            // nothing here claims otherwise.
            return;
        };
        let outcome = match &modal.target {
            super::AuditPurgeTarget::Project(project_id) => store.purge_project_records(project_id),
            super::AuditPurgeTarget::Global => store.purge_all_records(),
        }
        .map_err(|error| error.reason);
        state.audit_view.record_purge(outcome);
        reload(state);
    }

    fn purge_dialog_title(catalog: &super::Catalog, modal: &super::AuditPurgeModal) -> String {
        match modal.target {
            super::AuditPurgeTarget::Project(_) => {
                catalog.get("audit-view-purge-dialog-title-project")
            }
            super::AuditPurgeTarget::Global => catalog.get("audit-view-purge-dialog-title-global"),
        }
    }

    /// Factored out the same testable-without-`Element` way
    /// `transcript_purge_dialog_body` already is.
    pub(super) fn purge_dialog_body(
        catalog: &super::Catalog,
        modal: &super::AuditPurgeModal,
    ) -> String {
        let key = match modal.target {
            super::AuditPurgeTarget::Project(_) => "audit-view-purge-dialog-body-project",
            super::AuditPurgeTarget::Global => "audit-view-purge-dialog-body-global",
        };
        catalog.get_with_args(key, &CatalogArgs::new().number("count", modal.record_count))
    }

    /// Review 532 Required: `AuditStore::has_applied_trust_grant` decides
    /// trust from the exact rows a purge deletes, so this is not a
    /// second, unrelated fact -- it is the consequence the body above
    /// does not otherwise mention. Global scope states it unconditionally
    /// (any project currently trusted, open or closed, is affected, and
    /// closed ones cannot be checked from here); project scope states it
    /// only when `modal.revokes_trust` is true, the same "absent when
    /// not true" shape `transcript_purge_still_being_written_notice`
    /// already uses, rather than warning about a consequence this
    /// specific purge does not actually have.
    pub(super) fn purge_dialog_trust_notice(
        catalog: &super::Catalog,
        modal: &super::AuditPurgeModal,
    ) -> Option<String> {
        match modal.target {
            super::AuditPurgeTarget::Project(_) if modal.revokes_trust => {
                Some(catalog.get("audit-view-purge-dialog-trust-notice-project"))
            }
            super::AuditPurgeTarget::Global => {
                Some(catalog.get("audit-view-purge-dialog-trust-notice-global"))
            }
            super::AuditPurgeTarget::Project(_) => None,
        }
    }

    pub(super) fn purge_dialog_view<'a>(
        state: &'a State,
        modal: &'a super::AuditPurgeModal,
    ) -> Element<'a, Message> {
        let button_line = |target: super::AuditPurgeButton, label_key: &str, on_press: Message| {
            let marker = if modal.focus == target { "> " } else { "  " };
            crate::theme::button(
                state.theme,
                text(format!("{marker}{}", state.catalog.get(label_key)))
                    .size(state.theme.font_size_body()),
            )
            .on_press(on_press)
        };

        let mut lines: Vec<Element<'_, Message>> = vec![
            text(purge_dialog_title(&state.catalog, modal))
                .size(state.theme.font_size_heading())
                .into(),
            text(purge_dialog_body(&state.catalog, modal))
                .size(state.theme.font_size_body())
                .into(),
        ];
        if let Some(notice) = purge_dialog_trust_notice(&state.catalog, modal) {
            lines.push(text(notice).size(state.theme.font_size_body()).into());
        }
        lines.extend([
            button_line(
                super::AuditPurgeButton::Purge,
                "audit-view-purge-dialog-purge",
                Message::AuditPurgePressed,
            )
            .into(),
            button_line(
                super::AuditPurgeButton::Cancel,
                "audit-view-purge-dialog-cancel",
                Message::ModalDismiss,
            )
            .into(),
            text(state.catalog.get("audit-view-purge-dialog-hint"))
                .size(state.theme.font_size_status())
                .into(),
        ]);
        super::modal_dialog_box_split(state, lines, 3)
    }

    /// A compile-time literal symbol per family -- the same
    /// `trusted_symbol` division of labour `route_symbol`/
    /// `change_detection_status_symbol` already use, exhaustive by
    /// design (no wildcard): a thirteenth family fails this to compile,
    /// forcing a decision here even though [`ALL_FAMILIES`] above does
    /// not force one.
    fn family_symbol(family: AuditEventFamily) -> &'static str {
        match family {
            AuditEventFamily::ProjectAdded => "project_added",
            AuditEventFamily::TrustChange => "trust_change",
            AuditEventFamily::CommandApproval => "command_approval",
            AuditEventFamily::ManagedProcessLifecycle => "managed_process_lifecycle",
            AuditEventFamily::PlainTerminalObservation => "plain_terminal_observation",
            AuditEventFamily::PasteBlocked => "paste_blocked",
            AuditEventFamily::RestrictedModeBlocked => "restricted_mode_blocked",
            AuditEventFamily::RootAccessBlocked => "root_access_blocked",
            AuditEventFamily::SafeCloseDecision => "safe_close_decision",
            AuditEventFamily::SensitiveConfigChanged => "sensitive_config_changed",
            AuditEventFamily::TranscriptPurge => "transcript_purge",
            AuditEventFamily::AuditStoreRecovery => "audit_store_recovery",
            AuditEventFamily::Mimlys => "mimlys",
        }
    }

    /// The same symbol split, for `Option<AuditEventFamily>` -- `"all"`
    /// when no filter is set, matching `audit-view-family-label`'s own
    /// `*[all]`-adjacent arm set in `en.ftl`.
    fn family_filter_symbol(family: Option<AuditEventFamily>) -> &'static str {
        family.map_or("all", family_symbol)
    }

    /// Exhaustive by design, the same reason [`family_symbol`] is.
    fn outcome_symbol(outcome: AuditOutcome) -> &'static str {
        match outcome {
            AuditOutcome::Requested => "requested",
            AuditOutcome::Authorized => "authorized",
            AuditOutcome::Applied => "applied",
            AuditOutcome::Failed => "failed",
            AuditOutcome::Started => "started",
            AuditOutcome::Terminated => "terminated",
            AuditOutcome::Blocked => "blocked",
            AuditOutcome::Cancelled => "cancelled",
            AuditOutcome::Completed => "completed",
            AuditOutcome::Anomaly => "anomaly",
            AuditOutcome::NothingToConfirm => "nothing_to_confirm",
        }
    }

    fn outcome_filter_symbol(outcome: Option<AuditOutcome>) -> &'static str {
        outcome.map_or("all", outcome_symbol)
    }

    /// Exhaustive by design, the same reason [`family_symbol`] is --
    /// every `AuditStoreErrorReason` this view can be shown must have a
    /// word, not a silent fallback that could read as "nothing is
    /// wrong."
    fn error_reason_symbol(reason: AuditStoreErrorReason) -> &'static str {
        match reason {
            AuditStoreErrorReason::Path => "path",
            AuditStoreErrorReason::Io => "io",
            AuditStoreErrorReason::Busy => "busy",
            AuditStoreErrorReason::ReadOnly => "read_only",
            AuditStoreErrorReason::StorageFull => "storage_full",
            AuditStoreErrorReason::Corrupt => "corrupt",
            AuditStoreErrorReason::DecodeFailed => "decode_failed",
            AuditStoreErrorReason::UnsupportedApplication => "unsupported_application",
            AuditStoreErrorReason::UnsupportedSchema => "unsupported_schema",
            AuditStoreErrorReason::InvalidRecord => "invalid_record",
            AuditStoreErrorReason::InvalidQuery => "invalid_query",
            AuditStoreErrorReason::InvalidMigration => "invalid_migration",
            AuditStoreErrorReason::RecoveryIncomplete => "recovery_incomplete",
            AuditStoreErrorReason::DuplicateEventConflict => "duplicate_event_conflict",
            AuditStoreErrorReason::MissingAuthorization => "missing_authorization",
            AuditStoreErrorReason::OperationConflict => "operation_conflict",
            AuditStoreErrorReason::PhaseConflict => "phase_conflict",
        }
    }

    /// RFC-059 task breakdown's own required shape ("the wording guard
    /// asserts what the view composes," citing RFC-058 review 518's
    /// `project_board_lines`): the exact text `content_area`'s
    /// `AuditView` arm renders, factored out so a test can call this
    /// directly rather than comparing against a string rebuilt beside
    /// it.
    pub(super) fn lines(state: &State) -> Vec<String> {
        // §2's own required disclosure, review 530 Required 1: this
        // surface and Approval History will legitimately disagree
        // (RFC-059 D2 -- "what is live right now" versus "what
        // happened"), and neither screen may be worded so a reader
        // takes it for the other. Rendered unconditionally, every time
        // this surface renders, not only when a reader happens to
        // compare the two.
        let mut lines: Vec<String> = vec![state.catalog.get("audit-view-disclosure")];
        lines.extend(
            super::project_board_audit_notifications(state)
                .into_iter()
                .map(|notification| notification.text),
        );
        // §4: the real outcome of the most recently confirmed purge, if
        // any -- `Ok` carries `AuditPurgeReceipt::deleted_record_count`
        // straight from the `DELETE`, never a count taken before it or
        // the number of rows the page happened to have listed; `Err`
        // must read as a failure, never as a silent success.
        match &state.audit_view.last_purge {
            Some(Ok(receipt)) => lines.push(state.catalog.get_with_args(
                "audit-view-purge-receipt",
                &CatalogArgs::new().number("count", receipt.deleted_record_count),
            )),
            Some(Err(reason)) => lines.push(state.catalog.get_with_args(
                "audit-view-purge-failed",
                &CatalogArgs::new().trusted_symbol("reason", error_reason_symbol(*reason)),
            )),
            None => {}
        }
        if let Some(reason) = state.audit_view.load_error {
            lines.push(state.catalog.get_with_args(
                "audit-view-load-error",
                &CatalogArgs::new().trusted_symbol("reason", error_reason_symbol(reason)),
            ));
        } else {
            match state.audit_view.total_matching {
                Some(total) => {
                    let kept = state.audit_view.records.len() as u64;
                    let omitted = total.saturating_sub(kept);
                    lines.push(
                        state.catalog.get_with_args(
                            "audit-view-bounded-notice",
                            &CatalogArgs::new()
                                .number("kept", kept)
                                .number("omitted", omitted),
                        ),
                    );
                }
                None => {
                    let kept = state.audit_view.records.len() as u64;
                    lines.push(state.catalog.get_with_args(
                        "audit-view-count-unavailable",
                        &CatalogArgs::new().number("kept", kept),
                    ));
                }
            }
        }
        lines
    }

    /// One record's own row text -- factored out the same testable-
    /// without-`Element` way `approval_history_entry_body` already is,
    /// since a row mixes a compile-time family/outcome symbol with a
    /// dynamic, trusted-but-not-`'static` timestamp and id, which
    /// `CatalogArgs` only carries via `.untrusted` (quoting an id is
    /// harmless over-caution, not a lie: ids are already bounded to
    /// `[A-Za-z0-9_.:-]`, never attacker-shaped free text, §3).
    pub(super) fn row_text(catalog: &super::Catalog, record: &SequencedAuditRecord) -> String {
        let created_at =
            tekstide_core::text_safety::quote_untrusted(record.record.created_at.as_str());
        let has_project = record.record.project_id.is_some();
        let project = tekstide_core::text_safety::quote_untrusted(
            record
                .record
                .project_id
                .as_ref()
                .map_or("", ProjectId::as_str),
        );
        catalog.get_with_args(
            "audit-view-row",
            &CatalogArgs::new()
                .untrusted("created_at", &created_at)
                .trusted_symbol("family", family_symbol(record.record.family))
                .trusted_symbol("outcome", outcome_symbol(record.record.outcome))
                .trusted_symbol("has_project", if has_project { "yes" } else { "no" })
                .untrusted("project", &project),
        )
    }

    pub(super) fn family_filter_label(
        catalog: &super::Catalog,
        family: Option<AuditEventFamily>,
    ) -> String {
        catalog.get_with_args(
            "audit-view-family-label",
            &CatalogArgs::new().trusted_symbol("family", family_filter_symbol(family)),
        )
    }

    pub(super) fn outcome_filter_label(
        catalog: &super::Catalog,
        outcome: Option<AuditOutcome>,
    ) -> String {
        catalog.get_with_args(
            "audit-view-outcome-label",
            &CatalogArgs::new().trusted_symbol("outcome", outcome_filter_symbol(outcome)),
        )
    }

    fn project_filter_label(
        catalog: &super::Catalog,
        project: Option<&ProjectId>,
        projects: &[ProjectSession],
    ) -> String {
        let name = project.and_then(|id| {
            projects
                .iter()
                .find(|project| project.id() == id)
                .map(ProjectSession::display_name)
        });
        match name {
            Some(name) => {
                let name = tekstide_core::text_safety::quote_untrusted(name);
                catalog.get_with_args(
                    "audit-view-project-label",
                    &CatalogArgs::new()
                        .trusted_symbol("has_project", "yes")
                        .untrusted("project", &name),
                )
            }
            None => catalog.get_with_args(
                "audit-view-project-label",
                &CatalogArgs::new()
                    .trusted_symbol("has_project", "no")
                    .untrusted("project", &tekstide_core::text_safety::quote_untrusted("")),
            ),
        }
    }

    /// `ProjectOpenSurface::DiffReview`'s own render arm is
    /// `change_review_view`; this is `AppRoute::AuditView`'s. Same "pin
    /// the claims, scroll the list" shape that surface's own doc
    /// explains: [`lines`] above (health/error/bounded-count, each one
    /// line Tekstide wrote about the whole surface) plus the filter
    /// buttons are pinned; the record rows -- unboundedly many, up to
    /// `PAGE_LIMIT` at a time -- get their own scroll region.
    pub(super) fn view(state: &State) -> Element<'_, Message> {
        let mut pinned: Vec<Element<'_, Message>> = vec![
            text(state.catalog.get("audit-view-heading"))
                .size(state.theme.font_size_heading())
                .into(),
        ];
        for line in lines(state) {
            pinned.push(text(line).size(state.theme.font_size_status()).into());
        }

        let projects = state.app_shell.state().projects();
        pinned.push(
            row![
                crate::theme::button(
                    state.theme,
                    text(family_filter_label(
                        &state.catalog,
                        state.audit_view.filter_family
                    ))
                    .size(state.theme.font_size_body())
                )
                .on_press(Message::AuditViewCycleFamilyPressed),
                crate::theme::button(
                    state.theme,
                    text(outcome_filter_label(
                        &state.catalog,
                        state.audit_view.filter_outcome
                    ))
                    .size(state.theme.font_size_body())
                )
                .on_press(Message::AuditViewCycleOutcomePressed),
                crate::theme::button(
                    state.theme,
                    text(project_filter_label(
                        &state.catalog,
                        state.audit_view.filter_project.as_ref(),
                        projects
                    ))
                    .size(state.theme.font_size_body())
                )
                .on_press(Message::AuditViewCycleProjectPressed),
                crate::theme::button(
                    state.theme,
                    text(state.catalog.get("audit-view-clear-filters-button"))
                        .size(state.theme.font_size_body())
                )
                .on_press(Message::AuditViewClearFiltersPressed),
            ]
            .spacing(8)
            .into(),
        );

        // §4/D5: per-project purge is reachable only once the project
        // filter has picked a project -- it is the existing project
        // filter that does the choosing, not a second picker invented
        // for this one action. Global purge needs no such precondition.
        let mut purge_buttons: Vec<Element<'_, Message>> = vec![
            crate::theme::button(
                state.theme,
                text(state.catalog.get("audit-view-purge-global-button"))
                    .size(state.theme.font_size_body()),
            )
            .on_press(Message::OpenAuditPurgeDialog(AuditPurgeTarget::Global))
            .into(),
        ];
        if let Some(project_id) = &state.audit_view.filter_project {
            purge_buttons.push(
                crate::theme::button(
                    state.theme,
                    text(state.catalog.get("audit-view-purge-project-button"))
                        .size(state.theme.font_size_body()),
                )
                .on_press(Message::OpenAuditPurgeDialog(AuditPurgeTarget::Project(
                    project_id.clone(),
                )))
                .into(),
            );
        }
        pinned.push(row(purge_buttons).spacing(8).into());

        let mut row_elements: Vec<Element<'_, Message>> = Vec::new();
        if state.audit_view.records.is_empty() {
            row_elements.push(
                text(state.catalog.get("audit-view-empty"))
                    .size(state.theme.font_size_body())
                    .into(),
            );
        }
        for record in &state.audit_view.records {
            row_elements.push(
                text(row_text(&state.catalog, record))
                    .size(state.theme.font_size_body())
                    .into(),
            );
            if let Some(operation_id) = &record.record.operation_id {
                row_elements.push(
                    crate::theme::button(
                        state.theme,
                        text(state.catalog.get("audit-view-view-chain-button"))
                            .size(state.theme.font_size_status()),
                    )
                    .on_press(Message::AuditViewShowOperationPressed(operation_id.clone()))
                    .into(),
                );
            }
        }

        let mut footer: Vec<Element<'_, Message>> = Vec::new();
        if state.audit_view.next_before_sequence.is_some() {
            footer.push(
                crate::theme::button(
                    state.theme,
                    text(state.catalog.get("audit-view-load-more-button"))
                        .size(state.theme.font_size_body()),
                )
                .on_press(Message::AuditViewLoadMorePressed)
                .into(),
            );
        }

        column![
            column(pinned).spacing(8),
            scrollable(column(row_elements).spacing(8))
                .style(crate::theme::scrollable_style(state.theme))
                .width(Length::Fill)
                .height(Length::Fill),
            column(footer).spacing(8),
        ]
        .spacing(8)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
use audit_view::AuditViewState;

mod mimlys;
mod notices;
mod run_report;
mod system_theme;
mod theme_picker;
use run_report::{RunReportField, RunReportFieldKind, RunReportNotice};

/// RFC-042 D2's structural half: the content preview's own render
/// inputs, chrome and untrusted content kept in separate fields rather
/// than merged into one `Vec<String>` the renderer used to tell apart by
/// `if index == 0`. `chrome` is every word *Tekstide* wrote about the
/// selection -- the "Preview: path" heading, the "not a diff" label, or
/// any refusal/error/stale message -- and is exactly as trusted as every
/// other line on this surface. `content` is the file's own bytes, one
/// already-escaped [`ChangeReviewContentLine`] per rendered row (a
/// single element until RFC-042 PR-042-C splits on `\n`); `heading` and
/// `chrome` are never derived from it.
///
/// **PR-042-A's own required ablation (checklist: "a compile failure is
/// the ablation here -- record the error, not a test name"):** swapping
/// this struct's two fields (`chrome: content, content: chrome` in
/// [`change_review_content_lines`]'s `Ok` arm) fails with
/// `error[E0308]: mismatched types ... expected Vec<String>, found
/// Vec<ChangeReviewContentLine>` (and the same in reverse for the other
/// field). Confirmed, then reverted -- not committed.
struct ChangeReviewContentPreview {
    /// `None` exactly when there is no selection for this change set --
    /// the "nothing to show" case `change_review_view` already renders
    /// as if this whole preview were absent.
    heading: Option<String>,
    chrome: Vec<String>,
    content: Vec<ChangeReviewContentLine>,
}

impl ChangeReviewContentPreview {
    fn empty() -> Self {
        Self {
            heading: None,
            chrome: Vec::new(),
            content: Vec::new(),
        }
    }

    fn chrome_only(heading: String, chrome_line: String) -> Self {
        Self {
            heading: Some(heading),
            chrome: vec![chrome_line],
            content: Vec::new(),
        }
    }

    /// Test-only convenience: every rendered line, chrome and content
    /// together, in the same order `change_review_view` pushes them --
    /// for assertions that only care whether some text appears anywhere
    /// on the surface, not which field it came from. Production code
    /// never flattens the two back together.
    #[cfg(test)]
    fn all_lines(&self) -> Vec<String> {
        self.heading
            .iter()
            .cloned()
            .chain(self.chrome.iter().cloned())
            .chain(self.content.iter().map(|line| line.as_str().to_string()))
            .collect()
    }
}

/// RFC-041 PR-041-B, restructured by RFC-042 PR-042-A (D2's structural
/// half) into [`ChangeReviewContentPreview`] -- see that type's own doc
/// for why chrome and content are separate fields now, not one `Vec<String>`
/// discriminated by position. **Re-evaluated fresh on every call**: this
/// is `what-a-content-preview-must-not-claim.md`'s own §3 answer -- "if
/// rendering seems to need content in state, that is the design telling
/// you something: render from a value that lives for the request."
/// `read_diff_content` runs again here, every single time this is
/// called while a selection is active; its result is consumed entirely
/// inside this function and never leaves it, matching `DiffContent`'s
/// own structural guarantee (derives neither `Clone` nor `Serialize` --
/// a field holding one would not compile, the same argument that
/// already protects `ProjectSession` and every `AuditCoordinator::record_*`
/// call). Empty when nothing is selected, or the selection belongs to a
/// change set this call is not rendering (a newer one superseded it, per
/// `ChangeReviewSelection`'s own `change_set_id` scoping).
fn change_review_content_lines(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
    change_set: &tekstide_core::domain::ChangeSet,
) -> ChangeReviewContentPreview {
    let Some(selection) = &state.change_review_selection else {
        return ChangeReviewContentPreview::empty();
    };
    if selection.change_set_id != change_set.id {
        return ChangeReviewContentPreview::empty();
    }

    let heading = state.catalog.get_with_args(
        "change-review-content-heading",
        &CatalogArgs::new().untrusted(
            "path",
            &tekstide_core::text_safety::quote_untrusted(
                &selection.relative_path.display().to_string(),
            ),
        ),
    );

    let root = project.root_handle();

    // D2: refuse rather than render-with-a-warning when the file has
    // moved since the moment this selection was made -- `baseline` is
    // exactly that moment's own snapshot (captured once, in
    // `select_change_review_file`, never updated by this function).
    if let Some(baseline) = &selection.baseline {
        match tekstide_core::project::diff_content_is_stale(
            baseline,
            &root,
            &selection.relative_path,
        ) {
            Ok(true) => {
                return ChangeReviewContentPreview::chrome_only(
                    heading,
                    state.catalog.get("change-review-content-stale"),
                );
            }
            Ok(false) => {}
            Err(_) => {
                return ChangeReviewContentPreview::chrome_only(
                    heading,
                    state
                        .catalog
                        .get("change-review-content-error-metadata-unavailable"),
                );
            }
        }
    }

    // RFC-041 D1's own ablation: dropped retention must not break
    // metadata rendering (already unaffected -- this function is the
    // only thing that reads this map) and must render its own honest,
    // distinct refusal rather than silently showing nothing.
    let Some(detected) = state.detected_changes_by_change_set.get(&change_set.id) else {
        return ChangeReviewContentPreview::chrome_only(
            heading,
            state.catalog.get("change-review-content-unavailable"),
        );
    };

    match tekstide_core::project::read_diff_content(
        detected,
        &root,
        &selection.relative_path,
        tekstide_core::project::DiffPreviewPolicy::default(),
    ) {
        Ok(content) => {
            let (chrome, content) = change_review_diff_content_lines(&state.catalog, content);
            ChangeReviewContentPreview {
                heading: Some(heading),
                chrome,
                content,
            }
        }
        Err(error) => ChangeReviewContentPreview::chrome_only(
            heading,
            change_review_content_error_line(&state.catalog, &error),
        ),
    }
}

/// Per `DiffContent` variant -- reusing exactly what RFC-024 already
/// classified, never re-deriving Added/Modified/Deleted from
/// `ChangePathKind` (RFC-024 PR-024-C's own review gate). Returns
/// `(chrome, content)` separately (RFC-042 D2): `chrome` is Tekstide's
/// own words about this variant (the "not a diff" label, or the fact of
/// deletion/non-text/non-file -- never the file's own bytes); `content`
/// is the file's own escaped bytes, empty for every variant that never
/// had any to show.
fn change_review_diff_content_lines(
    catalog: &Catalog,
    content: tekstide_core::project::DiffContent,
) -> (Vec<String>, Vec<ChangeReviewContentLine>) {
    use tekstide_core::project::DiffContent;
    match content {
        // Added: the whole file is the whole change -- no "not a diff"
        // label, since nothing here claims to be a comparison.
        DiffContent::Added { bytes, .. } => (Vec::new(), change_review_content_body_lines(&bytes)),
        // Modified: RFC-041's own required, non-optional claim --
        // current content, explicitly labelled not a diff, on the
        // screen beside the content itself. Ablated:
        // `change_review_content_modified_content_is_labelled_not_a_diff`
        // removes this line and confirms the test fails.
        DiffContent::Modified { bytes, .. } => (
            vec![catalog.get("change-review-content-not-a-diff")],
            change_review_content_body_lines(&bytes),
        ),
        DiffContent::Deleted { kind } => (
            vec![catalog.get_with_args(
                "change-review-content-deleted",
                &CatalogArgs::new().trusted_symbol("kind", change_path_kind_symbol(kind)),
            )],
            Vec::new(),
        ),
        DiffContent::NonTextContent { len, .. } => (
            vec![catalog.get_with_args(
                "change-review-content-non-text",
                &CatalogArgs::new().number("len", len),
            )],
            Vec::new(),
        ),
        DiffContent::NonFile { kind } => (
            vec![catalog.get_with_args(
                "change-review-content-non-file",
                &CatalogArgs::new().trusted_symbol("kind", change_path_kind_symbol(kind)),
            )],
            Vec::new(),
        ),
    }
}

/// `what-a-content-preview-must-not-claim.md` §5: file content is
/// untrusted text in trusted chrome, exactly like a path or a project
/// name -- `quote_untrusted` applies. `bytes` may not be perfectly
/// valid UTF-8 even after the gate's own NUL-byte sniff passed (RFC-024
/// Decision 4 deliberately chose that sniff over a strict UTF-8 decode);
/// `from_utf8_lossy` is the same tolerant conversion this project's
/// other untrusted-bytes-to-text paths already use rather than a second,
/// stricter one invented here.
///
/// **RFC-042 PR-042-C, D2's visible half**: splits on the raw byte
/// `b'\n'` -- never on a decoded `char` boundary -- so a `\n` can never
/// be bisected out of a multi-byte UTF-8 sequence (`0x0A` cannot appear
/// as a UTF-8 continuation byte, so this split is safe over arbitrary,
/// possibly-invalid bytes without decoding first). Each segment is
/// decoded and escaped **independently**: `quote_untrusted` still
/// escapes every control character it always has (`\r`, `\t`, ANSI
/// escapes, bidi overrides) -- the line break is the only character this
/// slice stops escaping, per RFC-042's own Non-goals. `read_diff_content`
/// (`tekstide-core`) already enforces `policy.max_lines` before this
/// function ever sees `bytes`, using the identical split
/// (`bytes.split(|&b| b == b'\n')`) to count -- "line" means the same
/// thing on both sides, including a trailing newline's own empty final
/// segment counting as one line.
fn change_review_content_body_lines(bytes: &[u8]) -> Vec<ChangeReviewContentLine> {
    bytes
        .split(|&byte| byte == b'\n')
        .map(|line_bytes| {
            ChangeReviewContentLine::from_escaped(&String::from_utf8_lossy(line_bytes))
        })
        .collect()
}

fn change_path_kind_symbol(kind: tekstide_core::project::ChangePathKind) -> &'static str {
    use tekstide_core::project::ChangePathKind;
    match kind {
        ChangePathKind::File => "file",
        ChangePathKind::Directory => "directory",
        ChangePathKind::Symlink => "symlink",
        ChangePathKind::Other => "other",
    }
}

/// Every refusal `read_diff_content` can produce, named -- reusing
/// RFC-024's own gate rather than a second, informal error path.
/// `PathNotDetected` is structurally near-unreachable from this surface
/// (every selectable row already comes from a detected path), kept as
/// an explicit arm rather than a wildcard so a future change that made
/// it reachable would be forced to give it real words, not inherit
/// whatever the wildcard said.
fn change_review_content_error_line(
    catalog: &Catalog,
    error: &tekstide_core::project::DiffContentError,
) -> String {
    use tekstide_core::project::{DiffContentError, DiffGateRefusal};
    match error {
        DiffContentError::Gate(DiffGateRefusal::PathNotDetected) => {
            catalog.get("change-review-content-error-not-detected")
        }
        DiffContentError::Gate(DiffGateRefusal::Access(access_error)) => catalog.get_with_args(
            "change-review-content-error-access",
            &CatalogArgs::new().trusted_symbol(
                "reason",
                file_access_blocked_reason_symbol(access_error.reason),
            ),
        ),
        DiffContentError::Gate(DiffGateRefusal::MetadataUnavailable { .. }) => {
            catalog.get("change-review-content-error-metadata-unavailable")
        }
        DiffContentError::Gate(DiffGateRefusal::TooLarge { len, max, .. }) => catalog
            .get_with_args(
                "change-review-content-error-too-large",
                &CatalogArgs::new().number("len", *len).number("max", *max),
            ),
        DiffContentError::ReadFailed { .. } => {
            catalog.get("change-review-content-error-read-failed")
        }
        // RFC-042 D3: a distinct refusal and a distinct sentence from
        // RFC-024's own byte-bound `TooLarge` above -- a row count, not a
        // byte count, and the two can be hit independently. Not folded
        // into either existing omission count
        // (`omitted_changed_file_count`/`changed_files_omitted_by_detection`):
        // those are about a *list of files*; this is a refusal on *one
        // file's own content*, the same "a refusal is not a count" rule
        // `what-a-legible-preview-must-not-become.md` §5 states.
        DiffContentError::TooManyLines { lines, max, .. } => catalog.get_with_args(
            "change-review-content-error-too-many-lines",
            &CatalogArgs::new()
                .number("lines", *lines as u64)
                .number("max", *max as u64),
        ),
    }
}

fn file_access_blocked_reason_symbol(
    reason: tekstide_core::project::root::FileAccessBlockedReason,
) -> &'static str {
    use tekstide_core::project::root::FileAccessBlockedReason;
    match reason {
        FileAccessBlockedReason::AbsolutePathNotAllowed => "absolute-path-not-allowed",
        FileAccessBlockedReason::InvalidRelativePath => "invalid-relative-path",
        FileAccessBlockedReason::MissingPath => "missing-path",
        FileAccessBlockedReason::PermissionDenied => "permission-denied",
        FileAccessBlockedReason::CannotReadPath => "cannot-read-path",
        FileAccessBlockedReason::RootEscape => "root-escape",
        FileAccessBlockedReason::SymlinkEscape => "symlink-escape",
    }
}

/// PR-020-B: why a real key press reaches transcript content the way
/// it does -- "the most recently launched run in the active project"
/// (`pr-020-b-report-surface.md`'s own answer to the pack's unanswered
/// question: matches `OpenCurrentAgentRunDetail`'s own name,
/// `agent_run_limit` bounds how many could exist, and a selector is a
/// second surface with its own navigation decisions this slice is not
/// for). An empty project renders its own message rather than empty
/// chrome, per the handoff's own "zero-reachable-surface rule, one
/// layer in."
fn agent_run_detail_view(state: &State) -> Element<'_, Message> {
    let Some(project) = state.app_shell.state().active_project() else {
        // Unreachable while routed to `ActiveProjectWorkspace`, the same
        // "fail visible, not panic" fallback every other surface here
        // uses for this case.
        return text(state.catalog.get("agent-run-detail-empty"))
            .size(state.theme.font_size_body())
            .into();
    };
    let Some(run) = project.latest_agent_run_for_display() else {
        return text(state.catalog.get("agent-run-detail-no-runs"))
            .size(state.theme.font_size_body())
            .into();
    };

    let mut lines: Vec<Element<'_, Message>> = Vec::new();

    if let Some(line) = agent_run_detail_restored_line(&state.catalog, run) {
        lines.push(text(line).size(state.theme.font_size_status()).into());
    }

    match agent_run_transcript_window(project, run) {
        Ok((transcript, window)) => {
            for notice in agent_run_detail_notices_for_run(&state.catalog, run, transcript, &window)
            {
                lines.push(text(notice).size(state.theme.font_size_status()).into());
            }
            lines.push(
                text(
                    agent_run_detail_transcript_body(window.content())
                        .as_str()
                        .to_string(),
                )
                .size(state.theme.font_size_body())
                .into(),
            );
        }
        Err(reason) => {
            lines.push(
                text(agent_run_detail_unavailable_line(
                    &state.catalog,
                    run,
                    reason,
                ))
                .size(state.theme.font_size_body())
                .into(),
            );
        }
    }

    // RFC-056 PR-056-D: the controls stay above the report's scrolling content.
    column![
        text(state.catalog.get("agent-run-detail-heading")).size(state.theme.font_size_heading()),
        run_report::controls_view(state, run),
        scrollable(column(lines).spacing(12))
            .style(crate::theme::scrollable_style(state.theme))
            .width(Length::Fill)
            .height(Length::Fill),
    ]
    .spacing(12)
    .into()
}

/// RFC-056 D6/D12: what a restored run says about its ending. `None` for a
/// run this process launched, whose lifecycle notices already say it.
///
/// **A restored run whose ending was not seen says so.** Rendering it as
/// "finished" would state a fact nothing recorded, the `unknown`-versus-zero
/// defect RFC-053 fixed in the other direction.
fn agent_run_detail_restored_line(
    catalog: &Catalog,
    run: &tekstide_core::domain::AgentRun,
) -> Option<String> {
    use tekstide_core::domain::{AgentRunOrigin, RunEnding};
    if run.origin != AgentRunOrigin::RestoredFromRecord {
        return None;
    }
    Some(match &run.ending {
        RunEnding::Ended(at) => catalog.get_with_args(
            "agent-run-detail-restored-ended",
            &CatalogArgs::new().untrusted(
                "ended",
                &tekstide_core::text_safety::quote_untrusted(at.as_str()),
            ),
        ),
        RunEnding::Unknown | RunEnding::NotEnded => {
            catalog.get("agent-run-detail-restored-ending-unknown")
        }
    })
}

/// [`agent_run_detail_notices`] for a run: a restored run's transcript notices
/// **without** the "finished, and the transcript is complete" / "still active"
/// status line, because a restored run's status is [`agent_run_detail_restored_line`]'s
/// to say. The status notice is always the first.
fn agent_run_detail_notices_for_run(
    catalog: &Catalog,
    run: &tekstide_core::domain::AgentRun,
    transcript: &tekstide_core::domain::Transcript,
    window: &tekstide_core::transcript::TranscriptWindow,
) -> Vec<String> {
    let mut notices = agent_run_detail_notices(catalog, transcript, window);
    if run.origin == tekstide_core::domain::AgentRunOrigin::RestoredFromRecord {
        notices.remove(0);
    }
    notices
}

/// PR-020-B: why the transcript for `run` may not be readable -- kept
/// distinct from a generic `bool`/`Option` so [`agent_run_detail_view`]
/// can render an honest reason rather than one flattened "unavailable"
/// message. None of these are expected to fire on the real launch path
/// (a transcript is written for every AI CLI run, per this handoff's
/// own reachability chain) -- they exist because "unreachable in
/// practice" is not "impossible," the same discipline every other
/// best-effort fallback in this module already follows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AgentRunTranscriptUnavailable {
    NoTranscriptRef,
    TranscriptRecordMissing,
    StateRootUnavailable,
    PathResolutionFailed,
    ReadFailed,
}

/// RFC-049 D4′ and RFC-050 D3: when the **run itself records why** it has no
/// transcript, that reason is what the detail says.
///
/// `AgentRunTranscriptUnavailable` describes what the *reader* could not do —
/// no reference, no record, no readable file — and none of those sentences is
/// true of a run that was never given a transcript in the first place. Neither
/// is `DisabledByOptOut`: the user declined nothing here. The reasons are
/// exhaustive on `TranscriptAbsence`, so a future one cannot silently inherit
/// another's words.
fn agent_run_detail_unavailable_line(
    catalog: &Catalog,
    run: &tekstide_core::domain::AgentRun,
    reason: AgentRunTranscriptUnavailable,
) -> String {
    match run.transcript_absence {
        Some(tekstide_core::domain::TranscriptAbsence::WriterLockUnavailable) => {
            catalog.get("agent-run-detail-no-transcript-writer-lock")
        }
        Some(tekstide_core::domain::TranscriptAbsence::BudgetExhausted) => {
            catalog.get("agent-run-detail-no-transcript-budget-exhausted")
        }
        None => catalog.get(agent_run_detail_unavailable_key(reason)),
    }
}

fn agent_run_detail_unavailable_key(reason: AgentRunTranscriptUnavailable) -> &'static str {
    match reason {
        AgentRunTranscriptUnavailable::NoTranscriptRef
        | AgentRunTranscriptUnavailable::TranscriptRecordMissing => {
            "agent-run-detail-no-transcript"
        }
        AgentRunTranscriptUnavailable::StateRootUnavailable
        | AgentRunTranscriptUnavailable::PathResolutionFailed
        | AgentRunTranscriptUnavailable::ReadFailed => "agent-run-detail-read-error",
    }
}

/// PR-020-B: the real production entry point -- resolves the real
/// `$XDG_STATE_HOME`-derived state root, the same one a real launch
/// used to capture this transcript in the first place. See
/// [`agent_run_transcript_window_with_state_root`] for the chain
/// itself and why the state root is a parameter there rather than
/// resolved internally.
fn agent_run_transcript_window<'a>(
    project: &'a tekstide_core::project::ProjectSession,
    run: &tekstide_core::domain::AgentRun,
) -> Result<
    (
        &'a tekstide_core::domain::Transcript,
        tekstide_core::transcript::TranscriptWindow,
    ),
    AgentRunTranscriptUnavailable,
> {
    agent_run_transcript_window_with_state_root(project, run, open_real_agent_run_state_root())
}

/// PR-020-B: the full chain the handoff's own reachability table names
/// -- transcript reference, discoverable transcript record, real state
/// root, reconstructed storage path (`TranscriptPathResolver::resolve_agent_run`,
/// the same resolution the writer used, re-derived rather than trusting
/// the stored `Transcript.storage_path` raw -- re-validates containment
/// on every read, the reader's own defense-in-depth), bounded window
/// read. `still_being_written` mirrors `ProjectSession`'s own private
/// `agent_run_status_is_active` set exactly (`Preparing`/`Running`/
/// `AwaitingApproval`) -- not accessible from this crate, so restated
/// here rather than widened to `pub` for one caller.
///
/// `state_root` is a parameter, the same testability split
/// `attempt_agent_run_launch_with_profile_and_state_root` already
/// established -- found necessary, not merely convenient, while writing
/// this slice's own reachability test: an earlier version of this
/// function called `open_real_agent_run_state_root()` internally, which
/// always re-resolves the developer's real `$XDG_STATE_HOME` regardless
/// of what state root a test's own launch used, and silently failed
/// every read (`ReadFailed`, the real path simply never existing)
/// against a transcript captured under an injected test root. The real
/// production path still resolves the real root, through
/// [`agent_run_transcript_window`]'s own one line -- this split changes
/// nothing about production, only what a test can control.
fn agent_run_transcript_window_with_state_root<'a>(
    project: &'a tekstide_core::project::ProjectSession,
    run: &tekstide_core::domain::AgentRun,
    state_root: Option<std::path::PathBuf>,
) -> Result<
    (
        &'a tekstide_core::domain::Transcript,
        tekstide_core::transcript::TranscriptWindow,
    ),
    AgentRunTranscriptUnavailable,
> {
    let transcript_id = run
        .transcript_ref
        .as_ref()
        .ok_or(AgentRunTranscriptUnavailable::NoTranscriptRef)?;
    let transcript = project
        .transcripts()
        .iter()
        .find(|transcript| &transcript.id == transcript_id)
        .ok_or(AgentRunTranscriptUnavailable::TranscriptRecordMissing)?;
    let state_root = state_root.ok_or(AgentRunTranscriptUnavailable::StateRootUnavailable)?;

    let request = tekstide_core::transcript::TranscriptPathRequest::new(
        state_root,
        project.canonical_root_path().clone(),
        project.id().clone(),
        run.id.clone(),
    );
    let storage_path = tekstide_core::transcript::TranscriptPathResolver
        .resolve_agent_run(request)
        .map_err(|_| AgentRunTranscriptUnavailable::PathResolutionFailed)?;

    let still_being_written = matches!(
        run.status,
        tekstide_core::domain::AgentRunStatus::Preparing
            | tekstide_core::domain::AgentRunStatus::Running
            | tekstide_core::domain::AgentRunStatus::AwaitingApproval
    );
    let window = tekstide_core::project::read_transcript_window(
        &storage_path,
        tekstide_core::transcript::TranscriptReadPolicy::default(),
        still_being_written,
    )
    .map_err(|_| AgentRunTranscriptUnavailable::ReadFailed)?;

    Ok((transcript, window))
}

/// `the-window-boundary.md` §2: escaping happens **at the widget**,
/// using `text_safety::quote_untrusted` -- the one primitive every
/// other escaped surface in this crate uses, never a second one.
/// `TranscriptWindow::content()` is raw bytes (D3, `transcript::reader`'s
/// own doc), not guaranteed valid UTF-8 -- lossy decoding first, the
/// same treatment invalid UTF-8 gets everywhere else untrusted bytes
/// become displayed text in this project. Factored out from
/// [`agent_run_detail_view`] for the same testability reason
/// `approval_history_entry_body`/`trust_grant_dialog_paths` already
/// are: a test can assert on the escaped string directly, without an
/// `iced` widget tree and without a real file on disk.
fn agent_run_detail_transcript_body(content: &[u8]) -> TranscriptBody {
    let lossy_text = String::from_utf8_lossy(content);
    // Review 771: **a transcript's line breaks are line breaks.** The whole text used to go through
    // `quote_untrusted` in one piece, which escapes every control character -- the LF and the CR LF
    // a terminal writes at the end of every line included -- so a card of twenty lines was one
    // run-on paragraph of `<U+000D><U+000A>` markers. An LF, or a CR directly followed by an LF,
    // now ends a line (the same rule `agent::report::render_run_report` quotes a transcript by);
    // each line is quoted on its own, so everything else a line holds -- a lone CR, an ESC, a
    // bidi override -- is still a visible marker, and is isolated within its own line.
    let lines: Vec<String> = lossy_text
        .split_terminator('\n')
        .map(|line| {
            tekstide_core::text_safety::quote_untrusted(line.strip_suffix('\r').unwrap_or(line))
                .as_str()
                .to_owned()
        })
        .collect();
    TranscriptBody(lines.join("\n"))
}

/// Review 771: a transcript, escaped line by line by [`agent_run_detail_transcript_body`] and
/// joined with the one character that is allowed to stay a character: the line break. Only that
/// function builds one, so every character of it other than a break has been through
/// `quote_untrusted`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TranscriptBody(String);

impl TranscriptBody {
    fn as_str(&self) -> &str {
        &self.0
    }
}

/// `the-window-boundary.md`'s own required distinction, rendered as
/// this function's own required shape: **reader window** (this
/// `TranscriptWindow` is a tail slice of a possibly-larger file --
/// `delivered_start() > 0`) and **writer truncation**
/// (`Transcript.truncation_state`, RFC-011's own bounded-writer record
/// of bytes that were never captured to begin with) are two
/// **independent, separately rendered** notices, never merged into one
/// message -- "you are seeing part of this file" and "part of this
/// file was never kept" are different facts about the user's data, and
/// either can be true without the other. `Complete` vs
/// `StillBeingWritten` is a third, also separate. Factored out for the
/// same reason [`agent_run_detail_transcript_body`] is: directly
/// testable against constructed values, no real file needed to prove
/// the two notices render distinctly.
fn agent_run_detail_notices(
    catalog: &Catalog,
    transcript: &tekstide_core::domain::Transcript,
    window: &tekstide_core::transcript::TranscriptWindow,
) -> Vec<String> {
    let mut notices = Vec::new();

    notices.push(catalog.get(match window {
        tekstide_core::transcript::TranscriptWindow::StillBeingWritten { .. } => {
            "agent-run-detail-status-active"
        }
        tekstide_core::transcript::TranscriptWindow::Complete { .. } => {
            "agent-run-detail-status-finished"
        }
    }));

    notices.push(if window.delivered_start() > 0 {
        catalog.get_with_args(
            "agent-run-detail-window-partial",
            &CatalogArgs::new()
                .number("shown_len", window.content().len() as u64)
                .number("total_len", window.total_len())
                .number("delivered_start", window.delivered_start()),
        )
    } else {
        catalog.get_with_args(
            "agent-run-detail-window-full",
            &CatalogArgs::new().number("total_len", window.total_len()),
        )
    });

    if transcript.truncation_state == tekstide_core::domain::TruncationState::Truncated {
        notices.push(catalog.get("agent-run-detail-writer-truncated"));
    }

    notices
}

/// RFC-032, `what-the-trust-dialog-must-say.md` §1: escapes the paths
/// this dialog renders at the widget (`text_safety::quote_untrusted`,
/// the same primitive every other untrusted-text site in this crate
/// uses -- no second one). Factored out from [`trust_grant_dialog_body`]
/// so both are directly testable without going through `iced`'s
/// `Element` tree, the same shape `paste_preview`/`approval_dialog_body`
/// already use.
///
/// Returns the escaped **canonical** path -- what trust actually binds
/// to (`docs/src/contributors/security-decisions.md`) -- and, only when
/// it differs from the escaped root path, the escaped root path too:
/// "show both when they differ," per that same handoff item, for the
/// symlinked-project case.
fn trust_grant_dialog_paths(
    modal: &TrustGrantModal,
) -> (
    tekstide_core::text_safety::DisplayText,
    Option<tekstide_core::text_safety::DisplayText>,
) {
    let canonical = tekstide_core::text_safety::quote_untrusted(
        &modal.canonical_root_path.display().to_string(),
    );
    let secondary = (modal.root_path != modal.canonical_root_path).then(|| {
        tekstide_core::text_safety::quote_untrusted(&modal.root_path.display().to_string())
    });
    (canonical, secondary)
}

/// `degraded` is RFC-047 PR-047-C, D4: whether `AuditHealth::status()`
/// is `Degraded` at the moment this body is composed. Appended last, so
/// the canonical sentence and future-consequence text this dialog
/// already required (§3/§4 of `what-the-trust-dialog-must-say.md`) are
/// unaffected -- this adds one more fact, not a replacement for any of
/// them.
fn trust_grant_dialog_body(catalog: &Catalog, modal: &TrustGrantModal, degraded: bool) -> String {
    let (canonical, secondary) = trust_grant_dialog_paths(modal);
    let mut body = catalog.get_with_args(
        "trust-grant-dialog-body",
        &CatalogArgs::new().untrusted("path", &canonical),
    );
    if let Some(root) = secondary {
        body.push('\n');
        body.push_str(&catalog.get_with_args(
            "trust-grant-dialog-symlink-notice",
            &CatalogArgs::new().untrusted("root_path", &root),
        ));
    }
    if degraded {
        body.push('\n');
        body.push_str(&catalog.get("trust-grant-dialog-degraded-notice"));
    }
    body
}

/// RFC-032: the real trust-grant confirmation dialog --
/// `what-the-trust-dialog-must-say.md`'s own review gate, item by item:
/// the path is escaped at the widget and the canonical one is what's
/// shown ([`trust_grant_dialog_paths`]); focus defaults to `Cancel`
/// (`TrustGrantModal`'s own construction); the canonical sentence and
/// the present-and-future consequence are in `trust-grant-dialog-body`
/// verbatim, not paraphrased; the nine restricted-mode features are not
/// enumerated anywhere here.
fn trust_grant_dialog_view<'a>(
    state: &'a State,
    modal: &'a TrustGrantModal,
) -> Element<'a, Message> {
    // RFC-040 PR-040-B: `Grant` dispatches its own click message;
    // `Cancel` dispatches `ModalDismiss` directly -- same reasoning as
    // `paste_confirmation_modal_view`'s own `button_line`.
    let button_line = |target: TrustGrantButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("trust-grant-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(trust_grant_dialog_body(
            &state.catalog,
            modal,
            state.audit_health.status() == tekstide_core::audit::AuditHealthStatus::Degraded,
        ))
        .size(state.theme.font_size_body())
        .into(),
        button_line(
            TrustGrantButton::Grant,
            "trust-grant-dialog-grant",
            Message::TrustGrantGrantPressed,
        )
        .into(),
        button_line(
            TrustGrantButton::Cancel,
            "trust-grant-dialog-cancel",
            Message::ModalDismiss,
        )
        .into(),
        text(state.catalog.get("trust-grant-dialog-hint"))
            .size(state.theme.font_size_status())
            .into(),
    ];

    modal_dialog_box_split(state, lines, 3)
}

/// RFC-045 PR-045-C, **§5 — this is a security control, not a
/// formatting preference.**
///
/// `display_name` is user-controlled text. A profile with
/// `display_name = "Claude Code"` and `command = "/tmp/x"` is exactly the
/// spoof this confirmation exists to make visible, so the body names the
/// **path `resolve_executable` actually produced** and the **file the
/// profile came from**. It may show the display name too; it never shows
/// it *instead*. That is RFC-018's trusted-UI evidence rule applied to a
/// launch: what the user confirms is the thing that will run.
///
/// RFC-047 §5's wording constraints carry over — state the fact, do not
/// imply danger the profile does not carry, do not imply the user can
/// fix anything from this dialog.
fn configured_profile_dialog_body(
    catalog: &Catalog,
    modal: &ConfiguredProfileConfirmModal,
) -> String {
    let source =
        tekstide_core::text_safety::quote_untrusted(&modal.source_file.display().to_string());
    let args = CatalogArgs::new().untrusted("path", &source);
    let args = match &modal.resolved_executable {
        ResolvedExecutable::Absolute(path) => args.untrusted(
            "executable",
            &tekstide_core::text_safety::quote_untrusted(path),
        ),
        // Review 771: the words between the command and the directories are the catalog's, and
        // each of the two is escaped and isolated on its own.
        ResolvedExecutable::PathLookup { command, searched } => args.composed(
            "executable",
            &catalog.get_text_with_args(
                "configured-profile-dialog-executable-lookup",
                &CatalogArgs::new()
                    .untrusted(
                        "command",
                        &tekstide_core::text_safety::quote_untrusted(command),
                    )
                    .untrusted(
                        "searched",
                        &tekstide_core::text_safety::quote_untrusted(searched),
                    ),
            ),
        ),
    };
    catalog.get_with_args("configured-profile-dialog-body", &args)
}

/// RFC-045 PR-045-C, D4 first use. Same construction as
/// [`trust_grant_dialog_view`]: focus defaults to `Cancel`
/// (`ConfiguredProfileConfirmModal`'s own construction), only `Launch`
/// is a real decision, and the body is composed by
/// [`configured_profile_dialog_body`] rather than assembled here.
fn configured_profile_dialog_view<'a>(
    state: &'a State,
    modal: &'a ConfiguredProfileConfirmModal,
) -> Element<'a, Message> {
    let button_line = |target: ConfiguredProfileButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let mut lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("configured-profile-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(configured_profile_dialog_body(&state.catalog, modal))
            .size(state.theme.font_size_body())
            .into(),
    ];
    // RFC-049 D4′, worded under RFC-047 §5: states the fact and why, implies no
    // danger, and offers no fix from here — there is none to offer, since the
    // bytes that cannot be freed belong to runs that may still be writing.
    if let Some(notice) = configured_profile_transcript_budget_notice(&state.catalog, modal) {
        lines.push(text(notice).size(state.theme.font_size_body()).into());
    }
    lines.extend([
        button_line(
            ConfiguredProfileButton::Launch,
            "configured-profile-dialog-launch",
            Message::ConfiguredProfileLaunchPressed,
        )
        .into(),
        button_line(
            ConfiguredProfileButton::Cancel,
            "configured-profile-dialog-cancel",
            Message::ModalDismiss,
        )
        .into(),
    ]);

    modal_dialog_box_split(state, lines, 2)
}

/// RFC-049 D4′: the launch confirmation says this run's output will not be
/// kept. `None` when the budget is not exhausted — which is every ordinary
/// launch, and the reason this line means something when it does appear.
fn configured_profile_transcript_budget_notice(
    catalog: &Catalog,
    modal: &ConfiguredProfileConfirmModal,
) -> Option<String> {
    modal
        .transcript_budget_exhausted
        .then(|| catalog.get("configured-profile-dialog-transcript-budget-exhausted"))
}

/// RFC-045 PR-045-C, D4 reload. Names how many settings are waiting and
/// that they weaken the current posture — a reduce never reaches here,
/// having already applied.
fn configuration_reload_dialog_view<'a>(
    state: &'a State,
    modal: &'a ConfigurationReloadConfirmModal,
) -> Element<'a, Message> {
    let pending_count = state
        .configuration
        .pending_reload
        .as_ref()
        .map_or(0, |pending| pending.fields.len());
    let button_line = |target: ConfiguredProfileButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("configuration-reload-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(state.catalog.get_with_args(
            "configuration-reload-dialog-body",
            &CatalogArgs::new().number("count", pending_count as u32),
        ))
        .size(state.theme.font_size_body())
        .into(),
        button_line(
            ConfiguredProfileButton::Launch,
            "configuration-reload-dialog-apply",
            Message::ConfigurationReloadApplyPressed,
        )
        .into(),
        button_line(
            ConfiguredProfileButton::Cancel,
            "configuration-reload-dialog-cancel",
            Message::ModalDismiss,
        )
        .into(),
    ];

    modal_dialog_box_split(state, lines, 2)
}

/// RFC-033 PR-033-C: `$count`/`$bytes` are `TranscriptPurgeModal`'s own
/// captured-at-open-time values -- see its doc comment for why these are
/// not re-read live. `what-purge-must-remove.md`'s own required content:
/// what disappears (this project's transcript bytes, named as such, not
/// "data"), the scope ("this project" -- other projects unaffected), and
/// that it cannot be undone. Does not claim purge removes every trace:
/// a tombstone remains, per `purge_project_transcripts`'s own real
/// behavior, and this message says only what the surface can honestly
/// promise.
/// RFC-050 D3: says purge will leave the files that were still being written
/// when the project opened. `None` when there are none.
fn transcript_purge_still_being_written_notice(
    catalog: &Catalog,
    modal: &TranscriptPurgeModal,
) -> Option<String> {
    (modal.still_being_written > 0).then(|| {
        catalog.get_with_args(
            "transcript-purge-dialog-still-being-written",
            &CatalogArgs::new().number("count", modal.still_being_written),
        )
    })
}

/// RFC-050 D3′: says a transcript purge deletes **may** belong to a run still in
/// progress. `None` when none does.
///
/// Response 394 (F3): "may". The count comes from the deletion predicate, which
/// is deliberately conservative — `ReviewReady` and `Detached` read as live — so
/// a run this names can already have finished. What is certainly true is what the
/// line says: the transcript goes either way, and deleting it does not stop a run.
fn transcript_purge_running_run_notice(
    catalog: &Catalog,
    modal: &TranscriptPurgeModal,
) -> Option<String> {
    (modal.running_run_transcripts > 0).then(|| {
        catalog.get_with_args(
            "transcript-purge-dialog-running-run",
            &CatalogArgs::new().number("count", modal.running_run_transcripts),
        )
    })
}

fn transcript_purge_dialog_body(catalog: &Catalog, modal: &TranscriptPurgeModal) -> String {
    catalog.get_with_args(
        "transcript-purge-dialog-body",
        &CatalogArgs::new()
            .number("count", modal.transcript_count)
            .number("bytes", modal.retained_bytes),
    )
}

fn transcript_purge_dialog_view<'a>(
    state: &'a State,
    modal: &'a TranscriptPurgeModal,
) -> Element<'a, Message> {
    // RFC-040 PR-040-B: `Purge` dispatches its own click message;
    // `Cancel` dispatches `ModalDismiss` directly -- same reasoning as
    // `paste_confirmation_modal_view`'s own `button_line`.
    let button_line = |target: TranscriptPurgeButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let mut lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("transcript-purge-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(transcript_purge_dialog_body(&state.catalog, modal))
            .size(state.theme.font_size_body())
            .into(),
        button_line(
            TranscriptPurgeButton::Purge,
            "transcript-purge-dialog-purge",
            Message::TranscriptPurgePressed,
        )
        .into(),
        button_line(
            TranscriptPurgeButton::Cancel,
            "transcript-purge-dialog-cancel",
            Message::ModalDismiss,
        )
        .into(),
        text(state.catalog.get("transcript-purge-dialog-hint"))
            .size(state.theme.font_size_status())
            .into(),
    ];
    // RFC-050 PR-050-C: each notice sits under the body, and is absent when its
    // count is zero.
    let notices = [
        transcript_purge_still_being_written_notice(&state.catalog, modal),
        transcript_purge_running_run_notice(&state.catalog, modal),
    ];
    for (offset, notice) in notices.into_iter().flatten().enumerate() {
        lines.insert(
            2 + offset,
            text(notice).size(state.theme.font_size_body()).into(),
        );
    }

    modal_dialog_box_split(state, lines, 3)
}

/// RFC-039 PR-039-C, `what-closing-a-project-must-not-lose.md` §2:
/// escapes the canonical path this dialog names -- `text_safety::quote_untrusted`,
/// the same primitive every other untrusted-text site in this crate
/// uses, no second one. Factored out from [`project_close_dialog_body`]
/// for the same testability reason `trust_grant_dialog_paths` already
/// is: directly checkable without going through `iced`'s `Element` tree.
fn project_close_dialog_path(modal: &ProjectCloseModal) -> tekstide_core::text_safety::DisplayText {
    tekstide_core::text_safety::quote_untrusted(&modal.canonical_path.display().to_string())
}

fn project_close_dialog_body(catalog: &Catalog, modal: &ProjectCloseModal) -> String {
    let path = project_close_dialog_path(modal);
    catalog.get_with_args(
        "project-close-dialog-body",
        &CatalogArgs::new().untrusted("path", &path),
    )
}

/// §1: the real counts, not vague warning text -- `modal.reasons` is
/// exactly what `assess_project_close` computed at open time
/// (`ProjectCloseModal`'s own doc), so this can only ever say "2 running
/// processes, 1 dirty file," never "this project has unsaved work."
/// Joined and appended in Rust, not through the Fluent template, for the
/// same reason [`project_close_dialog_path`] is factored the way it is:
/// `CloseReason::message` is trusted, fixed-set text with no
/// `CatalogArgs` constructor that fits it (not a number, not untrusted
/// filesystem text, not a `&'static str` literal) -- the same disclosed
/// limitation `surface::board`'s own `trust_label`/`availability_label`
/// already carry.
///
/// **RFC-066 D3, review 503's required fix**: the prefix depends on `can_close`, same as
/// the title/footer below it. `project-close-dialog-live-work-prefix` ("This will end:")
/// is only ever true when the close is actually going ahead -- on the blocked path these are
/// the reason nothing is going ahead, not a consequence of something that is, so the reused
/// prefix asserted the opposite of the blocked title two lines above it.
///
/// **Review 752, item 1: the blocked line lists exactly the reasons that block**
/// ([`close_reason_blocks`]), never a running process, which never blocks a close: it is what a
/// confirmed close would end. A close that can go ahead lists them all, as before.
fn project_close_dialog_reasons_line(catalog: &Catalog, modal: &ProjectCloseModal) -> String {
    let joined = modal
        .reasons
        .iter()
        .filter(|reason| modal.can_close || close_reason_blocks(reason))
        .map(|reason| reason.message.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let prefix_key = if modal.can_close {
        "project-close-dialog-live-work-prefix"
    } else {
        "project-close-dialog-blocked-live-work-prefix"
    };
    format!("{} {joined}", catalog.get(prefix_key))
}

/// The lines under the path in the close dialog (RFC-081 slice E round 3, review 748 round 2).
///
/// **A close that can go ahead** says why it asks, in the quit question's own lines from the same
/// predicate (`quit-dialog-busy-terminals`, `quit-dialog-agent-runs`; each only when its count is
/// not 0), then what ends, by what it is: *"This will end: 2 terminals"*.
///
/// **The blocked dialog** lists, under *"Blocked by:"*, exactly the reasons that block
/// ([`close_reason_blocks`]; review 752, item 1). **A close that can go ahead and has no terminal
/// or agent run to name** keeps the reasons line, rather than say *"This will end:"* with nothing
/// after it.
fn project_close_dialog_lines(catalog: &Catalog, modal: &ProjectCloseModal) -> Vec<String> {
    if !modal.can_close {
        return vec![project_close_dialog_reasons_line(catalog, modal)];
    }
    let counted = |key: &str, count: u32| {
        catalog.get_with_args(key, &CatalogArgs::new().number("count", count))
    };
    let words = &modal.words;
    let mut lines = Vec::new();
    if words.busy_terminals > 0 {
        lines.push(counted("quit-dialog-busy-terminals", words.busy_terminals));
    }
    if words.agent_runs > 0 {
        lines.push(counted("quit-dialog-agent-runs", words.agent_runs));
    }
    let mut ends = Vec::new();
    if words.ending_terminals > 0 {
        ends.push(counted(
            "project-close-dialog-ends-terminals",
            words.ending_terminals,
        ));
    }
    if words.ending_agent_runs > 0 {
        ends.push(counted(
            "project-close-dialog-ends-agent-runs",
            words.ending_agent_runs,
        ));
    }
    if ends.is_empty() {
        lines.push(project_close_dialog_reasons_line(catalog, modal));
    } else {
        lines.push(format!(
            "{} {}",
            catalog.get("project-close-dialog-live-work-prefix"),
            ends.join(", ")
        ));
    }
    lines
}

/// Whether the dialog shows the line *"Backgrounded jobs end too, including jobs run with nohup or
/// disown."* It says what a close ends, so **only a close that can go ahead shows it, and only when
/// at least one terminal ends** (RFC-081 slice E round 4, review 748: a terminal-less agent run has
/// no jobs of that kind). **The blocked dialog never shows it** (review 752, item 1): a blocked
/// close ends nothing.
fn project_close_dialog_shows_the_jobs_line(modal: &ProjectCloseModal) -> bool {
    modal.can_close && modal.words.ending_terminals > 0
}

fn project_close_dialog_view<'a>(
    state: &'a State,
    modal: &'a ProjectCloseModal,
) -> Element<'a, Message> {
    // RFC-040 PR-040-B: `Close` dispatches its own click message;
    // `Cancel` dispatches `ModalDismiss` directly -- the literal same
    // message `Escape` already sends, which is what proves this
    // dialog's own `Cancelled` audit record is identical by click or by
    // key (see `Message::ProjectCloseClosePressed`'s own doc).
    let button_line = |target: ProjectCloseButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    // RFC-066 D3: a modal that opened `can_close: false` asks nothing -- `assess_close`
    // already refused before this dialog existed, so its title says that plainly rather
    // than posing "Close this project?" with no way to answer yes.
    let title_key = if modal.can_close {
        "project-close-dialog-title"
    } else {
        "project-close-dialog-blocked-title"
    };
    let mut lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get(title_key))
            .size(state.theme.font_size_heading())
            .into(),
        text(project_close_dialog_body(&state.catalog, modal))
            .size(state.theme.font_size_body())
            .into(),
    ];
    lines.extend(
        project_close_dialog_lines(&state.catalog, modal)
            .into_iter()
            .map(|line| text(line).size(state.theme.font_size_body()).into()),
    );
    // RFC-043 D1 + RFC-034 D4: named here, before the `Close` button
    // below is ever pressed, not only after in a toast or a changed
    // status line -- see `project_close_dialog_shows_the_jobs_line`'s
    // own doc for why this is conditional rather than always shown.
    if project_close_dialog_shows_the_jobs_line(modal) {
        lines.push(
            text(
                state
                    .catalog
                    .get("project-close-dialog-running-process-detail"),
            )
            .size(state.theme.font_size_body())
            .into(),
        );
    }

    // RFC-066 D3: no `Close` control at all while blocked, not a disabled one -- see
    // `ProjectCloseModal::can_close`'s own doc for why. The single remaining control
    // dispatches `ModalDismiss` directly, the same message Escape already sends, which is
    // what makes its own `Blocked` audit record identical by click or by key.
    let mut footer: Vec<Element<'_, Message>> = Vec::new();
    if modal.can_close {
        footer.push(
            button_line(
                ProjectCloseButton::Close,
                "project-close-dialog-close",
                Message::ProjectCloseClosePressed,
            )
            .into(),
        );
        footer.push(
            button_line(
                ProjectCloseButton::Cancel,
                "project-close-dialog-cancel",
                Message::ModalDismiss,
            )
            .into(),
        );
        footer.push(
            text(state.catalog.get("project-close-dialog-hint"))
                .size(state.theme.font_size_status())
                .into(),
        );
    } else {
        footer.push(
            button_line(
                ProjectCloseButton::Cancel,
                "project-close-dialog-dismiss",
                Message::ModalDismiss,
            )
            .into(),
        );
        footer.push(
            text(state.catalog.get("project-close-dialog-blocked-hint"))
                .size(state.theme.font_size_status())
                .into(),
        );
    }
    let footer_len = footer.len();
    lines.extend(footer);

    modal_dialog_box_split(state, lines, footer_len)
}

// ---------------------------------------------------------------------------------------------
// RFC-081 slice B: asking before quitting. D1 (whether to ask), D4 (the order), D5 (what could not
// be kept or confirmed), D6 (the edges).
// ---------------------------------------------------------------------------------------------

/// RFC-081 D1: reads every open project for the quit. The counts are `assess_close`'s own, and each
/// terminal that no active agent run owns is read from its real session. **A terminal the project
/// lists as active and this crate holds no pane for cannot be read, and counts as running
/// something**: a failure to read only ever adds a question.
fn quit_readings(state: &State) -> Vec<tekstide_core::quit::ProjectQuitReading> {
    state
        .app_shell
        .state()
        .projects()
        .iter()
        .map(|project| quit_reading_of(state, project))
        .collect()
}

/// What is known about one open project: the reading [`quit_readings`] takes of each, and the one
/// the project close takes of its own project (RFC-081 slice E), so that both read each terminal
/// the same way and never through a second predicate (RFC-066 D4).
fn quit_reading_of(
    state: &State,
    project: &tekstide_core::project::ProjectSession,
) -> tekstide_core::quit::ProjectQuitReading {
    let inventory = project.quit_inventory();
    let terminals = inventory
        .unowned_terminals
        .iter()
        .map(|terminal_id| {
            state
                .terminal_panes
                .iter()
                .find(|pane| pane.terminal_id() == terminal_id)
                .map_or(
                    tekstide_core::runtime::terminal::TerminalActivity::RunningSomething,
                    crate::surface::terminal::TerminalPane::activity,
                )
        })
        .collect();
    tekstide_core::quit::ProjectQuitReading {
        project_id: project.id().clone(),
        canonical_path: project.canonical_root_path().clone(),
        resources: project.close_resource_summary().clone(),
        terminals,
        open_terminals: inventory.open_terminals,
        active_agent_runs: inventory.active_agent_runs,
    }
}

/// RFC-081 D1, D4, D6: a close request. **A second one, while the dialog is open or while quitting,
/// changes nothing**, because the slot is taken. Otherwise it takes the slot, keeping whatever was
/// in it for **Cancel** to put back, and either asks (D2) or, when nothing would be lost, goes
/// straight to D4's first step.
fn begin_quit_request(state: &mut State) -> Task<Message> {
    if matches!(state.modal, Some(ModalContent::Quit(_))) {
        return Task::none();
    }
    let assessment = tekstide_core::quit::assess_quit(&quit_readings(state));
    let restore = state.modal.take().map(Box::new);
    match assessment {
        tekstide_core::quit::QuitAssessment::Ask(question) => {
            state.modal = Some(ModalContent::Quit(QuitModal {
                phase: QuitPhase::Asking {
                    question,
                    recovery_on: state.configuration.recovery_persist_unsaved_buffers(),
                    // The safe default: not quitting. `Enter` on a stray keystroke can only cancel.
                    focus: QuitButton::Cancel,
                },
                restore,
            }));
            bring_window_forward(state)
        }
        tekstide_core::quit::QuitAssessment::NothingWouldBeLost => run_quit_steps(state, restore),
    }
}

/// RFC-081 D7 (review 746, review 747), on every platform: when the question opens, the window is
/// restored, brought forward, and asks for the user's attention. `Cmd+Q` with the window minimised,
/// or a taskbar's *Close* on a minimised window, would otherwise open the question where nobody can
/// see it: a quit that seems to do nothing.
///
/// Three calls, because no one of them works everywhere: a compositor may refuse focus (`winit`
/// documents `gain_focus` as unsupported on Wayland), and that is where `request_user_attention`
/// does work (RFC-058 D9, as `ProjectAttentionRequested`). Best effort: with no window id learned
/// yet this does nothing. [`withdraw_window_attention`] takes the request back when the question
/// closes.
fn bring_window_forward(state: &State) -> Task<Message> {
    match state.window_id {
        Some(window_id) => Task::batch([
            iced::window::minimize(window_id, false),
            iced::window::gain_focus(window_id),
            iced::window::request_user_attention(
                window_id,
                Some(iced::window::UserAttention::Informational),
            ),
        ]),
        None => Task::none(),
    }
}

/// RFC-081 D7 (review 747): the quit question's attention request is withdrawn when the question
/// leaves the screen, by **Cancel**, `Escape`, or the steps of quitting. A taskbar flag left after
/// Cancel would claim that something still waits.
fn withdraw_window_attention(state: &State) -> Task<Message> {
    match state.window_id {
        Some(window_id) => iced::window::request_user_attention(window_id, None),
        None => Task::none(),
    }
}

/// RFC-081 D7: retargets `winit`'s Quit item, once the window exists. If it cannot, `Cmd+Q` stays
/// what it was (`terminate:`, no question), which is the safe state, and says so on stderr.
#[cfg(target_os = "macos")]
fn install_quit_menu() {
    let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
        eprintln!("tekstide: Cmd+Q was not changed: the update did not run on the main thread");
        return;
    };
    match crate::quit_menu::install(mtm, crate::quit_menu::terminate) {
        // One readiness line, like `TEKSTIDE_FIRST_FRAME_PRESENTED`: a CI step waits for it.
        Ok(_) => eprintln!("TEKSTIDE_QUIT_MENU_RETARGETED"),
        Err(error) => eprintln!("tekstide: Cmd+Q was not changed: {error:?}"),
    }
}

/// RFC-081 D4 step 1, then step 2. **Nothing has ended yet when the recovery write fails**, so it
/// stops here with D5's first case, and **Cancel** still goes back.
fn run_quit_steps(state: &mut State, restore: Option<Box<ModalContent>>) -> Task<Message> {
    let failed = write_recovery_for_quit(state);
    if !failed.is_empty() {
        state.modal = Some(ModalContent::Quit(QuitModal {
            phase: QuitPhase::RecoveryFailed {
                files: failed,
                focus: QuitButton::Cancel,
            },
            restore,
        }));
        return Task::none();
    }
    start_quit_sweep(state, restore)
}

/// RFC-081 D4 step 1: every dirty document's recovery record, when recovery is on (**with it off
/// there is nothing to write**). Returns the documents whose text **could not be kept**, as
/// absolute paths: those whose record was refused or failed, and, when the state directory could not
/// be found at all, every document with unsaved changes.
fn write_recovery_for_quit(state: &mut State) -> Vec<std::path::PathBuf> {
    if !state.configuration.recovery_persist_unsaved_buffers() {
        return Vec::new();
    }
    let pass = recovery_pass(state);
    let failed = if pass.state_root_available {
        pass.refused_paths
    } else {
        pass.dirty_paths
    };
    state.recovery_persist_refusals = pass.refusals;
    failed
}

/// RFC-081 D5: which project each live terminal's session belongs to, read before the sweep.
fn quit_sessions(state: &State) -> Vec<QuitSession> {
    state
        .terminal_panes
        .iter()
        .filter_map(|pane| {
            let session_id = pane.session_id()?;
            let project = state.app_shell.state().project(pane.project_id())?;
            Some(QuitSession {
                session_id,
                project_path: project.canonical_root_path().clone(),
            })
        })
        .collect()
}

/// RFC-081 D4 step 2: **one** sweep over every live terminal at once, off the UI thread, so the
/// window keeps drawing *Quitting…*. The wait is bounded by the sweep's own deadlines (about 3.2 s at the most, reached only when a
/// session refuses to end).
/// A thread that could not start, or one that panicked, answers `None`: not confirmed.
fn start_quit_sweep(state: &mut State, restore: Option<Box<ModalContent>>) -> Task<Message> {
    let sessions = quit_sessions(state);
    state.modal = Some(ModalContent::Quit(QuitModal {
        phase: QuitPhase::Quitting { sessions },
        restore,
    }));
    let sweep = state.quit_sweep_runner;
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    // A failed spawn drops `sender`, which the receiver reads as `None`.
    let _ = std::thread::Builder::new()
        .name("tekstide-quit-sweep".to_owned())
        .spawn(move || {
            let _ = sender.send(sweep());
        });
    Task::perform(
        async move { receiver.await.ok() },
        Message::QuitSweepFinished,
    )
}

/// RFC-081 D4 step 3 and D5's second case. A result that arrives when the window is not quitting
/// changes nothing. **Exit only when every session was confirmed**; otherwise say so first, naming
/// the projects whose sessions were not (all of them, when the sweep could not tell which).
fn finish_quit_sweep(
    state: &mut State,
    detail: Option<tekstide_core::runtime::terminal::ExitSweepDetail>,
) -> Task<Message> {
    let Some(ModalContent::Quit(modal)) = state.modal.as_mut() else {
        return Task::none();
    };
    let QuitPhase::Quitting { sessions } = &modal.phase else {
        return Task::none();
    };
    let confirmed = detail.as_ref().is_some_and(|detail| {
        !detail.report.registry_unavailable
            && detail.report.unconfirmed == 0
            && detail.unconfirmed_sessions.is_empty()
    });
    if confirmed {
        return exit_task(state);
    }
    // With the list of unconfirmed sessions: name their projects. Without it (no result, or the
    // registry could not be read): every project that had a terminal.
    let which: Option<&[i32]> = match &detail {
        Some(detail) if !detail.report.registry_unavailable => {
            Some(detail.unconfirmed_sessions.as_slice())
        }
        _ => None,
    };
    let mut projects: Vec<std::path::PathBuf> = Vec::new();
    for session in sessions {
        let named = match which {
            Some(ids) => ids.contains(&session.session_id),
            None => true,
        };
        if named && !projects.contains(&session.project_path) {
            projects.push(session.project_path.clone());
        }
    }
    modal.phase = QuitPhase::NotConfirmed { projects };
    Task::none()
}

/// RFC-081 D4 step 3. `exit_issued` is for a test to read: the `Task` itself cannot be.
fn exit_task(state: &mut State) -> Task<Message> {
    state.exit_issued = true;
    iced::exit()
}

fn perform_quit_action(state: &mut State, action: QuitAction) -> Task<Message> {
    match action {
        QuitAction::Nothing => Task::none(),
        QuitAction::Exit => exit_task(state),
        QuitAction::Cancel => {
            // D6: exactly what was there before the close request, which may be nothing.
            if let Some(ModalContent::Quit(modal)) = state.modal.take() {
                state.modal = modal.restore.map(|restored| *restored);
            }
            evaluate_promotion(state);
            withdraw_window_attention(state)
        }
        QuitAction::Quit => {
            let Some(ModalContent::Quit(modal)) = state.modal.take() else {
                return Task::none();
            };
            let withdrawal = withdraw_window_attention(state);
            Task::batch([withdrawal, run_quit_steps(state, modal.restore)])
        }
        QuitAction::QuitAnyway => {
            let Some(ModalContent::Quit(modal)) = state.modal.take() else {
                return Task::none();
            };
            let withdrawal = withdraw_window_attention(state);
            Task::batch([withdrawal, start_quit_sweep(state, modal.restore)])
        }
    }
}

fn activate_quit_dialog(state: &mut State) -> Task<Message> {
    let action = match &state.modal {
        Some(ModalContent::Quit(modal)) => quit_action_for_activate(modal),
        _ => QuitAction::Nothing,
    };
    perform_quit_action(state, action)
}

fn dismiss_quit_dialog(state: &mut State) -> Task<Message> {
    let action = match &state.modal {
        Some(ModalContent::Quit(modal)) => quit_action_for_dismiss(modal),
        _ => QuitAction::Nothing,
    };
    perform_quit_action(state, action)
}

/// RFC-081 D2: at most this many project (or file) paths are listed, then *"and N more"*.
const QUIT_DIALOG_LISTED_PATHS: usize = 5;

/// The listing the quit dialog uses for projects and for files: an optional prefix, at most five
/// paths each escaped and bounded as the project close shows one (`bounded_quoted_path`), then
/// *"and N more"*.
fn quit_dialog_path_lines(
    catalog: &Catalog,
    paths: &[std::path::PathBuf],
    with_prefix: bool,
) -> Vec<String> {
    let mut lines = Vec::new();
    if with_prefix && !paths.is_empty() {
        lines.push(catalog.get("quit-dialog-projects-prefix"));
    }
    for path in paths.iter().take(QUIT_DIALOG_LISTED_PATHS) {
        lines.push(
            bounded_quoted_path(&path.display().to_string())
                .as_str()
                .to_owned(),
        );
    }
    if paths.len() > QUIT_DIALOG_LISTED_PATHS {
        let more = u32::try_from(paths.len() - QUIT_DIALOG_LISTED_PATHS).unwrap_or(u32::MAX);
        lines.push(catalog.get_with_args(
            "quit-dialog-more",
            &CatalogArgs::new().number("count", more),
        ));
    }
    lines
}

/// RFC-081 D2: the question's lines, **one per kind that is present, in the order the strings were
/// given**; a kind with a count of 0 is absent. *"All terminals close"* shows whenever any terminal
/// is open, counted or not, so an idle terminal that was not counted is not read as one that
/// survives. The unsaved-file line follows `persist_unsaved_buffers`, and is never both.
fn quit_dialog_question_lines(
    catalog: &Catalog,
    question: &tekstide_core::quit::QuitQuestion,
    recovery_on: bool,
) -> Vec<String> {
    let counted = |key: &str, count: u32| {
        catalog.get_with_args(key, &CatalogArgs::new().number("count", count))
    };
    let mut lines = Vec::new();
    if question.busy_terminals > 0 {
        lines.push(counted(
            "quit-dialog-busy-terminals",
            question.busy_terminals,
        ));
    }
    if question.agent_runs > 0 {
        lines.push(counted("quit-dialog-agent-runs", question.agent_runs));
    }
    if question.any_terminal_open {
        lines.push(catalog.get("quit-dialog-everything-ends"));
    }
    if question.unsaved_files > 0 {
        let key = if recovery_on {
            "quit-dialog-unsaved-kept"
        } else {
            "quit-dialog-unsaved-lost"
        };
        lines.push(counted(key, question.unsaved_files));
    }
    if question.pending_approvals > 0 {
        lines.push(counted(
            "quit-dialog-pending-approvals",
            question.pending_approvals,
        ));
    }
    if question.review_ready_changes > 0 {
        lines.push(counted(
            "quit-dialog-review-ready",
            question.review_ready_changes,
        ));
    }
    if question.projects_not_checked > 0 {
        lines.push(counted(
            "quit-dialog-not-checked",
            question.projects_not_checked,
        ));
    }
    let paths: Vec<std::path::PathBuf> = question
        .projects
        .iter()
        .map(|project| project.canonical_path.clone())
        .collect();
    lines.extend(quit_dialog_path_lines(catalog, &paths, true));
    lines.push(catalog.get("quit-dialog-kept"));
    lines
}

/// What the quit question says: its own lines, and (RFC-082 slice A) one more when mimlys tasks
/// started here are followed. **A followed task alone never opens the question** -- the question
/// is assessed from the readings of terminals, runs, files, approvals and changes, none of which
/// a mimlys task is; this line only rides along when the question is open for another reason.
fn quit_dialog_lines(
    state: &State,
    question: &tekstide_core::quit::QuitQuestion,
    recovery_on: bool,
) -> Vec<String> {
    let mut lines = quit_dialog_question_lines(&state.catalog, question, recovery_on);
    let followed = state.mimlys.followed_total();
    if followed > 0 {
        let line = state.catalog.get_with_args(
            "quit-dialog-mimlys-tasks",
            &CatalogArgs::new().number("count", followed),
        );
        // Before the closing "kept" line, which stays last.
        let at = lines.len().saturating_sub(1);
        lines.insert(at, line);
    }
    lines
}

fn quit_dialog_view<'a>(state: &'a State, modal: &'a QuitModal) -> Element<'a, Message> {
    let heading = |content: String| -> Element<'a, Message> {
        text(content).size(state.theme.font_size_heading()).into()
    };
    let body = |content: String| -> Element<'a, Message> {
        text(content).size(state.theme.font_size_body()).into()
    };
    let hint = |key: &str| -> Element<'a, Message> {
        text(state.catalog.get(key))
            .size(state.theme.font_size_status())
            .into()
    };
    // `Quit` dispatches its own click message; `Cancel` dispatches `ModalDismiss`, the literal
    // message `Escape` sends, so a click and a key cannot decide differently.
    let button_line = |focused: bool, label_key: &str, on_press: Message| -> Element<'a, Message> {
        let marker = if focused { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
        .into()
    };

    match &modal.phase {
        QuitPhase::Asking {
            question,
            recovery_on,
            focus,
        } => {
            let mut lines = vec![heading(state.catalog.get("quit-dialog-title"))];
            let question_lines = quit_dialog_lines(state, question, *recovery_on);
            lines.extend(question_lines.into_iter().map(body));
            let footer = vec![
                button_line(
                    *focus == QuitButton::Quit,
                    "quit-dialog-quit",
                    Message::QuitDialogQuitPressed,
                ),
                button_line(
                    *focus == QuitButton::Cancel,
                    "quit-dialog-cancel",
                    Message::ModalDismiss,
                ),
                hint("quit-dialog-hint"),
            ];
            let footer_len = footer.len();
            lines.extend(footer);
            modal_dialog_box_split(state, lines, footer_len)
        }
        QuitPhase::RecoveryFailed { files, focus } => {
            let count = u32::try_from(files.len()).unwrap_or(u32::MAX);
            let mut lines = vec![
                heading(state.catalog.get("quit-dialog-recovery-failed-title")),
                body(state.catalog.get_with_args(
                    "quit-dialog-recovery-failed-body",
                    &CatalogArgs::new().number("count", count),
                )),
            ];
            lines.extend(
                quit_dialog_path_lines(&state.catalog, files, false)
                    .into_iter()
                    .map(body),
            );
            let footer = vec![
                button_line(
                    *focus == QuitButton::Quit,
                    "quit-dialog-recovery-failed-quit",
                    Message::QuitDialogQuitPressed,
                ),
                button_line(
                    *focus == QuitButton::Cancel,
                    "quit-dialog-recovery-failed-cancel",
                    Message::ModalDismiss,
                ),
                hint("quit-dialog-hint"),
            ];
            let footer_len = footer.len();
            lines.extend(footer);
            modal_dialog_box_split(state, lines, footer_len)
        }
        QuitPhase::Quitting { .. } => modal_dialog_box_split(
            state,
            vec![heading(state.catalog.get("quit-dialog-quitting"))],
            0,
        ),
        QuitPhase::NotConfirmed { projects } => {
            let mut lines = vec![
                heading(state.catalog.get("quit-dialog-not-confirmed-title")),
                body(state.catalog.get("quit-dialog-not-confirmed-body")),
            ];
            lines.extend(
                quit_dialog_path_lines(&state.catalog, projects, true)
                    .into_iter()
                    .map(body),
            );
            let footer = vec![
                button_line(
                    true,
                    "quit-dialog-not-confirmed-quit",
                    Message::QuitDialogQuitPressed,
                ),
                hint("quit-dialog-not-confirmed-hint"),
            ];
            let footer_len = footer.len();
            lines.extend(footer);
            modal_dialog_box_split(state, lines, footer_len)
        }
    }
}

fn external_change_modal_view<'a>(
    state: &'a State,
    modal: &'a ExternalChangeModal,
) -> Element<'a, Message> {
    // RFC-040 PR-040-B: `Reload` dispatches its own click message;
    // `Dismiss` dispatches `ModalDismiss` directly -- same reasoning as
    // `paste_confirmation_modal_view`'s own `button_line`.
    let button_line = |target: ExternalChangeButton, label_key: &str, on_press: Message| {
        let marker = if modal.focus == target { "> " } else { "  " };
        crate::theme::button(
            state.theme,
            text(format!("{marker}{}", state.catalog.get(label_key)))
                .size(state.theme.font_size_body()),
        )
        .on_press(on_press)
    };

    let lines: Vec<Element<'_, Message>> = vec![
        text(state.catalog.get("external-change-dialog-title"))
            .size(state.theme.font_size_heading())
            .into(),
        text(external_change_dialog_body(
            &state.catalog,
            &modal.relative_path,
            modal.had_local_edits,
        ))
        .size(state.theme.font_size_body())
        .into(),
        button_line(
            ExternalChangeButton::Reload,
            "external-change-dialog-reload",
            Message::ExternalChangeReloadPressed,
        )
        .into(),
        button_line(
            ExternalChangeButton::Dismiss,
            "external-change-dialog-dismiss",
            Message::ModalDismiss,
        )
        .into(),
        text(state.catalog.get("external-change-dialog-hint"))
            .size(state.theme.font_size_status())
            .into(),
    ];

    modal_dialog_box_split(state, lines, 3)
}

// `pub(crate)`, PR-076-D3: `theme::tests` reuses `tests::production_sources`
// rather than duplicating its source-walk.
#[cfg(test)]
pub(crate) mod tests;
