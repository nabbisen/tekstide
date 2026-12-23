//! RFC-054 PR-054-B: `[theme]` and `[font]`.

use std::collections::BTreeMap;

use crate::config::{
    BuiltInTheme, CONTRAST_RULES, Colour, ColourError, ContrastFor, ContrastRatio, FallbackReason,
    FamilyError, MAX_FONT_FAMILY_CHARS, MAX_SCRIM_ALPHA, MIN_DIALOG_BORDER_CONTRAST,
    MIN_FOCUS_CONTRAST, MIN_SCROLLBAR_CONTRAST, MIN_TEXT_CONTRAST, Palette, SettingFallback,
    ThemeRole, contrast_ratio, enforce_contrast, parse_and_validate, rule_ratio,
};

fn outcome(source: &str) -> crate::config::ConfigLoadOutcome {
    parse_and_validate(source).expect("a bad appearance value is a fallback, not a refusal")
}

fn reasons(source: &str) -> Vec<(String, FallbackReason)> {
    outcome(source)
        .fallbacks
        .into_iter()
        .map(|fallback| (fallback.setting, fallback.reason))
        .collect()
}

fn ratio_of(source: &str, setting: &str) -> (u32, ThemeRole) {
    let found = reasons(source)
        .into_iter()
        .find(|(name, _)| name == setting)
        .unwrap_or_else(|| panic!("no fallback for {setting}"));
    match found.1 {
        FallbackReason::LowContrast { ratio, against, .. } => (ratio.hundredths(), against),
        other => panic!("{setting} fell back for {other:?}, not contrast"),
    }
}

// --- the shipped palette ----------------------------------------------------

/// The validator's own precondition, and what makes its loop terminate: with
/// nothing configured, every rule already holds.
#[test]
fn the_shipped_palette_meets_the_rules_it_enforces() {
    let palette = Palette::default();
    for (drawn, surface, purpose) in CONTRAST_RULES {
        let ratio = rule_ratio(&palette, drawn, surface, purpose);
        assert!(
            ratio >= purpose.minimum(),
            "{drawn:?} on {surface:?} is {ratio}"
        );
    }
    assert_eq!(ContrastFor::Text.minimum(), MIN_TEXT_CONTRAST);
    assert_eq!(ContrastFor::FocusIndicator.minimum(), MIN_FOCUS_CONTRAST);
    assert_eq!(
        ContrastFor::ScrollbarHandle.minimum(),
        MIN_SCROLLBAR_CONTRAST
    );
    assert_eq!(
        ContrastFor::DialogBorder.minimum(),
        MIN_DIALOG_BORDER_CONTRAST
    );
}

// --- colours ------------------------------------------------------------------

#[test]
fn a_readable_theme_is_kept_whole() {
    let document = outcome(
        "[theme]\nbackground = \"#000000\"\nforeground = \"#FFFFFF\"\naccent = \"#ff8800\"\n\
         border_default = \"#888888\"\nsurface_elevated = \"#101010\"\nscrim = \"#00000080\"\n",
    );
    assert!(document.fallbacks.is_empty(), "{:?}", document.fallbacks);
    let overrides = &document.document.theme.overrides;
    assert_eq!(overrides.len(), 6);
    assert_eq!(
        overrides[&ThemeRole::Background],
        Colour::rgb(0.0, 0.0, 0.0)
    );
    assert_eq!(
        overrides[&ThemeRole::Foreground],
        Colour::rgb(1.0, 1.0, 1.0)
    );
    // Case-insensitive hex, and the scrim keeps its alpha.
    assert_eq!(overrides[&ThemeRole::Accent].r, 1.0);
    assert!((overrides[&ThemeRole::Scrim].a - 128.0 / 255.0).abs() < 1e-6);
}

/// **D5.** A pair below the minimum falls back, and the diagnostic carries the
/// measured ratio -- a number the user can act on. White against the shipped
/// foreground (`0.90` grey, luminance 0.7873) is (1.05)/(0.8373) = 1.2539.
/// Ablated by dropping the contrast check: this fails, and nothing else does.
#[test]
fn a_low_contrast_pair_falls_back_and_the_diagnostic_names_the_measured_ratio() {
    let source = "[theme]\nbackground = \"#FFFFFF\"\n";
    let (hundredths, against) = ratio_of(source, "theme.background");
    assert_eq!(hundredths, 125, "measured ratio, floored to hundredths");
    assert_eq!(against, ThemeRole::Foreground);
    assert!(
        outcome(source).document.theme.overrides.is_empty(),
        "the low-contrast colour must not be in force"
    );
}

#[test]
fn the_measured_ratio_is_floored_so_a_miss_can_never_read_as_a_pass() {
    assert_eq!(ContrastRatio::from_ratio(4.499).to_string(), "4.49");
    assert_eq!(ContrastRatio::from_ratio(4.5).to_string(), "4.50");
    assert_eq!(ContrastRatio::from_ratio(21.0).to_string(), "21.00");
    assert_eq!(ContrastRatio::from_ratio(4.499).digits(), (4, 4, 9));
}

