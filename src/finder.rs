//! Hands results back to Finder: reveal a file, or open a Finder window
//! (a "smart folder") that runs the same precise query.

use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const OPEN: &str = "/usr/bin/open";

/// Selects `path` in a Finder window (same as "Show in Finder").
pub fn reveal(path: &Path) -> io::Result<()> {
    run(Command::new(OPEN).arg("-R").arg(path))
}

/// Writes a `.savedSearch` file for `query` into the temp directory and
/// opens it, which shows the results in a regular Finder window.
pub fn open_saved_search(query: &str, scopes: &[PathBuf]) -> io::Result<PathBuf> {
    let xml = saved_search_xml(query, scopes);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!(
        "snapfind-{}-{}.savedSearch",
        std::process::id(),
        nanos
    ));
    // create_new: never follow or overwrite an existing file.
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    f.write_all(xml.as_bytes())?;
    drop(f);
    run(Command::new(OPEN).arg(&path))?;
    Ok(path)
}

fn run(cmd: &mut Command) -> io::Result<()> {
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("`open` exited with {status}")))
    }
}

/// Escapes text for an XML element body.
fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

/// The property list Finder reads for a saved search ("smart folder").
fn saved_search_xml(query: &str, scopes: &[PathBuf]) -> String {
    let q = xml_escape(query);
    let scope_items: Vec<String> = if scopes.is_empty() {
        vec!["kMDQueryScopeComputer".to_owned()]
    } else {
        scopes
            .iter()
            .map(|p| xml_escape(&p.to_string_lossy()))
            .collect()
    };
    let scope_xml: String = scope_items
        .iter()
        .map(|s| format!("\t\t\t<string>{s}</string>\n"))
        .collect();

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CompatibleVersion</key>
	<integer>1</integer>
	<key>RawQuery</key>
	<string>{q}</string>
	<key>RawQueryDict</key>
	<dict>
		<key>FinderFilesOnly</key>
		<true/>
		<key>RawQuery</key>
		<string>{q}</string>
		<key>SearchScopes</key>
		<array>
{scope_xml}		</array>
		<key>UserFilesOnly</key>
		<true/>
	</dict>
	<key>SearchCriteria</key>
	<dict>
		<key>CurrentFolderPath</key>
		<array>
{scope_xml}		</array>
		<key>FXScopeArrayOfPaths</key>
		<array>
{scope_xml}		</array>
	</dict>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_is_escaped() {
        assert_eq!(xml_escape(r#"<a & "b">"#), "&lt;a &amp; &quot;b&quot;&gt;");
    }

    #[test]
    fn saved_search_contains_query_and_scope() {
        let xml = saved_search_xml(
            r#"kMDItemFSName == "*a&b*"cd"#,
            &[PathBuf::from("/Users/me/Docs")],
        );
        assert!(xml.contains("<string>kMDItemFSName == &quot;*a&amp;b*&quot;cd</string>"));
        assert!(xml.contains("<string>/Users/me/Docs</string>"));
        assert!(!xml.contains("kMDQueryScopeComputer"));
    }

    #[test]
    fn saved_search_defaults_to_this_mac() {
        let xml = saved_search_xml("x", &[]);
        assert!(xml.contains("<string>kMDQueryScopeComputer</string>"));
    }
}
