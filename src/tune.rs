//! `snapfind tune`: makes Finder's own search box faster.
//!
//! The single biggest reason Finder search feels slow is that it searches
//! "This Mac" (every indexed volume, names *and* contents) by default.
//! Switching the default scope to the current folder makes results come back
//! almost instantly. This is the same setting as Finder → Settings →
//! Advanced → "When performing a search: Search the Current Folder".
//!
//! Nothing changes unless `--apply` is passed, and `--revert` restores the
//! macOS default.

use std::io;
use std::process::Command;

const DEFAULTS: &str = "/usr/bin/defaults";
const KILLALL: &str = "/usr/bin/killall";
const DOMAIN: &str = "com.apple.finder";
const KEY: &str = "FXDefaultSearchScope";
const CURRENT_FOLDER: &str = "SCcf";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Show,
    Apply,
    Revert,
}

fn describe(value: Option<&str>) -> &'static str {
    match value {
        Some("SCcf") => "Search the Current Folder (fast)",
        Some("SCsp") => "Use the Previous Search Scope",
        Some("SCev") | None => "Search This Mac (macOS default, slowest)",
        Some(_) => "an unrecognized value",
    }
}

fn read_scope() -> io::Result<Option<String>> {
    let out = Command::new(DEFAULTS)
        .args(["read", DOMAIN, KEY])
        .output()?;
    if !out.status.success() {
        // Key not set: macOS is using its default ("This Mac").
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(&out.stdout).trim().to_owned()))
}

fn defaults(args: &[&str]) -> io::Result<()> {
    let status = Command::new(DEFAULTS).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("`defaults` exited with {status}")))
    }
}

pub fn run(action: Action, restart_finder: bool) -> io::Result<()> {
    let before = read_scope()?;
    println!(
        "Finder default search scope: {}",
        describe(before.as_deref())
    );

    match action {
        Action::Show => {
            if before.as_deref() != Some(CURRENT_FOLDER) {
                println!();
                println!(
                    "Run `snapfind tune --apply` to make Finder search the current folder by default."
                );
                println!("It runs: defaults write {DOMAIN} {KEY} -string {CURRENT_FOLDER}");
                println!("Undo any time with `snapfind tune --revert`.");
            }
            return Ok(());
        }
        Action::Apply => {
            if before.as_deref() == Some(CURRENT_FOLDER) {
                println!("Already tuned. Nothing to do.");
                return Ok(());
            }
            defaults(&["write", DOMAIN, KEY, "-string", CURRENT_FOLDER])?;
        }
        Action::Revert => {
            if before.is_none() {
                println!("Already at the macOS default. Nothing to do.");
                return Ok(());
            }
            defaults(&["delete", DOMAIN, KEY])?;
        }
    }

    let after = read_scope()?;
    println!("Now: {}", describe(after.as_deref()));

    if restart_finder {
        // Finder relaunches itself automatically; open windows are restored.
        let _ = Command::new(KILLALL).arg("Finder").status();
        println!("Finder restarted.");
    } else {
        println!("Takes effect in new Finder windows (or pass --restart-finder).");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        assert!(describe(None).contains("This Mac"));
        assert!(describe(Some("SCcf")).contains("Current Folder"));
    }
}
