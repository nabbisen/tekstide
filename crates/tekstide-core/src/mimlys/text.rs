//! How mimlys's words are drawn: never as mimlys wrote them.
//!
//! **Tekstide never trusts mimlys's sanitizer** (*Settled* 7; review 770's Q7 found it removes
//! the escape and bidi controls but leaves their visible residue, keeps TAB, and leaves a real LF
//! and CR in `model_reason`). Two rules, and every mimlys string is drawn by one of them:
//!
//! - **a card field** is one line: every control or format character in it is a visible marker
//!   ([`one_line`], with [`cut_for_display`] first when it must be short);
//! - **`model_reason` and a question's text** follow the AgentRun report's rule since review 771:
//!   LF and CR LF are line breaks, and every other control, a lone CR and TAB included, is a marker
//!   ([`report_lines`]).
//!
//! The values stay raw wherever they are kept; this is applied where they are drawn.

use crate::text_safety::{DisplayText, quote_untrusted};

/// A value that is one line: every control or format character becomes `<U+XXXX>`, and the whole
/// is isolated from the text around it.
pub use crate::text_safety::quote_untrusted as one_line;

/// `text` cut to at most `max_chars` characters **of what is drawn** (a control character costs
/// the eight characters of its marker, so a goal made of them cannot be wider than one made of
/// letters), with `…` where it was cut. The cut falls between characters, never inside a marker.
/// It is still raw: it is drawn through [`one_line`].
pub fn cut_for_display(text: &str, max_chars: usize) -> String {
    let mut kept = String::new();
    let mut width = 0usize;
    for character in text.chars() {
        let drawn = if crate::text_safety::is_untrusted_display_control(character) {
            "<U+XXXX>".len()
        } else {
            1
        };
        if width + drawn > max_chars {
            kept.push('…');
            return kept;
        }
        width += drawn;
        kept.push(character);
    }
    kept
}

/// Text that may have lines: LF and CR LF break a line, and every other control (a lone CR, TAB,
/// ESC residue, U+202E) is a marker inside its line. One trailing line break ends the text; it
/// does not add an empty line. Each line is isolated on its own.
pub fn report_lines(text: &str) -> Vec<DisplayText> {
    text.split_terminator('\n')
        .map(|line| quote_untrusted(line.strip_suffix('\r').unwrap_or(line)))
        .collect()
}

#[cfg(test)]
mod tests;
