use super::*;

#[test]
fn a_note_is_counted_in_code_points_as_mimlys_counts_them() {
    // 500 four-byte code points: accepted (2 000 bytes, 1 000 UTF-16 units).
    let emoji_500 = "\u{1F600}".repeat(500);
    assert_eq!(code_points(&emoji_500), 500);
    assert!(Note::optional(&emoji_500).unwrap().is_some());
    // 501: refused.
    assert_eq!(
        Note::optional(&"\u{1F600}".repeat(501)),
        Err(NoteProblem::TooLong)
    );
    // 250 clusters of `e` + U+0301 are 500 code points: accepted ...
    let clusters = "e\u{301}".repeat(250);
    assert_eq!(code_points(&clusters), 500);
    assert!(Note::optional(&clusters).unwrap().is_some());
    // ... and one plain `e` more is 501 code points, though still 251 clusters: refused.
    assert_eq!(
        Note::optional(&format!("{clusters}e")),
        Err(NoteProblem::TooLong)
    );
    // Bytes do not count: 500 two-byte characters are fine.
    assert!(Note::optional(&"\u{e9}".repeat(500)).unwrap().is_some());
}

#[test]
fn an_empty_note_is_no_note_and_nothing_is_trimmed_or_cut() {
    assert_eq!(Note::optional(""), Ok(None));
    let spaced = "  keep my spaces \n and my line break  ";
    assert_eq!(Note::optional(spaced).unwrap().unwrap().as_str(), spaced);
}

#[test]
fn a_nul_is_not_a_note() {
    assert_eq!(Note::optional("a\0b"), Err(NoteProblem::Nul));
}

#[test]
fn each_decision_names_its_command_and_whether_it_halts() {
    assert_eq!(Decision::Approve.verb(), "approve");
    assert_eq!(Decision::Reject.verb(), "reject");
    assert_eq!(Decision::RejectAndHalt.verb(), "reject");
    assert!(!Decision::Approve.halts());
    assert!(!Decision::Reject.halts());
    assert!(Decision::RejectAndHalt.halts());
}
