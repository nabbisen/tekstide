use super::*;

fn v(text: &str) -> Option<Version> {
    parse_version_output(text.as_bytes())
}

#[test]
fn the_exact_form_is_read() {
    assert_eq!(
        v("mimlys 0.16.0\n"),
        Some(Version {
            major: 0,
            minor: 16,
            patch: 0
        })
    );
    assert_eq!(v("mimlys 1.9.3\n").unwrap().to_string(), "1.9.3");
}

#[test]
fn anything_but_the_exact_form_is_unreadable() {
    for bad in [
        "mimlys 0.16\n",
        "mimlys 0.16.0",
        "mimlys 0.16.0\n\n",
        "mimlys 0.16.0\r\n",
        "mimlys 0.16.0 (abc)\n",
        "mimlys 0.16.0-rc1\n",
        "mimlys 0.16.0.1\n",
        "mimlys +0.16.0\n",
        "mimlys 0.16.-1\n",
        " mimlys 0.16.0\n",
        "mimlys  0.16.0\n",
        "MIMLYS 0.16.0\n",
        "0.16.0\n",
        "",
        "mimlys 99999999999999999999.0.0\n",
    ] {
        assert_eq!(v(bad), None, "{bad:?} must be unreadable");
    }
    assert_eq!(parse_version_output(&[0xff, 0xfe]), None);
}

#[test]
fn supported_is_from_0_16_0_up_to_but_not_including_2_0_0() {
    for (text, supported) in [
        ("mimlys 0.16.0\n", true),
        ("mimlys 0.16.1\n", true),
        ("mimlys 0.17.0\n", true),
        ("mimlys 1.0.0\n", true),
        ("mimlys 1.9.3\n", true),
        ("mimlys 1.99.99\n", true),
        ("mimlys 0.15.0\n", false),
        ("mimlys 0.15.99\n", false),
        ("mimlys 0.0.1\n", false),
        ("mimlys 2.0.0\n", false),
        ("mimlys 2.0.1\n", false),
        ("mimlys 10.0.0\n", false),
    ] {
        assert_eq!(v(text).unwrap().is_supported(), supported, "{text:?}");
    }
}
