use super::*;
use crate::domain::TerminalId;
use crate::project::ProjectId;

#[test]
fn typed_input_is_allowed_without_paste_classification() {
    let handle = handle(1, 1);
    let decision = TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Typed,
        b"echo ok\n",
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Allow {
            source: TerminalInputSource::Typed,
            paste_class: None,
            byte_count: 8,
        }
    );
}

#[test]
fn single_line_paste_is_allowed_without_returning_payload() {
    let handle = handle(1, 1);
    let raw_paste = b"SECRET_TOKEN=must-not-be-stored";
    let decision = TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Paste,
        raw_paste,
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Allow {
            source: TerminalInputSource::Paste,
            paste_class: Some(TerminalPasteClass::SingleLine),
            byte_count: raw_paste.len(),
        }
    );
    assert!(!format!("{decision:?}").contains("SECRET_TOKEN"));
}

#[test]
fn multiline_paste_requires_confirmation_before_pty_write() {
    let handle = handle(1, 1);
    let decision = TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Paste,
        b"first\nsecond",
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::RequiresConfirmation {
            paste_class: TerminalPasteClass::Multiline,
            byte_count: 12,
            reason: TerminalInputDecisionReason::MultilinePasteRequiresConfirmation,
        }
    );
}

#[test]
fn control_containing_paste_is_blocked() {
    let handle = handle(1, 1);
    let decision = TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Paste,
        b"echo\x1b[31m",
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Block {
            source: TerminalInputSource::Paste,
            paste_class: Some(TerminalPasteClass::ControlContaining),
            byte_count: 9,
            reason: TerminalInputDecisionReason::ControlContainingPasteBlocked,
        }
    );
}

#[test]
fn c1_control_containing_paste_is_blocked() {
    let handle = handle(1, 1);

    for bytes in [
        b"\x90private".as_slice(),
        b"\x9b31m".as_slice(),
        b"\x9d52;c;SECRET".as_slice(),
    ] {
        let decision = TerminalInputPolicy.evaluate(
            &handle,
            Some(&handle),
            TerminalInputSource::Paste,
            bytes,
            TerminalTrustedUiState::Inactive,
        );

        assert_eq!(
            decision,
            TerminalInputDecision::Block {
                source: TerminalInputSource::Paste,
                paste_class: Some(TerminalPasteClass::ControlContaining),
                byte_count: bytes.len(),
                reason: TerminalInputDecisionReason::ControlContainingPasteBlocked,
            }
        );
        assert!(!format!("{decision:?}").contains("SECRET"));
    }
}

/// What a paste of `bytes` is classified as, through the real policy.
fn paste_class_of(bytes: &[u8]) -> Option<TerminalPasteClass> {
    let handle = handle(1, 1);
    match TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Paste,
        bytes,
        TerminalTrustedUiState::Inactive,
    ) {
        TerminalInputDecision::Allow { paste_class, .. }
        | TerminalInputDecision::Block { paste_class, .. } => paste_class,
        TerminalInputDecision::RequiresConfirmation { paste_class, .. } => Some(paste_class),
    }
}

/// Review 754, item 1: **a paste of real text in any script is not "control characters".**
/// Japanese, Cyrillic, Greek, accented Latin and an emoji: single-line when on one line,
/// multiline when they span lines. Their UTF-8 continuation bytes lie in `0x80..=0x9F`, which the
/// old byte-by-byte rule refused. **This is the test that goes red if the byte rule is put back
/// for valid UTF-8.**
#[test]
fn a_paste_of_real_text_in_any_script_is_not_control_containing() {
    for text in [
        "日本語のテキスト",
        "あ",
        "Привет, мир",
        "Д",
        "Καλημέρα κόσμε",
        "Ä é ñ ü",
        "ok \u{1F600}",
        "\u{E9}\t\u{E9}",
    ] {
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::SingleLine),
            "{text:?} on one line is a single-line paste"
        );
    }
    for text in ["日本語\nのテキスト", "Привет\r\nмир", "Ä\né"] {
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::Multiline),
            "{text:?} across lines is a multiline paste"
        );
    }
}