/// Exactly at the minimum passes; the smallest step below it does not. Built
/// from the arithmetic, not from a hand-picked colour, so the edge is the edge.
#[test]
fn the_minimum_is_inclusive_at_exactly_4_5() {
    let background = Colour::rgb(0.0, 0.0, 0.0);
    // Find the grey whose ratio against black is the smallest one >= 4.5.
    let mut passing = None;
    for step in 0..=255u32 {
        let grey = step as f32 / 255.0;
        if contrast_ratio(Colour::rgb(grey, grey, grey), background) >= MIN_TEXT_CONTRAST {
            passing = Some(step);
            break;
        }
    }
    let step = passing.expect("some grey clears 4.5:1 on black");
    let hex = |step: u32| format!("#{step:02X}{step:02X}{step:02X}");

    let mut fallbacks = Vec::new();
    let kept = enforce_contrast(
        BuiltInTheme::Dark,
        BTreeMap::from([
            (ThemeRole::Background, background),
            (
                ThemeRole::Foreground,
                Colour::parse_hex(&hex(step), false).unwrap(),
            ),
            // The shipped surface is dark; lift it out of the way so this
            // exercises only the pair under test.
            (ThemeRole::SurfaceElevated, Colour::rgb(0.0, 0.0, 0.0)),
        ]),
        &mut fallbacks,
    );
    assert!(fallbacks.is_empty(), "{fallbacks:?}");
    assert_eq!(kept.len(), 3);

    let mut fallbacks = Vec::new();
    let kept = enforce_contrast(
        BuiltInTheme::Dark,
        BTreeMap::from([
            (ThemeRole::Background, background),
            (
                ThemeRole::Foreground,
                Colour::parse_hex(&hex(step - 1), false).unwrap(),
            ),
            (ThemeRole::SurfaceElevated, Colour::rgb(0.0, 0.0, 0.0)),
        ]),
        &mut fallbacks,
    );
    assert!(
        kept.is_empty() || !kept.contains_key(&ThemeRole::Foreground),
        "one step below the minimum was kept"
    );
    assert!(!fallbacks.is_empty());
}

/// A light `background`, a dark `foreground` and a dark focus border agree with
/// one another and all fail the *shipped* dark `surface_elevated` behind every
/// dialog. Taking those two back leaves the light `background` against the
/// *shipped* light foreground and blue focus border, which it now fails -- so the
/// check must run to a fixed point, and say so for each colour it took back.
#[test]
fn reverting_colours_can_fail_another_pair_so_the_check_repeats() {
    let source = "[theme]\nbackground = \"#EEEEEE\"\nforeground = \"#111111\"\n\
                  border_focused = \"#0050A0\"\n";
    let reverted: Vec<String> = reasons(source)
        .into_iter()
        .map(|(setting, _)| setting)
        .collect();
    assert_eq!(
        reverted,
        [
            "theme.foreground",
            "theme.border_focused",
            "theme.background"
        ],
        "round one takes the two that fail the shipped surface; round two the background"
    );
    assert!(outcome(source).document.theme.overrides.is_empty());

    // The user's way out, which the diagnostics make findable: give the surface
    // a colour too.
    let fixed = "[theme]\nbackground = \"#EEEEEE\"\nforeground = \"#111111\"\n\
                 border_focused = \"#0050A0\"\nsurface_elevated = \"#DDDDDD\"\n";
    assert!(
        outcome(fixed).fallbacks.is_empty(),
        "{:?}",
        outcome(fixed).fallbacks
    );
}

/// The property, over input nobody chose: **whatever a file says, the palette
/// that comes out meets every rule at the chosen theme's own minimums** (RFC-083 T2: dark and light at
/// 4.5 and 3, high contrast at 7 and 4.5), every colour kept is one the user wrote, and every
/// colour dropped was reported, naming the theme. Run for each of the three themes.
#[test]
fn the_palette_that_comes_out_always_meets_every_rule() {
    for base in BuiltInTheme::ALL {
        let mut state = 0x2545_F491_4F6C_DD1Du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..3000 {
            let mut wanted = BTreeMap::new();
            for role in ThemeRole::ALL {
                if next() % 2 == 0 {
                    let bits = next();
                    wanted.insert(
                        role,
                        Colour::rgb(
                            (bits & 0xFF) as f32 / 255.0,
                            (bits >> 8 & 0xFF) as f32 / 255.0,
                            (bits >> 16 & 0xFF) as f32 / 255.0,
                        ),
                    );
                }
            }
            let mut fallbacks: Vec<SettingFallback> = Vec::new();
            let kept = enforce_contrast(base, wanted.clone(), &mut fallbacks);

            let palette = Palette::with_overrides(base, &kept);
            for (drawn, surface, purpose) in CONTRAST_RULES {
                assert!(
                    rule_ratio(&palette, drawn, surface, purpose) >= base.minimum(purpose),
                    "{}: {wanted:?} produced an unreadable {drawn:?} on {surface:?}",
                    base.config_name()
                );
            }
            for (role, colour) in &kept {
                assert_eq!(wanted.get(role), Some(colour), "kept a colour nobody wrote");
            }
            for role in wanted.keys().filter(|role| !kept.contains_key(role)) {
                assert!(
                    fallbacks
                        .iter()
                        .any(|f| f.setting == format!("theme.{}", role.config_name())
                            && f.theme == Some(base)),
                    "{}: {role:?} was dropped without a word, or without naming the theme",
                    base.config_name()
                );
            }
        }
    }
}

