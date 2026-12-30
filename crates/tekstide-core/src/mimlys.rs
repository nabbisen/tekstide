//! **RFC-082 slice A.** What Tekstide knows of `mimlys`, the agent runtime it can show and (from
//! Part 2) answer.
//!
//! Everything in this module is **pure or bounded**: parsing, escaping and building a command line
//! are pure; running a program goes only through [`runner`], which is bounded in time, in output
//! and in what the program inherits. Nothing here draws anything and nothing here decides
//! anything for the user.
//!
//! **mimlys's answers are untrusted input** (work order, *Settled* 6 and 7):
//! - JSON is parsed from capped bytes; a field Tekstide does not read is ignored;
//! - a field that is missing, or of the wrong type, makes the whole document [`Unreadable`], never
//!   a guess;
//! - a word Tekstide does not know (a state, a wait kind) is kept as written, with the fact that it
//!   is not known;
//! - **nothing mimlys sanitized is trusted to be safe**: the values are kept raw and escaped when
//!   they are drawn (`text::one_line`, `text::report_lines`).
//!
//! [`Unreadable`]: documents::Unreadable

pub mod card;
pub mod decision;
pub mod documents;
pub mod id;
pub mod program;
pub mod runner;
pub mod steps;
pub mod text;
pub mod version;

pub use id::MimlysId;
