//! Reads a table's script (from its .vbs override, else from the .vpx) and
//! pulls out the string literals that name its companion files: ROM, PUP
//! pack, music folder, UltraDMD/FlexDMD folder.

use anyhow::{Context, Result};
use std::io::Read;
use std::path::Path;

/// The script stored in a .vpx: a BIFF record stream in GameStg/GameData,
/// where the CODE record is followed by an i32 length and the script bytes.
pub fn vpx_script(vpx: &Path) -> Result<String> {
    let mut comp = cfb::open(vpx).with_context(|| format!("opening {}", vpx.display()))?;
    let mut data = Vec::new();
    comp.open_stream("/GameStg/GameData")
        .context("no GameStg/GameData stream")?
        .read_to_end(&mut data)?;
    let bytes = code_record(&data).context("no script (CODE record) in the table")?;
    Ok(latin1(bytes))
}

fn i32_at(d: &[u8], at: usize) -> Option<usize> {
    let b = d.get(at..at + 4)?;
    let v = i32::from_le_bytes(b.try_into().ok()?);
    usize::try_from(v).ok()
}

fn code_record(d: &[u8]) -> Option<&[u8]> {
    let take = |at: usize| -> Option<&[u8]> {
        let n = i32_at(d, at)?;
        d.get(at + 4..at + 4 + n)
    };
    // Walk the records properly first.
    let mut pos = 0;
    while let Some(len) = i32_at(d, pos) {
        if len < 4 || pos + 4 + len > d.len() {
            break;
        }
        if &d[pos + 4..pos + 8] == b"CODE" {
            return take(pos + 8);
        }
        pos += 4 + len;
    }
    // Fall back to a search for the tag, for files the walk doesn't follow.
    let pat = [4u8, 0, 0, 0, b'C', b'O', b'D', b'E'];
    d.windows(8)
        .position(|w| w == pat)
        .and_then(|p| take(p + 8))
}

/// VBScript files are ANSI; Windows-1252 and Latin-1 agree on every
/// character that can appear in a file name we care about.
pub fn latin1(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect(),
    }
}

/// The table's effective script: the .vbs override when there is one (that's
/// what VPX runs), else the one inside the .vpx.
pub fn table_script(vpx: &Path) -> Result<String> {
    let vbs = vpx.with_extension("vbs");
    if vbs.is_file() {
        return Ok(latin1(&std::fs::read(&vbs)?));
    }
    vpx_script(vpx)
}

/// String literals outside comments ("" is an escaped quote). Comments are
/// `'` and a `Rem` statement (at the line start or after `:`).
pub fn literals(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in script.lines() {
        let mut cur: Option<String> = None;
        let mut stmt_start = true;
        let mut it = line.char_indices().peekable();
        while let Some((i, c)) = it.next() {
            if let Some(s) = cur.as_mut() {
                if c == '"' {
                    if it.peek().map(|&(_, n)| n) == Some('"') {
                        it.next();
                        s.push('"');
                    } else {
                        out.push(cur.take().unwrap());
                    }
                } else {
                    s.push(c);
                }
                continue;
            }
            match c {
                '"' => {
                    cur = Some(String::new());
                    stmt_start = false;
                }
                '\'' => break,
                ':' => stmt_start = true,
                c if c.is_whitespace() => {}
                _ => {
                    if stmt_start && is_rem(&line[i..]) {
                        break;
                    }
                    stmt_start = false;
                }
            }
        }
    }
    out
}

fn is_rem(rest: &str) -> bool {
    let b = rest.as_bytes();
    b.len() >= 3
        && b[..3].eq_ignore_ascii_case(b"rem")
        && b.get(3).map(|c| c.is_ascii_whitespace()).unwrap_or(true)
}

/// A literal as a relative path: separators unified, leading `.\`, `\`
/// and trailing separators dropped.
pub fn clean_path(lit: &str) -> String {
    let mut s = lit.trim().replace('/', "\\");
    loop {
        if let Some(r) = s.strip_prefix(".\\") {
            s = r.to_string();
        } else if let Some(r) = s.strip_prefix('\\') {
            s = r.to_string();
        } else {
            break;
        }
    }
    s.trim_end_matches('\\').to_string()
}

/// First path component of a literal.
pub fn first_component(lit: &str) -> String {
    clean_path(lit).split('\\').next().unwrap_or("").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literals_skip_comments() {
        let s = "Const cGameName = \"acd_170h\" ' \"not_this\"\n\
                 'cGameName = \"old_rom\"\n\
                 Rem \"nope\"\n\
                 x = \"say \"\"hi\"\"\" : Rem \"nope2\"\n\
                 PlayMusic \"KISS\\track 1.mp3\"\n\
                 Remember = \"keep\"";
        assert_eq!(
            literals(s),
            vec!["acd_170h", "say \"hi\"", "KISS\\track 1.mp3", "keep"]
        );
    }

    #[test]
    fn paths() {
        assert_eq!(clean_path("./Futurama.flexDMD/"), "Futurama.flexDMD");
        assert_eq!(first_component("\\KISS.UltraDMD"), "KISS.UltraDMD");
        assert_eq!(first_component("KISS/track.mp3"), "KISS");
    }

    #[test]
    fn code_record_walk() {
        let mut d = Vec::new();
        d.extend_from_slice(&8i32.to_le_bytes());
        d.extend_from_slice(b"NAME1234");
        d.extend_from_slice(&4i32.to_le_bytes());
        d.extend_from_slice(b"CODE");
        d.extend_from_slice(&5i32.to_le_bytes());
        d.extend_from_slice(b"x=\"a\"");
        assert_eq!(code_record(&d), Some(&b"x=\"a\""[..]));
    }
}
