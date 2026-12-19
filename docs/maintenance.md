# Maintenance

## Coding style

All Rust code follows `AGENTS.md` at the repository root:

- `lowercase_with_underscores` for identifiers.
- 4 spaces, no tabs.
- `#![forbid(unsafe_code)]` on the library and all binaries.
- No external crates; `std` only.

## Formatting and lints

Cargo Clippy enforces the project lint policy defined in `rust/Cargo.toml`:
`unwrap_used`, `expect_used`, and `indexing_slicing` are denied. Tests may
locally allow them where ported assertions index fixed arrays. Run:

```bash
cd rust
cargo clippy --all-targets
```

Format touched Rust files with `cargo fmt` when rustfmt is available.

## Documentation

Keep `docs/` in sync with code changes. When a public rule changes,
update the relevant doc in the same change.
