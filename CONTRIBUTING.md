# Contributing to Tracey

Thanks for helping improve Tracey. This guide covers the practical workflow;
[AGENTS.md](AGENTS.md) holds the hard rules and [AI.md](AI.md) covers
AI-assisted contributions. By participating you agree to the
[Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Read [README.md](README.md) for what the compiler does today.
- Read [AGENTS.md](AGENTS.md) if you will change source code.
- Read [docs/maintenance.md](docs/maintenance.md) for style and documentation
  expectations.
- Check open issues and discussions so we do not duplicate work.

## Requirements

- A Rust toolchain with edition 2024 support (Rust 1.85 or later).
- Python 3 if you run the end-to-end suite.
- An AArch64 Linux host (or emulation) if you want to execute compiled
  programs; otherwise the runner compiles but skips execution.

## Getting set up

```bash
git clone https://github.com/uocazizah/Tracey.git
cd Tracey
cargo build --all-targets
cargo test
```

## Required checks

Run these before opening a pull request:

```bash
cargo fmt --check
cargo build --all-targets
cargo clippy --all-targets -- -D warnings
cargo test
bash tests/run.sh target/debug/traceyc
```

CI runs the same checks plus a smoke test. Do not claim a check passed
without the output to back it up.

## Making a change

1. Open an issue for anything larger than a small fix, so design can be agreed
   before code is written.
2. Create a branch from `master`.
3. Make the smallest coherent change. One logical change per commit.
4. Add or update tests in the same change as the behavior. End-to-end cases
   live in `tests/case_XX.trc` with a header comment.
5. Update `docs/` when a public rule, CLI flag, diagnostic, or ABI changes.
6. Commit in English using Conventional Commits (`fix:`, `feat:`, `docs:`,
   `chore:`, `test:`, `refactor:`).
7. Open a pull request using the template and fill in the test plan with real
   results.

## What we look for in review

- Correctness and safety come before cleverness.
- No `unsafe`, no external crates, no build script, no new targets.
- Errors instead of panics on untrusted input.
- Diagnostics go through the shared diagnostic engine.
- Documentation describes behavior that actually exists.
- Tests must not be weakened to make a change pass.

## Reporting bugs and requesting features

Use the issue forms:

- **Bug report** for incorrect compilation, diagnostics, or crashes.
- **Feature request** for language, CLI, or tooling proposals.

Questions and open-ended ideas belong in Discussions. Security problems must
be reported privately per [SECURITY.md](SECURITY.md), never in a public issue.

## Accessibility

Tracey welcomes contributors and users regardless of disability, assistive
technology, or communication style. When you contribute:

- Describe bugs in plain language and say which assistive technology, if any,
  you used.
- Give images and diagrams meaningful alt text; avoid conveying information by
  color alone.
- Keep terminal output and error messages readable by screen readers: no
  decorative ASCII art in diagnostics, no reliance on cursor movement.
- Write documentation with clear headings, short paragraphs, and descriptive
  link text.
- If a tool or workflow is a barrier for you, tell the maintainers — we will
  look for a reasonable alternative rather than turn you away.

See also the Accessibility section of the
[Code of Conduct](CODE_OF_CONDUCT.md#accessibility).

## Contact

- Maintainer: Uoc Azizah <uocazizah.maintainer@gmail.com>
- Security: see [SECURITY.md](SECURITY.md)
