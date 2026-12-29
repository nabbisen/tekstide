mod chord;

pub use chord::{Chord, ChordError};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum NavigationAction {
    OpenProjectBoard,
    /// RFC-038 PR-038-B: reveals the path field on the Project Board and
    /// focuses it -- the second-project case PR-038-A's own field does
    /// not serve, since that one only shows while the board is empty.
    /// Distinct from `SwitchActiveProject`: that action is for cycling
    /// between projects already open (`AppState::switch_active_project`,
    /// still `Configurable`/`None`, unrelated to this one); this one is
    /// for adding a project that is not open yet.
    OpenProjectEntryField,
    SwitchActiveProject,
    ToggleProjectMode,
    /// Terminal launch UX handoff: launches a new terminal in the active
    /// project. Distinct from `ToggleProjectMode` -- that flips between
    /// Content and Terminal Immersion with no side effect on session
    /// state; this always lands in Terminal Immersion and always
    /// attempts to create a new session, whichever mode was active.
    LaunchTerminal,
    /// RFC-018 PR-018-B: pastes real clipboard content into the
    /// currently keyboard-focused terminal, gated through
    /// `TerminalInputPolicy::evaluate` before any byte reaches a PTY.
    /// Distinct from typed keystrokes (`RoutedInput::Terminal`): this is
    /// a global keybinding rather than terminal-focus-routed input,
    /// since reading the clipboard is real I/O the shell crate performs
    /// once per press, not a per-keystroke encoding.
    PasteIntoTerminal,
    /// RFC-019 PR-019-D: saves the active project's open document through
    /// `save_active_document`. Global keybinding rather than a
    /// content-surface-routed key for the same reason `PasteIntoTerminal`
    /// is: it needs real I/O (the file write, plus the on-disk conflict
    /// check) and reads whichever document is open at press time, not a
    /// per-keystroke encoding.
    SaveActiveDocument,
    /// RFC-057 D3: `Ctrl+Z`, the universal undo convention. Global rather
    /// than editor-surface-routed, the same reasoning `SaveActiveDocument`
    /// already carries: it needs a real document-level write
    /// (`TextDocument::undo_operation`) and acts on whichever document is
    /// open at press time, not a per-keystroke encoding through
    /// `apply_edit_key`.
    UndoActiveDocument,
    /// The mirror of `UndoActiveDocument`: `Ctrl+Shift+Z`.
    RedoActiveDocument,
    /// **Review 771:** makes the next terminal of the active project, in the session bar's
    /// order, the `Primary` one, and wraps around; with one session or none it does nothing.
    /// Replaces `CycleVisibleTerminalSession`, a dead action whose certificate said there was
    /// no way to bring an existing session back to `Primary`: there is one now. Shell-local,
    /// like `SwitchActiveDocument`: the session set and its order live in the shell's panes.
    NextTerminal,
    /// **Review 771:** the mirror of `NextTerminal`: the previous session, wrapping.
    PreviousTerminal,
    /// RFC-022 PR-022-D: launches a real AgentRun in the active project,
    /// through a code-defined profile (`AiCliProfile::default_for_host`)
    /// resolved at launch time -- see response 218. Distinct from
    /// `LaunchTerminal`: the spawned process is an AI CLI under transcript
    /// capture/audit, not a plain shell, and the launch can be refused
    /// (no executable found, workspace discovery blocked in a Restricted
    /// project, resource limit reached) the way `LaunchTerminal` can.
    LaunchAgentRun,
    OpenCurrentAgentRunDetail,
    /// RFC-022 PR-022-E: opens the active project's `ApprovalHistory`
    /// surface -- named for what it renders (response 233: the surface
    /// shows every retained request, decided and expired included, not
    /// only ones still awaiting a decision, so the action's own name
    /// must not promise a "pending" subset the surface does not show).
    /// Renamed from `OpenPendingApproval`, the same identifier this
    /// action was declared under before the surface it opens had a
    /// name -- the seventh instance of "wired with no reader" this RFC
    /// has found was this exact action having no `app_command_for` arm
    /// at all until this response.
    OpenApprovalHistory,
    /// RFC-032: opens the active project's `TrustSettings` surface,
    /// where granting and revoking workspace trust actually happen --
    /// the second real `open_surface`-conditional dispatch after
    /// `OpenApprovalHistory`.
    OpenTrustSettings,
    OpenDiffReview,
    OpenSafeCloseDialog,
    OpenCommandPalette,
    /// RFC-038 PR-038-C: opens the Help modal, reachable from anywhere
    /// -- including Terminal Immersion, which `0.12.1`'s board-only
    /// keyboard list left unserved. Reference material (the derived
    /// keyboard list), not a working surface -- RFC-039's second
    /// principle is exactly this distinction, named a slice early.
    OpenHelp,
    /// RFC-038 PR-038-G: opens the folder browser (`ModalContent::
    /// FolderBrowser`) -- the owner's overturn of D1, a visible-control
    /// accelerator alongside the real button on the Project Board, not
    /// the only route to it.
    OpenFolderBrowser,
    /// RFC-045 PR-045-C, D5: re-reads and re-validates the user's
    /// `config.toml`. RFC-023 §Hot Reload specifies "a command or API
    /// call"; the API call existed (`ConfigStore::reload`) and no
    /// command did, so a file a user edited stayed unread until restart.
    ///
    /// **A global action rather than a surface-local one, and the RFC's
    /// own wording is worth reconciling here.** D5 says "one action in
    /// RFC-044's surface-action registry"; RFC-044's `SurfaceAction`
    /// registry is scoped to actions *within* a surface, each bound to a
    /// bare key valid only there (Enter, Space, Delete). Reloading
    /// configuration belongs to no surface -- and the RFC's own settled
    /// details call for "a chord," which is this registry's shape, not
    /// that one's. Both registries feed the Help modal and `--help`
    /// through exhaustive matches, so D5's actual requirement -- that it
    /// appear there *by construction rather than by remembering* -- is
    /// met either way.
    ReloadConfiguration,
    /// RFC-065 PR-065-C, D5: cycles to the next open document in the active project, wrapping,
    /// a no-op with fewer than two open -- the direct analogue of `SwitchActiveProject` for
    /// documents instead of projects. **Keyboard-only, deliberately** (`control_coverage`'s own
    /// `KeyboardOnly` entry): D11/the RFC's own non-goal name "a tab bar for documents, if a
    /// simpler switcher reaches the same place" as the alternative this is, not a gap awaiting
    /// one. A document's own cursor and viewport live on `TextDocument` itself, so switching
    /// restores them for free, by construction, rather than through any explicit save/restore
    /// step.
    SwitchActiveDocument,
    /// RFC-065 PR-065-D, D6: saves every open document, not only the active one -- new work,
    /// not a loop around `SaveActiveDocument`. `Ctrl+Shift+S`, the near-universal "save all"
    /// convention, in the same class of pre-existing muscle memory `SaveActiveDocument`/
    /// `UndoActiveDocument`/`RedoActiveDocument`/`PasteIntoTerminal` already are -- not a
    /// `Ctrl+Alt+<letter>` this crate mints, the same reasoning `SwitchActiveDocument` above
    /// does not use either because unlike that one, "save all" already has a universal
    /// keyboard convention to match.
    SaveAllDocuments,
    /// RFC-059 D7: opens the audit view, a new top-level destination
    /// (`AppRoute::AuditView`) rather than a `ProjectOpenSurface` --
    /// reachable with no active project, since the audit store is
    /// app-wide. Global, in the top bar's chrome alongside `OpenHelp`,
    /// not nested inside `TrustSettings` the way `OpenDiffReview`'s own
    /// button is: `what-the-audit-view-must-not-do.md`'s whole premise
    /// is a surface that shows what happened across every project, so
    /// requiring one to already be open would contradict it.
    OpenAuditView,
    /// RFC-076 D1, PR-076-B: sets the whole-UI scale factor to
    /// `tekstide_core::interface_scale::INTERFACE_SCALE_STEPS[0]`
    /// (smallest) -- one of five absolute-step actions, `SetInterfaceScale
    /// ToStep2` through `SetInterfaceScaleToStep5` below it. Absolute, not
    /// relative: this is "the interface is now exactly this size," never
    /// "one notch smaller than whatever it was," which is what makes the
    /// set bounded and enumerated by construction (D1) rather than by a
    /// clamp on a repeatable `+`/`-` accumulator -- the original chords
    /// `Ctrl+=`/`Ctrl+-` the RFC first specified would have needed.
    SetInterfaceScaleToStep1,
    /// The second step -- `tekstide_core::interface_scale::
    /// INTERFACE_SCALE_STEPS[1]`, which is also [`tekstide_core::
    /// interface_scale::INTERFACE_SCALE_RESET`]'s own value today. A
    /// distinct action from `ResetInterfaceScale` even so: see that
    /// action's own doc comment for why the two are not the same thing
    /// wearing two names.
    SetInterfaceScaleToStep2,
    /// The third step -- `tekstide_core::interface_scale::
    /// INTERFACE_SCALE_STEPS[2]`.
    SetInterfaceScaleToStep3,
    /// The fourth step -- `tekstide_core::interface_scale::
    /// INTERFACE_SCALE_STEPS[3]`.
    SetInterfaceScaleToStep4,
    /// The fifth and largest step -- `tekstide_core::interface_scale::
    /// INTERFACE_SCALE_STEPS[4]`.
    SetInterfaceScaleToStep5,
    /// RFC-076 D1: resets the scale to exactly `tekstide_core::
    /// interface_scale::INTERFACE_SCALE_RESET` (`1.0`) -- not "jump to
    /// step 2," even though the two coincide today. A fixed escape hatch
    /// independent of the step table, the same way `Ctrl+0` resets zoom
    /// to "100%" in a browser regardless of which preset the zoom menu
    /// currently shows, so a future change to the step values can never
    /// silently change what this chord does.
    ResetInterfaceScale,
    /// **RFC-083 T3 (review 763):** opens the theme picker, a modal of the three built-in themes.
    /// `Ctrl+Alt+E` (*appEarance*): `L` locks the screen on common Linux desktops, and every other
    /// mnemonic letter is taken. Shell-local like `OpenHelp`: the modal is `state.modal`, never
    /// part of core's route and mode model. Keyboard-only, deliberately (`control_coverage`):
    /// the file is the interface, and the picker is a way to set one line of it.
    OpenThemePicker,
    /// **RFC-082 slice A (review 772):** opens the active project's mimlys surface: the tasks started
    /// from this project, and the way to start one. `Ctrl+Alt+I`: `M` is the project mode toggle's, so
    /// the order named `I` (the *i* of mimlys). Opening it runs nothing.
    OpenMimlys,
}

