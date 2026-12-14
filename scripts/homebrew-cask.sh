#!/usr/bin/env bash
# Prints the Homebrew cask for a released version, with the real sha256 of
# the release's SnapFind zip. Usage: scripts/homebrew-cask.sh 0.1.0
set -euo pipefail

version="${1:?usage: $0 <version, e.g. 0.1.0>}"
url="https://github.com/raihankhan-rk/snapfind/releases/download/v${version}/SnapFind-v${version}.zip"

sha=$(curl -fsSL "$url" | shasum -a 256 | cut -d' ' -f1)
template="$(dirname "$0")/../packaging/homebrew/snapfind-cask.rb"

sed -e "s|^  version \".*\"|  version \"${version}\"|" \
    -e "s|sha256 \"[0-9a-f]\{64\}\"|sha256 \"${sha}\"|" \
    "$template"
