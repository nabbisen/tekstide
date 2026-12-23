//! RFC-083 T2, review 761: `[theme] base`. The built-in theme the eight color keys sit over; the
//! guard measuring at that theme's minimums; and what the board is told (the theme whose color
//! stands, never the word that was written).

use crate::config::{
    BuiltInTheme, ContrastFor, FallbackReason, Palette, SettingFallback, ThemeRole,
    parse_and_validate,
};

fn outcome(source: &str) -> crate::config::ConfigLoadOutcome {
    parse_and_validate(source).expect("a bad appearance value is a fallback, not a refusal")
}

/// `(setting, theme the fallback names, reason)` for every fallback, in the order reported.
fn fallbacks(source: &str) -> Vec<SettingFallback> {
    outcome(source).fallbacks
}

fn palette_of(source: &str) -> Palette {
    let document = outcome(source).document;
    Palette::with_overrides(document.theme.base, &document.theme.overrides)
}

// --- the key itself --------------------------------------------------------------------------

#[test]
fn the_three_names_are_parsed_and_absent_gives_dark() {
    for theme in BuiltInTheme::ALL {
        let source = format!("[theme]\nbase = \"{}\"\n", theme.config_name());
        let found = outcome(&source);
        assert_eq!(found.document.theme.base, theme, "{source}");
        assert!(
            found.fallbacks.is_empty(),
            "{source}: {:?}",
            found.fallbacks
        );
        assert!(found.warnings.is_empty(), "base is not an unknown key");
    }
    assert_eq!(outcome("").document.theme.base, BuiltInTheme::Dark);
    assert_eq!(
        outcome("[theme]\nforeground = \"#EEEEEE\"\n")
            .document
            .theme
            .base,
        BuiltInTheme::Dark,
        "a [theme] without base is dark"
    );
}

/// Another word, another case, `"system"` (until T4), a number: each is refused with its own reason,
/// dark is in force, and the fallback carries nothing the user wrote.
#[test]
fn a_refused_base_leaves_dark_in_force_with_the_one_reason() {
    for written in [
        "\"Light\"",
        "\"LIGHT\"",
        "\"High-Contrast\"",
        "\"high_contrast\"",
        "\"system\"",
        "\"solarized\"",
        "\"\"",
        "3",
        "3.5",
        "true",
        "[\"light\"]",
    ] {
        let source = format!("[theme]\nbase = {written}\n");
        let found = outcome(&source);
        assert_eq!(
            found.document.theme.base,
            BuiltInTheme::Dark,
            "{written} leaves dark in force"
        );
        assert_eq!(
            found.fallbacks,
            vec![SettingFallback {
                theme: None,
                setting: "theme.base".to_owned(),
                reason: FallbackReason::ThemeBaseUnknown,
            }],
            "{written}: one fallback, the existing head (its default stands), the new reason"
        );
        assert!(found.warnings.is_empty(), "{written}: not an unknown key");
    }
}

#[test]
fn a_refused_base_does_not_stop_the_colors_applying_over_dark() {
    let source = "[theme]\nbase = \"Light\"\nforeground = \"#FFFFFF\"\naccent = \"#FF8800\"\n";
    let found = outcome(source);
    assert_eq!(found.document.theme.base, BuiltInTheme::Dark);
    assert!(
        found.fallbacks.iter().any(|f| f.setting == "theme.base"),
        "{:?}",
        found.fallbacks
    );
    assert_eq!(
        found.document.theme.overrides.len(),
        2,
        "both colors are valid over dark"
    );
}

// --- the colors sit over the chosen theme -------------------------------------------------------

/// Under `base = "light"`, a white `foreground` is taken back to **light's** foreground, not dark's,
/// and the fallback names `light`.
#[test]
fn a_taken_back_color_falls_back_to_the_chosen_themes_own_value() {
    let source = "[theme]\nbase = \"light\"\nforeground = \"#FFFFFF\"\n";
    let found = outcome(source);
    assert!(found.document.theme.overrides.is_empty(), "taken back");
    let named: Vec<(&str, Option<BuiltInTheme>)> = found
        .fallbacks
        .iter()
        .map(|f| (f.setting.as_str(), f.theme))
        .collect();
    assert_eq!(named, [("theme.foreground", Some(BuiltInTheme::Light))]);
    assert!(matches!(
        found.fallbacks[0].reason,
        FallbackReason::LowContrast {
            purpose: ContrastFor::Text,
            ..
        }
    ));
    let palette = palette_of(source);
    assert_eq!(palette.foreground, BuiltInTheme::Light.palette().foreground);
    assert_ne!(
        palette.foreground,
        BuiltInTheme::Dark.palette().foreground,
        "not dark's"
    );
}

/// A color that is refused for its spelling names the theme too, and so does a number where a color
/// belongs: every refusal of the eight color keys says whose color stands.
#[test]
fn every_refusal_of_a_color_key_names_the_theme_and_no_other_setting_does() {
    for base in BuiltInTheme::ALL {
        let source = format!(
            "[theme]\nbase = \"{}\"\nbackground = \"red\"\nforeground = 7\n\
             accent = \"#10101099\"\n[font]\nbody_size = 99\n[terminal]\nscrollback_lines = \"many\"\n",
            base.config_name()
        );
        for fallback in fallbacks(&source) {
            if fallback.setting.starts_with("theme.") {
                assert_eq!(
                    fallback.theme,
                    Some(base),
                    "{}: {}",
                    base.config_name(),
                    fallback.setting
                );
            } else {
                assert_eq!(
                    fallback.theme, None,
                    "{}: its default stands",
                    fallback.setting
                );
            }
        }
    }
    // The scrim reduced to its cap is reduced, not refused: nothing stands in its place.
    let reduced = fallbacks("[theme]\nbase = \"light\"\nscrim = \"#000000FF\"\n");
    assert_eq!(reduced.len(), 1);
    assert_eq!(reduced[0].reason, FallbackReason::ScrimTooOpaque);
    assert_eq!(reduced[0].theme, None);
}