/// Review 754, item 1: **a control character is still blocked when it is written as UTF-8**:
/// every C1 control `U+0080..=U+009F` (`C2 80` .. `C2 9F`, `C2 9B` being CSI), DEL, and every C0
/// control except tab, line feed and carriage return.
#[test]
fn every_control_character_written_as_utf_8_is_still_blocked() {
    for code in 0x80_u32..=0x9f {
        let text = format!("a{}b", char::from_u32(code).unwrap());
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::ControlContaining),
            "U+{code:04X} is a C1 control"
        );
    }
    assert_eq!(
        paste_class_of(&[0xc2, 0x9b]),
        Some(TerminalPasteClass::ControlContaining),
        "C2 9B is CSI"
    );
    assert_eq!(
        paste_class_of("a\u{7f}b".as_bytes()),
        Some(TerminalPasteClass::ControlContaining),
        "DEL"
    );
    for code in 0x00_u32..=0x1f {
        let text = format!("a{}b", char::from_u32(code).unwrap());
        let expected = match code {
            0x09 => TerminalPasteClass::SingleLine,
            0x0a | 0x0d => TerminalPasteClass::Multiline,
            _ => TerminalPasteClass::ControlContaining,
        };
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(expected),
            "U+{code:04X}"
        );
    }
}

/// Review 754, item 1: **bytes that are not valid UTF-8 keep the byte rule**: a lone `0x9B` (or
/// any byte in `0x7F..=0x9F`) still blocks, even beside real text.
#[test]
fn bytes_that_are_not_valid_utf_8_keep_the_byte_rule() {
    assert_eq!(
        paste_class_of(&[0x9b]),
        Some(TerminalPasteClass::ControlContaining)
    );
    for byte in 0x7f_u8..=0x9f {
        assert_eq!(
            paste_class_of(&[b'a', byte, b'b']),
            Some(TerminalPasteClass::ControlContaining),
            "lone byte {byte:#04X} is not valid UTF-8 and is a control byte"
        );
    }
    let mut mixed = "日本語".as_bytes().to_vec();
    mixed.push(0x9b);
    assert_eq!(
        paste_class_of(&mixed),
        Some(TerminalPasteClass::ControlContaining),
        "valid text followed by a stray 0x9B is not valid UTF-8"
    );
}

/// Unicode's twelve `Bidi_Control` characters (review 754, round 2, A).
const BIDI_CONTROLS: [char; 12] = [
    '\u{061C}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}',
    '\u{2066}', '\u{2067}', '\u{2068}', '\u{2069}',
];

/// **Review 754, round 2, A: the twelve direction controls stay refused**, alone and inside
/// Japanese and Latin text, as they were through `0.43.0` (their UTF-8 has a byte in
/// `0x80..=0x9F`, which the old byte rule refused). **This is the test that goes red when the set
/// is removed.**
#[test]
fn each_of_the_twelve_bidi_control_characters_is_blocked() {
    assert_eq!(BIDI_CONTROLS.len(), 12);
    for character in BIDI_CONTROLS {
        for text in [
            character.to_string(),
            format!("日本語{character}のテキスト"),
            format!("ls {character}-la"),
            format!("{character}Привет"),
        ] {
            assert_eq!(
                paste_class_of(text.as_bytes()),
                Some(TerminalPasteClass::ControlContaining),
                "U+{:04X} in {text:?}",
                u32::from(character)
            );
        }
    }
}

/// What the order names as **still allowed**: an emoji sequence with `U+200D`, Arabic text with
/// none of the twelve, Persian with `U+200C`, and the rest of what the byte rule caught by
/// accident (`U+200B`, `U+2028`, `U+2029`) -- none of them changes the order of text.
#[test]
fn zero_width_joiners_arabic_persian_and_line_separators_are_not_blocked() {
    for text in [
        "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
        "مرحبا بالعالم",
        "می\u{200C}خواهم",
        "a\u{200B}b",
    ] {
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::SingleLine),
            "{text:?} is ordinary text"
        );
    }
    for text in ["a\u{2028}b", "a\u{2029}b"] {
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::SingleLine),
            "{text:?}: a line separator is not a control character here"
        );
    }
    // The set is exactly twelve: the characters beside it are not in it.
    for code in [
        0x061B_u32, 0x061D, 0x200D, 0x2010, 0x2029, 0x202F, 0x2065, 0x206A,
    ] {
        let text = format!("a{}b", char::from_u32(code).unwrap());
        assert_eq!(
            paste_class_of(text.as_bytes()),
            Some(TerminalPasteClass::SingleLine),
            "U+{code:04X} is not a Bidi_Control character"
        );
    }
}

