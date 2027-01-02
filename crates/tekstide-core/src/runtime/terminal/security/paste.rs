use crate::runtime::terminal::TerminalRuntimeHandle;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalInputSource {
    Typed,
    Paste,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalPasteClass {
    Empty,
    SingleLine,
    Multiline,
    ControlContaining,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalTrustedUiState {
    Inactive,
    ApprovalActive,
    PasteConfirmationActive,
    DestructiveDecisionActive,
    SecurityDialogActive,
}

impl TerminalTrustedUiState {
    pub fn is_active_or_modal(self) -> bool {
        !matches!(self, Self::Inactive)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TerminalInputDecision {
    Allow {
        source: TerminalInputSource,
        paste_class: Option<TerminalPasteClass>,
        byte_count: usize,
    },
    RequiresConfirmation {
        paste_class: TerminalPasteClass,
        byte_count: usize,
        reason: TerminalInputDecisionReason,
    },
    Block {
        source: TerminalInputSource,
        paste_class: Option<TerminalPasteClass>,
        byte_count: usize,
        reason: TerminalInputDecisionReason,
    },
}

impl TerminalInputDecision {
    pub fn is_allowed(&self) -> bool {
        matches!(self, Self::Allow { .. })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalInputDecisionReason {
    WrongProject,
    WrongTerminal,
    MultilinePasteRequiresConfirmation,
    ControlContainingPasteBlocked,
    PasteBlockedByTrustedUi(TerminalTrustedUiState),
}

#[derive(Default)]
pub struct TerminalInputPolicy;

impl TerminalInputPolicy {
    /// Decides what may be written to `target`.
    ///
    /// **`active_terminal` is the terminal that has the keyboard now, and `None` means there is none,
    /// which refuses.** A policy at a security boundary fails closed: with no active terminal the
    /// target cannot be the one the user is typing into, so the answer is `Block` with
    /// [`TerminalInputDecisionReason::WrongTerminal`] (the review 783, F35 change; before it, `None`
    /// skipped the comparison and allowed). The case is real: a paste is asked for while a terminal has
    /// the keyboard and is resolved later, after a chord moved the user to the Project Board or focus
    /// left the main area, and the terminal it was addressed to is then not the one in front of them.
    pub fn evaluate(
        &self,
        target: &TerminalRuntimeHandle,
        active_terminal: Option<&TerminalRuntimeHandle>,
        source: TerminalInputSource,
        bytes: &[u8],
        trusted_ui: TerminalTrustedUiState,
    ) -> TerminalInputDecision {
        let Some(active_terminal) = active_terminal else {
            return TerminalInputDecision::Block {
                source,
                paste_class: paste_class_for_source(source, bytes),
                byte_count: bytes.len(),
                reason: TerminalInputDecisionReason::WrongTerminal,
            };
        };
        if active_terminal.project_id != target.project_id {
            return TerminalInputDecision::Block {
                source,
                paste_class: paste_class_for_source(source, bytes),
                byte_count: bytes.len(),
                reason: TerminalInputDecisionReason::WrongProject,
            };
        }
        if active_terminal.terminal_id != target.terminal_id {
            return TerminalInputDecision::Block {
                source,
                paste_class: paste_class_for_source(source, bytes),
                byte_count: bytes.len(),
                reason: TerminalInputDecisionReason::WrongTerminal,
            };
        }

        match source {
            TerminalInputSource::Typed => TerminalInputDecision::Allow {
                source,
                paste_class: None,
                byte_count: bytes.len(),
            },
            TerminalInputSource::Paste => {
                let paste_class = classify_paste(bytes);

                if trusted_ui.is_active_or_modal() {
                    return TerminalInputDecision::Block {
                        source,
                        paste_class: Some(paste_class),
                        byte_count: bytes.len(),
                        reason: TerminalInputDecisionReason::PasteBlockedByTrustedUi(trusted_ui),
                    };
                }

                match paste_class {
                    TerminalPasteClass::Empty | TerminalPasteClass::SingleLine => {
                        TerminalInputDecision::Allow {
                            source,
                            paste_class: Some(paste_class),
                            byte_count: bytes.len(),
                        }
                    }
                    TerminalPasteClass::Multiline => TerminalInputDecision::RequiresConfirmation {
                        paste_class,
                        byte_count: bytes.len(),
                        reason: TerminalInputDecisionReason::MultilinePasteRequiresConfirmation,
                    },
                    TerminalPasteClass::ControlContaining => TerminalInputDecision::Block {
                        source,
                        paste_class: Some(paste_class),
                        byte_count: bytes.len(),
                        reason: TerminalInputDecisionReason::ControlContainingPasteBlocked,
                    },
                }
            }
        }
    }
}

fn paste_class_for_source(source: TerminalInputSource, bytes: &[u8]) -> Option<TerminalPasteClass> {
    match source {
        TerminalInputSource::Typed => None,
        TerminalInputSource::Paste => Some(classify_paste(bytes)),
    }
}

/// Classifies one paste.
///
/// **Control-containing** means a C0 control other than tab, line feed and carriage return
/// (`U+0000..=U+0008`, `U+000B`, `U+000C`, `U+000E..=U+001F`), DEL (`U+007F`), or a C1 control
/// (`U+0080..=U+009F`).
///
/// **How that is read depends on the bytes (review 754, item 1):**
/// - **Valid UTF-8 is classified by character.** The shell passes the bytes of a `String`, which
///   is always valid UTF-8, and in UTF-8 the *continuation* bytes of ordinary text lie in
///   `0x80..=0x9F` (あ is `E3 81 82`, Д is `D0 94`, Ä is `C3 84`). Reading those bytes one at a
///   time called most Japanese, Cyrillic and Greek text "control characters" and refused it, from
///   `0.5.1` until this change. A C1 control written as UTF-8 (`C2 9B`, which is CSI) is the
///   character `U+009B` and is still blocked.
/// - **The twelve Unicode `Bidi_Control` characters stay refused** (review 754, round 2):
///   `U+061C`, `U+200E`, `U+200F`, `U+202A`–`U+202E` and `U+2066`–`U+2069`. Through `0.43.0` the
///   byte rule refused them, because each one's UTF-8 has a byte in `0x80..=0x9F`; classifying by
///   character would have let them through. A direction override can make a pasted command read
///   differently from what the shell receives, and Unicode itself calls them control characters
///   (the property is `Bidi_Control`), so the notice *"it contains control characters"* is true of
///   them. **Nothing else the byte rule caught by accident is refused now**: `U+200B`–`U+200D`
///   (the zero-width joiner is part of many emoji, the non-joiner of Persian spelling), `U+2028`
///   and `U+2029` change nothing about the order of text.
/// - **Bytes that are not valid UTF-8 keep the byte rule, unchanged**: any byte in the control
///   ranges, `0x7F..=0x9F` included, blocks. A caller with raw bytes keeps the conservative
///   answer; nothing here can tell a stray `0x9B` from a C1 control.
///
/// Multiline and single-line are the same for both: a line feed or carriage return makes it
/// multiline.
fn classify_paste(bytes: &[u8]) -> TerminalPasteClass {
    if bytes.is_empty() {
        return TerminalPasteClass::Empty;
    }

    let has_control = match std::str::from_utf8(bytes) {
        Ok(text) => text.chars().any(is_control_character),
        Err(_) => bytes.iter().any(|byte| is_control_byte(*byte)),
    };
    if has_control {
        return TerminalPasteClass::ControlContaining;
    }

    if bytes.contains(&b'\n') || bytes.contains(&b'\r') {
        TerminalPasteClass::Multiline
    } else {
        TerminalPasteClass::SingleLine
    }
}

/// The control ranges as characters: what a valid-UTF-8 paste is checked against.
fn is_control_character(character: char) -> bool {
    matches!(
        character,
        '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}'
    ) || is_bidi_control(character)
}

/// Unicode's `Bidi_Control` property, written out: exactly these twelve characters, with no
/// dependency to look the property up. `U+061C` ARABIC LETTER MARK; `U+200E`, `U+200F` the LEFT-TO-RIGHT
/// and RIGHT-TO-LEFT MARKs; `U+202A`..`U+202E` the embeddings, `POP DIRECTIONAL FORMATTING` and the
/// overrides; `U+2066`..`U+2069` the isolates and `POP DIRECTIONAL ISOLATE`.
fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// The same ranges as single bytes: the rule for bytes that are not valid UTF-8, unchanged from
/// before review 754.
fn is_control_byte(byte: u8) -> bool {
    matches!(byte, 0x00..=0x08 | 0x0b..=0x0c | 0x0e..=0x1f | 0x7f..=0x9f)
}

#[cfg(test)]
mod tests;