impl NavigationAction {
    /// Every action, in declaration order. `config_name` is an exhaustive match,
    /// so adding an action without a name does not compile; a test holds this
    /// list to the policy so adding one without a rule does not pass.
    pub const ALL: [NavigationAction; 32] = [
        Self::OpenProjectBoard,
        Self::OpenProjectEntryField,
        Self::SwitchActiveProject,
        Self::ToggleProjectMode,
        Self::LaunchTerminal,
        Self::PasteIntoTerminal,
        Self::SaveActiveDocument,
        Self::UndoActiveDocument,
        Self::RedoActiveDocument,
        Self::NextTerminal,
        Self::PreviousTerminal,
        Self::LaunchAgentRun,
        Self::OpenCurrentAgentRunDetail,
        Self::OpenApprovalHistory,
        Self::OpenTrustSettings,
        Self::OpenDiffReview,
        Self::OpenSafeCloseDialog,
        Self::OpenCommandPalette,
        Self::OpenHelp,
        Self::OpenFolderBrowser,
        Self::ReloadConfiguration,
        Self::SwitchActiveDocument,
        Self::SaveAllDocuments,
        Self::OpenAuditView,
        Self::SetInterfaceScaleToStep1,
        Self::SetInterfaceScaleToStep2,
        Self::SetInterfaceScaleToStep3,
        Self::SetInterfaceScaleToStep4,
        Self::SetInterfaceScaleToStep5,
        Self::ResetInterfaceScale,
        Self::OpenThemePicker,
        Self::OpenMimlys,
    ];