/// A color you did not set is measured at the chosen theme's value: `surface_elevated` `#1A1A1A` is
/// fine against dark's foreground and fails against light's, which was not set.
#[test]
fn a_color_you_did_not_set_is_measured_at_the_chosen_themes_value() {
    let under_dark = outcome("[theme]\nsurface_elevated = \"#1A1A1A\"\n");
    assert!(
        under_dark.fallbacks.is_empty(),
        "{:?}",
        under_dark.fallbacks
    );

    let under_light = outcome("[theme]\nbase = \"light\"\nsurface_elevated = \"#1A1A1A\"\n");
    assert_eq!(
        under_light.fallbacks.len(),
        1,
        "{:?}",
        under_light.fallbacks
    );
    let only = &under_light.fallbacks[0];
    assert_eq!(only.setting, "theme.surface_elevated");
    assert_eq!(only.theme, Some(BuiltInTheme::Light));
    match only.reason {
        FallbackReason::LowContrast {
            against, purpose, ..
        } => {
            assert_eq!(against, ThemeRole::Foreground, "light's, which was not set");
            assert_eq!(purpose, ContrastFor::Text);
        }
        other => panic!("{other:?}"),
    }
    assert!(under_light.document.theme.overrides.is_empty());
}

// --- the minimums are the theme's ---------------------------------------------------------------

/// `#8A8A8A` is 6.08:1 on black: over 4.5, under 7. Held to 7 under high contrast, it is taken back
/// with the high-contrast sentence's data; under dark with a black `background` it is kept.
#[test]
fn the_high_contrast_minimums_reach_your_colors() {
    let source = "[theme]\nbase = \"high-contrast\"\nforeground = \"#8A8A8A\"\n";
    let found = outcome(source);
    assert!(found.document.theme.overrides.is_empty(), "taken back");
    assert_eq!(found.fallbacks.len(), 1, "{:?}", found.fallbacks);
    let only = &found.fallbacks[0];
    assert_eq!(only.setting, "theme.foreground");
    assert_eq!(only.theme, Some(BuiltInTheme::HighContrast));
    match only.reason {
        FallbackReason::LowContrast {
            ratio,
            against,
            purpose,
        } => {
            assert_eq!(purpose, ContrastFor::Text);
            assert_eq!(against, ThemeRole::Background);
            assert_eq!(ratio.hundredths(), 608, "about 6.08:1 on black");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        palette_of(source).foreground,
        BuiltInTheme::HighContrast.palette().foreground,
        "high contrast's own white stands"
    );

    let under_dark = outcome("[theme]\nbackground = \"#000000\"\nforeground = \"#8A8A8A\"\n");
    assert!(
        under_dark.fallbacks.is_empty(),
        "kept under dark: {:?}",
        under_dark.fallbacks
    );
    assert_eq!(under_dark.document.theme.overrides.len(), 2);
}

/// Each of the other three rules is 4.5 under high contrast, where dark and light hold 3: a gray that
/// is 4.24:1 on black is kept under dark and taken back under high contrast, for the focus border, a
/// scrollbar's handle and a dialog's border.
#[test]
fn the_high_contrast_minimum_for_the_other_three_rules_is_4_5() {
    for (key, role, purpose) in [
        (
            "border_focused",
            ThemeRole::BorderFocused,
            ContrastFor::FocusIndicator,
        ),
        (
            "scrollbar_handle",
            ThemeRole::ScrollbarHandle,
            ContrastFor::ScrollbarHandle,
        ),
        ("accent", ThemeRole::Accent, ContrastFor::DialogBorder),
    ] {
        let under_dark = outcome(&format!("[theme]\n{key} = \"#707070\"\n"));
        assert!(
            under_dark.fallbacks.is_empty(),
            "{key} under dark: {:?}",
            under_dark.fallbacks
        );
        assert!(under_dark.document.theme.overrides.contains_key(&role));

        let under_contrast = outcome(&format!(
            "[theme]\nbase = \"high-contrast\"\n{key} = \"#707070\"\n"
        ));
        assert!(
            !under_contrast.document.theme.overrides.contains_key(&role),
            "{key} under high contrast is taken back"
        );
        assert_eq!(under_contrast.fallbacks.len(), 1, "{key}");
        let only = &under_contrast.fallbacks[0];
        assert_eq!(only.setting, format!("theme.{key}"));
        assert_eq!(only.theme, Some(BuiltInTheme::HighContrast));
        match only.reason {
            FallbackReason::LowContrast { purpose: found, .. } => assert_eq!(found, purpose),
            other => panic!("{key}: {other:?}"),
        }
    }
}

/// Review 759's order is unchanged under every base: the dialog border takes back `accent` first, and
/// `scrim` only when the rule still fails with the theme's own `accent`.
#[test]
fn the_dialog_border_takes_back_accent_first_under_every_base() {
    for base in BuiltInTheme::ALL {
        let source = format!(
            "[theme]\nbase = \"{}\"\naccent = \"#000000\"\n",
            base.config_name()
        );
        let found = outcome(&source);
        let named: Vec<&str> = found.fallbacks.iter().map(|f| f.setting.as_str()).collect();
        // Light's pale window keeps a dark accent invisible; dark's and high contrast's dark windows
        // do too once the scrim darkens them further. Whatever is taken back, accent goes first.
        assert_eq!(
            named.first(),
            Some(&"theme.accent"),
            "{}",
            base.config_name()
        );
        assert!(!named.contains(&"theme.background"), "never background");
    }
}
