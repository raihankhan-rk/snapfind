# snapfind

**Blazing-fast, smarter file search for macOS.**

Finder search is slow because, by default, it searches *everything on your
Mac*, names **and** contents, and then shows you `node_modules`, caches and
app internals in no useful order. snapfind fixes that two ways:

1. **`snapfind <words>`**: a tiny CLI that asks the same Spotlight index Finder
   uses, matches file *names*, hides the noise, and ranks results so the file
   you meant is first. Typical searches finish in well under 100 ms.
2. **`snapfind tune --apply`**: flips one Finder setting so the search box in
   every Finder window searches the *current folder* by default instead of
   "This Mac". Fully reversible with `snapfind tune --revert`.

```console
$ snapfind diversion
/Users/you/Documents/Diversion Plan.pdf
/Users/you/Desktop/diversion-notes.md

$ snapfind q3 report -k pdf          # every word must match, any order
$ snapfind invoice -i ~/Documents -c # also look inside files
$ snapfind budget -f                 # show the results in a Finder window
$ snapfind budget -o                 # reveal the best match in Finder
```

> **Status:** early development (v0.x). Interfaces may change.

## Install

macOS 11 or later, Apple silicon or Intel.

```sh
# Homebrew
brew install raihankhan-rk/tap/snapfind

# npm (prebuilt binary, no install scripts)
npm install -g snapfind

# Cargo (build from source)
cargo install snapfind --locked
```

> These channels go live with the first public release.

## Usage

```
snapfind [OPTIONS] <QUERY>...
snapfind tune [--apply | --revert] [--restart-finder]

-i, --in <DIR>     Only search inside DIR (repeatable). Default: this Mac
-k, --kind <KIND>  folder, image, video, audio, pdf, doc, text, code, app, archive
-e, --ext <EXT>    Only files with this extension (repeatable)
-c, --content      Also match words inside files (slower)
-a, --all          Include noise (node_modules, .git, caches, hidden, ~/Library, system)
-n, --limit <N>    Show at most N results [default: 50, 0 = no limit]
-o, --open         Reveal the best match in Finder
-f, --finder       Show the results in a Finder window
-0, --print0       NUL-separated output, for `xargs -0`
```

Exit status: `0` results found, `1` no results, `2` usage or system error.

### What makes it "smarter"

- **Name-first.** Every word must appear in the file name, in any order.
  Case and accents are ignored, so `resume` finds `Résumé.pdf`.
- **No noise.** Hides `node_modules`, `.git`, virtualenvs, build output,
  caches, hidden folders, `~/Library`, app bundle internals and system files.
  Pass `--all` to see everything.
- **Ranked.** Exact names first, then matches at the start of a word, then
  shallower paths and recently modified files.

## What snapfind does and does not do

People install this on their own Mac, so here is the complete list.

| It does | It never does |
| --- | --- |
| Runs `/usr/bin/mdfind` (Apple's Spotlight CLI) with your query | Touch the network, phone home, or collect telemetry |
| Reads file modification times to rank results | Read file contents itself (Spotlight does, only with `-c`) |
| `-o`: runs `/usr/bin/open -R <file>` | Run a daemon, background agent or login item |
| `-f`: writes one `.savedSearch` file to your temp folder and opens it | Need `sudo`, Full Disk Access or any special permission |
| `tune --apply`: `defaults write com.apple.finder FXDefaultSearchScope -string SCcf` | Change any setting without `--apply` |
| `tune --revert`: `defaults delete com.apple.finder FXDefaultSearchScope` | Use a shell: every command is run by absolute path with arguments passed directly |
| `tune --restart-finder`: `killall Finder` (Finder relaunches) | Contain `unsafe` Rust (`#![forbid(unsafe_code)]`) |

It has exactly one dependency, [`lexopt`](https://crates.io/crates/lexopt),
a small argument parser with no dependencies of its own. Release binaries are
built by GitHub Actions from a tagged commit and carry
[build provenance attestations](https://docs.github.com/actions/security-for-github-actions/using-artifact-attestations),
which you can check with:

```sh
gh attestation verify snapfind-*.tar.gz --repo raihankhan-rk/snapfind
```

## Building from source

```sh
git clone https://github.com/raihankhan-rk/snapfind
cd snapfind
cargo test
cargo build --release   # binary at target/release/snapfind
```

## Contributing

Issues and pull requests are welcome; see [CONTRIBUTING.md](CONTRIBUTING.md).
Please report security problems privately as described in
[SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.

snapfind is not affiliated with or endorsed by Apple Inc. macOS, Finder and
Spotlight are trademarks of Apple Inc.
