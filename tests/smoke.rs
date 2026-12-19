#![allow(clippy::expect_used, clippy::unwrap_used)]

#[test]
fn version_matches_cargo_manifest() {
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
    )
    .expect("Cargo.toml must be readable");
    assert!(!tracey::VERSION.is_empty());
    assert!(manifest.contains(&format!("version = \"{}\"", tracey::VERSION)));
}
