//! RFC-083 T0, D8, and T1 (review 760): the terminal's own colors are held to numbers, so the values
//! are the author's to choose and these tests hold them. **One function over every built-in theme**
//! (`terminal_violations`), with each theme's exemptions and kept-apart pairs written out **by name**
//! (V2): a change to a value that breaks the rule goes red here, and says which theme, which color
//! and the number.

use super::super::{
    BuiltInTheme, Colour, Palette, TERMINAL_NAMED_COLOUR_NAMES, TerminalPalette, contrast_ratio,
};

/// The named colors a program uses as a *background*, or that are the background's own color: they are
/// not held to the text rule. **Each theme's exemptions, by name, and the only place they are made**
/// (V2: never implied by a rule that reads differently per theme). A color not on a theme's list is
/// held to the rule.
pub(super) fn exempt(theme: BuiltInTheme) -> &'static [&'static str] {
    match theme {
        BuiltInTheme::Dark => &["Black"],
        BuiltInTheme::Light => &["White", "Bright White"],
        BuiltInTheme::HighContrast => &["Black"],
    }
}

/// The pairs D8's twin rule holds apart, by name: `(color, the color it is kept from)`. Which pairs
/// are measured follows from the exemptions (`derived_kept_apart`), and a test holds that each list
/// written here is exactly that, so a list cannot quietly lose an entry.
pub(super) fn kept_apart(theme: BuiltInTheme) -> &'static [(&'static str, &'static str)] {
    match theme {
        BuiltInTheme::Dark | BuiltInTheme::HighContrast => &[
            ("Red", "Bright Red"),
            ("Green", "Bright Green"),
            ("Yellow", "Bright Yellow"),
            ("Blue", "Bright Blue"),
            ("Magenta", "Bright Magenta"),
            ("Cyan", "Bright Cyan"),
            ("White", "Bright White"),
            ("Bright Black", "White"),
        ],
        BuiltInTheme::Light => &[
            ("Black", "Bright Black"),
            ("Red", "Bright Red"),
            ("Green", "Bright Green"),
            ("Yellow", "Bright Yellow"),
            ("Blue", "Bright Blue"),
            ("Magenta", "Bright Magenta"),
            ("Cyan", "Bright Cyan"),
        ],
    }
}

/// The rule, applied: for each of the eight colors and its bright twin,
/// - neither exempt: the pair is measured;
/// - the ordinary color exempt and its twin not: the twin is measured against White (dark's Bright
///   Black, as D8 has it);
/// - both exempt: nothing is measured.
///
/// (A twin exempt while the ordinary color is not does not occur; the function would say so.)
pub(super) fn derived_kept_apart(exempt: &[&str]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for index in 0..8 {
        let ordinary = TERMINAL_NAMED_COLOUR_NAMES[index];
        let twin = TERMINAL_NAMED_COLOUR_NAMES[index + 8];
        match (exempt.contains(&ordinary), exempt.contains(&twin)) {
            (false, false) => pairs.push((ordinary.to_owned(), twin.to_owned())),
            (true, false) => pairs.push((twin.to_owned(), "White".to_owned())),
            (true, true) => {}
            (false, true) => {
                panic!("{twin} is exempt but {ordinary} is not: not a case the rule has")
            }
        }
    }
    pairs
}

pub(super) const MINIMUM_DELTA_E: f32 = 15.0;

fn index_of(name: &str) -> usize {
    TERMINAL_NAMED_COLOUR_NAMES
        .iter()
        .position(|candidate| *candidate == name)
        .unwrap_or_else(|| panic!("{name} is not a named terminal color"))
}