#[test]
fn a_bad_colour_falls_back_alone_and_the_rest_of_the_file_applies() {
    let source = "[theme]\nbackground = \"red\"\nforeground = \"#12345\"\naccent = \"#GGGGGG\"\n\
                  border_default = \"888888\"\nborder_focused = 7\nsurface_elevated = \"#10101099\"\n\
                  scrim = \"#00000080\"\n[font]\nbody_size = 15\n";
    let found = reasons(source);
    assert_eq!(
        found,
        vec![
            (
                "theme.accent".to_owned(),
                FallbackReason::BadColour(ColourError::Malformed)
            ),
            (
                "theme.background".to_owned(),
                FallbackReason::BadColour(ColourError::Malformed)
            ),
            (
                "theme.border_default".to_owned(),
                FallbackReason::BadColour(ColourError::Malformed)
            ),
            (
                "theme.border_focused".to_owned(),
                FallbackReason::NotAString
            ),
            (
                "theme.foreground".to_owned(),
                FallbackReason::BadColour(ColourError::Malformed)
            ),
            (
                "theme.surface_elevated".to_owned(),
                FallbackReason::BadColour(ColourError::AlphaNotAllowed)
            ),
        ]
    );
    let document = outcome(source).document;
    assert_eq!(document.theme.overrides.len(), 1, "the valid scrim applies");
    assert_eq!(document.font.body_size, Some(15.0), "and so does [font]");
}

// --- sizes --------------------------------------------------------------------

#[test]
fn each_size_bound_is_inclusive_and_refuses_just_outside() {
    for key in ["body_size", "heading_size", "status_size"] {
        let setting = format!("font.{key}");
        for accepted in ["8", "8.0", "14", "31.9", "32", "32.0"] {
            let source = format!("[font]\n{key} = {accepted}\n");
            assert!(
                outcome(&source).fallbacks.is_empty(),
                "{key} = {accepted} refused"
            );
        }
        for refused in ["7.99", "7", "0", "-14", "32.01", "33", "1000000"] {
            let source = format!("[font]\n{key} = {refused}\n");
            assert_eq!(
                reasons(&source),
                vec![(setting.clone(), FallbackReason::SizeOutOfRange)],
                "{key} = {refused}"
            );
        }
        for not_a_number in ["\"big\"", "true", "[14]"] {
            let source = format!("[font]\n{key} = {not_a_number}\n");
            assert_eq!(
                reasons(&source),
                vec![(setting.clone(), FallbackReason::NotANumber)],
                "{key} = {not_a_number}"
            );
        }
    }
    // TOML has `nan` and `inf`, and `contains` on a range is false for both.
    for weird in ["nan", "inf", "-inf"] {
        let source = format!("[font]\nbody_size = {weird}\n");
        assert_eq!(
            reasons(&source),
            vec![("font.body_size".to_owned(), FallbackReason::SizeOutOfRange)],
            "{weird}"
        );
    }
}

#[test]
fn one_bad_size_does_not_take_the_others_with_it() {
    let document = outcome("[font]\nbody_size = 3\nheading_size = 20\nstatus_size = 11\n").document;
    assert_eq!(document.font.body_size, None);
    assert_eq!(document.font.sizes().body, 16.0, "the default stands");
    assert_eq!(document.font.sizes().heading, 20.0);
    assert_eq!(document.font.sizes().status, 11.0);
}

// --- family -------------------------------------------------------------------

#[test]
fn a_family_is_a_name_and_only_a_name() {
    let kept = |source: &str| outcome(source).document.font.family;
    assert_eq!(
        kept("[font]\nfamily = \"  Inter Tight \"\n").as_deref(),
        Some("Inter Tight"),
        "trimmed"
    );
    let longest = "a".repeat(MAX_FONT_FAMILY_CHARS);
    assert_eq!(
        kept(&format!("[font]\nfamily = \"{longest}\"\n")).as_deref(),
        Some(longest.as_str())
    );

    let refused = |value: &str| {
        let source = format!("[font]\nfamily = {value}\n");
        let found = reasons(&source);
        assert!(outcome(&source).document.font.family.is_none(), "{value}");
        found
    };
    let family = |error| vec![("font.family".to_owned(), FallbackReason::BadFamily(error))];
    assert_eq!(refused("\"\""), family(FamilyError::Empty));
    assert_eq!(refused("\"   \""), family(FamilyError::Empty));
    assert_eq!(
        refused(&format!("\"{}\"", "a".repeat(MAX_FONT_FAMILY_CHARS + 1))),
        family(FamilyError::TooLong)
    );
    // §3: a path is not a name. Each of these would be a file open if anything
    // downstream ever opened what it was given.
    for path in [
        "\"/usr/share/fonts/x.ttf\"",
        "\"fonts/x.ttf\"",
        "\"..\\\\x.ttf\"",
        "'C:\\Windows\\Fonts\\arial.ttf'",
        "\"a\\u0007b\"",
        "\"a\\nb\"",
    ] {
        assert_eq!(
            refused(path),
            family(FamilyError::ForbiddenCharacter),
            "{path}"
        );
    }
    assert_eq!(
        refused("14"),
        vec![("font.family".to_owned(), FallbackReason::NotAString)]
    );
}

