# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.3.1] - 2026-12-30

### Changed

- The Nix build hashes only the crate sources (`Cargo.toml`, `Cargo.lock`,
  `build.rs`, `src/`), not the whole flake tree. The empty `vendor/md4x`
  submodule directory was hashed differently depending on how the flake was
  fetched, so the path pushed to the caches did not always match the one a
  consumer evaluated.
- flake.lock moves to the 2026-12-30 nixos-unstable (from 2026-04-02): the
  static Linux binaries are built with a current musl and Rust toolchain.
- flake.lock is now updated monthly by CI, and the build reports a nixpkgs
  pin older than 30 days.

## [0.3.0] - 2026-10-10

### Added

- The preview opens with a banner: the command path in the heading color, its
  usage (arguments and flags, `verbose` left out) and its description in bold,
  then a rule. The description is the blockquote under the heading; an alert
  such as `> [!NOTE]` is never mistaken for it.
- Code blocks in the preview are framed, with their language in the top
  border, like `┌ bash ──┐`. Lines too wide for the panel are cut with `…` so
  the frame stays intact.
- Code blocks are syntax highlighted (bash, sh, zsh, js, python, lua, ruby,
  php, batch). Other languages stay uncolored.
- `examples/langs.md`, a sample maskfile with one task per language mask can
  run.
- A `release` task at the top of `examples/maskfile.md` that shows every
  element the preview renders in one screen.
- Prebuilt binaries on each GitHub release: static Linux x86_64 and aarch64
  (any distribution), macOS Apple Silicon and Intel. The README explains the
  one-line install.

### Changed

- The Nix package for Linux is a static musl binary: its runtime closure is the
  binary alone (5.6 MiB instead of 51.5 MiB). Its store path name now ends with
  `-static-x86_64-unknown-linux-musl`. macOS is unchanged.
- Code in the preview uses the terminal's default color instead of gray.
- md4x is pinned to v0.0.26, its last release written in C.

### Removed

- `cargo install maski` from the README: the crate is not published on
  crates.io.

### Fixed

- Links in the preview no longer show stray characters around their text:
  md4x wraps them in OSC 8 hyperlink sequences that skim cannot display.
- With the preview above or below the list (`--preview down`, the default, or
  `up`), a short list no longer leaves a blank gap: the preview takes every row
  the list does not need, and a long list still gets half the screen.

## [0.2.0] - 2026-08-02

### Added

- Arguments are forwarded to `mask`, so `maski` is a drop-in replacement:
  `maski build --release` runs `mask build --release`, `maski help` runs
  `mask help`.
- Naming a command that only holds subcommands (no script of its own) opens the
  TUI at that level — `maski db` browses `db > migrate, seed`. `←` / `Esc` walk
  back up to the root as usual.
- `examples/maskfile.md`, a sample maskfile exercising subcommands, prompted
  arguments, flags, and the markdown features the preview panel renders.

### Changed

- `maski --help` (and the bare `maski help`) now prints `mask --help`, task list
  included, followed by maski's own options — instead of listing maski's flags
  alone.

### Fixed

- Preview no longer collapses the first item of a list nested in a *tight* list
  item onto its parent's line. mask's `**OPTIONS**` blocks are written that way,
  so every maskfile was affected. The bug is in md4x's ANSI renderer; `build.rs`
  patches a copy of it in `OUT_DIR` until the fix lands upstream.

## [0.1.3] - 2026-06-16

### Fixed

- Preview starts with a blank line so skim's scroll indicator, drawn in the
  top-right corner of the panel, no longer overlaps the first line of content.

## [0.1.2] - 2026-06-15

### Fixed

- Section preview now ignores `#` characters inside fenced code blocks. Bash
  comments such as `# 1. step` in a command's script were parsed as level-1
  headings, which cleared the breadcrumb and made the subcommands that followed
  lose their parent prefix — e.g. a `vm > rebuild` section overwrote the
  top-level `rebuild`, so the preview showed the wrong command. The section
  extractor is now fence-aware.

### Changed

- Nix packaging vendors dependencies from `Cargo.lock` (`cargoLock.lockFile`)
  instead of a hardcoded `cargoHash`, so the build no longer breaks on every
  version bump.

## [0.1.1] - 2026-04-14

### Added

- Nix flake (`flake.nix`) and install instructions.
- Cachix CI workflow for prebuilt binaries.
- MIT LICENSE.

### Fixed

- Remove stale git submodule directory before copying the md4x input.
- Force Node.js 24 in GitHub Actions.

## [0.1.0] - 2026-04-11

### Added

- Interactive TUI for `mask` taskfiles, driven by `mask --introspect`.
- Full maskfile section preview rendered to ANSI via the bundled md4x C library.
- Hierarchical navigation of subcommands with skim.
- README with screenshot.

[0.3.1]: https://github.com/ManUtopiK/maski/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/ManUtopiK/maski/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/ManUtopiK/maski/compare/v0.1.3...v0.2.0
[0.1.3]: https://github.com/ManUtopiK/maski/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/ManUtopiK/maski/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/ManUtopiK/maski/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/ManUtopiK/maski/releases/tag/v0.1.0