/// CIE76 ΔE between two sRGB colors (D65), the plain Euclidean distance in CIE L*a*b*.
pub(super) fn delta_e_76(first: Colour, second: Colour) -> f32 {
    fn lab(colour: Colour) -> [f32; 3] {
        fn linear(channel: f32) -> f32 {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        }
        let (r, g, b) = (linear(colour.r), linear(colour.g), linear(colour.b));
        let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
        fn f(t: f32) -> f32 {
            if t > 0.008856 {
                t.cbrt()
            } else {
                7.787 * t + 16.0 / 116.0
            }
        }
        let (fx, fy, fz) = (f(x / 0.95047), f(y), f(z / 1.08883));
        [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
    }
    let (a, b) = (lab(first), lab(second));
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Every way `palette` breaks `theme`'s terminal rules, as sentences naming the theme. Empty when it
/// holds. The one function the tests below (and their ablations) all go through.
pub(super) fn terminal_violations(theme: BuiltInTheme, palette: &TerminalPalette) -> Vec<String> {
    let name = theme.config_name();
    let minimum = theme.minimum(super::super::ContrastFor::Text);
    let mut violations = Vec::new();
    let ratio = contrast_ratio(palette.foreground, palette.background);
    if ratio < minimum {
        violations.push(format!(
            "{name}: the default foreground is {ratio:.2}:1 on the terminal's background, under {minimum}:1"
        ));
    }
    for (index, color_name) in TERMINAL_NAMED_COLOUR_NAMES.iter().enumerate() {
        if exempt(theme).contains(color_name) {
            continue;
        }
        let ratio = contrast_ratio(palette.named[index], palette.background);
        if ratio < minimum {
            violations.push(format!(
                "{name}: {color_name} is {ratio:.2}:1 on the terminal's background, under {minimum}:1"
            ));
        }
    }
    for (color, twin) in kept_apart(theme) {
        let distance = delta_e_76(
            palette.named[index_of(color)],
            palette.named[index_of(twin)],
        );
        if distance < MINIMUM_DELTA_E {
            violations.push(format!(
                "{name}: {color} is ΔE {distance:.1} from {twin}, under {MINIMUM_DELTA_E}"
            ));
        }
    }
    violations
}

fn assert_meets_its_rules(theme: BuiltInTheme) {
    assert_eq!(
        terminal_violations(theme, &theme.terminal_palette()),
        Vec::<String>::new(),
        "every named color but the exempt ones, and the default foreground, at the theme's text \
         minimum on the terminal's background; each pair kept at least ΔE 15 apart"
    );
}

// --- one test per theme, so a failure names the theme -------------------------------------------

#[test]
fn the_dark_terminal_meets_its_rules() {
    assert_meets_its_rules(BuiltInTheme::Dark);
}

#[test]
fn the_light_terminal_meets_its_rules() {
    assert_meets_its_rules(BuiltInTheme::Light);
}

#[test]
fn the_high_contrast_terminal_meets_its_rules() {
    assert_meets_its_rules(BuiltInTheme::HighContrast);
}

// --- the lists -----------------------------------------------------------------------------------

#[test]
fn each_themes_exemptions_are_exactly_the_names_listed_and_are_not_dead_entries() {
    assert_eq!(exempt(BuiltInTheme::Dark), ["Black"]);
    assert_eq!(exempt(BuiltInTheme::Light), ["White", "Bright White"]);
    assert_eq!(exempt(BuiltInTheme::HighContrast), ["Black"]);
    for theme in BuiltInTheme::ALL {
        let palette = theme.terminal_palette();
        let minimum = theme.minimum(super::super::ContrastFor::Text);
        for name in exempt(theme) {
            let ratio = contrast_ratio(palette.named[index_of(name)], palette.background);
            assert!(
                ratio < minimum,
                "{}: {name} is exempt because it is the background's own or dark ({ratio:.2}:1); \
                 if it is readable the entry is dead",
                theme.config_name()
            );
        }
    }
}

/// V2: the lists written out above are what the rule derives, so one cannot lose an entry unseen.
#[test]
fn each_written_kept_apart_list_is_exactly_what_the_rule_derives() {
    for theme in BuiltInTheme::ALL {
        let written: Vec<(String, String)> = kept_apart(theme)
            .iter()
            .map(|(color, twin)| ((*color).to_owned(), (*twin).to_owned()))
            .collect();
        let mut derived = derived_kept_apart(exempt(theme));
        let mut written_sorted = written.clone();
        derived.sort();
        written_sorted.sort();
        assert_eq!(
            written_sorted,
            derived,
            "{}: the written pairs differ from what the exemptions derive",
            theme.config_name()
        );
    }
    // And the counts the work order gives: eight pairs for dark and high contrast, seven for light.
    assert_eq!(kept_apart(BuiltInTheme::Dark).len(), 8);
    assert_eq!(kept_apart(BuiltInTheme::HighContrast).len(), 8);
    assert_eq!(kept_apart(BuiltInTheme::Light).len(), 7);
}

#[test]
fn every_themes_terminal_background_is_its_windows_background() {
    for theme in BuiltInTheme::ALL {
        assert_eq!(
            theme.terminal_palette().background,
            theme.palette().background,
            "{}: the terminal and the window around it are one ground",
            theme.config_name()
        );
    }
    assert_eq!(
        TerminalPalette::default().background,
        Palette::default().background
    );
}

#[test]
fn the_delta_e_helper_is_the_standard_one() {
    // Anchors: black to white is 100 in CIE76; identical colors are 0.
    let black = Colour::rgb(0.0, 0.0, 0.0);
    let white = Colour::rgb(1.0, 1.0, 1.0);
    assert!((delta_e_76(black, white) - 100.0).abs() < 0.1);
    assert!(delta_e_76(white, white).abs() < 1e-3);
    // The RFC's own check (D8): the proposed Red `[0.89, 0.27, 0.27]` against Bright Red
    // `[1.0, 0.3, 0.3]` is about ΔE 9.6, the finding that made the rule.
    let proposed = delta_e_76(Colour::rgb(0.89, 0.27, 0.27), Colour::rgb(1.0, 0.3, 0.3));
    assert!(
        (proposed - 9.6).abs() < 0.3,
        "the RFC records ΔE 9.6, measured {proposed:.2}"
    );
}

#[test]
fn the_rule_goes_red_on_the_ratio_and_on_the_distance() {
    // Red as it was: under 4.5:1.
    let mut dim_red = TerminalPalette::default();
    dim_red.named[1] = Colour::rgb(0.80, 0.0, 0.0);
    let found = terminal_violations(BuiltInTheme::Dark, &dim_red);
    assert!(
        found.iter().any(|v| v.starts_with("dark: Red is 3.11:1")),
        "the old Red is the ratio's failure: {found:?}"
    );
    // The RFC's first proposal: readable, but too near Bright Red.
    let mut near = TerminalPalette::default();
    near.named[1] = Colour::rgb(0.89, 0.27, 0.27);
    let found = terminal_violations(BuiltInTheme::Dark, &near);
    assert!(
        found.iter().any(|v| v.starts_with("dark: Red is ΔE 9.")),
        "a readable Red close to Bright Red is the distance's failure: {found:?}"
    );
    assert!(
        !found.iter().any(|v| v.contains(":1 on the terminal")),
        "and only the distance's: {found:?}"
    );
    // Review 760: D8's twin rule holds on every pair. Dark's White as it was (`0.85`) is ΔE 13.4 from
    // Bright White.
    let mut old_white = BuiltInTheme::Dark.terminal_palette();
    old_white.named[7] = Colour::rgb(0.85, 0.85, 0.85);
    let found = terminal_violations(BuiltInTheme::Dark, &old_white);
    assert!(
        found
            .iter()
            .any(|v| v.starts_with("dark: White is ΔE 13.4 from Bright White")),
        "{found:?}"
    );
    // The named theme is in every sentence.
    let mut light = BuiltInTheme::Light.terminal_palette();
    light.named[9] = Colour::rgb(0.92, 0.30, 0.30);
    let found = terminal_violations(BuiltInTheme::Light, &light);
    assert!(
        found
            .iter()
            .any(|v| v.starts_with("light: Bright Red is 3.5") && v.contains("under 4.5:1")),
        "{found:?}"
    );
    let mut contrast = BuiltInTheme::HighContrast.terminal_palette();
    contrast.named[8] = Colour::rgb(0.55, 0.55, 0.55);
    let found = terminal_violations(BuiltInTheme::HighContrast, &contrast);
    assert!(
        found.iter().any(
            |v| v.starts_with("high-contrast: Bright Black is 6.2") && v.contains("under 7:1")
        ),
        "{found:?}"
    );
}

/// Not a check: prints each measured value of every theme, so a request can report them. Run with
/// `--nocapture`.
#[test]
fn the_measured_values_of_the_terminal_palettes() {
    for theme in BuiltInTheme::ALL {
        let palette = theme.terminal_palette();
        let name = theme.config_name();
        println!(
            "{name}: default foreground {:.2}:1",
            contrast_ratio(palette.foreground, palette.background)
        );
        for (index, color_name) in TERMINAL_NAMED_COLOUR_NAMES.iter().enumerate() {
            println!(
                "{name}: {color_name:<15} {:.2}:1{}",
                contrast_ratio(palette.named[index], palette.background),
                if exempt(theme).contains(color_name) {
                    "  (exempt)"
                } else {
                    ""
                }
            );
        }
        for (color, twin) in kept_apart(theme) {
            println!(
                "{name}: {color} vs {twin}: dE76 {:.1}",
                delta_e_76(
                    palette.named[index_of(color)],
                    palette.named[index_of(twin)]
                )
            );
        }
    }
}
