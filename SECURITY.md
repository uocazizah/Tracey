# Security Policy

Tracey is an experimental bootstrap compiler and not yet a production-grade
toolchain. Even so, it parses untrusted source files, object files, and linker
inputs, so security reports are taken seriously.

## Supported versions

Tracey is developed on the `master` branch. Only the latest commit on `master`
is supported. There are no tagged releases or backported fixes at this stage.

## Reporting a vulnerability

Please **do not open a public issue** for a security problem. Report it
privately:

- Email: <uoctamika.codeberg.org@gmail.com>
- Discord: `uoctamika`

Include, where possible:

- the Tracey version or commit hash (`traceyc --version`, or `git rev-parse HEAD`);
- a minimal `.trc` input, object file, or command line that triggers the problem;
- the observed behavior and the expected behavior;
- the host architecture and how the binaries were built.

Do not include secrets, private keys, or third-party confidential data in the
report.

## What to expect

- Acknowledgement of the report as soon as practical.
- An assessment of scope and severity, and a coordinated disclosure timeline.
- Credit in the fix commit or release notes if you want it.

Please give maintainers reasonable time to fix the issue before public
disclosure.

## In scope

- Panics, aborts, or hangs on malformed source, object, or archive input.
- Out-of-bounds reads or writes, or integer overflow that causes memory
  corruption.
- Incorrect ELF output that could cause code execution beyond the requested
  program.
- Path traversal or unsafe file writes through compiler options such as `-o`
  and `-I`.
- Failures of the input validation guarantees described in `AGENTS.md`.

## Out of scope

- Compiling malicious programs and running the resulting AArch64 binary; the
  compiler is not a sandbox.
- Denial of service from intentionally pathological but small inputs that only
  consume ordinary compiler time.
- Missing hardening in the host Rust toolchain, the operating system, or QEMU.
- Vulnerabilities in third-party dependencies. The project has no external
  crates; report those upstream instead.

## Hardening already in place

- `#![forbid(unsafe_code)]` on the library and every driver.
- Zero external dependencies; `std` only.
- Denied Clippy lints: `unwrap_used`, `expect_used`, `indexing_slicing`.
- Bounded input sizes, checked arithmetic in codegen and the linker, and safe
  output-path checks.
- Atomic `O_NOFOLLOW` source opens on Unix hosts.
