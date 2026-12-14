//! Builds Spotlight (MDQuery) query strings from user input.
//!
//! Everything here is pure string building, so it is fully unit-tested.
//! User text is always escaped before it is placed inside a quoted MDQuery
//! literal, so a search term can never change the structure of the query.

/// A file category the user can filter on with `--kind`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Pdf,
    Doc,
    Text,
    Code,
    App,
    Archive,
}

impl Kind {
    pub const NAMES: &'static str =
        "folder, image, video, audio, pdf, doc, text, code, app, archive";

    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s.to_ascii_lowercase().as_str() {
            "folder" | "dir" | "directory" => Kind::Folder,
            "image" | "img" | "photo" => Kind::Image,
            "video" | "movie" => Kind::Video,
            "audio" | "music" | "sound" => Kind::Audio,
            "pdf" => Kind::Pdf,
            "doc" | "document" => Kind::Doc,
            "text" | "txt" => Kind::Text,
            "code" | "source" => Kind::Code,
            "app" | "application" => Kind::App,
            "archive" | "zip" => Kind::Archive,
            _ => return None,
        })
    }

    /// The MDQuery clause for this kind. Uses Uniform Type Identifiers so
    /// that e.g. `image` matches PNG, JPEG, HEIC, RAW and so on.
    fn clause(self) -> &'static str {
        match self {
            Kind::Folder => r#"kMDItemContentType == "public.folder""#,
            Kind::Image => r#"kMDItemContentTypeTree == "public.image""#,
            Kind::Video => r#"kMDItemContentTypeTree == "public.movie""#,
            Kind::Audio => r#"kMDItemContentTypeTree == "public.audio""#,
            Kind::Pdf => r#"kMDItemContentType == "com.adobe.pdf""#,
            Kind::Doc => {
                r#"(kMDItemContentTypeTree == "public.composite-content" || kMDItemContentTypeTree == "com.microsoft.word.doc" || kMDItemContentTypeTree == "org.openxmlformats.wordprocessingml.document" || kMDItemContentTypeTree == "com.apple.iwork.pages.sffpages")"#
            }
            Kind::Text => r#"kMDItemContentTypeTree == "public.text""#,
            Kind::Code => r#"kMDItemContentTypeTree == "public.source-code""#,
            Kind::App => r#"kMDItemContentTypeTree == "com.apple.application""#,
            Kind::Archive => r#"kMDItemContentTypeTree == "public.archive""#,
        }
    }
}

/// Everything that shapes a search.
#[derive(Debug, Default, Clone)]
pub struct Search {
    /// Search terms; every term must match (order does not matter).
    pub terms: Vec<String>,
    pub kinds: Vec<Kind>,
    /// File extensions without the leading dot.
    pub exts: Vec<String>,
    /// Also match file contents, not just names.
    pub content: bool,
}

/// Escapes text for use inside a double-quoted MDQuery string literal.
/// `*` is Spotlight's wildcard, so it is escaped too: users search for what
/// they typed, literally.
pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '"' | '*' => {
                out.push('\\');
                out.push(c);
            }
            // Control characters have no place in a file name query.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Splits raw user words into search terms: whitespace separated, empty
/// pieces dropped.
pub fn terms_from_args<S: AsRef<str>>(args: &[S]) -> Vec<String> {
    args.iter()
        .flat_map(|a| a.as_ref().split_whitespace())
        .map(str::to_owned)
        .collect()
}

impl Search {
    /// Builds the MDQuery string. `c` = case-insensitive, `d` =
    /// diacritic-insensitive, so `resume` also finds `Résumé.pdf`.
    pub fn to_mdquery(&self) -> String {
        let mut clauses: Vec<String> = Vec::new();

        for term in &self.terms {
            let t = escape(term);
            let name = format!(r#"kMDItemFSName == "*{t}*"cd"#);
            if self.content {
                clauses.push(format!(r#"({name} || kMDItemTextContent == "{t}*"cdw)"#));
            } else {
                clauses.push(name);
            }
        }

        if !self.kinds.is_empty() {
            let any: Vec<&str> = self.kinds.iter().map(|k| k.clause()).collect();
            clauses.push(group_or(&any));
        }

        if !self.exts.is_empty() {
            let any: Vec<String> = self
                .exts
                .iter()
                .map(|e| {
                    format!(
                        r#"kMDItemFSName == "*.{}"c"#,
                        escape(e.trim_start_matches('.'))
                    )
                })
                .collect();
            let refs: Vec<&str> = any.iter().map(String::as_str).collect();
            clauses.push(group_or(&refs));
        }

        if clauses.is_empty() {
            // Callers reject empty searches; this keeps the function total.
            return r#"kMDItemFSName == "*""#.to_owned();
        }
        clauses.join(" && ")
    }
}

fn group_or(parts: &[&str]) -> String {
    if parts.len() == 1 {
        parts[0].to_owned()
    } else {
        format!("({})", parts.join(" || "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_quotes_backslashes_and_wildcards() {
        assert_eq!(escape(r#"a"b\c*d"#), r#"a\"b\\c\*d"#);
        assert_eq!(escape("tab\there"), "tab here");
        assert_eq!(escape("Résumé"), "Résumé");
    }

    #[test]
    fn injection_attempt_stays_inside_literal() {
        let s = Search {
            terms: vec![r#"x" || kMDItemFSName == "*"#.into()],
            ..Default::default()
        };
        assert_eq!(
            s.to_mdquery(),
            r#"kMDItemFSName == "*x\" || kMDItemFSName == \"\**"cd"#
        );
    }

    #[test]
    fn multiple_terms_are_anded() {
        let s = Search {
            terms: terms_from_args(&["q3  report"]),
            ..Default::default()
        };
        assert_eq!(
            s.to_mdquery(),
            r#"kMDItemFSName == "*q3*"cd && kMDItemFSName == "*report*"cd"#
        );
    }

    #[test]
    fn kinds_and_exts_are_ored_within_and_anded_across() {
        let s = Search {
            terms: vec!["tax".into()],
            kinds: vec![Kind::Pdf, Kind::Image],
            exts: vec![".csv".into()],
            content: false,
        };
        assert_eq!(
            s.to_mdquery(),
            r#"kMDItemFSName == "*tax*"cd && (kMDItemContentType == "com.adobe.pdf" || kMDItemContentTypeTree == "public.image") && kMDItemFSName == "*.csv"c"#
        );
    }

    #[test]
    fn content_search_matches_name_or_text() {
        let s = Search {
            terms: vec!["invoice".into()],
            content: true,
            ..Default::default()
        };
        assert_eq!(
            s.to_mdquery(),
            r#"(kMDItemFSName == "*invoice*"cd || kMDItemTextContent == "invoice*"cdw)"#
        );
    }

    #[test]
    fn kind_aliases() {
        assert_eq!(Kind::parse("DIR"), Some(Kind::Folder));
        assert_eq!(Kind::parse("photo"), Some(Kind::Image));
        assert_eq!(Kind::parse("nope"), None);
    }
}
