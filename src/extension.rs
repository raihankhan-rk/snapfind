//! `snapfind finder`: turns the SnapFind Finder extension on or off.
//!
//! The extension ships inside SnapFind.app (installed by the Homebrew cask
//! or built with `macos/build.sh`). Enabling it is the same as ticking it in
//! System Settings → General → Login Items & Extensions → Finder; we just do
//! it with Apple's own `pluginkit` tool so it is one command.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::tune;

pub const EXTENSION_ID: &str = "io.github.raihankhan-rk.snapfind.FinderExtension";
const APPEX: &str = "Contents/PlugIns/SnapFindFinder.appex";
const APP_BINARY: &str = "Contents/MacOS/SnapFind";
const APP_DOMAIN: &str = "io.github.raihankhan-rk.snapfind";
const PLUGINKIT: &str = "/usr/bin/pluginkit";
const DEFAULTS: &str = "/usr/bin/defaults";
const OPEN: &str = "/usr/bin/open";
const KILLALL: &str = "/usr/bin/killall";
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Install,
    Uninstall,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Enabled,
    Disabled,
    NotRegistered,
}

/// Reads `pluginkit -m -i <id>` output: each line starts with `+` (enabled),
/// `-` (disabled by the user), `=` or a space (registered, default state).
pub fn parse_state(pluginkit_output: &str) -> State {
    let line = pluginkit_output
        .lines()
        .find(|l| l.contains(EXTENSION_ID))
        .unwrap_or("");
    match line.chars().next() {
        _ if line.is_empty() => State::NotRegistered,
        Some('+') => State::Enabled,
        _ => State::Disabled,
    }
}

fn state() -> io::Result<State> {
    let out = Command::new(PLUGINKIT)
        .args(["-m", "-i", EXTENSION_ID])
        .output()?;
    Ok(parse_state(&String::from_utf8_lossy(&out.stdout)))
}

/// Finds SnapFind.app: `--app`, the app this binary lives in (the Homebrew
/// cask links the CLI out of the app), then the usual Applications folders.
fn find_app(explicit: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = explicit {
        candidates.push(p.to_path_buf());
    }
    if let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize()) {
        // .../SnapFind.app/Contents/Helpers/snapfind
        if let Some(app) = exe.ancestors().nth(3) {
            if app.extension().is_some_and(|e| e == "app") {
                candidates.push(app.to_path_buf());
            }
        }
    }
    candidates.push(PathBuf::from("/Applications/SnapFind.app"));
    if let Some(home) = std::env::var_os("HOME") {
        candidates.push(Path::new(&home).join("Applications/SnapFind.app"));
    }
    candidates.into_iter().find(|app| app.join(APPEX).is_dir())
}

fn run(program: &str, args: &[&std::ffi::OsStr]) -> io::Result<()> {
    let status = Command::new(program).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{program} exited with {status}")))
    }
}

/// Reads one of SnapFind.app's settings.
fn app_setting(key: &str) -> Option<String> {
    let out = Command::new(DEFAULTS)
        .args(["read", APP_DOMAIN, key])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Shortcut names as stored by the app, shown to people.
fn shortcut_title(id: &str) -> &'static str {
    match id {
        "opt-space" => "⌥Space",
        "ctrl-opt-space" => "⌃⌥Space",
        "shift-opt-cmd-f" => "⇧⌥⌘F",
        "none" => "none",
        _ => "⇧⌘Space",
    }
}

