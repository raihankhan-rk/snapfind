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

- No network access, telemetry or install scripts. The only long-running
  process is the optional, visible menu bar app that holds the shortcut.
- The Finder extension runs in Apple's app sandbox with no extra
  entitlements; it can only open a `snapfind://` link. The search panel
  treats that link as untrusted input (it only selects a starting folder).
- Nothing is injected into Finder and System Integrity Protection stays on.
- The keyboard shortcut uses `RegisterEventHotKey`, which only reports that
  one combination: no Accessibility or Input Monitoring permission, no
  access to other keystrokes. Its only extra entitlement is Apple Events,
  used for one read-only question to Finder (the front window's folder).
- No `unsafe` Rust; one dependency (`lexopt`).
- The folder scan never follows symlinks and never enters app bundles or
  other packages.
- External programs (`mdfind`, `open`, `defaults`, `killall`) are run by
  absolute path, without a shell, with user input passed as single arguments.
- Search text is escaped before it is placed in a Spotlight query.
- Release binaries are built in GitHub Actions and published with SHA-256
  checksums and build provenance attestations.

Reports about any of these guarantees not holding are especially welcome.
