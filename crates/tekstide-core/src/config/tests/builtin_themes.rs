//! RFC-083 T1 and T2, review 760: the three built-in themes, as values with their rules. **One
//! function over every theme** for the window (`window_violations`) and for the dialog border's
//! termination property (`termination_violations`); the terminal's rules are in `terminal_palette.rs`.
//! A failure names the theme, the pair and the ratio.

use super::super::{
    BuiltInTheme, CONTRAST_RULES, Colour, ContrastFor, Palette, TerminalPalette, ThemeRole,
    contrast_ratio, rule_ratio,
};

/// Every rule in `CONTRAST_RULES` that `theme`'s window breaks at `theme`'s minimums.
fn window_violations(theme: BuiltInTheme, palette: &Palette) -> Vec<String> {
    CONTRAST_RULES
        .iter()
        .filter_map(|&(drawn, surface, purpose)| {
            let ratio = rule_ratio(palette, drawn, surface, purpose);
            let minimum = theme.minimum(purpose);
            (ratio < minimum).then(|| {
                format!(
                    "{}: {drawn:?} on {surface:?} ({purpose:?}) is {ratio:.2}:1, under {minimum}:1",
                    theme.config_name()
                )
            })
        })
        .collect()
}

/// **The dialog border's termination property** (slice B's take-back loop relies on it): with this
/// theme's `accent` and `scrim`, the dialog-border rule holds at the theme's minimum on **every gray
/// `background`**, all 256. Returns the failures.
fn termination_violations(theme: BuiltInTheme, palette: &Palette) -> Vec<String> {
    let minimum = theme.minimum(ContrastFor::DialogBorder);
    (0..=255u32)
        .filter_map(|step| {
            let level = step as f32 / 255.0;
            let mut on_gray = *palette;
            on_gray.background = Colour::rgb(level, level, level);
            let ratio = rule_ratio(
                &on_gray,
                ThemeRole::Accent,
                ThemeRole::Background,
                ContrastFor::DialogBorder,
            );
            (ratio < minimum).then(|| {
                format!(
                    "{}: the dialog border is {ratio:.2}:1 on the dimmed gray {step}/255, under {minimum}:1",
                    theme.config_name()
                )
            })
        })
        .collect()
}

fn assert_window_meets_its_rules(theme: BuiltInTheme) {
    let palette = theme.palette();
    assert_eq!(
        window_violations(theme, &palette),
        Vec::<String>::new(),
        "every rule in CONTRAST_RULES at the theme's minimums"
    );
}

fn assert_dialog_border_terminates(theme: BuiltInTheme) {
    let palette = theme.palette();
    assert_eq!(
        termination_violations(theme, &palette),
        Vec::<String>::new(),
        "with the theme's accent and scrim the dialog border holds on every gray background"
    );
}

// --- one test per theme and property, so a failure names the theme -----------------------------

#[test]
fn the_dark_window_meets_its_rules() {
    assert_window_meets_its_rules(BuiltInTheme::Dark);
}

#[test]
fn the_light_window_meets_its_rules() {
    assert_window_meets_its_rules(BuiltInTheme::Light);
}

#[test]
fn the_high_contrast_window_meets_its_rules() {
    assert_window_meets_its_rules(BuiltInTheme::HighContrast);
}

#[test]
fn the_dark_dialog_border_holds_on_every_gray_background() {
    assert_dialog_border_terminates(BuiltInTheme::Dark);
}

#[test]
fn the_light_dialog_border_holds_on_every_gray_background() {
    assert_dialog_border_terminates(BuiltInTheme::Light);
}

#[test]
fn the_high_contrast_dialog_border_holds_on_every_gray_background() {
    assert_dialog_border_terminates(BuiltInTheme::HighContrast);
}

/// The rule can go red, and names the theme, the pair and the ratio: light's `accent` as the order's
/// ablation puts it (`[0.0, 0.31, 0.69]`, the focus border's color) fails both the dialog border on
/// its dimmed window and the termination property, at about 1.36:1 on white.
#[test]
fn a_dark_accent_fails_the_light_themes_dialog_border_and_its_termination_property() {
    let mut palette = BuiltInTheme::Light.palette();
    palette.accent = Colour::rgb(0.0, 0.31, 0.69);
    let window = window_violations(BuiltInTheme::Light, &palette);
    assert!(
        window
            .iter()
            .any(|v| v.starts_with("light: Accent on Background (DialogBorder) is 1.")),
        "{window:?}"
    );
    let termination = termination_violations(BuiltInTheme::Light, &palette);
    assert!(!termination.is_empty());
    assert!(
        termination
            .iter()
            .any(|v| v.contains("gray 255/255") && v.starts_with("light: the dialog border is 1.3")),
        "white is the worst case, about 1.36:1: {termination:?}"
    );
}

// --- dark is today's ---------------------------------------------------------------------------

#[test]
fn dark_is_the_default_palette_and_the_default_terminal_palette() {
    assert_eq!(BuiltInTheme::Dark.palette(), Palette::default());
    assert_eq!(
        BuiltInTheme::Dark.terminal_palette(),
        TerminalPalette::default()
    );
}

