//! "B2S FullDMD fix" for 10.9: B2S, Nixie and PUP score views all have
//! priority 0 and Nixie registers first, so a B2S backglass with FullDMD art
//! loses to Nixie's plain DMD. And 10.9 ignores DmdDevice.ini, so with B2S
//! on top the DMD sits where the .directb2s says (<Displays><DMD .../>), in
//! DMDImage pixels. This writes both into the 10.9 copies:
//! - `[ScoreView] Priority.B2S = 1` in the table .ini
//! - `<Displays><DMD Target="ScoreView" X Y W H/>` in the .directb2s, from
//!   DmdDevice.ini's virtualdmd position, made relative to the FullDMD
//!   screen (PinUpPlayer.ini INFO5) and scaled to the DMDImage size.

use anyhow::{bail, Context, Result};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
}

/// A tiny INI reader: section and key names compared without case.
#[derive(Debug, Clone, Default)]
pub struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut ini = Ini::default();
        for line in text.lines() {
            let l = line.trim();
            if l.starts_with('[') && l.ends_with(']') {
                ini.sections.push((l[1..l.len() - 1].trim().to_string(), Vec::new()));
            } else if let Some((k, v)) = l.split_once('=') {
                if l.starts_with(';') || l.starts_with('#') {
                    continue;
                }
                if let Some(s) = ini.sections.last_mut() {
                    s.1.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
        }
        ini
    }

    pub fn load(path: &Path) -> Option<Self> {
        let b = std::fs::read(path).ok()?;
        Some(Self::parse(&crate::scan::latin1(&b)))
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.sections
            .iter()
            .filter(|(s, _)| s.eq_ignore_ascii_case(section))
            .flat_map(|(_, kv)| kv.iter())
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    fn num(&self, section: &str, key: &str) -> Option<i64> {
        self.get(section, key)?.parse::<f64>().ok().map(|f| f.round() as i64)
    }
}

/// Screen geometry from the cabinet's own config.
#[derive(Debug, Clone, Default)]
pub struct Screens {
    pub dmddevice: Option<Ini>,
    /// PinUpPlayer.ini INFO5 (FullDMD).
    pub fulldmd: Option<Rect>,
    /// PinUpPlayer.ini INFO1 (DMD), the last fallback for the DMD position.
    pub popper_dmd: Option<Rect>,
}

fn popper_rect(ini: &Ini, section: &str) -> Option<Rect> {
    Some(Rect {
        x: ini.num(section, "ScreenXPos")?,
        y: ini.num(section, "ScreenYPos")?,
        w: ini.num(section, "ScreenWidth")?,
        h: ini.num(section, "ScreenHeight")?,
    })
    .filter(|r| r.w > 0 && r.h > 0)
}

impl Screens {
    pub fn load(vpm: &Path, popper_dir: &Path) -> Self {
        let pup = Ini::load(&popper_dir.join("PinUpPlayer.ini"));
        Screens {
            dmddevice: Ini::load(&vpm.join("DmdDevice.ini")),
            fulldmd: pup.as_ref().and_then(|i| popper_rect(i, "INFO5")),
            popper_dmd: pup.as_ref().and_then(|i| popper_rect(i, "INFO1")),
        }
    }

    /// The virtual DMD's screen position for a ROM, and where it came from.
    pub fn dmd_for(&self, rom: Option<&str>) -> Option<(Rect, String)> {
        if let Some(d) = &self.dmddevice {
            let global = |k: &str| d.num("virtualdmd", k);
            if let Some(rom) = rom {
                let per = |k: &str| d.num(rom, &format!("virtualdmd {k}"));
                if ["left", "top", "width", "height"].iter().any(|k| per(k).is_some()) {
                    let r = Rect {
                        x: per("left").or(global("left"))?,
                        y: per("top").or(global("top"))?,
                        w: per("width").or(global("width"))?,
                        h: per("height").or(global("height"))?,
                    };
                    return Some((r, format!("DmdDevice.ini [{rom}]")));
                }
            }
            if let (Some(x), Some(y), Some(w), Some(h)) = (global("left"), global("top"), global("width"), global("height")) {
                return Some((Rect { x, y, w, h }, "DmdDevice.ini [virtualdmd]".into()));
            }
        }
        self.popper_dmd.map(|r| (r, "PinUpPlayer.ini INFO1 (DMD)".into()))
    }
}

/// DMD position in DMDImage pixels.
pub fn scale(dmd: Rect, full: Rect, img_w: i64, img_h: i64) -> Rect {
    let sx = img_w as f64 / full.w as f64;
    let sy = img_h as f64 / full.h as f64;
    Rect {
        x: (((dmd.x - full.x) as f64) * sx).round() as i64,
        y: (((dmd.y - full.y) as f64) * sy).round() as i64,
        w: (dmd.w as f64 * sx).round() as i64,
        h: (dmd.h as f64 * sy).round() as i64,
    }
}

/// Width and height of a PNG or JPEG.
pub fn image_size(b: &[u8]) -> Option<(i64, i64)> {
    if b.len() >= 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
        return Some((w as i64, h as i64));
    }
    if b.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]);
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]);
                return Some((w as i64, h as i64));
            }
            i += 2 + len;
        }
    }
    None
}