/// Quits a running SnapFind.app (it only holds the menu bar icon and
/// shortcut; nothing is lost).
fn quit_app() {
    let _ = Command::new(KILLALL)
        .arg("SnapFind")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Background mode: menu bar icon, global shortcut, open at login. The app
/// changes its own settings and login item, then is started in the background.
fn set_agent(app: &Path, on: bool) -> io::Result<()> {
    let flag = if on {
        "--enable-agent"
    } else {
        "--disable-agent"
    };
    run(
        app.join(APP_BINARY).to_str().unwrap_or_default(),
        &[flag.as_ref()],
    )?;
    quit_app();
    if on {
        run(
            OPEN,
            &[
                "-g".as_ref(),
                app.as_os_str(),
                "--args".as_ref(),
                "--background".as_ref(),
            ],
        )?;
    }
    Ok(())
}

pub fn execute(
    action: Action,
    app: Option<&Path>,
    with_tune: bool,
    with_hotkey: bool,
) -> io::Result<()> {
    match action {
        Action::Status => {
            let found = find_app(app);
            match &found {
                Some(p) => println!("SnapFind.app:      {}", p.display()),
                None => println!("SnapFind.app:      not found"),
            }
            let s = match state()? {
                State::Enabled => "on",
                State::Disabled => "off (run `snapfind finder install`)",
                State::NotRegistered => "not installed (run `snapfind finder install`)",
            };
            println!("Finder extension:  {s}");
            let agent = app_setting("agentEnabled").is_some_and(|v| v == "1");
            if agent {
                let id = app_setting("shortcut").unwrap_or_default();
                println!(
                    "Shortcut:          {} (menu bar icon, opens at login)",
                    shortcut_title(&id)
                );
            } else {
                println!("Shortcut:          off (run `snapfind finder install`)");
            }
            Ok(())
        }
        Action::Install => {
            let app = find_app(app).ok_or_else(|| {
                io::Error::other(
                    "SnapFind.app not found. Install it with `brew install --cask snapfind`, \
                     or pass --app <path to SnapFind.app>",
                )
            })?;
            let appex = app.join(APPEX);
            println!("Using {}", app.display());
            // Register the app (for the snapfind:// link Finder's button uses)
            // and its extension, then switch the extension on.
            run(LSREGISTER, &["-f".as_ref(), app.as_os_str()])?;
            run(PLUGINKIT, &["-a".as_ref(), appex.as_os_str()])?;
            run(
                PLUGINKIT,
                &[
                    "-e".as_ref(),
                    "use".as_ref(),
                    "-i".as_ref(),
                    EXTENSION_ID.as_ref(),
                ],
            )?;

            if state()? != State::Enabled {
                println!(
                    "macOS did not switch the extension on. Turn on \"SnapFind\" in System Settings → \
                     General → Login Items & Extensions → Finder (or Extensions → Added Extensions)."
                );
            } else {
                println!("Finder extension is on.");
            }
            if with_hotkey {
                set_agent(&app, true)?;
                let id = app_setting("shortcut").unwrap_or_default();
                println!(
                    "Shortcut {} is on: it searches the folder in the front Finder window.",
                    shortcut_title(&id)
                );
                println!("SnapFind's menu bar icon changes the shortcut or turns it off.");
            }
            if with_tune {
                println!();
                tune::run(tune::Action::Apply, false)?;
            }
            println!();
            println!("Right-click inside any folder → \"Search Here with SnapFind\".");
            println!();
            println!("To add the SnapFind button to Finder's toolbar (one time):");
            println!("  in any Finder window choose View → Customize Toolbar…, then drag");
            println!("  \"SnapFind\" into the toolbar. macOS does not let apps place it there.");
            Ok(())
        }
        Action::Uninstall => {
            run(
                PLUGINKIT,
                &[
                    "-e".as_ref(),
                    "ignore".as_ref(),
                    "-i".as_ref(),
                    EXTENSION_ID.as_ref(),
                ],
            )?;
            let found = find_app(app);
            if let Some(app) = &found {
                set_agent(app, false)?;
            } else {
                quit_app();
            }
            if let Some(app) = found {
                // Best effort: unregistering fails harmlessly if already gone.
                let _ = Command::new(PLUGINKIT)
                    .arg("-r")
                    .arg(app.join(APPEX))
                    .status();
                println!(
                    "Finder extension is off. To delete the app as well, remove {}",
                    app.display()
                );
                println!(
                    "(or `brew uninstall --cask snapfind` if you installed it with Homebrew)."
                );
            } else {
                println!("Finder extension is off.");
            }
            println!(
                "Finder's search scope was left as it is; `snapfind tune --revert` restores the macOS default."
            );
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pluginkit_states() {
        let on = format!("+    {EXTENSION_ID}(0.1.0)\n");
        let off = format!("-    {EXTENSION_ID}(0.1.0)\n");
        let default = format!("     {EXTENSION_ID}(0.1.0)\n");
        assert_eq!(parse_state(&on), State::Enabled);
        assert_eq!(parse_state(&off), State::Disabled);
        assert_eq!(parse_state(&default), State::Disabled);
        assert_eq!(parse_state(""), State::NotRegistered);
        assert_eq!(
            parse_state("+    some.other.extension(1.0)\n"),
            State::NotRegistered
        );
    }
}
