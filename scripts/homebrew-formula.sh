#!/usr/bin/env bash
# Prints the Homebrew formula for a released version, with the real sha256 of
# the GitHub source tarball. Usage: scripts/homebrew-formula.sh 0.1.0
set -euo pipefail

version="${1:?usage: $0 <version, e.g. 0.1.0>}"
repo="raihankhan-rk/snapfind"
url="https://github.com/${repo}/archive/refs/tags/v${version}.tar.gz"

sha=$(curl -fsSL "$url" | shasum -a 256 | cut -d' ' -f1)
template="$(dirname "$0")/../packaging/homebrew/snapfind.rb"

sed -e "s|archive/refs/tags/v[0-9][^\"]*\.tar\.gz|archive/refs/tags/v${version}.tar.gz|" \
    -e "s|sha256 \"[0-9a-f]\{64\}\"|sha256 \"${sha}\"|" \
    "$template"