/// The DMDImage's size, if the backglass has FullDMD art.
fn dmd_image_size(xml: &str) -> Option<(i64, i64)> {
    use base64::Engine;
    let start = xml.find("<DMDImage")?;
    let rest = &xml[start..];
    let v = rest.find("Value=\"")? + 7;
    let end = rest[v..].find('"')?;
    // Only the first few KB are needed for the header; decode a prefix that
    // is a whole number of base64 quads.
    let cleaned: String = rest[v..v + end]
        .replace("&#xD;", "")
        .replace("&#xA;", "")
        .chars()
        .filter(|c| !c.is_whitespace())
        .take(64 * 1024)
        .collect();
    let n = cleaned.len() / 4 * 4;
    let bytes = base64::engine::general_purpose::STANDARD.decode(&cleaned[..n]).ok()?;
    image_size(&bytes)
}

pub enum B2sOutcome {
    Added(Rect, String),
    AlreadySet,
    NoFullDmdArt,
}

/// Adds the DMD position to a .directb2s (in place).
pub fn fix_directb2s(path: &Path, screens: &Screens, rom: Option<&str>) -> Result<B2sOutcome> {
    let bytes = std::fs::read(path)?;
    let xml = String::from_utf8(bytes).context("the .directb2s is not UTF-8")?;
    if xml.contains("<Displays") {
        return Ok(B2sOutcome::AlreadySet);
    }
    let Some((iw, ih)) = dmd_image_size(&xml) else { return Ok(B2sOutcome::NoFullDmdArt) };
    let full = screens.fulldmd.context("no FullDMD screen (INFO5) in PinUpPlayer.ini")?;
    let (dmd, src) = screens.dmd_for(rom).context("no virtual DMD position in DmdDevice.ini or PinUpPlayer.ini")?;
    let r = scale(dmd, full, iw, ih);
    if r.w <= 0 || r.h <= 0 || r.x < 0 || r.y < 0 || r.x + r.w > iw || r.y + r.h > ih {
        bail!("the DMD from {src} ({},{} {}x{}) falls outside the FullDMD art ({iw}x{ih}) once scaled", dmd.x, dmd.y, dmd.w, dmd.h);
    }
    let close = xml.rfind("</DirectB2SData>").context("no </DirectB2SData>")?;
    let nl = if xml.contains("\r\n") { "\r\n" } else { "\n" };
    let block = format!(
        "  <Displays>{nl}    <DMD Target=\"ScoreView\" X=\"{}\" Y=\"{}\" W=\"{}\" H=\"{}\" />{nl}  </Displays>{nl}",
        r.x, r.y, r.w, r.h
    );
    let mut out = String::with_capacity(xml.len() + block.len());
    out.push_str(&xml[..close]);
    out.push_str(&block);
    out.push_str(&xml[close..]);
    let tmp = path.with_extension("directb2s.tmp");
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, path)?;
    Ok(B2sOutcome::Added(r, format!("{src}: {},{} {}x{}; art {iw}x{ih}", dmd.x, dmd.y, dmd.w, dmd.h)))
}