// --- §6: no configured string is echoed ---------------------------------------

/// A fallback is a setting name this crate defines and a closed reason, so there
/// is nowhere for a configured string to be. This holds the *type* to it by
/// feeding every kind of hostile value through the parser and demanding that
/// nothing the file said appears in anything that comes back -- and that an
/// unknown key, the one place file text does reach a diagnostic, is escaped.
#[test]
fn no_diagnostic_echoes_a_configured_string() {
    let hostile = "\u{1b}[31mEVIL\u{202e}/etc/passwd\u{0}\n";
    let toml_escaped = hostile
        .replace('\u{1b}', "\\u001b")
        .replace('\u{202e}', "\\u202e")
        .replace('\u{0}', "\\u0000")
        .replace('\n', "\\n");
    let source = format!(
        "[theme]\nbackground = \"{toml_escaped}\"\nforeground = \"{toml_escaped}\"\n\
         accent = 5\n\"{toml_escaped}\" = \"#000000\"\n\
         [font]\nfamily = \"{toml_escaped}\"\nbody_size = \"{toml_escaped}\"\n\
         \"{toml_escaped}\" = 1\n"
    );
    let outcome = outcome(&source);
    assert!(!outcome.fallbacks.is_empty());
    let known_settings: Vec<String> = ThemeRole::ALL
        .iter()
        .map(|role| format!("theme.{}", role.config_name()))
        .chain(
            ["family", "body_size", "heading_size", "status_size"]
                .iter()
                .map(|key| format!("font.{key}")),
        )
        .collect();
    for fallback in &outcome.fallbacks {
        assert!(
            known_settings.contains(&fallback.setting),
            "a fallback named {:?}, which this crate does not define",
            fallback.setting
        );
        let rendered = format!("{fallback:?}");
        assert!(
            !rendered.contains("EVIL") && !rendered.contains("passwd"),
            "{rendered}"
        );
    }
    // The two unknown keys warn -- once each, bounded and escaped.
    assert_eq!(outcome.warnings.len(), 2, "{:?}", outcome.warnings);
    for warning in &outcome.warnings {
        assert!(
            !warning
                .key
                .chars()
                .any(|c| c.is_control() || c == '\u{202e}'),
            "{:?}",
            warning.key
        );
    }
}

// --- the section itself -------------------------------------------------------

#[test]
fn a_theme_or_font_section_that_is_not_a_table_refuses_the_file() {
    for source in ["theme = \"dark\"\n", "font = 14\n"] {
        let error = parse_and_validate(source).unwrap_err();
        assert_eq!(error.message, "expected a table", "{source}");
    }
}

#[test]
fn an_unknown_key_in_theme_or_font_warns_and_does_nothing() {
    let outcome = outcome("[theme]\nchrome = \"#000000\"\n[font]\nweight = 700\n");
    let keys: Vec<&str> = outcome.warnings.iter().map(|w| w.key.as_str()).collect();
    assert_eq!(keys, ["theme.chrome", "font.weight"]);
    assert!(outcome.document.theme.overrides.is_empty());
}

// --- review 428 R1: the focus border ------------------------------------------

