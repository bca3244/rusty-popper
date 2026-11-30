# Contributing

Bug reports, fixes and small improvements are welcome. For anything bigger,
please open an issue first so we can agree on it before you spend time on it.

## Scope

Rusty Popper replaces PinUP Popper's menu (`PinUpMenu.exe`) and nothing more.
It reads Popper's setup and leaves the rest to the tools that already do it
well, so features that belong in VPin Studio or Popper's own setup (media
management, table editing, high scores, DOF configuration, backups) are out
of scope. Smaller and faster beats more options.

## Building

Windows only, with Rust stable and the MSVC toolchain:

```
cargo build -p rusty-popper
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

At run time it needs `libmpv-2.dll` (from a release zip) next to the exe, or
pass `--mpv PATH`. `rusty-popper --dry-run` checks your setup without opening
windows; the README's *Building from source* section lists the other options. All output goes to
`rusty-popper.log` next to the exe.

CI runs the build, tests and clippy on every pull request; please make sure
they pass. Keep the existing style: plain names, short comments that say why,
and user-facing text in plain words.

## Releases

Releases are cut by pushing a `vX.Y.Z` tag that matches the version in
`Cargo.toml` and has a `## [X.Y.Z]` section in `CHANGELOG.md`. The
[Release workflow](.github/workflows/release.yml) builds the zip and the
installer, and publishes them.

## Licence

By contributing you agree that your contributions are licensed under the
project's terms: MIT OR Apache-2.0, at the user's option.