/// Sets `[ScoreView] Priority.B2S = 1` in the table .ini unless it is set.
/// Returns false when the key was already there.
pub fn fix_table_ini(path: &Path) -> Result<bool> {
    let text = if path.exists() { crate::scan::latin1(&std::fs::read(path)?) } else { String::new() };
    if Ini::parse(&text).get("ScoreView", "Priority.B2S").is_some_and(|v| !v.is_empty()) {
        return Ok(false);
    }
    let nl = if text.contains("\r\n") || text.is_empty() { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let sec = lines.iter().position(|l| l.trim().eq_ignore_ascii_case("[ScoreView]"));
    match sec {
        Some(i) => {
            // Replace an empty `Priority.B2S =` in the section, else add the key.
            let end = lines[i + 1..].iter().position(|l| l.trim().starts_with('[')).map(|p| i + 1 + p).unwrap_or(lines.len());
            let existing = (i + 1..end).find(|&j| {
                lines[j].split_once('=').map(|(k, _)| k.trim().eq_ignore_ascii_case("Priority.B2S")).unwrap_or(false)
            });
            match existing {
                Some(j) => lines[j] = "Priority.B2S = 1".into(),
                None => lines.insert(i + 1, "Priority.B2S = 1".into()),
            }
        }
        None => {
            if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                lines.push(String::new());
            }
            lines.push("[ScoreView]".into());
            lines.push("Priority.B2S = 1".into());
        }
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    std::fs::write(path, out.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acdc_numbers() {
        // AC/DC on the cabinet: virtual DMD 4089,470 1425x350 on the
        // FullDMD at 3840,0 1920x1080, art 1914x1076 -> 248/468/1421/349.
        let r = scale(Rect { x: 4089, y: 470, w: 1425, h: 350 }, Rect { x: 3840, y: 0, w: 1920, h: 1080 }, 1914, 1076);
        assert_eq!(r, Rect { x: 248, y: 468, w: 1421, h: 349 });
    }

    #[test]
    fn dmd_lookup() {
        let d = Ini::parse("[virtualdmd]\nleft = 4086\ntop = 359\nwidth = 1427\nheight = 357\n[wcs_l2]\nvirtualdmd left = 3870\nvirtualdmd top = 593\n");
        let s = Screens { dmddevice: Some(d), fulldmd: None, popper_dmd: None };
        let (r, src) = s.dmd_for(Some("WCS_L2")).unwrap();
        assert_eq!(r, Rect { x: 3870, y: 593, w: 1427, h: 357 });
        assert!(src.to_lowercase().contains("wcs_l2"));
        assert_eq!(s.dmd_for(Some("other")).unwrap().0.x, 4086);
    }

    #[test]
    fn ini_and_b2s_edits() {
        let d = std::env::temp_dir().join(format!("vpxmig-b2s-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let ini = d.join("t.ini");
        std::fs::write(&ini, "[Player]\r\nX = 1\r\n").unwrap();
        assert!(fix_table_ini(&ini).unwrap());
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(t.contains("[ScoreView]\r\nPriority.B2S = 1\r\n"), "{t:?}");
        assert!(!fix_table_ini(&ini).unwrap());

        // A 1914x1076 PNG header as the DMDImage.
        use base64::Engine;
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&1914u32.to_be_bytes());
        png.extend_from_slice(&1076u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        let b64 = base64::engine::general_purpose::STANDARD.encode(&png);
        let b2s = d.join("t.directb2s");
        std::fs::write(&b2s, format!("<DirectB2SData Version=\"1.27\">\r\n  <Images>\r\n    <DMDImage Value=\"{b64}\" />\r\n  </Images>\r\n</DirectB2SData>")).unwrap();
        let s = Screens {
            dmddevice: Some(Ini::parse("[acd_170h]\nvirtualdmd left = 4089\nvirtualdmd top = 470\nvirtualdmd width = 1425\nvirtualdmd height = 350\n")),
            fulldmd: Some(Rect { x: 3840, y: 0, w: 1920, h: 1080 }),
            popper_dmd: None,
        };
        match fix_directb2s(&b2s, &s, Some("acd_170h")).unwrap() {
            B2sOutcome::Added(r, _) => assert_eq!(r, Rect { x: 248, y: 468, w: 1421, h: 349 }),
            _ => panic!("not added"),
        }
        let t = std::fs::read_to_string(&b2s).unwrap();
        assert!(t.contains("<DMD Target=\"ScoreView\" X=\"248\" Y=\"468\" W=\"1421\" H=\"349\" />"));
        assert!(t.trim_end().ends_with("</DirectB2SData>"));
        assert!(matches!(fix_directb2s(&b2s, &s, Some("acd_170h")).unwrap(), B2sOutcome::AlreadySet));
        let _ = std::fs::remove_dir_all(&d);
    }
}