    /// The key a `[keybindings]` entry uses for this action: the identifier in
    /// `snake_case`. **A fixed, static string**, so a diagnostic can name the
    /// action without echoing anything the file said.
    pub fn config_name(self) -> &'static str {
        match self {
            Self::OpenProjectBoard => "open_project_board",
            Self::OpenProjectEntryField => "open_project_entry_field",
            Self::SwitchActiveProject => "switch_active_project",
            Self::ToggleProjectMode => "toggle_project_mode",
            Self::LaunchTerminal => "launch_terminal",
            Self::PasteIntoTerminal => "paste_into_terminal",
            Self::SaveActiveDocument => "save_active_document",
            Self::UndoActiveDocument => "undo_active_document",
            Self::RedoActiveDocument => "redo_active_document",
            Self::NextTerminal => "next_terminal",
            Self::PreviousTerminal => "previous_terminal",
            Self::LaunchAgentRun => "launch_agent_run",
            Self::OpenCurrentAgentRunDetail => "open_current_agent_run_detail",
            Self::OpenApprovalHistory => "open_approval_history",
            Self::OpenTrustSettings => "open_trust_settings",
            Self::OpenDiffReview => "open_diff_review",
            Self::OpenSafeCloseDialog => "open_safe_close_dialog",
            Self::OpenCommandPalette => "open_command_palette",
            Self::OpenHelp => "open_help",
            Self::OpenFolderBrowser => "open_folder_browser",
            Self::ReloadConfiguration => "reload_configuration",
            Self::SwitchActiveDocument => "switch_active_document",
            Self::SaveAllDocuments => "save_all_documents",
            Self::OpenAuditView => "open_audit_view",
            Self::SetInterfaceScaleToStep1 => "set_interface_scale_to_step_1",
            Self::SetInterfaceScaleToStep2 => "set_interface_scale_to_step_2",
            Self::SetInterfaceScaleToStep3 => "set_interface_scale_to_step_3",
            Self::SetInterfaceScaleToStep4 => "set_interface_scale_to_step_4",
            Self::SetInterfaceScaleToStep5 => "set_interface_scale_to_step_5",
            Self::ResetInterfaceScale => "reset_interface_scale",
            Self::OpenThemePicker => "open_theme_picker",
            Self::OpenMimlys => "open_mimlys",
        }
    }

    pub fn from_config_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.config_name() == name)
    }
}

/// What kind of rule this is. **Derived from a [`RuleBinding`], never stored
/// beside one**, so it cannot disagree with it.
///
/// RFC-054 D3′ retired the two statuses this replaces. `Candidate` meant "has
/// a real chord" and `Configurable` was meant to mean "a user can bind this" --
/// but two rules carried `Configurable` with **no** chord, which reads as
/// *bindable* and meant *dead*, and two shipped surfaces were unreachable
/// because of it (`future-work.md` records both). A status that could sit
/// beside `None` was the trap.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum KeybindingStatus {
    /// A chord held for a feature that does not exist yet. Never rebindable.
    Reserved,
    /// Has a default chord and can be rebound.
    Bound,
    /// Has **no** chord, and says why. Rebinding it would configure nothing.
    Dead,
}

