//! snapfind: blazing-fast, smarter file search for macOS.
//!
//! snapfind asks the Spotlight index that macOS already maintains (the same
//! one Finder uses), searches file *names* by default instead of contents,
//! hides noise like `node_modules` and caches, and ranks what is left so the
//! file you meant comes first. It never touches the network, runs no
//! background process, and needs no special permissions.

mod extension;
mod finder;
mod query;
mod rank;
mod spotlight;
mod tune;
mod walk;

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime};

use query::{Kind, Search};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
snapfind - blazing-fast, smarter file search for macOS

USAGE:
    snapfind [OPTIONS] <QUERY>...
    snapfind finder [install | uninstall | status]
    snapfind tune [--apply | --revert] [--restart-finder]

Every word of QUERY must appear in the file name (any order, case and
accents ignored). Results are ranked best-first.

OPTIONS:
    -i, --in <DIR>        Only search inside DIR (repeatable). Default: this Mac
    -k, --kind <KIND>     folder, image, video, audio, pdf, doc, text, code,
                          app, archive (repeatable)
    -e, --ext <EXT>       Only files with this extension (repeatable)
    -c, --content         Also match words inside files (slower)
    -a, --all             Include noise: node_modules, .git, caches, hidden
                          folders, ~/Library and system files
    -n, --limit <N>       Show at most N results [default: 50, 0 = no limit]
    -o, --open            Reveal the best match in Finder
    -f, --finder          Show the results in a Finder window
    -0, --print0          Separate results with NUL (for xargs -0)
    -h, --help            Print help
    -V, --version         Print version

FINDER (needs SnapFind.app, e.g. `brew install --cask snapfind`):
    snapfind finder install    Add SnapFind to Finder (right-click item, toolbar
                               button), turn on the ⇧⌘Space shortcut with a menu
                               bar icon (--no-hotkey to skip), and make Finder
                               search the current folder (--no-tune to skip);
                               --app <PATH> picks the app
    snapfind finder uninstall  Remove them again
    snapfind finder status     Show whether the Finder extension is on

TUNE:
    snapfind tune         Show Finder's default search scope
    --apply               Make Finder search the current folder by default
    --revert              Restore the macOS default (search This Mac)
    --restart-finder      Relaunch Finder so the change applies right away

EXAMPLES:
    snapfind diversion
    snapfind q3 report -k pdf
    snapfind invoice -i ~/Documents -c
    snapfind finder install
";

struct Opts {
    search: Search,
    dirs: Vec<PathBuf>,
    all: bool,
    limit: usize,
    open: bool,
    finder: bool,
    print0: bool,
}

enum Cmd {
    Search(Opts),
    Tune {
        action: tune::Action,
        restart: bool,
    },
    Finder {
        action: extension::Action,
        app: Option<PathBuf>,
        tune: bool,
        hotkey: bool,
    },
    Help,
    Version,
}

fn main() -> ExitCode {
    match parse(std::env::args_os().skip(1)).and_then(execute) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("snapfind: {e}");
            ExitCode::from(2)
        }
    }
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Cmd, String> {
    let mut args: Vec<OsString> = args.into_iter().collect();
    // Subcommands only count as the very first argument, so searching for a
    // file called "tune" works (`snapfind tune` is the command; `snapfind --
    // tune` or `snapfind guitar tune` are searches).
    match args.first().and_then(|a| a.to_str()) {
        Some("tune") => {
            args.remove(0);
            parse_tune(args)
        }
        Some("finder") => {
            args.remove(0);
            parse_finder(args)
        }
        _ => parse_search(args),
    }
}

fn parse_tune(args: Vec<OsString>) -> Result<Cmd, String> {
    use lexopt::prelude::*;
    let err = |e: lexopt::Error| e.to_string();
    let mut p = lexopt::Parser::from_args(args);
    let mut action = tune::Action::Show;
    let mut restart = false;
    while let Some(arg) = p.next().map_err(err)? {
        match arg {
            Short('h') | Long("help") => return Ok(Cmd::Help),
            Long("apply") => action = tune::Action::Apply,
            Long("revert") => action = tune::Action::Revert,
            Long("restart-finder") => restart = true,
            _ => return Err(format!("tune: {}", arg.unexpected())),
        }
    }
    Ok(Cmd::Tune { action, restart })
}

