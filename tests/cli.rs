//! End-to-end checks of the compiled binary. These avoid depending on the
//! Spotlight index (CI runners often have it disabled), so they cover the
//! command-line contract: help, version, exit codes and error messages.

use std::process::Command;

fn snapfind(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_snapfind"))
        .args(args)
        .output()
        .expect("failed to run snapfind")
}

#[test]
fn version() {
    let out = snapfind(&["--version"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert_eq!(
        stdout.trim(),
        format!("snapfind {}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn help_mentions_usage_and_tune() {
    let out = snapfind(&["--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("USAGE:"));
    assert!(stdout.contains("snapfind tune"));
}

#[test]
fn no_query_is_a_usage_error() {
    let out = snapfind(&[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("nothing to search for"));
}

#[test]
fn unknown_flag_is_a_usage_error() {
    let out = snapfind(&["x", "--definitely-not-a-flag"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn missing_folder_is_reported() {
    let out = snapfind(&["x", "--in", "/definitely/not/a/real/folder"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("--in"));
}
