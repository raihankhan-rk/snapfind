# snapfind

**Blazing-fast, smarter file search for macOS.**

Finder search is slow because, by default, it searches *everything on your
Mac*, names **and** contents, and then shows you `node_modules`, caches and
app internals in no useful order. snapfind fixes that, right inside Finder:

- **⇧⌘Space from any Finder window.** A Spotlight-style panel opens on the
  folder you're looking at; ranked results appear as you type. Press Return
  to jump to the file in Finder, ⌘Y to preview it, Tab to widen the search
  to the whole Mac. Also on Finder's right-click menu (*Search Here with
  SnapFind*) and as a toolbar button.
- **`snapfind tune --apply`** makes Finder's own search box search the
  *current folder* by default instead of "This Mac". Reversible with
  `snapfind tune --revert`.
- **A tiny CLI** for the terminal, using the same engine:

```console
$ snapfind diversion
/Users/you/Documents/Diversion Plan.pdf
/Users/you/Desktop/diversion-notes.md

$ snapfind q3 report -k pdf          # every word must match, any order
$ snapfind invoice -i ~/Documents -c # also look inside files
$ snapfind budget -f                 # show the results in a Finder window (uses Spotlight)
```

Under the hood, searching a folder scans it directly with a parallel scan
(always up to date, no index needed), and searching the whole Mac asks the
Spotlight index macOS already keeps. If Spotlight's index is off or broken,
which is a common reason Finder search hangs on "Loading…", snapfind scans
your home and Applications folders instead. Either way it matches file
*names*, skips the noise and ranks what is left.

> **Status:** early development (v0.x). Interfaces may change.

## Install

macOS 11 or later, Apple silicon or Intel.

**Finder integration + CLI (recommended):**

```sh
brew install --cask raihankhan-rk/tap/snapfind
```

That installs SnapFind.app and the `snapfind` command, and switches on the
Finder extension. Open a new Finder window and the SnapFind button is in the
toolbar. Right-click inside any folder and choose **Search Here with
SnapFind**. To also get the toolbar button, choose View → Customize
Toolbar… in Finder once and drag **SnapFind** into the toolbar (macOS does
not let apps add it for you). The first time you search Documents, Desktop
or Downloads, macOS asks whether SnapFind may access that folder.

**CLI only:**

```sh
brew install raihankhan-rk/tap/snapfind   # Homebrew (builds from source)
npm install -g snapfind                   # npm (prebuilt binary, no install scripts)
cargo install snapfind --locked           # Cargo
```

> These channels go live with the first public release. Until then, build
> it yourself (see below).

## Finder integration

```sh
snapfind finder install     # right-click item, toolbar button, ⇧⌘Space shortcut
snapfind finder status      # what is on?
snapfind finder uninstall   # switch it all off again
```

`finder install` also runs `snapfind tune --apply` (skip with `--no-tune`)
and turns on the keyboard shortcut (skip with `--no-hotkey`). The shortcut
needs SnapFind to keep running, so it shows a **menu bar icon** and opens at
login; from that icon you can pick another shortcut (⌥Space, ⌃⌥Space,
⇧⌥⌘F), turn off *Open at Login*, or quit. Without the shortcut, SnapFind
only runs while its panel is open.

Pressed in Finder, the shortcut searches the folder in the front window
(the first time, macOS asks whether SnapFind may ask Finder for that
folder). Pressed anywhere else, it searches the whole Mac.

| Key | In the panel |
| --- | --- |
| type | search file names as you type; matches are in bold |
| ↑ ↓ (or ⌃N ⌃P) | move through results |
| ↩ | show the file in Finder (folders open) |
| ⌘↩ | open the file (folders: show in their parent) |
| ⌘Y | Quick Look preview |
| ⇥ | switch between this folder and This Mac |
| ⌘⇧C | copy the path |
| drag | drag a result into Finder, Mail, the Desktop… |
| esc | clear the search; press again to close |

Apple does not let apps replace the search box built into Finder itself
(the only way is injecting code into Finder, which requires turning off
System Integrity Protection; SnapFind will never do that). The SnapFind
button uses Finder Sync, Apple's supported extension point, the same one
Dropbox and Google Drive use.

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
| Reads folder listings (names only) of the folders you search | Touch the network, phone home, or collect telemetry |
| Runs `/usr/bin/mdfind` (Apple's Spotlight CLI) for whole-Mac and content searches | Read file contents itself (Spotlight does, only with `-c`) |
| Reads file modification times to rank results | Follow symlinks or look inside app bundles |
| `-o`: runs `/usr/bin/open -R <file>` | Run its own daemon, background agent or login item |
| `-f`: writes one `.savedSearch` file to your temp folder and opens it | Need `sudo`, Full Disk Access or any special permission |
| `tune --apply`: `defaults write com.apple.finder FXDefaultSearchScope -string SCcf` | Change any setting without being asked to |
| `tune --revert`: `defaults delete com.apple.finder FXDefaultSearchScope` | Use a shell: every command is run by absolute path with arguments passed directly |
| `tune --restart-finder`: `killall Finder` (Finder relaunches) | Contain `unsafe` Rust (`#![forbid(unsafe_code)]`) |
| `finder install`/`uninstall`: registers and switches the extension on/off with Apple's `pluginkit` and `lsregister` | Inject code into Finder or need SIP turned off |
| Shortcut: registers one key combination with `RegisterEventHotKey` | Watch your keyboard (no Accessibility or Input Monitoring permission) |
| Shortcut in Finder: one read-only Apple Event asking Finder for its front folder | Control Finder or any other app beyond that question |

**SnapFind.app** has two parts. The **Finder extension** is loaded by
Finder itself (as all Finder extensions are), runs in Apple's app sandbox
with no file or network access, and only adds the button and menu item.
Clicking them opens a `snapfind://search` link. The **search panel** app
runs the bundled `snapfind` CLI to search. With the shortcut off it starts
when the panel opens and quits when it closes; with the shortcut on it stays
running, always visible as a menu bar icon, and is listed under System
Settings → General → Login Items. Any app or web page can open a
`snapfind://` link, so the panel only accepts a folder to start in (checked
to be a real folder) and starting text for the search field, and does
nothing with a result until you press a key.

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
cargo build --release   # CLI at target/release/snapfind
```

SnapFind.app needs Apple's Command Line Tools (`xcode-select --install`),
not Xcode:

```sh
macos/build.sh                                  # builds dist/SnapFind.app (ad-hoc signed)
ditto dist/SnapFind.app ~/Applications/SnapFind.app
~/Applications/SnapFind.app/Contents/Helpers/snapfind finder install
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
