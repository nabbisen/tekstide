use super::*;

fn one_line_cut(text: &str, max_chars: usize) -> String {
    one_line(&cut_for_display(text, max_chars))
        .as_str()
        .to_owned()
}

fn drawn(lines: &[DisplayText]) -> Vec<&str> {
    lines.iter().map(DisplayText::as_str).collect()
}

#[test]
fn a_card_field_is_one_line_with_every_control_a_marker() {
    let text = one_line("a\nb\r\nc\td\u{1b}[31m\u{202E}e\u{7f}");
    let drawn = text.as_str();
    assert!(!drawn.contains('\n') && !drawn.contains('\r') && !drawn.contains('\t'));
    assert!(!drawn.contains('\u{1b}') && !drawn.contains('\u{202E}'));
    for marker in [
        "<U+000A>", "<U+000D>", "<U+0009>", "<U+001B>", "<U+202E>", "<U+007F>",
    ] {
        assert!(drawn.contains(marker), "{marker} in {drawn:?}");
    }
}

#[test]
fn a_cut_counts_what_is_drawn_and_never_splits_a_marker() {
    // Ten letters fit in ten; ten newlines would draw eighty characters.
    assert_eq!(one_line_cut("abcdefghij", 10), "\u{2068}abcdefghij\u{2069}");
    let cut = one_line_cut("abcdefghijk", 10);
    assert!(cut.ends_with("…\u{2069}"), "{cut}");
    let controls = one_line_cut(&"\n".repeat(10), 10);
    let inside = controls.trim_matches(['\u{2068}', '\u{2069}']);
    assert_eq!(inside, "<U+000A>…", "one marker fits, the second does not");
    assert!(!inside.contains('\n'));
}

#[test]
fn a_cut_is_by_characters_not_bytes() {
    let cut = one_line_cut("日本語日本語", 3);
    assert_eq!(cut, "\u{2068}日本語…\u{2069}");
}

#[test]
fn lf_and_crlf_break_lines_and_every_other_control_is_a_marker() {
    let lines = report_lines("first\r\nsecond\nthird\rcol\u{1b}[0m \u{202E}end\tx\n");
    let drawn = drawn(&lines);
    assert_eq!(drawn.len(), 3, "{drawn:?}");
    assert_eq!(drawn[0], "\u{2068}first\u{2069}");
    assert_eq!(drawn[1], "\u{2068}second\u{2069}");
    assert!(
        drawn[2].contains("<U+000D>"),
        "a lone CR is a marker: {}",
        drawn[2]
    );
    assert!(drawn[2].contains("<U+001B>") && drawn[2].contains("<U+202E>"));
    assert!(
        drawn[2].contains("<U+0009>"),
        "TAB is a marker: {}",
        drawn[2]
    );
    for line in &drawn {
        assert!(!line.contains(['\n', '\r', '\t', '\u{1b}', '\u{202E}']));
    }
}

#[test]
fn a_trailing_break_adds_no_empty_line_and_an_inner_blank_line_stays() {
    assert_eq!(report_lines("a\n").len(), 1);
    assert_eq!(report_lines("a\n\nb").len(), 3);
    assert!(report_lines("").is_empty());
    assert_eq!(report_lines("a\r\n\r\n").len(), 2);
}