/// Dark's eight values, asserted: the ones `appearance.rs` shipped before this slice.
#[test]
fn darks_window_values_are_the_eight_that_shipped() {
    let dark = BuiltInTheme::Dark.palette();
    assert_eq!(dark.background, Colour::rgb(0.08, 0.08, 0.09));
    assert_eq!(dark.foreground, Colour::rgb(0.90, 0.90, 0.90));
    assert_eq!(dark.accent, Colour::rgb(0.30, 0.60, 1.0));
    assert_eq!(dark.border_default, Colour::rgb(0.45, 0.45, 0.45));
    assert_eq!(dark.border_focused, Colour::rgb(0.30, 0.60, 1.0));
    assert_eq!(dark.surface_elevated, Colour::rgb(0.12, 0.12, 0.12));
    assert_eq!(dark.scrim, Colour::rgba(0.0, 0.0, 0.0, 0.75));
    assert_eq!(dark.scrollbar_handle, Colour::rgb(0.45, 0.45, 0.45));
}

/// The one change to dark's terminal: White, `0.85` -> `0.82`. Everything else is as shipped.
#[test]
fn darks_terminal_is_the_shipped_table_with_one_white() {
    let terminal = BuiltInTheme::Dark.terminal_palette();
    assert_eq!(terminal.background, Colour::rgb(0.08, 0.08, 0.09));
    assert_eq!(terminal.foreground, Colour::rgb(0.85, 0.85, 0.85));
    assert_eq!(terminal.named[7], Colour::rgb(0.82, 0.82, 0.82), "White");
    let shipped: [(usize, Colour); 15] = [
        (0, Colour::rgb(0.0, 0.0, 0.0)),
        (1, Colour::rgb(0.96, 0.15, 0.15)),
        (2, Colour::rgb(0.0, 0.75, 0.0)),
        (3, Colour::rgb(0.80, 0.80, 0.0)),
        (4, Colour::rgb(0.30, 0.55, 1.0)),
        (5, Colour::rgb(0.785, 0.275, 0.785)),
        (6, Colour::rgb(0.0, 0.75, 0.75)),
        (8, Colour::rgb(0.495, 0.495, 0.495)),
        (9, Colour::rgb(1.0, 0.3, 0.3)),
        (10, Colour::rgb(0.3, 1.0, 0.3)),
        (11, Colour::rgb(1.0, 1.0, 0.3)),
        (12, Colour::rgb(0.5, 0.7, 1.0)),
        (13, Colour::rgb(1.0, 0.4, 1.0)),
        (14, Colour::rgb(0.4, 1.0, 1.0)),
        (15, Colour::rgb(1.0, 1.0, 1.0)),
    ];
    for (index, colour) in shipped {
        assert_eq!(terminal.named[index], colour, "named color {index}");
    }
}

// --- the minimums and the names ----------------------------------------------------------------

/// **The high-contrast theme's minimums are 7 and 4.5.** Its name is earned by these numbers; dark
/// and light hold the ordinary ones.
#[test]
fn the_high_contrast_minimums_are_7_and_4_5_and_the_others_are_the_ordinary_ones() {
    for purpose in [
        ContrastFor::Text,
        ContrastFor::FocusIndicator,
        ContrastFor::ScrollbarHandle,
        ContrastFor::DialogBorder,
    ] {
        for ordinary in [BuiltInTheme::Dark, BuiltInTheme::Light] {
            assert_eq!(ordinary.minimum(purpose), purpose.minimum(), "{purpose:?}");
        }
    }
    assert_eq!(BuiltInTheme::HighContrast.minimum(ContrastFor::Text), 7.0);
    for purpose in [
        ContrastFor::FocusIndicator,
        ContrastFor::ScrollbarHandle,
        ContrastFor::DialogBorder,
    ] {
        assert_eq!(
            BuiltInTheme::HighContrast.minimum(purpose),
            4.5,
            "{purpose:?}"
        );
    }
    assert_eq!(BuiltInTheme::Dark.minimum(ContrastFor::Text), 4.5);
    assert_eq!(BuiltInTheme::Dark.minimum(ContrastFor::FocusIndicator), 3.0);
}

#[test]
fn the_three_names_are_dark_light_and_high_contrast_and_no_other() {
    assert_eq!(BuiltInTheme::ALL.len(), 3);
    let names: Vec<&str> = BuiltInTheme::ALL.iter().map(|t| t.config_name()).collect();
    assert_eq!(names, ["dark", "light", "high-contrast"]);
    for theme in BuiltInTheme::ALL {
        assert_eq!(
            BuiltInTheme::from_config_name(theme.config_name()),
            Some(theme)
        );
    }
    for refused in [
        "Dark",
        "Light",
        "HIGH-CONTRAST",
        "high_contrast",
        "highcontrast",
        "system",
        "solarized",
        "",
        " dark",
        "dark ",
    ] {
        assert_eq!(
            BuiltInTheme::from_config_name(refused),
            None,
            "{refused:?} is not a theme name"
        );
    }
}

/// Not a check: prints each measured window value of every theme. Run with `--nocapture`.
#[test]
fn the_measured_values_of_the_window_palettes() {
    for theme in BuiltInTheme::ALL {
        let palette = theme.palette();
        let name = theme.config_name();
        for &(drawn, surface, purpose) in &CONTRAST_RULES {
            println!(
                "{name}: {drawn:?} on {surface:?} ({purpose:?}): {:.2}:1 (minimum {})",
                rule_ratio(&palette, drawn, surface, purpose),
                theme.minimum(purpose)
            );
        }
        println!(
            "{name}: foreground on background (as a sanity anchor) {:.2}:1",
            contrast_ratio(palette.foreground, palette.background)
        );
    }
}