fn parse_finder(args: Vec<OsString>) -> Result<Cmd, String> {
    use lexopt::prelude::*;
    let err = |e: lexopt::Error| e.to_string();
    let mut p = lexopt::Parser::from_args(args);
    let mut action = None;
    let mut app = None;
    let mut tune = true;
    let mut hotkey = true;
    while let Some(arg) = p.next().map_err(err)? {
        match arg {
            Short('h') | Long("help") => return Ok(Cmd::Help),
            Long("app") => app = Some(PathBuf::from(p.value().map_err(err)?)),
            Long("no-tune") => tune = false,
            Long("no-hotkey") => hotkey = false,
            Value(v) if action.is_none() => {
                action = Some(match v.to_str() {
                    Some("install") => extension::Action::Install,
                    Some("uninstall") => extension::Action::Uninstall,
                    Some("status") => extension::Action::Status,
                    _ => {
                        return Err(format!(
                            "finder: unknown action '{}' (expected install, uninstall or status)",
                            v.to_string_lossy()
                        ));
                    }
                });
            }
            _ => return Err(format!("finder: {}", arg.unexpected())),
        }
    }
    Ok(Cmd::Finder {
        action: action.unwrap_or(extension::Action::Status),
        app,
        tune,
        hotkey,
    })
}

fn parse_search(args: Vec<OsString>) -> Result<Cmd, String> {
    use lexopt::prelude::*;

    let mut p = lexopt::Parser::from_args(args);
    let mut words: Vec<String> = Vec::new();
    let mut opts = Opts {
        search: Search::default(),
        dirs: Vec::new(),
        all: false,
        limit: 50,
        open: false,
        finder: false,
        print0: false,
    };

    let err = |e: lexopt::Error| e.to_string();
    while let Some(arg) = p.next().map_err(err)? {
        match arg {
            Short('h') | Long("help") => return Ok(Cmd::Help),
            Short('V') | Long("version") => return Ok(Cmd::Version),
            Short('i') | Long("in") => {
                let dir = PathBuf::from(p.value().map_err(err)?);
                let abs = dir
                    .canonicalize()
                    .map_err(|e| format!("--in {}: {e}", dir.display()))?;
                if !abs.is_dir() {
                    return Err(format!("--in {}: not a folder", dir.display()));
                }
                opts.dirs.push(abs);
            }
            Short('k') | Long("kind") => {
                let v = p.value().map_err(err)?.string().map_err(err)?;
                let kind = Kind::parse(&v).ok_or_else(|| {
                    format!("unknown kind '{v}' (expected one of: {})", Kind::NAMES)
                })?;
                opts.search.kinds.push(kind);
            }
            Short('e') | Long("ext") => {
                let v = p.value().map_err(err)?.string().map_err(err)?;
                opts.search.exts.push(v);
            }
            Short('c') | Long("content") => opts.search.content = true,
            Short('a') | Long("all") => opts.all = true,
            Short('n') | Long("limit") => {
                opts.limit = p.value().map_err(err)?.parse().map_err(err)?;
            }
            Short('o') | Long("open") => opts.open = true,
            Short('f') | Long("finder") => opts.finder = true,
            Short('0') | Long("print0") => opts.print0 = true,
            Value(v) => words.push(v.string().map_err(err)?),
            _ => return Err(arg.unexpected().to_string()),
        }
    }

    opts.search.terms = query::terms_from_args(&words);
    if opts.search.terms.is_empty() && opts.search.kinds.is_empty() && opts.search.exts.is_empty() {
        return Err("nothing to search for. Try `snapfind <name>` or `snapfind --help`".into());
    }
    Ok(Cmd::Search(opts))
}

