# AI.md

## AI-assisted development

Tracey explicitly supports AI-assisted development. LLM agents and coding
assistants are welcome to help with:

- reading and explaining the compiler pipeline;
- writing or refactoring Rust code;
- adding tests and end-to-end cases;
- updating documentation;
- triaging diagnostics and small bug fixes.

Agents should read `AGENTS.md` first. `AGENTS.md` defines the hard rules;
this file explains the social and practical expectations around AI work.

## Limitations from third parties

AI-assisted contributions depend on tools and services outside this
project's control. Be aware of these limitations:

- **Model behavior is not deterministic.** The same prompt can produce
  different patches. Do not assume a previous answer still applies.
- **Training data may be stale.** Models can propose APIs, flags, or
  language behavior that do not exist in this repository.
- **Context windows are finite.** Long files and long discussions can be
  silently truncated, causing the agent to miss constraints.
- **Tool access varies.** Some agents cannot run `cargo`, execute AArch64
  binaries, or read the full tree. They may guess instead of verifying.
- **Rate limits, outages, and provider changes** can interrupt work or
  change model behavior without notice.
- **Licensing and provenance** of model output may be unclear. Do not
  paste code from unknown sources without review.
- **Privacy.** Do not send secrets, private keys, or non-public user data
  to external model providers.

These are limitations of the surrounding ecosystem, not of Tracey itself.
The repository cannot guarantee that an AI tool is available, correct, or
safe to use.

## Maintainers must review AI slop

AI output is a draft, not a contribution. Maintainers are responsible for
reviewing every AI-assisted change and must reject "AI slop":

- **Unverified claims.** "Tests pass" without command output is not
  evidence. Run `cargo build`, `cargo test`, `cargo clippy --all-targets`,
  and the end-to-end suite, and show the result.
- **Hallucinated features.** Docs or code that describe behavior the
  compiler does not implement must be removed or corrected.
- **Overbroad rewrites.** Large, unrelated reformatting or refactoring
  makes review impossible. Ask for the smallest coherent change.
- **Plausible but wrong code.** Check ownership, error paths, bounds,
  integer conversions, and ABI assumptions by hand.
- **Test tampering.** Tests must not be weakened to make a patch pass.
- **Generated-file edits.** Patches touching `target/` or unrelated
  lockfiles should be rejected.
- **Unsafe code.** `unsafe` is forbidden; the Cargo Clippy lints in
  `Cargo.toml` must stay clean.
- **Commit noise.** AI-generated commits must still be one logical change
  per commit, in English, following the existing Conventional Commit
  style.

Reviewers should not approve a change merely because it compiles. They
must understand what it does, why it is correct, and what it might break.

## Practical checklist for AI-assisted PRs

- [ ] `AGENTS.md` was followed.
- [ ] The change is minimal and scoped.
- [ ] `cargo build` succeeds.
- [ ] `cargo test` succeeds (or the skip reason is documented).
- [ ] `cargo clippy --all-targets` is clean.
- [ ] Diagnostics are emitted through the shared engine.
- [ ] Docs match actual behavior.
- [ ] No generated files or unrelated churn.
- [ ] New output and documentation are accessible: no color-only signals,
      images have alt text, headings and links are descriptive.
- [ ] The maintainer can explain the change without the model present.
