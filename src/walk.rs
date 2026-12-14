//! A fast, parallel folder scan: the search engine that works without
//! Spotlight.
//!
//! Spotlight is quick when its index is healthy, but the index can be
//! disabled, stale or broken (Finder's search then spins on "Loading…").
//! Scanning a folder directly is always correct and, for a single folder
//! tree, usually just as fast. Uses only the standard library.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::query::{Kind, Search};
use crate::rank;

/// Folders that look like files in Finder ("packages"). We can match them
/// by name but never descend into them.
const PACKAGE_EXTS: &[&str] = &[
    "app",
    "framework",
    "bundle",
    "plugin",
    "kext",
    "appex",
    "xpc",
    "photoslibrary",
    "musiclibrary",
    "tvlibrary",
    "imovielibrary",
    "fcpbundle",
    "logicx",
    "band",
    "xcodeproj",
    "xcworkspace",
    "xcarchive",
    "playground",
    "pkg",
    "mpkg",
    "rtfd",
    "pages",
    "numbers",
    "key",
    "sparsebundle",
    "photoboothlibrary",
    "lproj",
    "docset",
    "scptd",
    "workflow",
    "qlgenerator",
    "mdimporter",
    "prefPane",
    "saver",
    "wdgt",
];

/// Lowercases and removes accents so `résumé` matches `RESUME`. Handles
/// both precomposed (é) and decomposed (e + ◌́) forms, which macOS file
/// names can use.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars().flat_map(char::to_lowercase) {
        if ('\u{300}'..='\u{36f}').contains(&c) {
            continue; // combining accent
        }
        out.push(match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'ď' | 'đ' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
            'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
            'ř' => 'r',
            'ś' | 'š' | 'ş' => 's',
            'ť' | 'ţ' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
            'ý' | 'ÿ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            c => c,
        });
    }
    out
}

fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[i + 1..],
        _ => "",
    }
}

fn is_package(name: &str) -> bool {
    let ext = extension(name);
    !ext.is_empty() && PACKAGE_EXTS.iter().any(|p| p.eq_ignore_ascii_case(ext))
}

/// File kinds by extension, mirroring the Spotlight type filters.
fn kind_matches(kind: Kind, name: &str, is_dir: bool) -> bool {
    let ext = extension(name).to_ascii_lowercase();
    let e = ext.as_str();
    match kind {
        Kind::Folder => is_dir && !is_package(name),
        Kind::App => e == "app",
        _ if is_dir && !is_package(name) => false,
        Kind::Image => matches!(
            e,
            "jpg"
                | "jpeg"
                | "png"
                | "heic"
                | "heif"
                | "gif"
                | "tif"
                | "tiff"
                | "webp"
                | "bmp"
                | "svg"
                | "psd"
                | "raw"
                | "dng"
                | "cr2"
                | "cr3"
                | "nef"
                | "arw"
                | "avif"
                | "ico"
        ),
        Kind::Video => matches!(
            e,
            "mp4" | "mov" | "m4v" | "avi" | "mkv" | "webm" | "mpg" | "mpeg" | "3gp"
        ),
        Kind::Audio => matches!(
            e,
            "mp3" | "m4a" | "wav" | "aif" | "aiff" | "flac" | "aac" | "ogg" | "opus" | "caf"
        ),
        Kind::Pdf => e == "pdf",
        Kind::Doc => matches!(
            e,
            "doc"
                | "docx"
                | "pages"
                | "rtf"
                | "rtfd"
                | "odt"
                | "xls"
                | "xlsx"
                | "numbers"
                | "ppt"
                | "pptx"
                | "key"
                | "pdf"
                | "txt"
                | "md"
        ),
        Kind::Text => matches!(
            e,
            "txt"
                | "md"
                | "markdown"
                | "csv"
                | "tsv"
                | "json"
                | "yaml"
                | "yml"
                | "log"
                | "rtf"
                | "xml"
        ),
        Kind::Code => matches!(
            e,
            "rs" | "py"
                | "js"
                | "mjs"
                | "ts"
                | "tsx"
                | "jsx"
                | "swift"
                | "go"
                | "c"
                | "h"
                | "cc"
                | "cpp"
                | "hpp"
                | "m"
                | "mm"
                | "java"
                | "kt"
                | "rb"
                | "php"
                | "sh"
                | "zsh"
                | "cs"
                | "scala"
                | "lua"
                | "sql"
                | "html"
                | "css"
                | "scss"
                | "vue"
                | "svelte"
        ),
        Kind::Archive => matches!(
            e,
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "dmg" | "iso" | "zst"
        ),
    }
}