fn execute(cmd: Cmd) -> Result<ExitCode, String> {
    match cmd {
        Cmd::Help => {
            print!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Version => {
            println!("snapfind {VERSION}");
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Tune { action, restart } => {
            tune::run(action, restart).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Finder {
            action,
            app,
            tune,
            hotkey,
        } => {
            extension::execute(action, app.as_deref(), tune, hotkey).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Cmd::Search(opts) => search(opts),
    }
}

fn search(opts: Opts) -> Result<ExitCode, String> {
    let mdquery = opts.search.to_mdquery();

    if opts.finder {
        finder::open_saved_search(&mdquery, &opts.dirs).map_err(|e| e.to_string())?;
        return Ok(ExitCode::SUCCESS);
    }

    let home = std::env::var("HOME").ok();
    let (raw, scanned) = gather(&opts, &mdquery, home.as_deref())?;

    let terms: Vec<String> = opts.search.terms.iter().map(|t| walk::fold(t)).collect();
    let now = SystemTime::now();

    let mut seen = HashSet::new();
    let mut ranked: Vec<(i64, OsString)> = raw
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .filter_map(|p| {
            let s = p.to_string_lossy();
            // The folder scan already skips noise folders; only Spotlight
            // results need filtering.
            if !scanned && !opts.all && rank::is_noise(&s, home.as_deref()) {
                return None;
            }
            let modified = std::fs::symlink_metadata(&p)
                .and_then(|m| m.modified())
                .ok();
            let score = rank::score(&s, &terms, modified, now);
            Some((score, p))
        })
        .collect();
    // Best first; ties broken by path for stable output.
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    if opts.limit > 0 {
        ranked.truncate(opts.limit);
    }

    if ranked.is_empty() {
        if !opts.print0 {
            eprintln!("No matches.");
        }
        return Ok(ExitCode::from(1));
    }

    if opts.open {
        finder::reveal(Path::new(&ranked[0].1)).map_err(|e| e.to_string())?;
    }

    print_results(&ranked, opts.print0).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

/// Collects raw matching paths. Returns them and whether they came from
/// the folder scan (true) or from Spotlight (false).
///
/// - Searching inside folders (`--in`, and Finder's "Search Here"): scan the
///   folders directly. Always up to date, and independent of Spotlight.
/// - Searching contents (`--content`): only Spotlight can do this.
/// - Searching the whole Mac: ask Spotlight; if it returns nothing at all
///   (index off or broken), scan the home and Applications folders instead.
fn gather(opts: &Opts, mdquery: &str, home: Option<&str>) -> Result<(Vec<OsString>, bool), String> {
    let quiet = opts.print0 || !io::stderr().is_terminal();
    let scan = |roots: &[PathBuf]| {
        let outcome = walk::find(
            roots,
            walk::Matcher::new(&opts.search),
            opts.all,
            Duration::from_secs(10),
            spotlight::MAX_RAW,
        );
        if outcome.truncated && !quiet {
            eprintln!("snapfind: stopped scanning after 10 s; results may be incomplete.");
        }
        outcome
            .paths
            .into_iter()
            .map(PathBuf::into_os_string)
            .collect::<Vec<_>>()
    };

    if opts.search.content {
        let mut raw = Vec::new();
        if opts.dirs.is_empty() {
            raw = spotlight::find(mdquery, None).map_err(|e| e.to_string())?;
        } else {
            for dir in &opts.dirs {
                raw.extend(spotlight::find(mdquery, Some(dir)).map_err(|e| e.to_string())?);
            }
        }
        return Ok((raw, false));
    }

    if !opts.dirs.is_empty() {
        for dir in &opts.dirs {
            if let Err(e) = std::fs::read_dir(dir) {
                return Err(if e.kind() == io::ErrorKind::PermissionDenied {
                    format!(
                        "no permission to read {}. Allow access in System Settings → Privacy & Security → Files & Folders",
                        dir.display()
                    )
                } else {
                    format!("{}: {e}", dir.display())
                });
            }
        }
        return Ok((scan(&opts.dirs), true));
    }

    let raw = spotlight::find(mdquery, None).map_err(|e| e.to_string())?;
    if !raw.is_empty() {
        return Ok((raw, false));
    }
    let mut roots = Vec::new();
    if let Some(h) = home {
        roots.push(PathBuf::from(h));
    }
    roots.push(PathBuf::from("/Applications"));
    if !quiet {
        eprintln!(
            "snapfind: Spotlight returned nothing; scanning your home and Applications folders directly."
        );
    }
    Ok((scan(&roots), true))
}

fn print_results(ranked: &[(i64, OsString)], print0: bool) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;

    let stdout = io::stdout();
    let color = !print0 && stdout.is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let mut out = io::BufWriter::new(stdout.lock());

    for (_, path) in ranked {
        let bytes = path.as_bytes();
        if color {
            // Dim the folder, bold the file name.
            let split = bytes.iter().rposition(|&b| b == b'/').map_or(0, |i| i + 1);
            out.write_all(b"\x1b[2m")?;
            out.write_all(&bytes[..split])?;
            out.write_all(b"\x1b[0m\x1b[1m")?;
            out.write_all(&bytes[split..])?;
            out.write_all(b"\x1b[0m\n")?;
        } else {
            out.write_all(bytes)?;
            out.write_all(if print0 { b"\0" } else { b"\n" })?;
        }
    }
    match out.flush() {
        // `snapfind x | head` closes the pipe early: that is not an error.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        r => r,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<OsString> {
        a.iter().map(OsString::from).collect()
    }

    #[test]
    fn parses_search() {
        let Cmd::Search(o) = parse(args(&["q3", "report", "-k", "pdf", "-n", "5"])).unwrap() else {
            panic!("expected search");
        };
        assert_eq!(o.search.terms, vec!["q3", "report"]);
        assert_eq!(o.search.kinds, vec![Kind::Pdf]);
        assert_eq!(o.limit, 5);
    }

    #[test]
    fn parses_tune() {
        let Cmd::Tune { action, restart } =
            parse(args(&["tune", "--apply", "--restart-finder"])).unwrap()
        else {
            panic!("expected tune");
        };
        assert_eq!(action, tune::Action::Apply);
        assert!(restart);
    }

    #[test]
    fn tune_is_a_normal_word_after_other_words() {
        let Cmd::Search(o) = parse(args(&["guitar", "tune"])).unwrap() else {
            panic!("expected search");
        };
        assert_eq!(o.search.terms, vec!["guitar", "tune"]);
    }

    #[test]
    fn rejects_empty_and_bad_input() {
        assert!(parse(args(&[])).is_err());
        assert!(parse(args(&["x", "-k", "nope"])).is_err());
        assert!(parse(args(&["x", "--bogus"])).is_err());
        assert!(parse(args(&["x", "-i", "/definitely/not/here"])).is_err());
        assert!(parse(args(&["tune", "--kind", "pdf"])).is_err());
        assert!(parse(args(&["finder", "explode"])).is_err());
    }

    #[test]
    fn double_dash_makes_subcommand_names_searchable() {
        let Cmd::Search(o) = parse(args(&["--limit", "5", "--", "tune"])).unwrap() else {
            panic!("expected search");
        };
        assert_eq!(o.search.terms, vec!["tune"]);
        let Cmd::Search(o) = parse(args(&["--", "-draft"])).unwrap() else {
            panic!("expected search");
        };
        assert_eq!(o.search.terms, vec!["-draft"]);
    }

    #[test]
    fn parses_finder() {
        let Cmd::Finder {
            action,
            app,
            tune,
            hotkey,
        } = parse(args(&[
            "finder",
            "install",
            "--no-tune",
            "--no-hotkey",
            "--app",
            "/x/SnapFind.app",
        ]))
        .unwrap()
        else {
            panic!("expected finder");
        };
        assert_eq!(action, extension::Action::Install);
        assert_eq!(app, Some(PathBuf::from("/x/SnapFind.app")));
        assert!(!tune);
        assert!(!hotkey);
        let Cmd::Finder { action, .. } = parse(args(&["finder"])).unwrap() else {
            panic!("expected finder");
        };
        assert_eq!(action, extension::Action::Status);
    }
}