#[test]
fn non_control_binary_paste_is_single_line_by_current_policy() {
    let handle = handle(1, 1);
    let bytes = &[0xc3, 0x28];
    let decision = TerminalInputPolicy.evaluate(
        &handle,
        Some(&handle),
        TerminalInputSource::Paste,
        bytes,
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Allow {
            source: TerminalInputSource::Paste,
            paste_class: Some(TerminalPasteClass::SingleLine),
            byte_count: bytes.len(),
        }
    );
}

#[test]
fn paste_is_blocked_while_trusted_ui_is_active_or_modal() {
    let handle = handle(1, 1);
    for trusted_ui in [
        TerminalTrustedUiState::ApprovalActive,
        TerminalTrustedUiState::PasteConfirmationActive,
        TerminalTrustedUiState::DestructiveDecisionActive,
        TerminalTrustedUiState::SecurityDialogActive,
    ] {
        let decision = TerminalInputPolicy.evaluate(
            &handle,
            Some(&handle),
            TerminalInputSource::Paste,
            b"safe-looking",
            trusted_ui,
        );

        assert_eq!(
            decision,
            TerminalInputDecision::Block {
                source: TerminalInputSource::Paste,
                paste_class: Some(TerminalPasteClass::SingleLine),
                byte_count: 12,
                reason: TerminalInputDecisionReason::PasteBlockedByTrustedUi(trusted_ui),
            }
        );
    }
}

#[test]
fn cross_project_paste_routing_is_rejected() {
    let target = handle(1, 1);
    let active = handle(2, 1);
    let decision = TerminalInputPolicy.evaluate(
        &target,
        Some(&active),
        TerminalInputSource::Paste,
        b"safe-looking",
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Block {
            source: TerminalInputSource::Paste,
            paste_class: Some(TerminalPasteClass::SingleLine),
            byte_count: 12,
            reason: TerminalInputDecisionReason::WrongProject,
        }
    );
}

#[test]
fn wrong_terminal_paste_routing_is_rejected() {
    let target = handle(1, 1);
    let active = handle(1, 2);
    let decision = TerminalInputPolicy.evaluate(
        &target,
        Some(&active),
        TerminalInputSource::Paste,
        b"safe-looking",
        TerminalTrustedUiState::Inactive,
    );

    assert_eq!(
        decision,
        TerminalInputDecision::Block {
            source: TerminalInputSource::Paste,
            paste_class: Some(TerminalPasteClass::SingleLine),
            byte_count: 12,
            reason: TerminalInputDecisionReason::WrongTerminal,
        }
    );
}

/// Review 783, F35: with no active terminal the policy **fails closed**. A single-line paste, which is
/// allowed with the matching active terminal, is blocked with `WrongTerminal`, and so is a multi-line
/// one, which needs confirmation with the matching active terminal. The controls are the same bytes.
#[test]
fn no_active_terminal_blocks_a_single_line_paste_and_a_multi_line_one() {
    let target = handle(1, 1);
    for (bytes, class, with_the_terminal) in [
        (
            b"safe-looking".as_slice(),
            TerminalPasteClass::SingleLine,
            true,
        ),
        (
            b"first\nsecond".as_slice(),
            TerminalPasteClass::Multiline,
            false,
        ),
    ] {
        let decision = TerminalInputPolicy.evaluate(
            &target,
            None,
            TerminalInputSource::Paste,
            bytes,
            TerminalTrustedUiState::Inactive,
        );
        assert_eq!(
            decision,
            TerminalInputDecision::Block {
                source: TerminalInputSource::Paste,
                paste_class: Some(class),
                byte_count: bytes.len(),
                reason: TerminalInputDecisionReason::WrongTerminal,
            },
            "no active terminal must refuse {class:?}"
        );

        let control = TerminalInputPolicy.evaluate(
            &target,
            Some(&target),
            TerminalInputSource::Paste,
            bytes,
            TerminalTrustedUiState::Inactive,
        );
        if with_the_terminal {
            assert!(control.is_allowed(), "control: {control:?}");
        } else {
            assert!(
                matches!(control, TerminalInputDecision::RequiresConfirmation { .. }),
                "control: {control:?}"
            );
        }
    }
}

fn handle(project: u64, terminal: u64) -> TerminalRuntimeHandle {
    TerminalRuntimeHandle::new(TerminalId::for_test(terminal), ProjectId::for_test(project))
}