/// The name/kind/extension part of a search, prepared for fast matching.
pub struct Matcher {
    terms: Vec<String>,
    kinds: Vec<Kind>,
    exts: Vec<String>,
}

impl Matcher {
    pub fn new(search: &Search) -> Matcher {
        Matcher {
            terms: search.terms.iter().map(|t| fold(t)).collect(),
            kinds: search.kinds.clone(),
            exts: search
                .exts
                .iter()
                .map(|e| e.trim_start_matches('.').to_ascii_lowercase())
                .collect(),
        }
    }

    pub fn matches(&self, name: &str, is_dir: bool) -> bool {
        let folded = fold(name);
        if !self.terms.iter().all(|t| folded.contains(t.as_str())) {
            return false;
        }
        if !self.kinds.is_empty() && !self.kinds.iter().any(|k| kind_matches(*k, name, is_dir)) {
            return false;
        }
        if !self.exts.is_empty() && !self.exts.iter().any(|e| extension(&folded) == e) {
            return false;
        }
        true
    }
}

/// Whether the scan should go into folder `name` (at `path`).
fn should_descend(
    name: &str,
    path: &Path,
    include_noise: bool,
    home_library: Option<&Path>,
) -> bool {
    if is_package(name) {
        return false;
    }
    if include_noise {
        return true;
    }
    if name.starts_with('.') || rank::NOISE_DIRS.contains(&name) {
        return false;
    }
    home_library != Some(path)
}

pub struct Outcome {
    pub paths: Vec<PathBuf>,
    /// True if the time budget ran out before every folder was scanned.
    pub truncated: bool,
}

struct Queue {
    dirs: VecDeque<PathBuf>,
    active: usize,
}

