## Summary

<!-- What does this change do, and why? Keep it to a few sentences. -->

## Related issues

<!-- e.g. Closes #12, Relates to #34. Write "None" if there is no issue. -->

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Refactor or cleanup (no behavior change)
- [ ] Documentation
- [ ] Build, CI, or tooling
- [ ] Dependency update

## Test plan

List the commands you ran and their results. Do not paste "tests pass"
without output.

- [ ] `cargo fmt --check`
- [ ] `cargo build --all-targets`
- [ ] `cargo clippy --all-targets -- -D warnings`
- [ ] `cargo test`
- [ ] `bash tests/run.sh target/debug/traceyc`

```text
<!-- Paste the relevant command output here. -->
```

## Documentation

- [ ] No documented behavior changed.
- [ ] `docs/` was updated in this change.
- [ ] `AGENTS.md` was followed (no `unsafe`, no crates, no build script).

## Accessibility

- [ ] New diagnostics or output stay readable by screen readers and do not rely
      on color alone.
- [ ] New images or diagrams have meaningful alt text.
- [ ] Documentation uses clear headings and descriptive link text.

## Checklist

- [ ] The change is one logical commit (or a small, coherent series).
- [ ] Tests were added or updated for new or changed behavior.
- [ ] No generated files or unrelated churn.
- [ ] I can explain this change without an AI tool present.

🤖 This repository follows the [Code of Conduct](https://github.com/uocazizah/Tracey/blob/master/CODE_OF_CONDUCT.md)
and [CONTRIBUTOR.md](https://github.com/uocazizah/Tracey/blob/master/CONTRIBUTOR.md).
