//! Review 771: an AI CLI run's terminal can be seen and typed into. The run's terminal is `Primary`
//! after the launch and a key reaches its process; `next_terminal` and `previous_terminal` bring
//! any terminal of the project back, and so does a session bar button; the trust control has the
//! keyboard where `Tab` lands; the first-launch confirmation says what it did not check was not
//! found; a refusal after "Launch it" is seen; and a transcript's line breaks are line breaks.

use super::*;

use crate::input::RoutedInput;
use iced::keyboard::{Key, Modifiers, key::Named};
use tekstide_core::domain::{TerminalId, TerminalStatus, VisibleSlot};
use tekstide_core::navigation::{KeybindingPolicy, NavigationAction};

fn active_sessions(state: &State) -> Vec<(TerminalId, VisibleSlot)> {
    state
        .app_shell
        .state()
        .active_project()
        .expect("fixture: an active project")
        .terminal_sessions()
        .iter()
        .map(|session| (session.id.clone(), session.visible_slot()))
        .collect()
}

/// The ids of the active project's sessions, in the session bar's order.
fn session_ids(state: &State) -> Vec<TerminalId> {
    active_sessions(state)
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

/// The one session holding `Primary`, which every test below asserts there is exactly one of.
fn primary_of(state: &State) -> TerminalId {
    let primaries: Vec<TerminalId> = active_sessions(state)
        .into_iter()
        .filter(|(_, slot)| *slot == VisibleSlot::Primary)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(primaries.len(), 1, "exactly one Primary: {primaries:?}");
    primaries[0].clone()
}

/// A real chord, through the router and `update`: `Ctrl+Alt+<named key>`, the primary modifier
/// spelled the way each platform fills it (`Modifiers::COMMAND`).
fn press_chord(state: &mut State, key: Named) -> RoutedInputKind {
    let proof = crate::input::ModalAbsent::check(&state.modal).expect("no dialog is open");
    let routed = crate::input::route_non_modal_input(
        proof,
        &KeybindingPolicy::linux_mvp(),
        FocusZone::MainArea,
        None,
        crate::input::KeyPress {
            key: Key::Named(key),
            modifiers: Modifiers::COMMAND | Modifiers::ALT,
        },
    );
    let kind = match &routed {
        RoutedInput::Shell(shell_input) => RoutedInputKind::Shell(shell_input.action()),
        _ => RoutedInputKind::Other,
    };
    let _ = super::super::update(state, Message::Input(routed));
    kind
}

#[derive(Debug, PartialEq, Eq)]
enum RoutedInputKind {
    Shell(NavigationAction),
    Other,
}

fn launch_plain_terminals(state: &mut State, count: usize) {
    for _ in 0..count {
        super::super::launch_terminal_in_active_project(state);
    }
    assert_eq!(state.terminal_panes.len(), count, "fixture: {count} panes");
}

fn state_with_a_project(label: &str) -> State {
    let mut app_shell = ApplicationShell::new();
    let project_dir = fresh_project_dir(label);
    app_shell
        .add_project_from_path(&project_dir)
        .expect("a freshly created directory is a valid project root");
    state_with(app_shell)
}

// ---- 1: the run's terminal is shown and takes the keyboard ----------------------------------

/// **The defect of review 770.** A run launched through the real route (`Ctrl+Alt+A`'s button
/// twin, the first-launch confirmation, "Launch it") leaves its terminal `Primary`, the plain
/// terminal that held `Primary` `Hidden`, the project in Terminal Immersion, and the keyboard
/// routed to the run's process: a real key press reaches it, read back from a file the controlled
/// test executable writes.
#[test]
fn a_runs_terminal_is_primary_after_launch_and_a_key_reaches_its_process() {
    let state_dir = temp_audit_state_dir("771-run-primary");
    let _audit_state_dir = test_audit_state_dir(&state_dir);
    let (mut state, executable, _config_home) = state_with_a_configured_profile("771-run-primary");

    // A raw-mode reader: one byte from the terminal into a file, after saying it is ready.
    let out = executable.with_file_name("typed");
    let ready = executable.with_file_name("ready");
    std::fs::write(
        &executable,
        format!(
            "#!/bin/sh\nstty raw -echo\n: > {ready:?}\ndd bs=1 count=1 of={out:?} 2>/dev/null\n"
        ),
    )
    .unwrap();

    // A plain terminal first, holding `Primary` -- the one the run's must demote.
    launch_plain_terminals(&mut state, 1);
    let plain = primary_of(&state);

    let _ = super::super::update(&mut state, Message::LaunchAgentRunButtonPressed);
    assert!(
        matches!(
            state.modal,
            Some(ModalContent::ConfiguredProfileFirstUse(_))
        ),
        "fixture: the first use is confirmed first: {:?}",
        state.modal
    );
    let _ = super::super::update(&mut state, Message::ConfiguredProfileLaunchPressed);

    assert_eq!(
        state.terminal_panes.len(),
        2,
        "the run's pane is registered"
    );
    assert!(
        active_agent_run_notice(&state).is_none(),
        "{:?}",
        active_agent_run_notice(&state)
    );
    let project = state.app_shell.state().active_project().unwrap();
    let run = project.agent_runs().last().expect("a run was launched");
    let run_terminal = run.terminal_id.clone().expect("the run has a terminal");
    assert_eq!(
        primary_of(&state),
        run_terminal,
        "the run's terminal is the Primary one -- shown, and the one keys go to"
    );
    let plain_slot = active_sessions(&state)
        .into_iter()
        .find(|(id, _)| *id == plain)
        .map(|(_, slot)| slot);
    assert_eq!(
        plain_slot,
        Some(VisibleSlot::Hidden),
        "the session that held Primary is Hidden now, as with Ctrl+Alt+T"
    );
    assert_eq!(
        project.mode(),
        tekstide_core::project::ProjectMode::TerminalImmersion,
        "the project shows its terminal"
    );
    assert_eq!(
        super::super::active_terminal_focus(&state),
        Some(run_terminal.clone()),
        "input routing's terminal is the run's"
    );

    // A real key, through the router, reaches the process.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !ready.exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the controlled executable never became ready"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let proof = crate::input::ModalAbsent::check(&state.modal).expect("no dialog is open");
    let routed = crate::input::route_non_modal_input(
        proof,
        &KeybindingPolicy::linux_mvp(),
        FocusZone::MainArea,
        super::super::active_terminal_focus(&state).as_ref(),
        crate::input::KeyPress {
            key: Key::Character("q".into()),
            modifiers: Modifiers::empty(),
        },
    );
    assert!(matches!(routed, RoutedInput::Terminal(_)), "{routed:?}");
    let _ = super::super::update(&mut state, Message::Input(routed));
    loop {
        if std::fs::read(&out).is_ok_and(|bytes| bytes == b"q") {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the key never reached the run's process: {:?}",
            std::fs::read(&out)
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

// ---- 2: next and previous --------------------------------------------------------------------

/// With three sessions, `Ctrl+Alt+PageDown` and `Ctrl+Alt+PageUp` go through all three **and
/// wrap**, in the session bar's order, from real key presses through the router.
#[test]
fn next_and_previous_terminal_cycle_through_three_sessions_and_wrap() {
    let mut state = state_with_a_project("771-cycle");
    launch_plain_terminals(&mut state, 3);
    let ids = session_ids(&state);
    assert_eq!(
        primary_of(&state),
        ids[2],
        "fixture: the last launch is Primary"
    );

    for expected in [0, 1, 2, 0] {
        let kind = press_chord(&mut state, Named::PageDown);
        assert_eq!(kind, RoutedInputKind::Shell(NavigationAction::NextTerminal));
        assert_eq!(
            primary_of(&state),
            ids[expected],
            "next, towards {expected}"
        );
    }
    for expected in [2, 1, 0, 2] {
        let kind = press_chord(&mut state, Named::PageUp);
        assert_eq!(
            kind,
            RoutedInputKind::Shell(NavigationAction::PreviousTerminal)
        );
        assert_eq!(
            primary_of(&state),
            ids[expected],
            "previous, towards {expected}"
        );
    }
    assert!(
        active_sessions(&state)
            .iter()
            .filter(|(_, slot)| *slot != VisibleSlot::Primary)
            .all(|(_, slot)| *slot == VisibleSlot::Hidden),
        "every other session is Hidden"
    );
}

/// With one session, or none, they do nothing -- no panic, no change.
#[test]
fn next_and_previous_terminal_do_nothing_with_one_session_or_none() {
    let mut state = state_with_a_project("771-cycle-few");
    assert!(session_ids(&state).is_empty());
    press_chord(&mut state, Named::PageDown);
    press_chord(&mut state, Named::PageUp);
    assert!(session_ids(&state).is_empty());

    launch_plain_terminals(&mut state, 1);
    let only = primary_of(&state);
    let before = active_sessions(&state);
    press_chord(&mut state, Named::PageDown);
    press_chord(&mut state, Named::PageUp);
    assert_eq!(active_sessions(&state), before);
    assert_eq!(primary_of(&state), only);
}

/// The two actions are rebindable like the rest: a `[keybindings]` line moves `next_terminal`,
/// and the page key is a key the file's grammar accepts.
#[test]
fn next_terminal_can_be_rebound_in_the_configuration_file() {
    let (state, _home) = state_from_config(
        "771-rebind",
        "[keybindings]\nnext_terminal = \"Ctrl+Alt+PageUp\"\nprevious_terminal = \"Ctrl+Alt+PageDown\"\n",
    );
    let rule = |action| effective_chord(&state, action);
    assert_eq!(rule(NavigationAction::NextTerminal), "Ctrl+Alt+PageUp");
    assert_eq!(
        rule(NavigationAction::PreviousTerminal),
        "Ctrl+Alt+PageDown"
    );
}

// ---- 2b: the session bar ---------------------------------------------------------------------

/// A session bar button makes its session `Primary` -- an exited one too, to read what it
/// printed -- and one that is not the active project's is left alone.
#[test]
fn a_session_bar_button_makes_its_session_primary_an_exited_one_included() {
    let mut state = state_with_a_project("771-bar");
    launch_plain_terminals(&mut state, 3);
    let ids = session_ids(&state);

    let _ = super::super::update(&mut state, Message::TerminalSessionPressed(ids[0].clone()));
    assert_eq!(primary_of(&state), ids[0]);

    // An exited session, sent away the way the exit path does, is brought back by its button.
    let project_id = state
        .app_shell
        .state()
        .active_project_id()
        .cloned()
        .unwrap();
    let project = state
        .app_shell
        .state_mut()
        .project_mut(&project_id)
        .unwrap();
    project
        .transition_terminal_status(&ids[1], TerminalStatus::Exited)
        .expect("fixture: the session exits");
    project
        .assign_terminal_visible_slot(&ids[1], VisibleSlot::Hidden)
        .unwrap();
    let _ = super::super::update(&mut state, Message::TerminalSessionPressed(ids[1].clone()));
    assert_eq!(primary_of(&state), ids[1]);

    // An id that is no session of this project changes nothing.
    let before = active_sessions(&state);
    let _ = super::super::update(
        &mut state,
        Message::TerminalSessionPressed(TerminalId::new_uuid()),
    );
    assert_eq!(active_sessions(&state), before);
}

/// A click behind an open dialog does nothing, like every background control.
#[test]
fn a_session_bar_button_does_nothing_behind_an_open_dialog() {
    let mut state = state_with_a_project("771-bar-modal");
    launch_plain_terminals(&mut state, 2);
    let ids = session_ids(&state);
    let before = primary_of(&state);
    state.modal = Some(ModalContent::default());
    let other = ids.iter().find(|id| **id != before).unwrap().clone();
    let _ = super::super::update(&mut state, Message::TerminalSessionPressed(other));
    assert_eq!(primary_of(&state), before);
}

// ---- 3: Tab reaches the trust control ---------------------------------------------------------

/// `Tab` lands the keyboard on the main area, and there the trust control says it has it (`> `);
/// with the keyboard elsewhere, or a dialog open, it does not -- and `Enter` is what the marker
/// promises: it opens the grant dialog.
#[test]
fn tab_reaches_grant_trust_in_trust_settings() {
    let mut state = state_with_a_project("771-tab-trust");
    let _ = super::super::update(&mut state, Message::OpenTrustSettingsButtonPressed);
    assert_eq!(
        state
            .app_shell
            .state()
            .active_project()
            .unwrap()
            .open_surface(),
        tekstide_core::project::ProjectOpenSurface::TrustSettings
    );
    let grant = state.catalog.get("trust-settings-grant-button");

    // From the tab strip, one real Tab key.
    state.focus = FocusZone::TabStrip;
    let proof = crate::input::ModalAbsent::check(&state.modal).unwrap();
    let routed = crate::input::route_non_modal_input(
        proof,
        &KeybindingPolicy::linux_mvp(),
        state.focus,
        None,
        crate::input::KeyPress {
            key: Key::Named(Named::Tab),
            modifiers: Modifiers::empty(),
        },
    );
    assert_eq!(routed, RoutedInput::FocusNext);
    let _ = super::super::update(&mut state, Message::Input(routed));
    assert_eq!(state.focus, FocusZone::MainArea);
    assert_eq!(
        super::super::trust_settings_trust_button_label(&state, false),
        format!("> {grant}"),
        "Tab reached it, and it says so"
    );

    // The keyboard is somewhere else: the marker is not shown.
    state.focus = FocusZone::Sidebar;
    assert_eq!(
        super::super::trust_settings_trust_button_label(&state, false),
        format!("  {grant}")
    );

    // And what the marker promises is what Enter does.
    state.focus = FocusZone::MainArea;
    send_main_area_key(&mut state, Key::Named(Named::Enter));
    assert!(
        matches!(state.modal, Some(ModalContent::TrustGrant(_))),
        "Enter on the focused control opens the grant dialog: {:?}",
        state.modal
    );
    assert_eq!(
        super::super::trust_settings_trust_button_label(&state, false),
        format!("  {grant}"),
        "with the dialog in front, the keys are the dialog's"
    );
}

// ---- 4: the confirmation's words, and a refusal after "Launch it" -------------------------------

/// A bare command is **looked for**, not found: no `found on`, and the new words, each placeholder
/// isolated, the directories searched named.
#[test]
fn the_confirmation_for_a_bare_command_says_looked_for_in_not_found_on() {
    let (configuration, _home) = configuration_from_file(
        "771-bare-command",
        "[agent]\ndefault_profile = \"configured\"\n\n\
         [agent.profile.configured]\ndisplay_name = \"Configured\"\ncommand = \"mimlys\"\n",
    );
    let state = state_with_configuration(ApplicationShell::new(), configuration);
    let profile = state
        .configuration
        .default_profile()
        .cloned()
        .expect("fixture: a configured default profile");
    let modal = super::super::configured_profile_confirmation(
        &profile,
        PathBuf::from("/fixture/config.toml"),
        false,
    );
    let body = super::super::configured_profile_dialog_body(&state.catalog, &modal);

    assert!(!body.contains("found on"), "{body}");
    assert!(
        body.contains(", looked for in "),
        "the new words of the message: {body}"
    );
    assert!(body.contains("mimlys"), "{body}");
    assert!(
        body.contains("/usr/bin"),
        "the directories searched: {body}"
    );
    assert!(
        !body.contains("<U+2068>") && !body.contains("<U+2069>"),
        "the isolation marks of a composed message are not escaped a second time: {body}"
    );
}

/// The words are a catalog message, not Rust: `en.ftl` holds them, word for word.
#[test]
fn the_lookup_wording_is_in_the_catalog_word_for_word() {
    let source = std::fs::read_to_string(real_locales_dir().join("en.ftl")).unwrap();
    assert!(
        source.lines().any(|line| line
            == "configured-profile-dialog-executable-lookup = { $command }, looked for in { $searched }"),
        "the message of review 771, word for word"
    );
    let shell = std::fs::read_to_string(crate_src_dir().join("shell.rs")).unwrap();
    assert!(
        !shell.contains("found on"),
        "no hard-coded `found on` is left in shell.rs"
    );
}

/// **A launch refusal is visible in each place a launch can start.** A launch starts from three
/// places -- the `Ctrl+Alt+A` chord, the Trust Settings button, and "Launch it" in the first-use
/// confirmation -- and in each the project lands in Terminal Immersion with the refusal held, where
/// `terminal_launch_notice_rows` draws it: at the top of the terminal workspace, **empty or not**.
#[test]
fn a_launch_refusal_is_visible_wherever_a_launch_can_start() {
    let state_dir = temp_audit_state_dir("771-refusal");
    let _audit_state_dir = test_audit_state_dir(&state_dir);

    // 1. The chord, in a project that is not trusted.
    let mut state = state_with_a_project("771-refusal-chord");
    let shell_input = crate::input::shell_input_for_test(NavigationAction::LaunchAgentRun);
    let _ = super::super::update(&mut state, Message::Input(RoutedInput::Shell(shell_input)));
    assert_refusal_is_drawn(&state, "the chord");

    // 2. The Trust Settings button, from the surface that offers it.
    let mut state = state_with_a_project("771-refusal-button");
    let _ = super::super::update(&mut state, Message::OpenTrustSettingsButtonPressed);
    let _ = super::super::update(&mut state, Message::LaunchAgentRunButtonPressed);
    assert_refusal_is_drawn(&state, "the Trust Settings button");

    // 3. "Launch it": the executable the user confirmed is gone by the time they press it.
    let (mut state, executable, _config_home) = state_with_a_configured_profile("771-refusal-ok");
    let _ = super::super::update(&mut state, Message::LaunchAgentRunButtonPressed);
    assert!(matches!(
        state.modal,
        Some(ModalContent::ConfiguredProfileFirstUse(_))
    ));
    std::fs::remove_file(&executable).unwrap();
    let _ = super::super::update(&mut state, Message::ConfiguredProfileLaunchPressed);
    assert_refusal_is_drawn(&state, "\"Launch it\"");
}

fn assert_refusal_is_drawn(state: &State, place: &str) {
    assert!(
        active_agent_run_notice(state).is_some(),
        "{place}: the refusal is held"
    );
    assert_eq!(
        state
            .app_shell
            .state()
            .active_project()
            .map(tekstide_core::project::ProjectSession::mode),
        Some(tekstide_core::project::ProjectMode::TerminalImmersion),
        "{place}: the project is where the notice is drawn"
    );
    assert_eq!(
        super::super::terminal_launch_notice_rows(state).len(),
        1,
        "{place}: the notice is a row of the terminal workspace"
    );
}

/// Both terminal workspaces -- the one with panes and the one without -- draw those rows, which is
/// what "visible wherever a launch starts" stands on.
#[test]
fn both_terminal_workspaces_draw_the_launch_notice_rows() {
    let source = std::fs::read_to_string(crate_src_dir().join("shell.rs")).unwrap();
    for function in [
        "fn empty_terminal_workspace_view",
        "fn terminal_workspace_view",
    ] {
        let body = source
            .split(function)
            .nth(1)
            .and_then(|rest| rest.split("\nfn ").next())
            .unwrap_or_else(|| panic!("{function} not found"));
        assert!(
            body.contains("terminal_launch_notice_rows(state)"),
            "{function} must draw the launch notice rows"
        );
    }
}

// ---- 5: the report's line breaks -----------------------------------------------------------------

/// LF and CR LF are line breaks; a lone CR, an ESC and a bidi override stay visible markers, each
/// line isolated on its own, and the marker of a line break itself is gone.
#[test]
fn a_transcripts_line_breaks_are_line_breaks_and_other_controls_stay_markers() {
    let body = super::super::agent_run_detail_transcript_body(
        "first\r\nsecond\nthird\rcol\u{1b}[0m \u{202E}end\r\r\nlast\r\n".as_bytes(),
    );
    let lines: Vec<&str> = body.as_str().split('\n').collect();
    assert_eq!(
        lines.len(),
        4,
        "LF and CR LF are breaks, and the final one ends the text rather than adding an empty \
         line: {lines:?}"
    );
    assert!(
        lines[0].contains("first") && !lines[0].contains("<U+"),
        "{lines:?}"
    );
    assert!(
        lines[1].contains("second") && !lines[1].contains("<U+"),
        "{lines:?}"
    );
    // `third\rcol ESC[0m <override>end\r` + CR LF: the lone CRs, the ESC and the override are
    // markers; only the CR directly before the LF is part of the break.
    for marker in ["<U+000D>col", "<U+001B>", "<U+202E>", "end<U+000D>\u{2069}"] {
        assert!(lines[2].contains(marker), "{marker} in {:?}", lines[2]);
    }
    assert!(
        lines[3].contains("last") && !lines[3].contains("<U+"),
        "{lines:?}"
    );
    for raw in ['\r', '\u{1b}', '\u{202E}'] {
        assert!(
            !body.as_str().contains(raw),
            "{raw:?} must never reach the screen raw: {:?}",
            body.as_str()
        );
    }
    assert!(
        !body.as_str().contains("<U+000A>") && !body.as_str().contains("<U+000D><U+000A>"),
        "a line break is not shown as a marker: {:?}",
        body.as_str()
    );
    assert!(
        !body.as_str().contains("<U+2068>") && !body.as_str().contains("<U+2069>"),
        "isolation marks are never escaped: {:?}",
        body.as_str()
    );
}