/// How a rule relates to a chord. Exactly one of three, so **an action cannot
/// be both bound and dead**: there is no value of this type that has a chord
/// and a death certificate, or neither. (RFC-054 D3′; held by the type, not by
/// review.)
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum RuleBinding {
    /// `chord` is claimed so nothing else takes it; pressing it does nothing
    /// yet. `Ctrl+Shift+P` is held for a command palette that does not exist.
    Reserved { chord: &'static str },
    /// `default_chord` reaches the action unless the user rebinds it; `chord` is
    /// the one that does (equal to the default until a configuration file
    /// changes it -- see [`KeybindingPolicy::with_overrides`]).
    Bound {
        default_chord: &'static str,
        chord: String,
    },
    /// No chord reaches this action, and `reachability` states how a user
    /// reaches what it stands for -- **or that they do not.** A death
    /// certificate is a claim, so it is written out and pinned by a test.
    Dead { reachability: &'static str },
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct KeybindingRule {
    pub action: NavigationAction,
    binding: RuleBinding,
}

impl KeybindingRule {
    pub fn reserved(action: NavigationAction, chord: &'static str) -> Self {
        Self {
            action,
            binding: RuleBinding::Reserved { chord },
        }
    }

    pub fn bound(action: NavigationAction, default_chord: &'static str) -> Self {
        Self {
            action,
            binding: RuleBinding::Bound {
                default_chord,
                chord: default_chord.to_owned(),
            },
        }
    }

    pub fn dead(action: NavigationAction, reachability: &'static str) -> Self {
        Self {
            action,
            binding: RuleBinding::Dead { reachability },
        }
    }

    pub fn binding(&self) -> &RuleBinding {
        &self.binding
    }

    pub fn status(&self) -> KeybindingStatus {
        match self.binding {
            RuleBinding::Reserved { .. } => KeybindingStatus::Reserved,
            RuleBinding::Bound { .. } => KeybindingStatus::Bound,
            RuleBinding::Dead { .. } => KeybindingStatus::Dead,
        }
    }

    /// The chord this rule holds by default: a `Reserved` rule's held chord,
    /// a `Bound` rule's default, and `None` only for a `Dead` rule.
    pub fn default_binding(&self) -> Option<&'static str> {
        match self.binding {
            RuleBinding::Reserved { chord } => Some(chord),
            RuleBinding::Bound { default_chord, .. } => Some(default_chord),
            RuleBinding::Dead { .. } => None,
        }
    }

    /// The chord that reaches this action **now**: a `Bound` rule's current
    /// chord (the user's, if configuration rebound it), a `Reserved` rule's
    /// held chord, and `None` for a `Dead` rule. Routing and the Help modal use
    /// this; [`Self::default_binding`] is what ships.
    pub fn effective_binding(&self) -> Option<&str> {
        match &self.binding {
            RuleBinding::Reserved { chord } => Some(chord),
            RuleBinding::Bound { chord, .. } => Some(chord.as_str()),
            RuleBinding::Dead { .. } => None,
        }
    }

    /// For a `Dead` rule, how a user reaches what it stands for.
    pub fn dead_reachability(&self) -> Option<&'static str> {
        match self.binding {
            RuleBinding::Dead { reachability } => Some(reachability),
            _ => None,
        }
    }
}

/// Why a rebind was refused. Fixed variants carrying only actions and
/// statuses this crate defines -- never text from the file.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RefusalReason {
    /// The action is `Reserved` or `Dead`; there is nothing to rebind.
    NotRebindable(KeybindingStatus),
    /// The chord is one a `Reserved` rule holds.
    ReservedChord { held_by: NavigationAction },
    /// The chord would reach two actions.
    Collision { with: NavigationAction },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct KeybindingRefusal {
    pub action: NavigationAction,
    pub chord: Chord,
    pub reason: RefusalReason,
}

/// The effective policy and everything that was refused to produce it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeybindingResolution {
    pub policy: KeybindingPolicy,
    pub refusals: Vec<KeybindingRefusal>,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct KeybindingPolicy {
    pub rules: Vec<KeybindingRule>,
}

impl KeybindingPolicy {
    /// RFC-028 D3's own note on this constructor: "linux" names the
    /// *Linux MVP profile* this table shipped as, not a platform -- and
    /// RFC-028 D9 confirms it by investigation rather than leaving the
    /// name to imply otherwise: every rule below (every action, every
    /// letter, every collision argument) is platform-**independent**, the
    /// single table every host uses. What varies by host is which real
    /// keypress fills each chord's `Ctrl` slot
    /// (`crates/tekstide/src/input.rs`'s `format_binding` checks
    /// `Modifiers::command()`) and which label a human reads for it
    /// (`Chord::primary_modifier_label`, presentation-only) -- never the
    /// stored chord text itself. See `chord.rs`'s own module doc for why
    /// a second, macOS-spelled table was tried and reverted.
    pub fn linux_mvp() -> Self {
        Self {
            rules: vec![
                KeybindingRule::reserved(NavigationAction::OpenCommandPalette, "Ctrl+Shift+P"),
                KeybindingRule::bound(NavigationAction::OpenProjectBoard, "Ctrl+Alt+P"),
                // RFC-038 PR-038-B: `Ctrl+Alt+O` (Open), following the
                // existing `Ctrl+Alt+<letter>` shape (`P`, `M`, `T`, `A`,
                // `R`, `H`, `U` elsewhere in this list) -- unclaimed by
                // any other rule here and not `Ctrl+Shift+P`'s `Reserved`
                // command-palette binding, so it collides with nothing
                // (checked mechanically by
                // `open_project_entry_field_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone). RFC-038's own D2 named this
                // letter directly.
                KeybindingRule::bound(NavigationAction::OpenProjectEntryField, "Ctrl+Alt+O"),
                KeybindingRule::bound(NavigationAction::ToggleProjectMode, "Ctrl+Alt+M"),
                // Terminal launch UX handoff: `Ctrl+Alt+T`, following the
                // existing `Ctrl+Alt+<letter>` shape (`P`, `M` above) --
                // `T` for Terminal, unused by any other rule here and not
                // `Ctrl+Shift+P`'s `Reserved` command-palette binding, so
                // it collides with nothing (checked mechanically by
                // `linux_mvp_terminal_launch_binding_collides_with_nothing`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::LaunchTerminal, "Ctrl+Alt+T"),
                // RFC-018 PR-018-B: `Ctrl+Shift+V`, the terminal-emulator
                // convention (distinct from `Ctrl+V`, which most
                // terminals leave to the shell's own line editing). Does
                // not collide with `Ctrl+Shift+P` (`Reserved`, command
                // palette) or any `Ctrl+Alt+<letter>` rule -- checked
                // mechanically by
                // `paste_into_terminal_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone.
                KeybindingRule::bound(NavigationAction::PasteIntoTerminal, "Ctrl+Shift+V"),
                // RFC-019 PR-019-D: `Ctrl+S`, the universal save
                // convention across editors and terminal-adjacent tools.
                // Does not collide with any `Ctrl+Alt+<letter>` rule or
                // `Ctrl+Shift+<letter>` rule above -- checked mechanically
                // by `save_active_document_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone.
                KeybindingRule::bound(NavigationAction::SaveActiveDocument, "Ctrl+S"),
                // RFC-057 D3: `Ctrl+Z`, the universal undo convention
                // across editors. Does not collide with any
                // `Ctrl+Alt+<letter>` rule, `Ctrl+Shift+<letter>` rule, or
                // plain `Ctrl+S` above -- checked mechanically by
                // `undo_active_document_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone.
                KeybindingRule::bound(NavigationAction::UndoActiveDocument, "Ctrl+Z"),
                // RFC-057 D3: `Ctrl+Shift+Z`, the universal redo
                // convention -- distinct from the `Ctrl+Y` some editors
                // use, matching `Ctrl+Shift+V`'s own terminal-emulator
                // precedent above of preferring `Shift` over a second
                // letter. Does not collide with `Ctrl+Shift+P`
                // (`Reserved`), `Ctrl+Shift+V`, or any other rule here --
                // checked mechanically by
                // `redo_active_document_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone.
                KeybindingRule::bound(NavigationAction::RedoActiveDocument, "Ctrl+Shift+Z"),
                // RFC-022 PR-022-D: `Ctrl+Alt+A`, following the existing
                // `Ctrl+Alt+<letter>` shape (`P`, `M`, `T` above) -- `A`
                // for Agent, unused by any other rule here and not
                // `Ctrl+Shift+P`'s `Reserved` command-palette binding, so
                // it collides with nothing (checked mechanically by
                // `launch_agent_run_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::LaunchAgentRun, "Ctrl+Alt+A"),
                // RFC-039 PR-039-B: `Ctrl+Alt+N` (Next) -- the global
                // accelerator alongside the real, visible controls
                // (clicking a tab, or Left/Right + Enter across the tab
                // strip's own keyboard focus) that the RFC's Principle 1
                // requires every action to have: cycles to the next open
                // project in `AppState::projects()`'s own order,
                // wrapping, a no-op with fewer than two projects open.
                // Not `Ctrl+Alt+S` (sWitch) -- too easily confused with
                // plain `Ctrl+S` (`SaveActiveDocument`) one modifier away.
                // Unclaimed by any other rule here and not `Ctrl+Shift+P`'s
                // `Reserved` command-palette binding, so it collides with
                // nothing (checked mechanically by
                // `switch_active_project_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone). Takes RFC-036's dead-action
                // count from four to three.
                KeybindingRule::bound(NavigationAction::SwitchActiveProject, "Ctrl+Alt+N"),
                // Review 771: `Ctrl+Alt+PageDown` and `Ctrl+Alt+PageUp`, the browser-tab and
                // terminal-tab convention. Not a letter: every mnemonic letter is taken, and these
                // two are a pair that belong on a pair of keys. Neither collides with any other
                // rule (checked mechanically by
                // `next_and_previous_terminal_shortcuts_collide_with_no_other_rule`).
                KeybindingRule::bound(NavigationAction::NextTerminal, "Ctrl+Alt+PageDown"),
                KeybindingRule::bound(NavigationAction::PreviousTerminal, "Ctrl+Alt+PageUp"),
                // pr-020-b-report-surface.md: `Configurable` with a
                // `None` binding reads as "a user can bind this" but
                // actually means "unreachable until RFC-023 exists" --
                // the same category error response 248 named and this
                // project has now fixed three times (`OpenTrustSettings`,
                // `OpenApprovalHistory`, this one). `AgentRunDetail` is
                // this slice's own real render arm
                // (`content_mode_view`), with no other route to open it.
                // Order matters, per the handoff's own instruction: the
                // render arm landed first, so this binding never exists
                // in a state where it silently opens the plain editor
                // instead. `Ctrl+Alt+R`, following the existing
                // `Ctrl+Alt+<letter>` shape (`P`, `M`, `T`, `A`, `U`,
                // `H` above) -- `R` for Report. Considered and rejected
                // as ambiguous with a hypothetical "Reload" when `U` was
                // chosen for `OpenTrustSettings` (response 248's own
                // comment on that binding) -- there is no `Reload`
                // action anywhere in this policy today, so that concern
                // does not block it here; unused by any other rule and
                // not `Ctrl+Shift+P`'s `Reserved` command-palette
                // binding, so it collides with nothing (checked
                // mechanically by
                // `open_current_agent_run_detail_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::OpenCurrentAgentRunDetail, "Ctrl+Alt+R"),
                // approval-history-binding handoff: `Configurable` with a
                // `None` binding reads as "a user can bind this" but
                // actually means "unreachable until RFC-023 exists" -- the
                // same category error response 248 named and RFC-032 fixed
                // for `OpenTrustSettings`. `ApprovalHistory` is RFC-022
                // PR-022-E's own surface, already built and tested, with
                // no other route to open it. `Ctrl+Alt+H`, following the
                // existing `Ctrl+Alt+<letter>` shape (`P`, `M`, `T`, `A`,
                // `U` above) -- `H` for History, unused by any other rule
                // here and not `Ctrl+Shift+P`'s `Reserved` command-palette
                // binding, so it collides with nothing (checked
                // mechanically by
                // `open_approval_history_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::OpenApprovalHistory, "Ctrl+Alt+H"),
                // RFC-032, response 248's required fix: `Configurable`
                // with a `None` binding reads as "a user can bind this"
                // but actually means "unreachable until RFC-023 exists"
                // -- the category error response 248 named directly.
                // `TrustSettings` is the *only* route to granting trust
                // at all, so a `None` binding here would leave the
                // entire chain RFC-032 exists to unblock unreachable by
                // any real user input. `Ctrl+Alt+U`, following the
                // existing `Ctrl+Alt+<letter>` shape (`P`, `M`, `T`, `A`
                // above) -- `U` for trUst (the other natural letters,
                // `T`/`G`/`R`, are already `LaunchTerminal`/free-but-
                // less-mnemonic/free-but-ambiguous-with-Reload), unused
                // by any other rule here and not `Ctrl+Shift+P`'s
                // `Reserved` command-palette binding, so it collides
                // with nothing (checked mechanically by
                // `open_trust_settings_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::OpenTrustSettings, "Ctrl+Alt+U"),
                // RFC-020, the change review surface handoff: `Ctrl+Alt+D`
                // (Diff), following the existing `Ctrl+Alt+<letter>` shape
                // (`P`, `M`, `T`, `A`, `N`, `R`, `H`, `U`, `K`, `B` above)
                // -- unclaimed by any other rule here and not
                // `Ctrl+Shift+P`'s `Reserved` command-palette binding, so
                // it collides with nothing (checked mechanically by
                // `open_diff_review_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone). Takes RFC-036's dead-action
                // count from three to two.
                KeybindingRule::bound(NavigationAction::OpenDiffReview, "Ctrl+Alt+D"),
                KeybindingRule::dead(
                    NavigationAction::OpenSafeCloseDialog,
                    "No handler exists, and none is needed: the close-project dialog is reached \
                     from a project tab's close button and from Delete on a focused tab. A \
                     global chord would duplicate both, so this action is retired rather than \
                     given one.",
                ),
                // RFC-038 PR-038-C: `Ctrl+Alt+K`. No strong mnemonic
                // available -- `H` (Help) is `OpenApprovalHistory`'s and
                // `P` is `OpenProjectBoard`'s, the same constraint `U`
                // (trUst) was chosen under for `OpenTrustSettings`.
                // Unclaimed by any other rule here and not
                // `Ctrl+Shift+P`'s `Reserved` command-palette binding, so
                // it collides with nothing (checked mechanically by
                // `open_help_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::OpenHelp, "Ctrl+Alt+K"),
                // RFC-038 PR-038-G: `Ctrl+Alt+B` (Browse), following the
                // existing `Ctrl+Alt+<letter>` shape -- unclaimed by any
                // other rule here and not `Ctrl+Shift+P`'s `Reserved`
                // command-palette binding, so it collides with nothing
                // (checked mechanically by
                // `open_folder_browser_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone). An accelerator alongside the
                // real button, not the only route -- RFC-038-G's own
                // task breakdown: "a button, not only a key."
                KeybindingRule::bound(NavigationAction::OpenFolderBrowser, "Ctrl+Alt+B"),
                // RFC-045 PR-045-C, D5. `Ctrl+Alt+C` for
                // *configuration*, in the same `Ctrl+Alt+<letter>` shape
                // every other action here uses -- unclaimed by any other
                // rule, checked mechanically by
                // `reload_configuration_shortcut_is_a_candidate_that_collides_with_no_other_rule`
                // rather than by reading the list.
                KeybindingRule::bound(NavigationAction::ReloadConfiguration, "Ctrl+Alt+C"),
                // RFC-065 PR-065-C, D5/D11: `Ctrl+Alt+F` (File) -- the
                // same `Ctrl+Alt+<letter>` shape every other action here
                // uses, following `SwitchActiveProject`'s own `N` (Next)
                // precedent in spirit but naming what this one cycles
                // rather than the direction, since `N` is already taken.
                // Unclaimed by any other rule here and not `Ctrl+Shift+P`'s
                // `Reserved` command-palette binding, so it collides with
                // nothing (checked mechanically by
                // `switch_active_document_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone). D11's own point: eighteen
                // chords were held before this one, the chord space had
                // room, and adding one is a known operation, not a design
                // question.
                KeybindingRule::bound(NavigationAction::SwitchActiveDocument, "Ctrl+Alt+F"),
                // RFC-065 PR-065-D, D6: `Ctrl+Shift+S`, the near-universal
                // "save all" convention -- the same class of pre-existing
                // muscle memory `Ctrl+S`/`Ctrl+Z`/`Ctrl+Shift+Z`/
                // `Ctrl+Shift+V` already are here, not a `Ctrl+Alt+<letter>`
                // this crate mints for every new action. Unclaimed by any
                // other rule here and not `Ctrl+Shift+P`'s `Reserved`
                // command-palette binding, so it collides with nothing
                // (checked mechanically by
                // `save_all_documents_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::SaveAllDocuments, "Ctrl+Shift+S"),
                // RFC-059 D7: `Ctrl+Alt+V` (audit View) -- following the
                // existing `Ctrl+Alt+<letter>` shape (`P`, `O`, `M`, `T`,
                // `A`, `N`, `R`, `H`, `U`, `D`, `K`, `B`, `C`, `F` above).
                // `A` (Audit) is already `LaunchAgentRun`'s; the task
                // breakdown calls this surface "the view" throughout, and
                // `V` is unclaimed by any other rule here and not
                // `Ctrl+Shift+P`'s `Reserved` command-palette binding, so
                // it collides with nothing (checked mechanically by
                // `open_audit_view_shortcut_is_a_candidate_that_collides_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::OpenAuditView, "Ctrl+Alt+V"),
                // RFC-076 D1, PR-076-B: the instruction's own first draft
                // named `Ctrl+=`/`Ctrl+-`/`Ctrl+0` -- withdrawn before
                // landing, because two of the three cannot be expressed:
                // `chord.rs`'s own grammar refuses any key that is not
                // `is_ascii_alphanumeric()`, and widening it to admit `=`/
                // `-` would reintroduce the exact failure `chord.rs`'s own
                // `No Shift with a digit` rule already refuses for `=` and
                // `-`'s own reason -- both sit elsewhere, or behind
                // `Shift`, on AZERTY and QWERTZ, so a chord spelled with
                // either would silently never match on those layouts.
                // `Ctrl+Alt+1` through `Ctrl+Alt+5` instead: digits are
                // layout-stable unshifted on every Latin layout, which is
                // the whole reason to prefer them here, and every
                // `Ctrl+Alt+<digit>` was free -- unclaimed by any
                // `Ctrl+Alt+<letter>` rule above and not `Ctrl+Shift+P`'s
                // `Reserved` command-palette binding, so none collides
                // with anything else here (checked mechanically by
                // `interface_scale_shortcuts_are_candidates_that_collide_with_no_other_rule`,
                // not by inspection alone).
                KeybindingRule::bound(NavigationAction::SetInterfaceScaleToStep1, "Ctrl+Alt+1"),
                KeybindingRule::bound(NavigationAction::SetInterfaceScaleToStep2, "Ctrl+Alt+2"),
                KeybindingRule::bound(NavigationAction::SetInterfaceScaleToStep3, "Ctrl+Alt+3"),
                KeybindingRule::bound(NavigationAction::SetInterfaceScaleToStep4, "Ctrl+Alt+4"),
                KeybindingRule::bound(NavigationAction::SetInterfaceScaleToStep5, "Ctrl+Alt+5"),
                // `Ctrl+Alt+0`: the reset, following the same digit shape
                // as the five steps above -- `0` is the one digit none of
                // them claims, and not `Ctrl+Shift+P`'s `Reserved`
                // binding either, so it collides with nothing (checked
                // mechanically by the same test named above).
                KeybindingRule::bound(NavigationAction::ResetInterfaceScale, "Ctrl+Alt+0"),
                // RFC-083 T3 (review 763): `Ctrl+Alt+E`, for appEarance. `L` would lock the screen on
                // common Linux desktops, and `T`, `C`, `H`, `S` are taken. Unclaimed by any rule
                // here and not `Ctrl+Shift+P`'s `Reserved` binding, so it collides with nothing
                // (checked mechanically by
                // `open_theme_picker_shortcut_is_a_candidate_that_collides_with_no_other_rule`).
                KeybindingRule::bound(NavigationAction::OpenThemePicker, "Ctrl+Alt+E"),
                // RFC-082 slice A (review 772): `Ctrl+Alt+I`. Unclaimed by any rule here and not
                // `Ctrl+Shift+P`'s `Reserved` binding, so it collides with nothing (checked mechanically
                // by `open_mimlys_shortcut_is_a_candidate_that_collides_with_no_other_rule`).
                KeybindingRule::bound(NavigationAction::OpenMimlys, "Ctrl+Alt+I"),
            ],
        }
    }

    /// The bindings a user can actually press today, derived from the
    /// policy rather than listed anywhere -- the one source any help
    /// text must be built from.
    ///
    /// Two categories are deliberately excluded, and both exclusions are
    /// the point of deriving this instead of writing a list:
    ///
    /// - A `Dead` rule (no chord, with a stated reachability) is **dead**, not
    ///   pending. `OpenSafeCloseDialog` is in this state (RFC-039 PR-039-B
    ///   moved `SwitchActiveProject` out of it, down from four to three; the
    ///   change review surface handoff moved `OpenDiffReview` out of it, down
    ///   from three to two; review 771 moved the other, `CycleVisibleTerminal
    ///   Session`, out by building `NextTerminal` and `PreviousTerminal`);
    ///   advertising a dead one would promise an action no key can
    ///   reach. This project has already had to fix that exact category
    ///   error three times in the policy itself (`OpenTrustSettings`,
    ///   `OpenApprovalHistory`, `OpenCurrentAgentRunDetail`) -- help
    ///   text derived from the policy cannot repeat it a fourth.
    /// - `Reserved` means the binding is claimed so nothing else takes
    ///   it, not that pressing it does something. `Ctrl+Shift+P` is
    ///   reserved for a command palette that does not exist.
    ///
    /// A hand-written help list would have to be edited whenever a rule
    /// changes status, which is exactly the kind of state-asserting text
    /// `ARCHITECTURE.md` records this project repeatedly failing to keep
    /// current. This cannot go stale: it *is* the policy.
    pub fn advertised_bindings(&self) -> Vec<(NavigationAction, &str)> {
        self.rules
            .iter()
            .filter_map(|rule| match rule.binding() {
                RuleBinding::Bound { chord, .. } => Some((rule.action, chord.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Applies a user's rebinds and reports every one it **refused**. The
    /// default stands for a refused rebind -- never last-wins, never a silently
    /// unreachable action (RFC-054 §4).
    ///
    /// A rebind is refused when:
    ///
    /// * the action is `Reserved` or `Dead` -- there is nothing to rebind
    ///   ([`RefusalReason::NotRebindable`]);
    /// * the chord is one a `Reserved` rule holds
    ///   ([`RefusalReason::ReservedChord`]) -- `Ctrl+Shift+P` belongs to a
    ///   command palette that does not exist, and a user binding it would lose it
    ///   the day the palette lands;
    /// * the chord would reach two actions ([`RefusalReason::Collision`]).
    ///   **Every** rebind that takes part in a collision is refused, not "the
    ///   later one", so the outcome does not depend on the order things were
    ///   written. Refusing one can leave another colliding with a default it
    ///   was not before, so this repeats until nothing collides; the sequence
    ///   is deterministic (rules in policy order).
    ///
    /// A swap is not a collision: rebinding A to B's default while rebinding B
    /// elsewhere leaves every chord unique, and is accepted.
    pub fn with_overrides(
        mut self,
        overrides: &[(NavigationAction, Chord)],
    ) -> KeybindingResolution {
        let mut refusals = Vec::new();
        let mut wanted: Vec<(NavigationAction, Chord)> = Vec::new();
        for (action, chord) in overrides {
            let reason = match self.rule_for(*action).map(KeybindingRule::status) {
                Some(KeybindingStatus::Bound) => None,
                Some(status) => Some(RefusalReason::NotRebindable(status)),
                None => Some(RefusalReason::NotRebindable(KeybindingStatus::Dead)),
            };
            let reason = reason.or_else(|| {
                self.rules
                    .iter()
                    .find(|rule| {
                        rule.status() == KeybindingStatus::Reserved
                            && rule.default_binding() == Some(chord.to_string().as_str())
                    })
                    .map(|rule| RefusalReason::ReservedChord {
                        held_by: rule.action,
                    })
            });
            match reason {
                Some(reason) => refusals.push(KeybindingRefusal {
                    action: *action,
                    chord: *chord,
                    reason,
                }),
                None => wanted.push((*action, *chord)),
            }
        }

        loop {
            let effective =
                |policy: &Self, action: NavigationAction, wanted: &[(NavigationAction, Chord)]| {
                    wanted
                        .iter()
                        .find(|(candidate, _)| *candidate == action)
                        .map(|(_, chord)| chord.to_string())
                        .or_else(|| {
                            policy
                                .rule_for(action)
                                .and_then(KeybindingRule::default_binding)
                                .map(str::to_owned)
                        })
                };
            let mut collision: Option<(NavigationAction, NavigationAction)> = None;
            for (action, _) in &wanted {
                let mine = effective(&self, *action, &wanted);
                let other = self.rules.iter().find_map(|rule| {
                    (rule.action != *action
                        && rule.status() != KeybindingStatus::Dead
                        && effective(&self, rule.action, &wanted) == mine)
                        .then_some(rule.action)
                });
                if let Some(other) = other {
                    collision = Some((*action, other));
                    break;
                }
            }
            let Some((action, other)) = collision else {
                break;
            };
            // Refuse this rebind, and the one it collided with if that is also
            // a rebind: neither may win because of where it sat in the file.
            for refused in [action, other] {
                if let Some(position) = wanted.iter().position(|(a, _)| *a == refused) {
                    let (refused_action, chord) = wanted.remove(position);
                    refusals.push(KeybindingRefusal {
                        action: refused_action,
                        chord,
                        reason: RefusalReason::Collision {
                            with: if refused == action { other } else { action },
                        },
                    });
                }
            }
        }

        for (action, chord) in &wanted {
            if let Some(rule) = self.rules.iter_mut().find(|rule| rule.action == *action)
                && let RuleBinding::Bound { chord: current, .. } = &mut rule.binding
            {
                *current = chord.to_string();
            }
        }
        KeybindingResolution {
            policy: self,
            refusals,
        }
    }

    pub fn rule_for(&self, action: NavigationAction) -> Option<&KeybindingRule> {
        self.rules.iter().find(|rule| rule.action == action)
    }

    pub fn binding_is_reserved_for(&self, binding: &str, action: NavigationAction) -> bool {
        self.rules.iter().any(|rule| {
            rule.action == action
                && rule.default_binding() == Some(binding)
                && rule.status() == KeybindingStatus::Reserved
        })
    }

    pub fn uses_binding(&self, binding: &str) -> bool {
        self.rules
            .iter()
            .any(|rule| rule.effective_binding() == Some(binding))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalLayoutClass {
    Wide,
    Narrow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerminalPanePolicy {
    pub layout: TerminalLayoutClass,
    pub max_visible_panes: u8,
}

impl TerminalPanePolicy {
    pub fn for_layout(layout: TerminalLayoutClass) -> Self {
        Self {
            layout,
            max_visible_panes: 2,
        }
    }

    pub fn visible_pane_count(self, requested_visible_panes: u8) -> u8 {
        requested_visible_panes.min(self.max_visible_panes)
    }
}

#[cfg(test)]
mod tests;
