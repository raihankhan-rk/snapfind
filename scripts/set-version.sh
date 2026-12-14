#!/usr/bin/env bash
# Sets one version everywhere it appears (Cargo.toml, Cargo.lock, npm
# packages, Homebrew template). Usage: scripts/set-version.sh 0.2.0
set -euo pipefail

version="${1:?usage: $0 <version, e.g. 0.2.0>}"
if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "not a semver version: $version" >&2
  exit 1
fi
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

# Cargo: only the [package] version line (the first `version =`).
sed -i.bak "1,/^version = /s/^version = \".*\"/version = \"${version}\"/" Cargo.toml && rm Cargo.toml.bak
cargo update --workspace --quiet

# npm: package versions plus the pinned optionalDependencies.
for f in npm/*/package.json; do
  node -e '
    const fs = require("fs");
    const [file, v] = process.argv.slice(1);
    const pkg = JSON.parse(fs.readFileSync(file, "utf8"));
    pkg.version = v;
    for (const dep of Object.keys(pkg.optionalDependencies || {})) pkg.optionalDependencies[dep] = v;
    fs.writeFileSync(file, JSON.stringify(pkg, null, 2) + "\n");
  ' "$f" "$version"
done

sed -i.bak "s|archive/refs/tags/v[0-9][^\"]*\.tar\.gz|archive/refs/tags/v${version}.tar.gz|" packaging/homebrew/snapfind.rb
rm packaging/homebrew/snapfind.rb.bak
sed -i.bak "s|^  version \".*\"|  version \"${version}\"|" packaging/homebrew/snapfind-cask.rb
rm packaging/homebrew/snapfind-cask.rb.bak

echo "Set version to ${version}. Review with: git diff"
