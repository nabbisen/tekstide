//! **RFC-082 slice A, Part 2: what the user decides on a request, and the note that goes with it.**
//!
//! Three decisions answer a mimlys approval request: *Approve*, *Reject* (the model proposes
//! again), and *Reject and halt* (the task halts). A decision may carry **a note**, optional and
//! at most [`NOTE_MAX`] **code points** as mimlys counts them (review 770, Q8): not bytes, and not
//! grapheme clusters, so `250 × (e + U+0301)` plus one `e` is 501 and is refused. **Tekstide never
//! cuts a note**: over the limit, the decision is not sent at all, and the person shortens it.
//!
//! A note is handed to mimlys as **one argument, `--note=<text>`** ([`super::runner::Invocation`]),
//! so whatever it says, even `--halt`, can never be read as an option.

/// The longest note mimlys takes, in code points (`LIM-D2`).
pub const NOTE_MAX: usize = 500;

/// How the user answered a request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Approve,
    Reject,
    /// `reject --halt`: the task halts instead of the model proposing again.
    RejectAndHalt,
}

impl Decision {
    /// The mimlys command that carries it.
    pub fn verb(self) -> &'static str {
        match self {
            Decision::Approve => "approve",
            Decision::Reject | Decision::RejectAndHalt => "reject",
        }
    }

    /// Whether `--halt` goes with it.
    pub fn halts(self) -> bool {
        self == Decision::RejectAndHalt
    }
}

/// Why a note is not given to mimlys.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoteProblem {
    /// More than [`NOTE_MAX`] code points.
    TooLong,
    /// A NUL cannot be in an argument.
    Nul,
}

/// A note that mimlys takes: at most [`NOTE_MAX`] code points, no NUL. Not empty (an empty note is
/// no note: [`Note::optional`]).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note(String);

/// How many code points `text` is, as mimlys counts.
pub fn code_points(text: &str) -> usize {
    text.chars().count()
}

impl Note {
    /// `None` for an empty text; otherwise the note, or why it is not one. **Nothing is trimmed or
    /// cut**: what the user typed is what mimlys is given.
    pub fn optional(text: &str) -> Result<Option<Note>, NoteProblem> {
        if text.is_empty() {
            return Ok(None);
        }
        if text.contains('\0') {
            return Err(NoteProblem::Nul);
        }
        if code_points(text) > NOTE_MAX {
            return Err(NoteProblem::TooLong);
        }
        Ok(Some(Note(text.to_owned())))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests;