/// A focus indicator you cannot see is a property the product claims and does
/// not have. 3:1 against each surface it is drawn on; the fallback names the
/// purpose so the board can say which minimum it missed.
#[test]
fn a_focus_border_below_3_to_1_falls_back_and_names_the_measured_ratio() {
    let source = "[theme]\nborder_focused = \"#101014\"\n";
    let found = reasons(source);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "theme.border_focused");
    match found[0].1 {
        FallbackReason::LowContrast {
            ratio,
            against,
            purpose,
        } => {
            assert_eq!(purpose, ContrastFor::FocusIndicator);
            assert_eq!(against, ThemeRole::Background);
            assert!(
                ratio.hundredths() < 300 && ratio.hundredths() >= 100,
                "{ratio}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(outcome(source).document.theme.overrides.is_empty());

    // Exactly-at and just-under, from the arithmetic: the smallest grey that
    // clears 3:1 on the shipped background is kept; one step darker is not.
    let background = Palette::default().background;
    let hex = |step: u32| format!("#{step:02X}{step:02X}{step:02X}");
    let step = (0..=255u32)
        .find(|step| {
            let grey = *step as f32 / 255.0;
            contrast_ratio(Colour::rgb(grey, grey, grey), background) >= MIN_FOCUS_CONTRAST
                && contrast_ratio(
                    Colour::rgb(grey, grey, grey),
                    Palette::default().surface_elevated,
                ) >= MIN_FOCUS_CONTRAST
        })
        .expect("some grey clears 3:1 on both surfaces");
    assert!(
        outcome(&format!("[theme]\nborder_focused = \"{}\"\n", hex(step)))
            .fallbacks
            .is_empty()
    );
    assert!(
        !outcome(&format!(
            "[theme]\nborder_focused = \"{}\"\n",
            hex(step - 1)
        ))
        .fallbacks
        .is_empty()
    );
}

/// The ordinary border is a color the user chose; it decorates, and the word or second channel is
/// always there. Deliberately unmeasured, and said so in the book -- a decision, not an oversight.
/// (**`accent` is measured on exactly one pair since RFC-083 T0 slice B**: the dialog's border
/// against the window as the scrim dims it; see
/// `an_accent_the_scrim_dims_out_of_sight_falls_back_and_names_the_measured_ratio`. It is still not
/// measured against the two surfaces, which `accent_is_still_free_against_the_two_surfaces` holds.)
#[test]
fn the_ordinary_border_is_not_measured() {
    let source = "[theme]\nborder_default = \"#0B0B0F\"\n";
    let document = outcome(source);
    assert!(document.fallbacks.is_empty(), "{:?}", document.fallbacks);
    assert_eq!(document.document.theme.overrides.len(), 1);
}

// --- review 428 R2: the scrim stays a dimming layer ---------------------------

#[test]
fn a_scrim_more_opaque_than_the_cap_is_reduced_to_it_with_a_diagnostic() {
    // `#000000` has no alpha digits: it is fully opaque, and is exactly the
    // rectangle the cap exists to prevent.
    let source = "[theme]\nscrim = \"#000000\"\n";
    let found = outcome(source);
    assert_eq!(
        found.fallbacks,
        vec![SettingFallback {
            theme: None,
            setting: "theme.scrim".to_owned(),
            reason: FallbackReason::ScrimTooOpaque,
        }]
    );
    let scrim = found.document.theme.overrides[&ThemeRole::Scrim];
    assert_eq!(
        scrim.a, MAX_SCRIM_ALPHA,
        "in force at the limit, not dropped"
    );
    assert_eq!((scrim.r, scrim.g, scrim.b), (0.0, 0.0, 0.0));

    // The edge, in bytes: 0xE5 = 229/255 = 0.898 is under 0.90 and kept as
    // written; 0xE6 = 230/255 = 0.902 is over it.
    let kept = outcome("[theme]\nscrim = \"#000000E5\"\n");
    assert!(kept.fallbacks.is_empty());
    assert!((kept.document.theme.overrides[&ThemeRole::Scrim].a - 229.0 / 255.0).abs() < 1e-6);
    let over = outcome("[theme]\nscrim = \"#000000E6\"\n");
    assert_eq!(over.fallbacks.len(), 1);
    assert_eq!(
        over.document.theme.overrides[&ThemeRole::Scrim].a,
        MAX_SCRIM_ALPHA
    );
}

// --- RFC-083 T0 slice B: the scrollbar's handle, and the dialog's border under the scrim ---------

fn grey_hex(step: u32) -> String {
    format!("#{step:02X}{step:02X}{step:02X}")
}

fn grey(step: u32) -> Colour {
    let level = step as f32 / 255.0;
    Colour::rgb(level, level, level)
}

fn only_fallback(source: &str) -> (String, ContrastFor, ThemeRole, u32) {
    let found = reasons(source);
    assert_eq!(found.len(), 1, "{found:?}");
    match found[0].1 {
        FallbackReason::LowContrast {
            ratio,
            against,
            purpose,
        } => (found[0].0.clone(), purpose, against, ratio.hundredths()),
        other => panic!("{other:?}"),
    }
}

/// `scrollbar_handle` is a role like the other seven: in `ALL`, a `[theme]` key, a default. Ablated
/// by removing it from `ALL`.
#[test]
fn the_scrollbar_handle_is_a_role_with_its_key_and_its_default() {
    assert_eq!(ThemeRole::ALL.len(), 8);
    assert!(ThemeRole::ALL.contains(&ThemeRole::ScrollbarHandle));
    assert_eq!(ThemeRole::ScrollbarHandle.config_name(), "scrollbar_handle");
    assert_eq!(
        ThemeRole::from_config_name("scrollbar_handle"),
        Some(ThemeRole::ScrollbarHandle)
    );
    assert_eq!(
        Palette::default().scrollbar_handle,
        Colour::rgb(0.45, 0.45, 0.45)
    );
    assert!(!ThemeRole::ScrollbarHandle.allows_alpha());
    // A configured one is what the palette carries, and no other role moves.
    let document = outcome("[theme]\nscrollbar_handle = \"#7A8A93\"\n");
    assert!(document.fallbacks.is_empty(), "{:?}", document.fallbacks);
    let palette = Palette::with_overrides(
        document.document.theme.base,
        &document.document.theme.overrides,
    );
    assert_eq!(
        palette.scrollbar_handle,
        Colour::parse_hex("#7A8A93", false).unwrap()
    );
    assert_eq!(palette.background, Palette::default().background);
    // Eight digits is refused on it: only the scrim is translucent.
    let found = reasons("[theme]\nscrollbar_handle = \"#7A8A93FF\"\n");
    assert_eq!(
        found,
        vec![(
            "theme.scrollbar_handle".to_owned(),
            FallbackReason::BadColour(ColourError::AlphaNotAllowed)
        )]
    );
}

/// The numbers the order gives, recomputed (independently, in Python, and here): the default handle
/// on the default `background`, on the default `surface_elevated`, and on white, so a light `[theme]`
/// that passes today still passes; and the configuration page's example handle on its example
/// surfaces.
#[test]
fn the_measured_values_of_the_default_scrollbar_handle() {
    let palette = Palette::default();
    let hundredths = |a: Colour, b: Colour| (contrast_ratio(a, b) * 100.0).round() as i32;
    assert_eq!(
        hundredths(palette.scrollbar_handle, palette.background),
        385
    );
    assert_eq!(
        hundredths(palette.scrollbar_handle, palette.surface_elevated),
        348
    );
    assert_eq!(
        hundredths(palette.scrollbar_handle, Colour::rgb(1.0, 1.0, 1.0)),
        476
    );
    let example = Colour::parse_hex("#7A8A93", false).unwrap();
    for (surface, wanted) in [("#0B1F2A", 473), ("#12303F", 387)] {
        assert_eq!(
            hundredths(example, Colour::parse_hex(surface, false).unwrap()),
            wanted,
            "{surface}"
        );
    }
}

/// **Rule: `scrollbar_handle` against `background`, 3:1.** A handle too close to the window goes
/// back to its default, and the diagnostic names the ratio it measured and the role it was measured
/// against. Exactly at the minimum passes, one step under does not; built from the arithmetic.
#[test]
fn a_handle_below_3_to_1_on_the_background_falls_back_and_names_the_measured_ratio() {
    let (setting, purpose, against, hundredths) =
        only_fallback("[theme]\nscrollbar_handle = \"#101014\"\n");
    assert_eq!(setting, "theme.scrollbar_handle");
    assert_eq!(purpose, ContrastFor::ScrollbarHandle);
    assert_eq!(against, ThemeRole::Background);
    assert!((100..300).contains(&hundredths), "{hundredths}");

    // On a configured light background, with the surfaces the handle is drawn on set to match, the
    // smallest grey that clears 3:1 is kept and the one under it is not. Both surfaces are set so
    // that only the `background` rule is the edge under test.
    let surround = "background = \"#FFFFFF\"\nforeground = \"#000000\"\n\
         surface_elevated = \"#FFFFFF\"\nborder_focused = \"#000000\"\n\
         scrim = \"#00000066\"\naccent = \"#FFFFFF\"\n";
    let white = Colour::rgb(1.0, 1.0, 1.0);
    // The lightest grey that still clears 3:1 on white (the handle is darker than the window).
    let darkest_passing = (0..=255u32)
        .filter(|step| contrast_ratio(grey(*step), white) >= MIN_SCROLLBAR_CONTRAST)
        .max()
        .expect("some grey clears 3:1 on white");
    let kept = outcome(&format!(
        "[theme]\n{surround}scrollbar_handle = \"{}\"\n",
        grey_hex(darkest_passing)
    ));
    assert!(
        !kept
            .fallbacks
            .iter()
            .any(|f| f.setting == "theme.scrollbar_handle"),
        "{:?}",
        kept.fallbacks
    );
    let lighter = outcome(&format!(
        "[theme]\n{surround}scrollbar_handle = \"{}\"\n",
        grey_hex(darkest_passing + 1)
    ));
    assert!(
        lighter
            .fallbacks
            .iter()
            .any(|f| f.setting == "theme.scrollbar_handle"),
        "one step under the minimum was kept"
    );
}

/// **Rule: `scrollbar_handle` against `surface_elevated`, 3:1.** A handle that clears the window and
/// not the dialog's own surface falls back on that rule alone, and the board is told which surface.
/// The shipped `surface_elevated` is the lighter of the two, so the band exists: it is found from
/// the arithmetic, not picked.
#[test]
fn a_handle_that_clears_the_background_but_not_the_surface_names_the_surface() {
    let palette = Palette::default();
    let step = (0..=255u32)
        .find(|step| {
            contrast_ratio(grey(*step), palette.background) >= MIN_SCROLLBAR_CONTRAST
                && contrast_ratio(grey(*step), palette.surface_elevated) < MIN_SCROLLBAR_CONTRAST
        })
        .expect("a grey between the two thresholds exists");
    let (setting, purpose, against, hundredths) = only_fallback(&format!(
        "[theme]\nscrollbar_handle = \"{}\"\n",
        grey_hex(step)
    ));
    assert_eq!(setting, "theme.scrollbar_handle");
    assert_eq!(purpose, ContrastFor::ScrollbarHandle);
    assert_eq!(against, ThemeRole::SurfaceElevated);
    assert!(hundredths < 300, "{hundredths}");
    // ...and the first grey that clears both is kept.
    let clears_both = (step..=255u32)
        .find(|step| {
            contrast_ratio(grey(*step), palette.surface_elevated) >= MIN_SCROLLBAR_CONTRAST
        })
        .expect("a grey clears both");
    assert!(
        outcome(&format!(
            "[theme]\nscrollbar_handle = \"{}\"\n",
            grey_hex(clears_both)
        ))
        .fallbacks
        .is_empty()
    );
}

/// **Rule: `accent`, the dialog's border, against `background` as the scrim dims it, 3:1.** The
/// surface is the window **under the scrim**, not `background` itself: a dark accent on the shipped
/// background reads the ratio of the dimmed window. The fallback is the one the board names.
#[test]
fn an_accent_the_scrim_dims_out_of_sight_falls_back_and_names_the_measured_ratio() {
    let (setting, purpose, against, hundredths) = only_fallback("[theme]\naccent = \"#0B0B0F\"\n");
    assert_eq!(setting, "theme.accent");
    assert_eq!(purpose, ContrastFor::DialogBorder);
    assert_eq!(against, ThemeRole::Background);
    // Near-black on a window the scrim has made near-black: a hair over 1.
    assert!((100..300).contains(&hundredths), "{hundredths}");

    // The surface really is dimmed: the shipped accent measures differently against the dimmed
    // window than against the undimmed `background`, and the rule uses the dimmed one.
    let palette = Palette::default();
    let dimmed = rule_ratio(
        &palette,
        ThemeRole::Accent,
        ThemeRole::Background,
        ContrastFor::DialogBorder,
    );
    let undimmed = contrast_ratio(palette.accent, palette.background);
    assert!(
        (dimmed - undimmed).abs() > 0.5,
        "the rule did not dim the surface: {dimmed} vs {undimmed}"
    );
    assert!(
        (dimmed * 100.0).round() as i32 == 709,
        "the shipped accent on the shipped dimmed window is 7.09:1, measured {dimmed}"
    );

    // Exactly-at and just-under, from the arithmetic, on a light window whose dimmed color is
    // grey 0.25: the darkest grey accent that clears 3:1 is kept, the next darker one is not.
    let surround = "background = \"#FFFFFF\"\nforeground = \"#000000\"\n\
         surface_elevated = \"#FFFFFF\"\nborder_focused = \"#000000\"\n\
         scrollbar_handle = \"#000000\"\n";
    let dimmed_white = Colour::rgb(0.25, 0.25, 0.25);
    let darkest_passing = (0..=255u32)
        .rev()
        .take_while(|step| contrast_ratio(grey(*step), dimmed_white) >= MIN_DIALOG_BORDER_CONTRAST)
        .last()
        .expect("some grey clears 3:1 on the dimmed window");
    let kept = outcome(&format!(
        "[theme]\n{surround}accent = \"{}\"\n",
        grey_hex(darkest_passing)
    ));
    assert!(
        !kept.fallbacks.iter().any(|f| f.setting == "theme.accent"),
        "{:?}",
        kept.fallbacks
    );
    let darker = outcome(&format!(
        "[theme]\n{surround}accent = \"{}\"\n",
        grey_hex(darkest_passing - 1)
    ));
    assert!(
        darker.fallbacks.iter().any(|f| f.setting == "theme.accent"),
        "one step under the minimum was kept"
    );
}

/// **The scrim is a member of the dialog-border rule.** Two shipped colors (`accent`, `background`)
/// fail against a configured light scrim, and the only configured thing that can be taken back is
/// the scrim. Were it not a member, the palette that comes out would fail a rule with nothing left
/// to revert -- the all-default argument the loop's termination rests on.
#[test]
fn a_configured_scrim_that_dims_nothing_is_taken_back_by_the_dialog_border_rule() {
    let (setting, purpose, _, hundredths) = only_fallback("[theme]\nscrim = \"#FFFFFFE5\"\n");
    assert_eq!(setting, "theme.scrim");
    assert_eq!(purpose, ContrastFor::DialogBorder);
    assert!(hundredths < 300, "{hundredths}");
    assert!(
        outcome("[theme]\nscrim = \"#FFFFFFE5\"\n")
            .document
            .theme
            .overrides
            .is_empty()
    );
}

/// **Review 759 round 2: the dialog-border rule takes back `accent` first, and never `background`.**
/// Review 751's light theme has a dark `accent` (`#0050B0`, 1.37:1 on the window the scrim dims):
/// only `accent` goes, with one line on the board, and the light theme stays. Ablated by putting
/// `background` back as a member of the rule: this goes red, with `background` and the cascade named.
#[test]
fn a_dark_accent_costs_a_light_theme_only_the_accent() {
    let source = "[theme]\nbackground = \"#FFFFFF\"\nforeground = \"#1A1A1A\"\n\
         surface_elevated = \"#F0F0F0\"\nborder_default = \"#767676\"\n\
         border_focused = \"#0050B0\"\naccent = \"#0050B0\"\n";
    let found = reasons(source);
    assert_eq!(found.len(), 1, "one line on the board: {found:?}");
    assert_eq!(found[0].0, "theme.accent");
    match found[0].1 {
        FallbackReason::LowContrast {
            ratio,
            against,
            purpose,
        } => {
            assert_eq!(purpose, ContrastFor::DialogBorder);
            assert_eq!(against, ThemeRole::Background);
            assert_eq!(
                ratio.hundredths(),
                137,
                "#0050B0 on the dimmed white window"
            );
        }
        other => panic!("{other:?}"),
    }
    // The light theme is in force, whole but for the accent.
    let overrides = outcome(source).document.theme.overrides;
    assert_eq!(overrides.len(), 5, "{overrides:?}");
    assert!(!overrides.contains_key(&ThemeRole::Accent));
    for role in [
        ThemeRole::Background,
        ThemeRole::Foreground,
        ThemeRole::SurfaceElevated,
        ThemeRole::BorderDefault,
        ThemeRole::BorderFocused,
    ] {
        assert!(overrides.contains_key(&role), "{role:?} was taken back");
    }
    let palette = Palette::with_overrides(BuiltInTheme::Dark, &overrides);
    for (drawn, surface, purpose) in CONTRAST_RULES {
        assert!(rule_ratio(&palette, drawn, surface, purpose) >= purpose.minimum());
    }
}

/// A dark `accent` with a darker-than-default scrim on the default `background`: only `accent` goes,
/// and the default `accent` then holds the rule (7.13:1 by the reviewer's figure; asserted here as a
/// range, and that the scrim stays in force).
#[test]
fn a_dark_accent_under_a_dark_scrim_takes_back_only_the_accent() {
    let source = "[theme]\naccent = \"#202020\"\nscrim = \"#000000CC\"\n";
    let (setting, purpose, against, hundredths) = only_fallback(source);
    assert_eq!(setting, "theme.accent");
    assert_eq!(purpose, ContrastFor::DialogBorder);
    assert_eq!(against, ThemeRole::Background);
    assert_eq!(
        hundredths, 125,
        "#202020 on the dimmed default window, floored"
    );
    let overrides = outcome(source).document.theme.overrides;
    assert_eq!(overrides.len(), 1);
    assert!(overrides.contains_key(&ThemeRole::Scrim), "the scrim stays");
    let palette = Palette::with_overrides(BuiltInTheme::Dark, &overrides);
    let default_accent = rule_ratio(
        &palette,
        ThemeRole::Accent,
        ThemeRole::Background,
        ContrastFor::DialogBorder,
    );
    assert!(
        (7.0..7.3).contains(&default_accent),
        "the default accent under that scrim: {default_accent}"
    );
}

/// A light `accent` **and** a light scrim: the window the scrim leaves is bright, the light accent
/// is lost on it, and the default `accent` is lost on it too (2.32:1), so both go, `accent` first
/// (the order of the board's lines is the order they were taken back in). **A dark accent under a
/// light scrim is not this case:** it is *more* visible on the brighter window and passes.
#[test]
fn a_light_accent_under_a_light_scrim_takes_back_both_accent_first() {
    let found = reasons("[theme]\naccent = \"#F0F0F0\"\nscrim = \"#FFFFFFE5\"\n");
    let names: Vec<&str> = found.iter().map(|(setting, _)| setting.as_str()).collect();
    assert_eq!(names, ["theme.accent", "theme.scrim"], "{found:?}");
    for (_, reason) in &found {
        match reason {
            FallbackReason::LowContrast { purpose, .. } => {
                assert_eq!(*purpose, ContrastFor::DialogBorder)
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(
        outcome("[theme]\naccent = \"#F0F0F0\"\nscrim = \"#FFFFFFE5\"\n")
            .document
            .theme
            .overrides
            .is_empty()
    );
}

/// **It terminates because of this**: with `accent` and `scrim` at their defaults the rule holds on
/// any `background`, worst at white (3.62:1). Held over every gray, so the argument in
/// `enforce_contrast`'s comment is a measurement and not a sentence.
#[test]
fn the_default_accent_under_the_default_scrim_holds_the_rule_on_any_background() {
    let mut worst = f32::MAX;
    for step in 0..=255u32 {
        let palette = Palette {
            background: grey(step),
            ..Palette::default()
        };
        worst = worst.min(rule_ratio(
            &palette,
            ThemeRole::Accent,
            ThemeRole::Background,
            ContrastFor::DialogBorder,
        ));
    }
    assert!(worst >= MIN_DIALOG_BORDER_CONTRAST, "{worst}");
    assert!(
        ((worst * 100.0).round() as i32) == 362,
        "worst case {worst}"
    );
}

/// `accent` is **not** measured against the two surfaces (the book's *"accent and border_default
/// are decoration"*, narrowed by this slice to one pair): the only rule with `accent` in it is the
/// dimmed window. Ablated by adding `accent` against `background` or `surface_elevated` as a rule.
#[test]
fn accent_is_measured_on_exactly_one_pair_the_window_as_the_scrim_dims_it() {
    let rules_on_accent: Vec<_> = CONTRAST_RULES
        .iter()
        .filter(|(drawn, _, _)| *drawn == ThemeRole::Accent)
        .collect();
    assert_eq!(
        rules_on_accent,
        vec![&(
            ThemeRole::Accent,
            ThemeRole::Background,
            ContrastFor::DialogBorder
        )],
        "accent is measured on exactly one pair, and it is the dimmed window"
    );
}
