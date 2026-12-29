//! The one place that turns `KeybindingPolicy` into text a user can
//! read, shared by the Project Board's empty state and `--help`.
//!
//! **Why this module exists at all.** Until `0.12.1` the shipped
//! application named no shortcut anywhere: the string `Ctrl` appeared
//! zero times in the locale catalogue while nine bindings were live, so
//! every capability the product had was reachable only by a user who had
//! read `navigation.rs`. The README carried a keyboard reference; the
//! running program did not.
//!
//! **Why it is derived, not written.** The list comes from
//! `KeybindingPolicy::advertised_bindings()`, which filters on rule
//! status, so help text cannot drift from the policy the input layer
//! actually dispatches on -- and cannot advertise the four
//! `Configurable`-with-no-binding actions that are dead rather than
//! pending. A second hand-maintained list is precisely the
//! state-asserting text `ARCHITECTURE.md` records this project failing
//! to keep current three times in one folder migration.
//!
//! The action -> catalog-key match below is exhaustive on purpose: a new
//! `NavigationAction` fails to compile here until someone decides
//! whether it is user-visible and what it is called, the same
//! make-it-unrepresentable discipline the theme's contrast destructure
//! uses.

use tekstide_core::navigation::{Chord, KeybindingPolicy, NavigationAction};

use crate::i18n::Catalog;

/// One row of help: the binding as the policy spells it, and the
/// already-localized description of what it does.
pub struct KeyboardHelpLine {
    /// A chord (`"Ctrl+Alt+P"` on Linux, `"⌘+Alt+P"` on macOS --
    /// [`Chord::display_spelling`] respells the policy's own canonical
    /// text for this host; see `navigation.rs`'s and `chord.rs`'s own
    /// module docs for why the policy's *stored* chord stays `Ctrl`
    /// everywhere and only this presentation step varies). Either fixed
    /// text from the policy or, when the user rebound it, the
    /// **canonical rendering of a parsed chord** -- the grammar admits
    /// only `Ctrl`/`Alt`/`Shift`, `+` and one `A`-`Z`/`0`-`9`, so nothing
    /// the file wrote can reach here as text, and it is not routed
    /// through `text_safety::quote_untrusted`.
    pub binding: String,
    pub description: String,
}

/// The catalog key describing each user-visible action.
///
/// Exhaustive by design -- see the module doc. The four actions that
/// return `None` are the ones with no binding today; they are matched
/// explicitly rather than swept up by a wildcard so that giving one a
/// binding later forces a decision here instead of silently producing an
/// undescribed row.
fn action_catalog_key(action: NavigationAction) -> Option<&'static str> {
    match action {
        NavigationAction::OpenProjectBoard => Some("keyboard-help-open-project-board"),
        NavigationAction::OpenProjectEntryField => Some("keyboard-help-open-project-entry-field"),
        NavigationAction::ToggleProjectMode => Some("keyboard-help-toggle-project-mode"),
        NavigationAction::LaunchTerminal => Some("keyboard-help-launch-terminal"),
        NavigationAction::PasteIntoTerminal => Some("keyboard-help-paste-into-terminal"),
        NavigationAction::SaveActiveDocument => Some("keyboard-help-save-active-document"),
        NavigationAction::UndoActiveDocument => Some("keyboard-help-undo-active-document"),
        NavigationAction::RedoActiveDocument => Some("keyboard-help-redo-active-document"),
        NavigationAction::LaunchAgentRun => Some("keyboard-help-launch-agent-run"),
        NavigationAction::OpenCurrentAgentRunDetail => {
            Some("keyboard-help-open-current-agent-run-detail")
        }
        NavigationAction::OpenApprovalHistory => Some("keyboard-help-open-approval-history"),
        NavigationAction::OpenTrustSettings => Some("keyboard-help-open-trust-settings"),
        NavigationAction::OpenHelp => Some("keyboard-help-open-help"),
        NavigationAction::OpenFolderBrowser => Some("keyboard-help-open-folder-browser"),
        NavigationAction::ReloadConfiguration => Some("keyboard-help-reload-configuration"),
        NavigationAction::SwitchActiveProject => Some("keyboard-help-switch-active-project"),
        NavigationAction::SwitchActiveDocument => Some("keyboard-help-switch-active-document"),
        NavigationAction::SaveAllDocuments => Some("keyboard-help-save-all-documents"),
        NavigationAction::OpenDiffReview => Some("keyboard-help-open-diff-review"),
        NavigationAction::OpenAuditView => Some("keyboard-help-open-audit-view"),
        NavigationAction::SetInterfaceScaleToStep1 => {
            Some("keyboard-help-set-interface-scale-to-step-1")
        }
        NavigationAction::SetInterfaceScaleToStep2 => {
            Some("keyboard-help-set-interface-scale-to-step-2")
        }
        NavigationAction::SetInterfaceScaleToStep3 => {
            Some("keyboard-help-set-interface-scale-to-step-3")
        }
        NavigationAction::SetInterfaceScaleToStep4 => {
            Some("keyboard-help-set-interface-scale-to-step-4")
        }
        NavigationAction::SetInterfaceScaleToStep5 => {
            Some("keyboard-help-set-interface-scale-to-step-5")
        }
        NavigationAction::ResetInterfaceScale => Some("keyboard-help-reset-interface-scale"),
        NavigationAction::OpenThemePicker => Some("keyboard-help-open-theme-picker"),
        NavigationAction::OpenMimlys => Some("keyboard-help-open-mimlys"),
        NavigationAction::NextTerminal => Some("keyboard-help-next-terminal"),
        NavigationAction::PreviousTerminal => Some("keyboard-help-previous-terminal"),
        NavigationAction::OpenSafeCloseDialog | NavigationAction::OpenCommandPalette => None,
    }
}