/// Scans `roots` in parallel and returns every path whose name matches.
/// Symlinks are never followed. Stops after `budget` or `max` matches.
pub fn find(
    roots: &[PathBuf],
    matcher: Matcher,
    include_noise: bool,
    budget: Duration,
    max: usize,
) -> Outcome {
    let deadline = Instant::now() + budget;
    let home_library = std::env::var_os("HOME").map(|h| Path::new(&h).join("Library"));
    let shared = Arc::new((
        Mutex::new(Queue {
            dirs: roots.iter().cloned().collect(),
            active: 0,
        }),
        Condvar::new(),
    ));
    let results = Arc::new(Mutex::new(Vec::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let truncated = Arc::new(AtomicBool::new(false));
    let matcher = Arc::new(matcher);
    let home_library = Arc::new(home_library);

    let threads = thread::available_parallelism()
        .map_or(4, |n| n.get())
        .clamp(2, 16);
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let shared = Arc::clone(&shared);
            let results = Arc::clone(&results);
            let stop = Arc::clone(&stop);
            let truncated = Arc::clone(&truncated);
            let matcher = Arc::clone(&matcher);
            let home_library = Arc::clone(&home_library);
            thread::spawn(move || {
                let (lock, cvar) = &*shared;
                loop {
                    // Take the next folder, or finish when nothing is left
                    // and no other thread can add more.
                    let dir = {
                        let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if stop.load(Ordering::Relaxed) {
                                return;
                            }
                            if let Some(d) = q.dirs.pop_front() {
                                q.active += 1;
                                break d;
                            }
                            if q.active == 0 {
                                cvar.notify_all();
                                return;
                            }
                            q = cvar.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };

                    let mut subdirs = Vec::new();
                    let mut found = Vec::new();
                    if let Ok(entries) = fs::read_dir(&dir) {
                        for entry in entries.flatten() {
                            let Ok(ft) = entry.file_type() else { continue };
                            let name = entry.file_name();
                            let name = name.to_string_lossy();
                            let path = entry.path();
                            let is_dir = ft.is_dir();
                            if matcher.matches(&name, is_dir) {
                                found.push(path.clone());
                            }
                            if is_dir
                                && should_descend(
                                    &name,
                                    &path,
                                    include_noise,
                                    home_library.as_deref(),
                                )
                            {
                                subdirs.push(path);
                            }
                        }
                    }

                    if !found.is_empty() {
                        let mut r = results.lock().unwrap_or_else(|e| e.into_inner());
                        r.extend(found);
                        if r.len() >= max {
                            stop.store(true, Ordering::Relaxed);
                        }
                    }
                    if Instant::now() >= deadline {
                        truncated.store(true, Ordering::Relaxed);
                        stop.store(true, Ordering::Relaxed);
                    }

                    let mut q = lock.lock().unwrap_or_else(|e| e.into_inner());
                    q.active -= 1;
                    q.dirs.extend(subdirs);
                    cvar.notify_all();
                }
            })
        })
        .collect();

    for h in handles {
        let _ = h.join();
    }
    let paths = std::mem::take(&mut *results.lock().unwrap_or_else(|e| e.into_inner()));
    Outcome {
        paths,
        truncated: truncated.load(Ordering::Relaxed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{File, create_dir_all};

    fn search(terms: &[&str]) -> Search {
        Search {
            terms: terms.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn folds_case_and_accents() {
        assert_eq!(fold("Résumé"), "resume");
        assert_eq!(fold("Re\u{301}sume\u{301}"), "resume"); // decomposed
        assert_eq!(fold("ÅNGSTRÖM"), "angstrom");
    }

    #[test]
    fn matcher_requires_every_term() {
        let m = Matcher::new(&search(&["aadhaar", "card"]));
        assert!(m.matches("Aadhaar Card (front).pdf", false));
        assert!(m.matches("card-AADHAAR.jpg", false));
        assert!(!m.matches("Aadhaar.pdf", false));
    }

    #[test]
    fn matcher_kinds_and_exts() {
        let mut s = search(&["tax"]);
        s.kinds = vec![Kind::Pdf];
        let m = Matcher::new(&s);
        assert!(m.matches("Tax 2026.PDF", false));
        assert!(!m.matches("tax.docx", false));
        let mut s = search(&[]);
        s.exts = vec![".CSV".into()];
        let m = Matcher::new(&s);
        assert!(m.matches("export.csv", false));
        assert!(!m.matches("csv-notes.txt", false));
        let mut s = search(&["proj"]);
        s.kinds = vec![Kind::Folder];
        let m = Matcher::new(&s);
        assert!(m.matches("Projects", true));
        assert!(!m.matches("Projects.app", true));
    }

    #[test]
    fn scans_tree_and_skips_noise_and_packages() {
        let root = std::env::temp_dir().join(format!("snapfind-walk-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for d in [
            "a/b/c",
            "node_modules/pkg",
            ".hidden",
            "Tool.app/Contents",
            "Docs",
        ] {
            create_dir_all(root.join(d)).unwrap();
        }
        for f in [
            "a/b/c/Aadhaar card.pdf",
            "node_modules/pkg/aadhaar.js",
            ".hidden/aadhaar.txt",
            "Tool.app/Contents/aadhaar.plist",
            "Docs/AADHAAR-scan.jpg",
            "Docs/passport.pdf",
        ] {
            File::create(root.join(f)).unwrap();
        }

        let run = |noise: bool| {
            let mut got: Vec<String> = find(
                std::slice::from_ref(&root),
                Matcher::new(&search(&["aadhaar"])),
                noise,
                Duration::from_secs(10),
                1000,
            )
            .paths
            .iter()
            .map(|p| {
                p.strip_prefix(&root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
            got.sort();
            got
        };

        assert_eq!(
            run(false),
            vec!["Docs/AADHAAR-scan.jpg", "a/b/c/Aadhaar card.pdf"]
        );
        let all = run(true);
        assert!(all.contains(&"node_modules/pkg/aadhaar.js".to_string()));
        assert!(all.contains(&".hidden/aadhaar.txt".to_string()));
        // Packages are never entered, even with --all.
        assert!(!all.iter().any(|p| p.starts_with("Tool.app")));

        fs::remove_dir_all(&root).unwrap();
    }
}
