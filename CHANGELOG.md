# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and this project
uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Parallel folder scan (standard library only): folder searches no longer
  depend on Spotlight, and whole-Mac searches fall back to it when the
  Spotlight index returns nothing.

- `snapfind <words>`: name search over the Spotlight index with noise
  filtering and ranking.
- Filters: `--in`, `--kind`, `--ext`, `--content`, `--all`, `--limit`.
- Finder integration: `--open` (reveal best match) and `--finder` (results
  in a Finder window).
- `snapfind tune`: show, apply or revert Finder's default search scope.
- SnapFind.app: a Finder extension (toolbar button and "Search Here with
  SnapFind" right-click item) and a search-as-you-type panel, built with
  `macos/build.sh`.
- `snapfind finder install | uninstall | status` to switch the Finder
  extension on and off.
- Global shortcut (⇧⌘Space, configurable) that searches the folder in the
  front Finder window, with a menu bar icon and open-at-login; skip with
  `finder install --no-hotkey`.
- Redesigned search panel: Spotlight-style bar that grows with results,
  highlighted matches, modification dates, Quick Look (⌘Y), Tab to switch
  scope, copy path, drag and drop, and clear empty and permission states.
- Homebrew cask template, and app signing/notarization in the release
  workflow.
