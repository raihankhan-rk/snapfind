# Security Policy

snapfind runs on people's own Macs, so we take security reports seriously.

## Supported versions

Only the latest release receives security fixes.

## Reporting a vulnerability

Please **do not open a public issue**. Instead, use GitHub's private
vulnerability reporting: go to the repository's **Security** tab and choose
**Report a vulnerability**.

Please include the version (`snapfind --version`), your macOS version, and
steps to reproduce. You can expect an acknowledgement within 7 days. Once a
fix is released we will credit you in the release notes unless you prefer
otherwise.

## Scope and design

snapfind is designed to have a small attack surface:

- No network access, telemetry, daemons or install scripts.
- No `unsafe` Rust; one dependency (`lexopt`).
- External programs (`mdfind`, `open`, `defaults`, `killall`) are run by
  absolute path, without a shell, with user input passed as single arguments.
- Search text is escaped before it is placed in a Spotlight query.
- Release binaries are built in GitHub Actions and published with SHA-256
  checksums and build provenance attestations.

Reports about any of these guarantees not holding are especially welcome.
