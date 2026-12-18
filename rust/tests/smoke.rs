#![allow(clippy::expect_used)]

#[test]
fn version_matches_etc_version() {
    let expected = std::fs::read_to_string("../etc/version")
        .expect("etc/version must be readable")
        .trim()
        .to_string();
    assert!(!tracey::VERSION.is_empty());
    assert_eq!(tracey::VERSION, expected);
}