/// RFC-040 PR-040-A, D1: whether a live action is answered by a real,
/// visible, mouse-clickable control, or is a deliberate keyboard-only
/// convention -- never neither. `VisibleControl`'s `on_press_snippet` is
/// not decoration: `shell::tests::every_live_action_has_a_visible_control_or_a_reasoned_allow_list_entry`
/// greps the whole crate for it, so this variant asserts a real, current
/// fact about the source, not a claim that could go stale the moment
/// the button it describes is removed.
///
/// `#[cfg(test)]`: this is audit/test infrastructure, per PR-040-A's own
/// "build nothing [production], make the audit a test" scope -- unlike
/// [`action_catalog_key`] above, which a real production caller
/// (`keyboard_help_lines`) uses, nothing outside this crate's own test
/// suite has a reason to ask "does this action have a visible control."
#[cfg(test)]
pub(crate) enum ControlCoverage {
    VisibleControl {
        /// What a person sees, for a citation in this module's own
        /// tests -- not itself verified; `on_press_snippet` is.
        description: &'static str,
        /// A literal substring `shell.rs` or `surface::board`'s source
        /// must contain -- the exact `.on_press(Message::Variant`
        /// dispatch the description above names.
        on_press_snippet: &'static str,
    },
    /// A stated reason, not just a name -- D1's own requirement.
    /// `Permanent` entries are deliberate, lasting exceptions
    /// (`PasteIntoTerminal`'s D3 convention, `OpenProjectEntryField`'s
    /// workflow-already-served-elsewhere reading); `TrackedGap` entries
    /// are honest that nothing exists yet and name the slice that closes
    /// them, so this table can be edited incrementally without ever
    /// making the crate's own gates fail -- the measurement PR-040-C's
    /// own evidence cites is this table's composition changing, not this
    /// test going red and green again.
    KeyboardOnly(&'static str),
    /// RFC-044 D3: the mirror `KeyboardOnly` never had, because
    /// `control_coverage`'s own domain ([`NavigationAction`]) could not
    /// represent it -- every entry there is required to carry a live
    /// `KeybindingPolicy` rule, so "no keyboard route" was not merely
    /// unnoticed, it was inexpressible. Reachable now that
    /// [`SurfaceAction`]'s own coverage function
    /// ([`surface_keyboard_coverage`]) asks the opposite question
    /// (`control_coverage` still only asks "does a mouse reach this,"
    /// unchanged). Requires a reason exactly as `KeyboardOnly` already
    /// does, and the same `TrackedGap`/`Permanent` vocabulary applies:
    /// a `TrackedGap` names the slice that closes it (this RFC's own
    /// PR-044-B); a `Permanent` one is a real, considered decision that
    /// a key would cost more than it is worth (§6 of
    /// `what-advertising-keys-must-not-become.md`), not a place to park
    /// a gap nobody had to justify.
    ///
    /// `#[allow(dead_code)]`: PR-044-B closed the one entry that used to
    /// construct this (`TabStripCloseProject`), so nothing currently
    /// does. Left in the type rather than removed -- §6 of
    /// `what-advertising-keys-must-not-become.md` explicitly anticipates
    /// a future, legitimate mouse-only control needing exactly this
    /// arm, and removing a vocabulary word the moment its one current
    /// user goes away would make the *next* gap someone's job to
    /// reinvent rather than reach for.
    #[allow(dead_code)]
    MouseOnly { reason: &'static str },
}

/// Exhaustive by design, the same discipline [`action_catalog_key`]
/// above already uses and for the same reason: a new `NavigationAction`
/// fails to compile here until someone decides which camp it is in.
/// `None` for the four dead/reserved actions -- [`action_catalog_key`]'s
/// own `None` arm -- since an action with no live route has no control
/// to have.
#[cfg(test)]
pub(crate) fn control_coverage(action: NavigationAction) -> Option<ControlCoverage> {
    match action {
        NavigationAction::OpenProjectBoard => Some(ControlCoverage::VisibleControl {
            description: "the \"Projects\" tab (project_tab_strip, RFC-039 PR-039-A/B)",
            on_press_snippet: ".on_press(Message::GoToProjectBoardTabPressed)",
        }),
        NavigationAction::SwitchActiveProject => Some(ControlCoverage::VisibleControl {
            description: "each open project's own tab (project_tab_strip, RFC-039 PR-039-B)",
            on_press_snippet: ".on_press(Message::SwitchActiveProjectTabPressed",
        }),
        NavigationAction::OpenFolderBrowser => Some(ControlCoverage::VisibleControl {
            description: "the Project Board's \"Browse...\" button (RFC-038 PR-038-G)",
            on_press_snippet: "Message::OpenFolderBrowserButtonPressed",
        }),
        NavigationAction::ReloadConfiguration => Some(ControlCoverage::KeyboardOnly(
            "RFC-045's own What this RFC must not become: \"a settings GUI -- the file is the \
             interface; the board line and two confirmations are the whole surface.\" A reload \
             button is not in that list, and it is surface for a command M13's file watcher is \
             scheduled to make unnecessary: automatic reload is RFC-023 §Hot Reload's real \
             destination, and this command exists because that watcher does not. Permanent for \
             this design; revisit with the watcher, not before.",
        )),
        NavigationAction::PasteIntoTerminal => Some(ControlCoverage::KeyboardOnly(
            "D3: terminals conventionally paste by keyboard; a paste button on a terminal grid \
             would confuse more than help. Permanent.",
        )),
        NavigationAction::OpenProjectEntryField => Some(ControlCoverage::KeyboardOnly(
            "the underlying workflow (add a project) already has a visible control -- \
             OpenFolderBrowser's own Browse button. This keystroke is an accelerator to an \
             alternate input path for that same workflow, not a workflow with no visible \
             route. Permanent.",
        )),
        NavigationAction::ToggleProjectMode => Some(ControlCoverage::VisibleControl {
            description: "the workspace's own mode-toggle row (mode_toggle_row, RFC-040 PR-040-C)",
            on_press_snippet: ".on_press(Message::ToggleProjectModeButtonPressed)",
        }),
        NavigationAction::LaunchTerminal => Some(ControlCoverage::VisibleControl {
            description: "Terminal Immersion's own \"+ New Terminal\" button \
                          (launch_terminal_button, RFC-040 PR-040-C)",
            on_press_snippet: ".on_press(Message::LaunchTerminalButtonPressed)",
        }),
        // Not `.on_press(Message::SaveActiveDocumentButtonPressed` -- the
        // editor surface's own `view` is generic over `Message` (the same
        // "surface renders, shell.rs supplies the message" split
        // `board::empty_state_view` already uses), so the real button
        // lives in `surface::editor::view` while the concrete message is
        // only named at `content_mode_editor_view`'s own call site. The
        // snippet below is that call site's own argument, which
        // disappears exactly when the wiring does.
        NavigationAction::SaveActiveDocument => Some(ControlCoverage::VisibleControl {
            description: "the editor's own \"Save\" button (surface::editor::view, RFC-040 PR-040-C)",
            on_press_snippet: "Message::SaveActiveDocumentButtonPressed,",
        }),
        NavigationAction::SaveAllDocuments => Some(ControlCoverage::VisibleControl {
            description: "the editor's own \"Save All\" button (surface::editor::view, RFC-065 PR-065-D)",
            on_press_snippet: "Message::SaveAllDocumentsButtonPressed,",
        }),
        // RFC-057 D3: `Ctrl+Z`/`Ctrl+Shift+Z` are the universal
        // text-editing convention, and the task breakdown's own PR-057-D
        // scope names four tests and a chrome disclosure
        // (`history_bound_line`) -- never a button. Permanent for this
        // design; a future editor toolbar could add one, but nothing in
        // this RFC calls for it.
        NavigationAction::UndoActiveDocument => Some(ControlCoverage::KeyboardOnly(
            "RFC-057 D3: the universal `Ctrl+Z` convention. No editor toolbar exists to put an \
             Undo button on, and the task breakdown names no such button. Permanent for this \
             design.",
        )),
        NavigationAction::RedoActiveDocument => Some(ControlCoverage::KeyboardOnly(
            "RFC-057 D3: the universal `Ctrl+Shift+Z` convention, the mirror of \
             `UndoActiveDocument`'s own reason. Permanent for this design.",
        )),
        NavigationAction::LaunchAgentRun => Some(ControlCoverage::VisibleControl {
            description: "TrustSettings's own \"Launch AI CLI Run\" button (RFC-040 PR-040-C)",
            on_press_snippet: ".on_press(Message::LaunchAgentRunButtonPressed)",
        }),
        NavigationAction::OpenCurrentAgentRunDetail => Some(ControlCoverage::VisibleControl {
            description: "TrustSettings's own \"AgentRun Report\" button (RFC-040 PR-040-C)",
            on_press_snippet: ".on_press(Message::OpenCurrentAgentRunDetailButtonPressed)",
        }),
        NavigationAction::OpenApprovalHistory => Some(ControlCoverage::VisibleControl {
            description: "TrustSettings's own \"Approval History\" button (RFC-040 PR-040-C)",
            on_press_snippet: ".on_press(Message::OpenApprovalHistoryButtonPressed)",
        }),
        NavigationAction::OpenTrustSettings => Some(ControlCoverage::VisibleControl {
            description: "the top bar's own \"Trust Settings\" button (top_bar_title_and_actions_row, \
                          RFC-040 PR-040-C, RFC-057 D10)",
            on_press_snippet: ".on_press(Message::OpenTrustSettingsButtonPressed)",
        }),
        NavigationAction::OpenHelp => Some(ControlCoverage::VisibleControl {
            description: "the top bar's own \"?\" button (top_bar_title_and_actions_row, \
                          RFC-040 PR-040-C, RFC-057 D10)",
            on_press_snippet: ".on_press(Message::OpenHelpButtonPressed)",
        }),
        NavigationAction::OpenMimlys => Some(ControlCoverage::VisibleControl {
            description: "TrustSettings's own \"mimlys\" button (RFC-082 slice A)",
            on_press_snippet: ".on_press(Message::OpenMimlysButtonPressed)",
        }),
        NavigationAction::OpenDiffReview => Some(ControlCoverage::VisibleControl {
            description: "TrustSettings's own \"Change Review\" button (RFC-020, the change \
                          review surface)",
            on_press_snippet: ".on_press(Message::OpenDiffReviewButtonPressed)",
        }),
        NavigationAction::OpenAuditView => Some(ControlCoverage::VisibleControl {
            description: "the top bar's own \"Audit\" button (top_bar_title_and_actions_row, \
                          RFC-059 D7), shown always -- the keyboard reference reachable with no \
                          project open, the same reasoning as OpenHelp's own",
            on_press_snippet: ".on_press(Message::OpenAuditViewButtonPressed)",
        }),
        NavigationAction::SwitchActiveDocument => Some(ControlCoverage::KeyboardOnly(
            "RFC-065 D5/D11, and the RFC's own non-goal: \"a tab bar for documents, if a \
             simpler switcher reaches the same place.\" This chord is that simpler switcher, \
             not a stopgap awaiting a tab bar -- the explorer's own row navigation (which can \
             also reach an open document, since PR-065-B's dedup switches to it) is itself \
             keyboard-only with no mouse row click either. Permanent for this design.",
        )),
        // RFC-076 PR-076-C: D4's own amendment corrected the enumeration this reason used
        // to cite -- it predated D1's own feature. The top bar's own "Text size" button
        // now exists (`top_bar_title_and_actions_row`), but it is a *relative* control
        // (cycle to the next step, clamped at the largest -- response 660's own required
        // correction, since unlike a filter cycle, text size has a direction and wrapping
        // back to the smallest would make the control occasionally shrink the text it
        // exists to grow) rather than six static per-step targets, so it cannot honestly
        // claim any one of these five actions by name -- there is no literal `.on_press`
        // dispatch of e.g. `SetInterfaceScaleToStep3` specifically for the same reason
        // `AuditViewCycleFamilyPressed` names no one `AuditEventFamily`. `ResetInterfaceScale`
        // is different: the control's own "Reset" button targets that exact, named value,
        // so it moves to `VisibleControl` below instead.
        NavigationAction::SetInterfaceScaleToStep1
        | NavigationAction::SetInterfaceScaleToStep2
        | NavigationAction::SetInterfaceScaleToStep3
        | NavigationAction::SetInterfaceScaleToStep4
        | NavigationAction::SetInterfaceScaleToStep5 => Some(ControlCoverage::KeyboardOnly(
            "RFC-076 PR-076-C: the top bar's own \"Text size\" button (top_bar_title_and_\
             actions_row) reaches the interface scale visibly, but as a single relative \
             control that advances one step at a time, clamped at the largest rather than \
             wrapping, not six static targets -- there is no on-press dispatch that names \
             this specific step. D4's original reasoning (that a scale step was not in its \
             enumeration) no longer holds now that the enumeration is corrected; this \
             exclusion stands on the control's own relative shape instead. Permanent for \
             this design: a clamped cycle plus a separate Reset is simpler and no less \
             discoverable than five separate buttons would be, and `ResetInterfaceScale` \
             below is the one step worth a direct target.",
        )),
        NavigationAction::ResetInterfaceScale => Some(ControlCoverage::VisibleControl {
            description: "the top bar's own \"Reset\" button, beside \"Text size\" \
                          (top_bar_title_and_actions_row, RFC-076 PR-076-C)",
            on_press_snippet: ".on_press(Message::ResetInterfaceScaleButtonPressed)",
        }),
        // RFC-083 T3 (review 763): the file is the interface, and the picker sets one line of it. A
        // top-bar button is not in the order, and a button for a command that has a chord and a file
        // line would be surface the RFC's non-goals do not ask for.
        NavigationAction::OpenThemePicker => Some(ControlCoverage::KeyboardOnly(
            "RFC-083 T3: the picker is a keyboard-first way to set one line of the configuration \
             file, which stays the interface (RFC-045's own \"the file is the interface\"). The \
             order lists a chord, the modal's own rows and its `Keep` and `Cancel` buttons, and no \
             top-bar control. Revisit when the owner asks for one.",
        )),
        // Review 771: the pointer's route to the same effect is the session bar, whose every entry is
        // a button that makes its session `Primary` (`session_bar::view`).
        NavigationAction::NextTerminal | NavigationAction::PreviousTerminal => {
            Some(ControlCoverage::VisibleControl {
                description: "the session bar's own entries, one button per terminal of the \
                              project (surface::terminal::session_bar, review 771): a click \
                              makes that session the one shown and typed into",
                on_press_snippet: ".on_press(on_press(entry.id.clone()))",
            })
        }
        NavigationAction::OpenSafeCloseDialog | NavigationAction::OpenCommandPalette => None,
    }
}

/// RFC-044 D1: a **surface-local** action -- something a user can do
/// on one specific surface, deliberately keyed by (surface, action) so
/// `Enter` meaning six different things on six surfaces is six
/// variants, not one collision (the surface is encoded in the variant
/// name/grouping below, mirroring how [`NavigationAction`] itself has
/// no separate "surface" field either -- its own domain is implicitly
/// "global").
///
/// **Wider than [`NavigationAction`] on purpose, and that widening is
/// D1's whole substance.** Every `NavigationAction` is required to
/// carry a live [`KeybindingPolicy`] rule to exist in that enum's
/// domain at all -- so `control_coverage`'s own exhaustive match could
/// never represent an action with *no* keyboard route: the action
/// would simply not be a `NavigationAction` yet. Closing a project is
/// the proof -- it has no `NavigationAction` variant and no
/// `KeybindingPolicy` rule, which is exactly why `0.15.0`'s release
/// gate found the gap by accident rather than by anything mechanical.
/// `SurfaceAction` carries no such guarantee, so it can name an action
/// that has no keyboard route today.
///
/// **Scope, stated rather than left implicit**: covers the seven of
/// eight surface-local handlers whose keys perform a *discrete action*
/// (open, activate, mark, close, submit, dismiss) -- not
/// `handle_editor_key`, whose own keys are continuous text-editing
/// input, not a fixed, nameable set of actions the way a button press
/// is. Arrow-key row highlighting is also excluded from every handler
/// that has it: it is a keyboard-native concept with no mouse
/// equivalent to lack (there is nothing for `MouseOnly` to say about
/// "move the highlight without selecting"), so it is not the kind of
/// gap this RFC exists to close.
///
/// **A third exclusion, the largest of the three, response 349's own
/// required addition: modal buttons.** Seven `ModalContent` variants
/// carry real buttons with real `on_press` handlers --
/// `FolderBrowserChooseCurrentDirectory` is one -- and none of them are
/// `SurfaceAction` entries either. **Verified as a real asymmetry, not
/// assumed the way this RFC's own risk document warns against**: modal
/// buttons are keyboard-reachable by construction, not by individual
/// handler wiring. `ModalFocusNext` (nine call sites) cycles focus
/// generically across whichever buttons the current modal has, and the
/// dialogs say so on screen ("Tab/Shift+Tab moves focus; Enter
/// activates," six catalog entries carrying that exact hint). A
/// surface has nothing equivalent: `FocusZone` is three variants
/// (`Sidebar`/`TabStrip`/`MainArea`) that cycle *zones*, not widgets,
/// which is the entire reason a surface-local button can go
/// keyboard-unreachable in the first place and a modal button
/// structurally cannot. **This asymmetry is this RFC's own
/// justification for existing at all** -- the risk document's §4 warns
/// that an exhaustive match is only as good as the set it is exhaustive
/// over, and an inventory whose own largest exclusion goes unstated
/// invites the exact "we already enumerated that" misreading that let
/// a mouse-only close button survive four prior reviews.
///
/// All three exclusions are a scoping decision, recorded here rather
/// than silently omitted -- if any of them stops being true (the
/// editor gains a discrete, non-typing action; a highlight gains its
/// own mouse-only meaning; a modal ever grows a button `ModalFocusNext`
/// does not reach), it belongs in this enum.
///
/// **Not `#[cfg(test)]`, unlike `control_coverage`'s own domain:**
/// response 349/351's own flag, decided at PR-044-C's start rather than
/// on contact. D2 requires the surface-grouped Help section and
/// `--help` to be *generated from the registry*, and both are real
/// production code -- a `#[cfg(test)]` enum cannot be their data
/// source. `surface_keyboard_coverage`/`ControlCoverage`, directly
/// below, stay test-only: that pairing is still the audit layer,
/// mirroring `control_coverage`'s own role for `NavigationAction`
/// exactly, unchanged by this. What is new is [`surface_action_entry`],
/// further below, the production sibling `action_catalog_key` already
/// has for the global registry -- real data, a real caller
/// (`keyboard_help_lines`/`usage_text`'s own surface-grouped
/// additions), checked at test time against the same [`SurfaceAction`]
/// set rather than duplicated by hand.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SurfaceAction {
    TabStripCloseProject,
    TabStripGoToProjectBoard,
    TabStripSwitchToProject,
    ExplorerActivateHighlightedRow,
    ApprovalHistoryOpenHighlightedEntry,
    ChangeReviewMarkAccepted,
    ChangeReviewMarkRejected,
    ChangeReviewSelectHighlightedFile,
    TrustSettingsActivateTrustControl,
    TrustSettingsToggleTranscriptCaptureDeclined,
    TrustSettingsOpenTranscriptPurgeDialog,
    ProjectBoardRowReopenHighlightedProject,
    ProjectBoardPathFieldSubmit,
    ProjectBoardPathFieldDismiss,
}

/// RFC-044 D3: the required mirror of `control_coverage` -- not "how
/// does a *mouse* reach this" (that question, and `control_coverage`
/// itself, are unchanged, and still only asked of [`NavigationAction`])
/// but **"how does the *keyboard* reach this"**, exhaustive over the
/// widened [`SurfaceAction`] domain D1 defines. Adding a `SurfaceAction`
/// variant without extending this match fails to compile -- the same
/// discipline [`action_catalog_key`]/`control_coverage` already use,
/// aimed at the axis neither of them asked about.
///
/// **Why `ControlCoverage::MouseOnly` is reachable here and never was
/// from `control_coverage`**: every arm below that answers "yes, a key
/// reaches this" reuses `ControlCoverage::VisibleControl`'s own shape
/// (`description` plus a literal, grep-checked source snippet) --
/// repurposed for *this* function to mean "a real key binding exists
/// and here is the literal match proving it," the keyboard analogue of
/// what that field already meant for a mouse press. `KeyboardOnly` is
/// not reused here at all, deliberately: reusing it for "the keyboard
/// *does* reach this" would silently invert its own established
/// meaning ("only the keyboard reaches this, no mouse control exists")
/// into its opposite, which is exactly the confusion a shared type
/// must not create. `MouseOnly { reason }` is the one genuinely new
/// arm this function needs, and it requires a reason exactly as
/// `KeyboardOnly` already does -- `TrackedGap` entries name the slice
/// that closes them (PR-044-B), `Permanent` entries are a real,
/// considered decision that a key would cost more than it is worth,
/// per §6 of `what-advertising-keys-must-not-become.md`.
#[cfg(test)]
pub(crate) fn surface_keyboard_coverage(action: SurfaceAction) -> ControlCoverage {
    match action {
        SurfaceAction::TabStripCloseProject => ControlCoverage::VisibleControl {
            description: "Delete, with a project's own tab highlighted -- PR-044-B, closing the \
                          access defect that widened this RFC's scope",
            on_press_snippet: "keyboard::key::Named::Delete",
        },
        SurfaceAction::TabStripGoToProjectBoard => ControlCoverage::VisibleControl {
            description: "Enter, with the tab strip's own first (\"Projects\") entry highlighted",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::TabStripSwitchToProject => ControlCoverage::VisibleControl {
            description: "Enter, with a project's own tab highlighted",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::ExplorerActivateHighlightedRow => ControlCoverage::VisibleControl {
            description: "Enter, opening the highlighted file or navigating into the \
                          highlighted directory",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::ApprovalHistoryOpenHighlightedEntry => ControlCoverage::VisibleControl {
            description: "Enter, with an approval history row highlighted",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::ChangeReviewMarkAccepted => ControlCoverage::VisibleControl {
            description: "the bare `a` key, response 334 Required 1",
            on_press_snippet: "\"a\" => Some(ChangeReviewDecision::Accepted)",
        },
        SurfaceAction::ChangeReviewMarkRejected => ControlCoverage::VisibleControl {
            description: "the bare `r` key, response 334 Required 1",
            on_press_snippet: "\"r\" => Some(ChangeReviewDecision::Rejected)",
        },
        SurfaceAction::ChangeReviewSelectHighlightedFile => ControlCoverage::VisibleControl {
            description: "Enter, with a changed-file row highlighted",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::TrustSettingsActivateTrustControl => ControlCoverage::VisibleControl {
            description: "Enter, activating whichever of Grant/Revoke Trust is currently shown",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::TrustSettingsToggleTranscriptCaptureDeclined => {
            ControlCoverage::VisibleControl {
                description: "the Space key, response 248 PR-033-B",
                on_press_snippet: "keyboard::key::Named::Space",
            }
        }
        SurfaceAction::TrustSettingsOpenTranscriptPurgeDialog => ControlCoverage::VisibleControl {
            description: "the Delete key, response 248 PR-033-C",
            on_press_snippet: "keyboard::key::Named::Delete",
        },
        SurfaceAction::ProjectBoardRowReopenHighlightedProject => ControlCoverage::VisibleControl {
            description: "Enter, with a recent-project row highlighted",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::ProjectBoardPathFieldSubmit => ControlCoverage::VisibleControl {
            description: "Enter, while the path field is showing",
            on_press_snippet: "keyboard::key::Named::Enter",
        },
        SurfaceAction::ProjectBoardPathFieldDismiss => ControlCoverage::VisibleControl {
            description: "Escape, only when the field was explicitly requested (Ctrl+Alt+O)",
            on_press_snippet: "keyboard::key::Named::Escape",
        },
    }
}

/// Every [`SurfaceAction`], in registry order -- grouped by surface,
/// the order [`surface_action_help_lines`] renders them in and the
/// order PR-044-A's own inventory test already walks. **The one list
/// every production and test caller shares** -- a second,
/// differently-ordered copy would be exactly the "hand-written list"
/// D2 requires this RFC not to become.
pub(crate) const SURFACE_ACTION_ORDER: &[SurfaceAction] = &[
    SurfaceAction::TabStripCloseProject,
    SurfaceAction::TabStripGoToProjectBoard,
    SurfaceAction::TabStripSwitchToProject,
    SurfaceAction::ExplorerActivateHighlightedRow,
    SurfaceAction::ApprovalHistoryOpenHighlightedEntry,
    SurfaceAction::ChangeReviewMarkAccepted,
    SurfaceAction::ChangeReviewMarkRejected,
    SurfaceAction::ChangeReviewSelectHighlightedFile,
    SurfaceAction::TrustSettingsActivateTrustControl,
    SurfaceAction::TrustSettingsToggleTranscriptCaptureDeclined,
    SurfaceAction::TrustSettingsOpenTranscriptPurgeDialog,
    SurfaceAction::ProjectBoardRowReopenHighlightedProject,
    SurfaceAction::ProjectBoardPathFieldSubmit,
    SurfaceAction::ProjectBoardPathFieldDismiss,
];

/// One row of surface-grouped help: which surface it belongs to (a
/// catalog key naming a Help section heading, not a per-line label),
/// the real live key, and its own description's catalog key.
pub(crate) struct SurfaceActionEntry {
    pub(crate) group_key: &'static str,
    /// A `&'static str` straight from this function -- trusted,
    /// fixed-set text, the same shape [`KeyboardHelpLine::binding`]
    /// already has, never routed through `text_safety::quote_untrusted`.
    pub(crate) binding: &'static str,
    pub(crate) description_key: &'static str,
}

/// Production: one [`SurfaceAction`]'s own real binding and catalog
/// keys -- the data source [`surface_action_help_lines`] renders,
/// mirroring [`action_catalog_key`]'s own role for [`NavigationAction`].
/// `Option`, matching that function's own shape exactly, for the same
/// reason: today every arm is `Some` (there are no `MouseOnly` entries
/// left after PR-044-B), but a future action added to [`SurfaceAction`]
/// without a real keyboard route -- `surface_keyboard_coverage` would
/// call it `MouseOnly` -- has nothing to advertise here, and `None`
/// is how that stays representable rather than becoming a made-up
/// binding.
pub(crate) fn surface_action_entry(action: SurfaceAction) -> Option<SurfaceActionEntry> {
    match action {
        SurfaceAction::TabStripCloseProject => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-tab-strip",
            binding: "Delete",
            description_key: "keyboard-help-surface-tab-strip-close-project",
        }),
        SurfaceAction::TabStripGoToProjectBoard => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-tab-strip",
            binding: "Enter",
            description_key: "keyboard-help-surface-tab-strip-go-to-project-board",
        }),
        SurfaceAction::TabStripSwitchToProject => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-tab-strip",
            binding: "Enter",
            description_key: "keyboard-help-surface-tab-strip-switch-to-project",
        }),
        SurfaceAction::ExplorerActivateHighlightedRow => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-explorer",
            binding: "Enter",
            description_key: "keyboard-help-surface-explorer-activate-row",
        }),
        SurfaceAction::ApprovalHistoryOpenHighlightedEntry => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-approval-history",
            binding: "Enter",
            description_key: "keyboard-help-surface-approval-history-open-entry",
        }),
        SurfaceAction::ChangeReviewMarkAccepted => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-change-review",
            binding: "a",
            description_key: "keyboard-help-surface-change-review-mark-accepted",
        }),
        SurfaceAction::ChangeReviewMarkRejected => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-change-review",
            binding: "r",
            description_key: "keyboard-help-surface-change-review-mark-rejected",
        }),
        SurfaceAction::ChangeReviewSelectHighlightedFile => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-change-review",
            binding: "Enter",
            description_key: "keyboard-help-surface-change-review-select-file",
        }),
        SurfaceAction::TrustSettingsActivateTrustControl => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-trust-settings",
            binding: "Enter",
            description_key: "keyboard-help-surface-trust-settings-activate-trust-control",
        }),
        SurfaceAction::TrustSettingsToggleTranscriptCaptureDeclined => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-trust-settings",
            binding: "Space",
            description_key: "keyboard-help-surface-trust-settings-toggle-transcript-capture",
        }),
        SurfaceAction::TrustSettingsOpenTranscriptPurgeDialog => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-trust-settings",
            binding: "Delete",
            description_key: "keyboard-help-surface-trust-settings-open-transcript-purge",
        }),
        SurfaceAction::ProjectBoardRowReopenHighlightedProject => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-project-board",
            binding: "Enter",
            description_key: "keyboard-help-surface-project-board-reopen-project",
        }),
        SurfaceAction::ProjectBoardPathFieldSubmit => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-project-board-path-field",
            binding: "Enter",
            description_key: "keyboard-help-surface-project-board-path-field-submit",
        }),
        SurfaceAction::ProjectBoardPathFieldDismiss => Some(SurfaceActionEntry {
            group_key: "keyboard-help-surface-project-board-path-field",
            binding: "Escape",
            description_key: "keyboard-help-surface-project-board-path-field-dismiss",
        }),
    }
}

