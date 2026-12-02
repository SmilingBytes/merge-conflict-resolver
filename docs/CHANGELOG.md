# Changelog

All notable changes to mcr. Versions follow [semantic versioning](https://semver.org).
The release workflow uses the section of the tagged version as the GitHub release notes.

## [0.1.0] - 2026-12-02

First release.

### Features

- Three-pane merge view: incoming branch, merged result and your branch, scrolling together on one cursor row.
- Resolve conflicts hunk by hunk (`s`, `t`, `b`, `d`), line by line (`space`, `x`), or in `$EDITOR` (`e`), with full undo / redo.
- Works for merges, rebases and cherry-picks in progress (`mcr`), can start a merge itself (`mcr merge <branch>`), and runs as a `git mergetool` on plain files (`mcr file`).
- Saved progress is resumed when mcr is reopened in the same merge.
- Tree-sitter syntax highlighting for Python, Rust, JavaScript / JSX, TypeScript / TSX, Go, JSON, TOML, YAML, Markdown, Bash, HTML and CSS.
- Themes: Tokyo Night (default, Storm, Day) and Material dark / light, plus custom theme files.
- File tree sidebar listing every conflicted file with its open hunks.
- Repo-wide conflict progress bar (`ui.progress`).
- Line blame tooltip for both sides of the cursor row (`g b`).
- Configurable keys (including multi-key sequences), layout and icons (Nerd Font, Unicode or ASCII).

### Install

- Prebuilt binaries for Linux (x64, ARM64), macOS (Intel, Apple Silicon) and Windows (x64).
- One-line installers: `install.sh` (Linux / macOS) and `install.ps1` (Windows).
- `.deb` packages for Debian / Ubuntu.
- mise: `mise use -g github:SmilingBytes/merge-conflict-resolver`.
