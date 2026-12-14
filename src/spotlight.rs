//! Runs Spotlight queries through Apple's own `/usr/bin/mdfind`.
//!
//! We call the system binary by absolute path (never through `$PATH` or a
//! shell) and pass the query as a single argument, so nothing the user types
//! is ever interpreted by a shell.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader};
use std::os::unix::ffi::OsStringExt;
use std::path::Path;
use std::process::{Command, Stdio};

const MDFIND: &str = "/usr/bin/mdfind";

/// Upper bound on raw Spotlight matches we read before ranking. Generous
/// enough for any real search, small enough to stay instant.
pub const MAX_RAW: usize = 20_000;

/// Runs `query`, optionally restricted to `scope`, and returns matching
/// paths (at most [`MAX_RAW`]).
pub fn find(query: &str, scope: Option<&Path>) -> io::Result<Vec<OsString>> {
    let mut cmd = Command::new(MDFIND);
    cmd.arg("-0");
    if let Some(dir) = scope {
        cmd.arg("-onlyin").arg(dir);
    }
    cmd.arg(query)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // mdfind logs locale chatter to stderr; it is not useful to users.
        .stderr(Stdio::null());

    let mut child = cmd
        .spawn()
        .map_err(|e| io::Error::new(e.kind(), format!("could not run {MDFIND}: {e}")))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let mut reader = BufReader::new(stdout);

    let mut out = Vec::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(0, &mut buf)? == 0 {
            break;
        }
        if buf.last() == Some(&0) {
            buf.pop();
        }
        if buf.is_empty() {
            continue;
        }
        out.push(OsString::from_vec(std::mem::take(&mut buf)));
        if out.len() >= MAX_RAW {
            // We have plenty; stop Spotlight early instead of draining it.
            let _ = child.kill();
            break;
        }
    }
    let _ = child.wait();
    Ok(out)
}