/// One surface's own group of help lines -- the heading (already
/// catalog-resolved) plus every live binding on that surface, in
/// [`SURFACE_ACTION_ORDER`]'s own order.
pub struct SurfaceHelpGroup {
    pub heading: String,
    pub lines: Vec<KeyboardHelpLine>,
}

/// D2/PR-044-C: the surface-grouped section, generated from
/// [`SURFACE_ACTION_ORDER`]/[`surface_action_entry`] -- not a second,
/// hand-written list. Groups are emitted in the order their first
/// member appears in [`SURFACE_ACTION_ORDER`], and lines within a group
/// keep that same relative order. An action with no real keyboard route
/// (`surface_action_entry` returning `None`) contributes no line and no
/// empty group -- nothing to advertise, per D2's own "findable, not
/// exhaustive" principle.
pub fn surface_action_help_lines(catalog: &Catalog) -> Vec<SurfaceHelpGroup> {
    let mut groups: Vec<SurfaceHelpGroup> = Vec::new();
    for &action in SURFACE_ACTION_ORDER {
        let Some(entry) = surface_action_entry(action) else {
            continue;
        };
        let heading = catalog.get(entry.group_key);
        let line = KeyboardHelpLine {
            binding: entry.binding.to_owned(),
            description: catalog.get(entry.description_key),
        };
        match groups.iter_mut().find(|group| group.heading == heading) {
            Some(group) => group.lines.push(line),
            None => groups.push(SurfaceHelpGroup {
                heading,
                lines: vec![line],
            }),
        }
    }
    groups
}

