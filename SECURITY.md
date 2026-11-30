# Security

## Reporting a problem

Please report security problems privately, not in a public issue: use
**[Report a vulnerability](https://github.com/bca3244/rusty-popper/security/advisories/new)**
on the repository's Security tab (GitHub's private vulnerability reporting).
Say what's affected, how to reproduce it, and which version you tried.

This is a hobby project, so replies are best-effort, but security reports
come first. Fixes ship as a normal release, which the in-app updater offers.

## What's in scope

- **The phone remote**: the small web server Rusty Popper runs on your
  network when you turn it on (port 8642 by default)
- **The updater**: how releases are found, downloaded, checked and installed
- **The installer** and the startup / firewall scripts
- **The release builds** themselves

The phone remote is meant for a home network only. Its PIN keeps guests
out but isn't encryption, and the port should never be forwarded from a
router; reports that need either of those are still welcome, but expected.

## Supported versions

Only the latest release gets fixes.
