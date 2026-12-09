//! What's new: release notes for the cabinet's What's New card (shown before
//! an update is installed) and the phone remote's What's New page.
//!
//! The notes of the versions up to this one come from CHANGELOG.md, built
//! into the exe; an update's come from its GitHub release (whose text is its
//! CHANGELOG section, see release.yml).

use serde::Serialize;

static CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

/// One version's notes, as Markdown.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Notes {
    pub version: String,
    /// "2026-12-08", or empty when unknown.
    pub date: String,
    pub body: String,
}

/// The newest `n` versions in the built-in CHANGELOG.md, newest first.
pub fn changelog(n: usize) -> Vec<Notes> {
    sections(CHANGELOG).into_iter().take(n).collect()
}

/// The `## [X.Y.Z] - date` sections of a changelog, in file order.
fn sections(text: &str) -> Vec<Notes> {
    let mut out: Vec<Notes> = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## [") {
            if let Some((version, after)) = rest.split_once(']') {
                let date = after.trim().trim_start_matches(['-', '–']).trim().to_string();
                out.push(Notes { version: version.to_string(), date, body: String::new() });
                continue;
            }
        }
        if let Some(n) = out.last_mut() {
            n.body.push_str(line);
            n.body.push('\n');
        }
    }
    for n in &mut out {
        n.body = n.body.trim().to_string();
    }
    out
}

/// A line of the cabinet's card, before wrapping.
#[derive(Debug, Clone, PartialEq, Hash)]
pub enum Line {
    /// "v0.4.13", when the card holds more than one version.
    Version(String),
    /// "Added", "Changed", "Fixed".
    Heading(String),
    Bullet(String),
    Text(String),
}

/// The card's lines for `notes` (newest first), as plain text.
pub fn lines(notes: &[Notes]) -> Vec<Line> {
    let mut out = Vec::new();
    for n in notes {
        if notes.len() > 1 {
            out.push(Line::Version(format!("v{}", n.version)));
        }
        for raw in n.body.trim_start_matches('\u{feff}').lines() {
            let l = raw.trim();
            if l.is_empty() || l.starts_with("## [") {
                continue;
            }
            let hashes = l.chars().take_while(|&c| c == '#').count();
            if (1..=6).contains(&hashes) && l[hashes..].starts_with(' ') {
                out.push(Line::Heading(plain(l.trim_start_matches('#').trim())));
            } else if let Some(b) = l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")) {
                out.push(Line::Bullet(plain(b)));
            } else if raw.starts_with("  ") && matches!(out.last(), Some(Line::Bullet(_))) {
                // A bullet carried on to the next line.
                if let Some(Line::Bullet(b)) = out.last_mut() {
                    b.push(' ');
                    b.push_str(&plain(l));
                }
            } else {
                out.push(Line::Text(plain(l)));
            }
        }
    }
    out
}

/// Markdown text without its marks: `**bold**`, `*italic*`, `` `code` ``
/// and `[text](link)` become their bare text.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '`' => {}
            '_' if out.ends_with(' ') || out.is_empty() || chars.peek().is_none_or(|n| *n == ' ' || n.is_ascii_punctuation()) => {}
            '[' => {
                // [text](link): keep the text, drop the link.
                let rest: String = chars.clone().collect();
                if let Some((text, after)) = rest.split_once("](") {
                    if let Some(close) = after.find(')') {
                        if !text.contains('[') {
                            out.push_str(&plain(text));
                            let skip = text.chars().count() + 2 + after[..close].chars().count() + 1;
                            for _ in 0..skip {
                                chars.next();
                            }
                            continue;
                        }
                    }
                }
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_changelog_sections() {
        let s = sections("# Changelog\n\nIntro.\n\n## [0.4.12] - 2026-12-08\n\n### Changed\n- A\n\n## [0.4.11] - 2026-12-06\n\n### Fixed\n- B\n");
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].version.as_str(), s[0].date.as_str(), s[0].body.as_str()), ("0.4.12", "2026-12-08", "### Changed\n- A"));
        assert_eq!(s[1].body, "### Fixed\n- B");
        let built_in = changelog(3);
        assert_eq!(built_in.len(), 3);
        assert_eq!(built_in[0].version, env!("CARGO_PKG_VERSION"), "CHANGELOG.md's newest section should be this version");
    }

    #[test]
    fn strips_markdown() {
        assert_eq!(plain("**Phone remote:** *Real-time* uses `rate_cap_ms` [here](https://x/y) now"), "Phone remote: Real-time uses rate_cap_ms here now");
        assert_eq!(plain("snake_case stays, _this_ goes"), "snake_case stays, this goes");
        assert_eq!(plain("a [b] c"), "a [b] c");
    }

    #[test]
    fn card_lines() {
        let one = [Notes { version: "1.0.0".into(), date: String::new(), body: "\u{feff}### Added\n- **One**\n  more\n- Two\n\nText".into() }];
        assert_eq!(
            lines(&one),
            vec![Line::Heading("Added".into()), Line::Bullet("One more".into()), Line::Bullet("Two".into()), Line::Text("Text".into())]
        );
        let two = [one[0].clone(), Notes { version: "0.9.0".into(), ..Default::default() }];
        assert_eq!(lines(&two)[0], Line::Version("v1.0.0".into()));
        assert!(lines(&two).contains(&Line::Version("v0.9.0".into())));
    }
}