/// Every live binding, described. Order follows the policy's own rule
/// order rather than being re-sorted here, so the help reads in the
/// order the policy declares.
///
/// **`policy` is the policy in force**, so a rebound chord is the chord this
/// prints -- the Help modal cannot advertise a key that no longer works.
/// `--help` passes the shipped defaults instead ([`usage_text`]).
pub fn keyboard_help_lines(catalog: &Catalog, policy: &KeybindingPolicy) -> Vec<KeyboardHelpLine> {
    policy
        .advertised_bindings()
        .into_iter()
        .filter_map(|(action, binding)| {
            action_catalog_key(action).map(|key| KeyboardHelpLine {
                // RFC-028 D9: `Chord::display_spelling`, not a bare
                // `.to_owned()` -- `binding` is the policy's own
                // canonical spelling (always `Ctrl`, on every host; see
                // `navigation.rs`'s and `chord.rs`'s own module docs),
                // and this is the presentation boundary where it becomes
                // the label a human on this host actually reads.
                binding: Chord::display_spelling(binding),
                description: catalog.get(key),
            })
        })
        .collect()
}

/// The `--help` text, built from the same lines the GUI renders.
///
/// English rather than catalog-driven, and that is a real limitation
/// stated rather than hidden: argument parsing happens before
/// `Catalog::resolve` in `boot()`, and reordering boot to localize usage
/// text was more change than a correction release should carry. The
/// *shortcut descriptions* below are catalog-driven, so only the framing
/// sentences are fixed English. Recorded in RFC-038.
pub fn usage_text(catalog: &Catalog, executable: &str) -> String {
    let mut out = String::new();
    out.push_str("tekstide -- a local-first, multi-project AI CLI development workbench\n\n");
    out.push_str("USAGE:\n");
    out.push_str(&format!("    {executable} [PROJECT_PATH]...\n\n"));
    out.push_str("Opens each PROJECT_PATH as a project. With no path, the Project Board\n");
    // RFC-028 D9: this framing sentence is fixed English (see the doc
    // above), but the one chord it names still has to read correctly on
    // macOS -- `Chord::display_spelling` is the same presentation step
    // the catalog-driven lines below go through.
    out.push_str(&format!(
        "opens empty, with a field to type or paste one ({} opens the\n",
        Chord::display_spelling("Ctrl+Alt+O")
    ));
    out.push_str("same field once a project is already open).\n\n");
    out.push_str("OPTIONS:\n");
    out.push_str("    -h, --help       Print this help\n");
    out.push_str("    -V, --version    Print version\n");
    out.push_str("    --licenses       Print third-party licence notices\n\n");
    out.push_str("KEYBOARD:\n");
    // `--help` runs before the configuration is read, so it prints the chords
    // Tekstide ships with; the Help modal (`Ctrl+Alt+K`) prints the ones in
    // force, and `[keybindings]` in config.toml changes them.
    let lines = keyboard_help_lines(catalog, &KeybindingPolicy::linux_mvp());
    let groups = surface_action_help_lines(catalog);
    // The chord column is as wide as the longest chord printed (review 772, item 10): a fixed
    // width left `Ctrl+Alt+PageDown` running into its description.
    let width = lines
        .iter()
        .chain(groups.iter().flat_map(|group| group.lines.iter()))
        .map(|line| line.binding.chars().count())
        .max()
        .unwrap_or(0)
        .max(14);
    for line in &lines {
        out.push_str(&format!(
            "    {:<width$} {}\n",
            line.binding, line.description
        ));
    }
    // RFC-044 D2/PR-044-C: the same surface-grouped section
    // `help_modal_view` renders, generated from the same registry --
    // `--help` and the GUI must not be able to disagree about what a
    // surface's own keys do.
    for group in groups {
        out.push_str(&format!("\n{}:\n", group.heading));
        for line in group.lines {
            out.push_str(&format!(
                "    {:<width$} {}\n",
                line.binding, line.description
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests;
