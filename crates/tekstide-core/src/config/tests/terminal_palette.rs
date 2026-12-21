//! RFC-083 T0, D8: the terminal's own colors are held to numbers, so the values are the author's to
//! choose and these tests hold them. A change to a value that breaks the rule goes red here.

use super::super::{Colour, Palette, TERMINAL_NAMED_COLOUR_NAMES, TerminalPalette, contrast_ratio};

/// The named colors a program uses as a *background*, which are meant to be dark against the
/// terminal's own background, so the 4.5:1 text rule does not apply to them. **Dark's one exemption,
/// and the list is the only place it is made** (V2: an exemption is named, never implied). A color
/// that is not on this list is held to the rule.
const READABILITY_EXEMPT: [&str; 1] = ["Black"];

/// The pairs D8 holds apart: `(index, its twin's index)`. A named color made readable stays at least
/// [`MINIMUM_DELTA_E`] from its bright twin; Bright Black, which has no darker twin, from White.
const KEPT_APART: [(usize, usize); 3] = [
    (1, 9),  // Red, Bright Red
    (5, 13), // Magenta, Bright Magenta
    (8, 7),  // Bright Black, White
];

const MINIMUM_DELTA_E: f32 = 15.0;
const MINIMUM_TEXT_RATIO: f32 = 4.5;

/// CIE76 ΔE between two sRGB colors (D65), the plain Euclidean distance in CIE L*a*b*.
fn delta_e_76(first: Colour, second: Colour) -> f32 {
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

/// Every way `palette` breaks D8's rule, as sentences. Empty when it holds. The one function the tests
/// below (and their ablations) all go through.
fn d8_violations(palette: &TerminalPalette) -> Vec<String> {
    let mut violations = Vec::new();
    let ratio = contrast_ratio(palette.foreground, palette.background);
    if ratio < MINIMUM_TEXT_RATIO {
        violations.push(format!(
            "the default foreground is {ratio:.2}:1 on the terminal's background, under {MINIMUM_TEXT_RATIO}:1"
        ));
    }
    for (index, name) in TERMINAL_NAMED_COLOUR_NAMES.iter().enumerate() {
        if READABILITY_EXEMPT.contains(name) {
            continue;
        }
        let ratio = contrast_ratio(palette.named[index], palette.background);
        if ratio < MINIMUM_TEXT_RATIO {
            violations.push(format!(
                "{name} is {ratio:.2}:1 on the terminal's background, under {MINIMUM_TEXT_RATIO}:1"
            ));
        }
    }
    for (index, twin) in KEPT_APART {
        let distance = delta_e_76(palette.named[index], palette.named[twin]);
        if distance < MINIMUM_DELTA_E {
            violations.push(format!(
                "{} is ΔE {distance:.1} from {}, under {MINIMUM_DELTA_E}",
                TERMINAL_NAMED_COLOUR_NAMES[index], TERMINAL_NAMED_COLOUR_NAMES[twin]
            ));
        }
    }
    violations
}

#[test]
fn the_default_terminal_palette_keeps_d8s_rule() {
    let palette = TerminalPalette::default();
    assert_eq!(
        d8_violations(&palette),
        Vec::<String>::new(),
        "D8: every named color but the exempt ones, and the default foreground, at 4.5:1 on the \
         terminal's background; each readable color kept apart from its twin"
    );
}

#[test]
fn the_exemption_is_exactly_the_names_listed_and_is_not_a_dead_entry() {
    assert_eq!(
        READABILITY_EXEMPT,
        ["Black"],
        "dark has one exemption, by name"
    );
    let palette = TerminalPalette::default();
    for name in READABILITY_EXEMPT {
        let index = TERMINAL_NAMED_COLOUR_NAMES
            .iter()
            .position(|n| *n == name)
            .expect("an exemption names a real color");
        let ratio = contrast_ratio(palette.named[index], palette.background);
        assert!(
            ratio < MINIMUM_TEXT_RATIO,
            "{name} is exempt because it is dark ({ratio:.2}:1); if it is readable the entry is dead"
        );
    }
}

#[test]
fn the_terminals_background_is_the_windows_default_background() {
    assert_eq!(
        TerminalPalette::default().background,
        Palette::default().background,
        "in the default theme the terminal and the window around it are one ground"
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
    let found = d8_violations(&dim_red);
    assert!(
        found.iter().any(|v| v.starts_with("Red is 3.11:1")),
        "the old Red is the ratio's failure: {found:?}"
    );
    // The RFC's first proposal: readable, but too near Bright Red.
    let mut near = TerminalPalette::default();
    near.named[1] = Colour::rgb(0.89, 0.27, 0.27);
    let found = d8_violations(&near);
    assert!(
        found.iter().any(|v| v.starts_with("Red is ΔE 9.")),
        "a readable Red close to Bright Red is the distance's failure: {found:?}"
    );
    assert!(
        !found.iter().any(|v| v.contains(":1 on the terminal")),
        "and only the distance's: {found:?}"
    );
}

/// Not a check: prints each measured value, so a request can report them. Run with `--nocapture`.
#[test]
fn the_measured_values_of_the_default_terminal_palette() {
    let palette = TerminalPalette::default();
    println!(
        "terminal palette: default foreground {:.2}:1",
        contrast_ratio(palette.foreground, palette.background)
    );
    for (index, name) in TERMINAL_NAMED_COLOUR_NAMES.iter().enumerate() {
        println!(
            "terminal palette: {name:<15} {:.2}:1{}",
            contrast_ratio(palette.named[index], palette.background),
            if READABILITY_EXEMPT.contains(name) {
                "  (exempt)"
            } else {
                ""
            }
        );
    }
    for (index, twin) in KEPT_APART {
        println!(
            "terminal palette: {} vs {}: dE76 {:.1}",
            TERMINAL_NAMED_COLOUR_NAMES[index],
            TERMINAL_NAMED_COLOUR_NAMES[twin],
            delta_e_76(palette.named[index], palette.named[twin])
        );
    }
}
