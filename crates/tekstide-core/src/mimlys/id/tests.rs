use super::*;

const GOOD: &str = "01a2b756-5613-7636-8968-716bcfddc544";

#[test]
fn a_mimlys_id_is_accepted() {
    assert_eq!(MimlysId::parse(GOOD).unwrap().as_str(), GOOD);
}

#[test]
fn anything_else_is_refused() {
    for bad in [
        "",
        "01a2b756",
        // upper case
        "01A2B756-5613-7636-8968-716BCFDDC544",
        // the dashes in the wrong places
        "01a2b7565-613-7636-8968-716bcfddc544",
        // 37 characters, and 35
        "01a2b756-5613-7636-8968-716bcfddc5444",
        "01a2b756-5613-7636-8968-716bcfddc54",
        // not hex
        "01a2b756-5613-7636-8968-716bcfddc54g",
        // an option, a space, a newline, a control character
        "--approval=01a2b756-5613-7636-8968-716bc",
        " 1a2b756-5613-7636-8968-716bcfddc544",
        "01a2b756-5613-7636-8968-716bcfddc54\n",
        "01a2b756-5613-7636-8968-716bcfddc54\u{1b}",
        // non-ASCII digits (full-width) of the right character count
        "０1a2b756-5613-7636-8968-716bcfddc544",
    ] {
        assert!(MimlysId::parse(bad).is_none(), "{bad:?} must be refused");
    }
}
