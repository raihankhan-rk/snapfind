# Contributing to snapfind

Thanks for helping! snapfind aims to stay small, fast and easy to audit, so
please keep these in mind:

- **No new dependencies** without discussion in an issue first. Every crate
  we add is code that runs on users' Macs.
- **No `unsafe`.** It is forbidden at the crate level.
- **No network access, telemetry or background processes.** Ever.
- Run external programs by absolute path with `std::process::Command`, never
  through a shell.

## Development

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
```

The macOS app lives in `macos/` (Swift, AppKit, no third-party code) and is
built by `macos/build.sh` with only the Command Line Tools. Keep the
extension minimal and sandboxed; searching belongs in the Rust CLI.

Spotlight-dependent behaviour cannot run in CI (the index is usually disabled
on runners), so keep logic in pure, unit-tested functions (`src/query.rs`,
`src/rank.rs`) and keep the code that calls macOS thin.

## Pull requests

- Keep each PR focused on one change and describe what and why.
- Add or update tests for behaviour changes.
- Add a line to `CHANGELOG.md` under "Unreleased".

By contributing you agree that your contributions are dual licensed under
MIT OR Apache-2.0, as described in the README, and that you will follow our
[Code of Conduct](CODE_OF_CONDUCT.md).
