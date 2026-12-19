# Maintenance

## Coding style

Follow [AGENTS.md](../AGENTS.md) at the repository root:

- Use `lowercase_with_underscores` names.
- Use 4 spaces, never tabs.
- Keep `#![forbid(unsafe_code)]` on the library and every binary.
- Use `std` only; do not add crates or build scripts.

## Formatting and lints

`Cargo.toml` denies the Clippy lints `unwrap_used`, `expect_used`, and `indexing_slicing`. Tests may locally allow them where ported assertions index fixed arrays.

```bash
cargo fmt
cargo clippy --all-targets
```

Keep library code free of `unwrap()`, `expect()`, and unchecked indexing on input-derived data. Return errors instead.

## Documentation

Update `docs/` in the same change as a public rule, CLI flag, diagnostic format, or ABI change. Keep examples runnable from the repository root and use paths that match the current source tree.
