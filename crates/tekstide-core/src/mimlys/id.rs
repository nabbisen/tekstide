//! The shape of a mimlys id, and nothing else.
//!
//! mimlys names a task, an approval request, a grant and an event with a UUID in its text form:
//! 36 characters, lowercase hexadecimal, in the 8-4-4-4-12 form. **An id is used only once it has
//! that shape** (*Settled* 4): an id that came from anywhere else (a document, a card) is checked
//! here before it is placed in a command line or used to answer a request, so an id can never be
//! read as an option, hold a space, or carry a control character.

/// A well-formed mimlys id. The only way to make one is [`MimlysId::parse`].
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MimlysId(String);

impl MimlysId {
    /// `Some` only for exactly 36 characters of lowercase hex in the 8-4-4-4-12 form.
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        if bytes.len() != 36 {
            return None;
        }
        for (index, byte) in bytes.iter().enumerate() {
            let is_dash_place = matches!(index, 8 | 13 | 18 | 23);
            let ok = if is_dash_place {
                *byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(byte)
            };
            if !ok {
                return None;
            }
        }
        Some(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for MimlysId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests;
