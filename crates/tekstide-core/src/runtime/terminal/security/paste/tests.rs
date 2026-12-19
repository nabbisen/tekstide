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

fn handle(project: u64, terminal: u64) -> TerminalRuntimeHandle {
    TerminalRuntimeHandle::new(TerminalId::for_test(terminal), ProjectId::for_test(project))
}
