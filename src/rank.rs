//! Noise filtering and ranking: the "smarter" half of snapfind.
//!
//! Spotlight returns matches in no useful order and happily includes
//! `node_modules`, caches and app bundle internals. We drop the noise and
//! put the file you most likely meant at the top.

use std::path::Path;
use std::time::{Duration, SystemTime};

/// Folder names whose contents are almost never what a person searches for.
pub const NOISE_DIRS: &[&str] = &[
    "node_modules",
    "bower_components",
    "__pycache__",
    ".git",
    ".svn",
    ".hg",
    ".venv",
    "venv",
    ".tox",
    ".cache",
    ".Trash",
    "DerivedData",
    "Pods",
    ".build",
    ".next",
    ".gradle",
];

/// System locations Finder hides from search by default.
const NOISE_PREFIXES: &[&str] = &[
    "/System/",
    "/Library/",
    "/private/",
    "/usr/",
    "/bin/",
    "/sbin/",
    "/opt/",
    "/cores/",
    "/Volumes/Recovery/",
];

/// Returns true if `path` is noise that should be hidden unless `--all`.
/// `home` is the user's home directory, used to hide `~/Library`.
pub fn is_noise(path: &str, home: Option<&str>) -> bool {
    if NOISE_PREFIXES.iter().any(|p| path.starts_with(p)) {
        return true;
    }
    if let Some(home) = home {
        if let Some(rest) = path.strip_prefix(home) {
            if rest.starts_with("/Library/") {
                return true;
            }
        }
    }
    // Inspect every directory component (not the file name itself, so that
    // searching for `.zshrc` or a folder literally called `venv` still works
    // when it is the match).
    let mut parts = path.split('/').filter(|p| !p.is_empty()).peekable();
    while let Some(part) = parts.next() {
        let is_last = parts.peek().is_none();
        if is_last {
            break;
        }
        if NOISE_DIRS.contains(&part) {
            return true;
        }
        // Hidden folders and the insides of app/framework bundles.
        if part.starts_with('.') {
            return true;
        }
        if part.ends_with(".app") || part.ends_with(".framework") || part.ends_with(".bundle") {
            return true;
        }
    }
    false
}

/// Scores how well `path` matches the lowercase `terms`. Higher is better.
/// `modified` is the file's modification time, if known.
pub fn score(path: &str, terms: &[String], modified: Option<SystemTime>, now: SystemTime) -> i64 {
    let name = Path::new(path)
        .file_name()
        .map(|n| crate::walk::fold(&n.to_string_lossy()))
        .unwrap_or_default();
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name.as_str(),
    };

    let mut s: i64 = 0;
    let joined = terms.join(" ");
    if !terms.is_empty() {
        if stem == joined || name == joined {
            s += 1000;
        } else if name.starts_with(&terms[0]) {
            s += 300;
        }
    }
    for t in terms {
        match name.find(t.as_str()) {
            Some(i) if is_word_start(&name, i) => s += 100,
            Some(_) => s += 40,
            // Matched only through diacritics or contents: still relevant.
            None => s += 10,
        }
    }

    // Shallower, shorter paths are usually the "real" file.
    let depth = path.matches('/').count() as i64;
    s -= depth * 6;
    s -= (name.len() as i64) / 4;

    if let Some(m) = modified {
        if let Ok(age) = now.duration_since(m) {
            const DAY: u64 = 86_400;
            s += if age < Duration::from_secs(DAY) {
                80
            } else if age < Duration::from_secs(7 * DAY) {
                50
            } else if age < Duration::from_secs(30 * DAY) {
                25
            } else if age < Duration::from_secs(365 * DAY) {
                10
            } else {
                0
            };
        }
    }
    s
}

/// A match at index `i` starts a "word": beginning of the name, after a
/// separator, or a digit/letter boundary.
fn is_word_start(name: &str, i: usize) -> bool {
    if i == 0 {
        return true;
    }
    match name[..i].chars().next_back() {
        Some(prev) => !prev.is_alphanumeric(),
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Option<&str> = Some("/Users/me");

    #[test]
    fn noise_is_filtered() {
        assert!(is_noise(
            "/Users/me/code/app/node_modules/x/readme.md",
            HOME
        ));
        assert!(is_noise("/Users/me/Library/Caches/thing.txt", HOME));
        assert!(is_noise("/Users/me/.config/thing.txt", HOME));
        assert!(is_noise("/Applications/Foo.app/Contents/Info.plist", HOME));
        assert!(is_noise("/System/Library/foo", HOME));
    }

    #[test]
    fn real_files_are_kept() {
        assert!(!is_noise("/Users/me/Documents/Tax 2026.pdf", HOME));
        assert!(!is_noise("/Users/me/.zshrc", HOME));
        assert!(!is_noise("/Users/me/code/venv", HOME));
        assert!(!is_noise("/Applications/Foo.app", HOME));
    }

    fn t(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn exact_name_beats_substring() {
        let now = SystemTime::now();
        let terms = t(&["report"]);
        let exact = score("/Users/me/Documents/Report.pdf", &terms, None, now);
        let sub = score("/Users/me/Documents/misreported.pdf", &terms, None, now);
        assert!(exact > sub, "{exact} <= {sub}");
    }

    #[test]
    fn word_start_beats_mid_word() {
        let now = SystemTime::now();
        let terms = t(&["plan"]);
        let word = score("/Users/me/q3-plan.key", &terms, None, now);
        let mid = score("/Users/me/airplane.key", &terms, None, now);
        assert!(word > mid);
    }

    #[test]
    fn recent_beats_old_when_otherwise_equal() {
        let now = SystemTime::now();
        let terms = t(&["notes"]);
        let recent = score("/Users/me/a/notes.txt", &terms, Some(now), now);
        let old = score(
            "/Users/me/b/notes.txt",
            &terms,
            Some(now - Duration::from_secs(400 * 86_400)),
            now,
        );
        assert!(recent > old);
    }

    #[test]
    fn shallow_beats_deep() {
        let now = SystemTime::now();
        let terms = t(&["budget"]);
        let shallow = score("/Users/me/budget.xlsx", &terms, None, now);
        let deep = score("/Users/me/a/b/c/d/e/budget.xlsx", &terms, None, now);
        assert!(shallow > deep);
    }
}
