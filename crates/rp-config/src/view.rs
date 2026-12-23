//! VPX's cabinet view (10.8 and 10.9) of a table ("Window" mode): where a point of the
//! table lands on the playfield screen, and which scale and vertical offset
//! put two chosen lines on the screen's top and bottom edges.
//!
//! The projection follows VPX's own (`ViewSetup::ComputeMVP`), as seen by
//! the player: up the screen is towards the backglass. It was checked on a
//! cabinet against real captures (within a pixel of 3840). Only the
//! up-and-down direction along the table's middle is needed, so it is worked
//! out in one plane: `y` runs down the table, `z` up from the playfield.

use crate::options::Format;
use crate::vpx::Ini;
use anyhow::{bail, Context, Result};
use std::path::Path;

/// VPX units per centimetre.
const CM: f64 = 50.0 / (2.54 * 1.0625);
/// The section of a table's `.ini` that holds its saved view.
pub const VIEW_SECTION: &str = "TableOverride";
/// What the scales and the vertical offset may be: VPX 10.9 takes nothing
/// else. 10.8 takes anything, so there it's what still makes sense.
pub fn limits(format: Format) -> ((f64, f64), (f64, f64)) {
    match format {
        Format::V10_8 => ((0.2, 4.0), (-100.0, 100.0)),
        Format::V10_9 => ((0.5, 1.5), (-20.0, 50.0)),
    }
}
/// How high the parts at the very top of the screen are taken to be, as a
/// share of the window's height there: a picture can't tell, and what shows
/// there is mostly the back wall and ramps, not the playfield. A second
/// round from the new picture makes up for most of a wrong guess.
const TOP_HEIGHT: f64 = 0.68;

/// Everything that decides a table's cabinet view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CabView {
    /// The playfield's near and far ends, in VPX units.
    pub top: f64,
    pub bottom: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    /// Centimetres.
    pub vofs: f64,
    /// Heights of the screen's far and near edges above the playfield.
    pub window_top: f64,
    pub window_bottom: f64,
    /// The screen's long side in centimetres, and its slope in degrees.
    pub screen: f64,
    pub inclination: f64,
    /// The player's eyes from the screen's near edge, in centimetres.
    pub player_y: f64,
    pub player_z: f64,
    /// Whose projection it is.
    pub format: Format,
}

/// One plane of the projection, ready to use.
struct Plane {
    /// Table to eye space: scale about the table's middle, then the eye.
    k: f64,
    mid: f64,
    wbot: f64,
    eye_y: f64,
    eye_z: f64,
    sin: f64,
    cos: f64,
    centre: f64,
    half: f64,
}

impl CabView {
    fn plane(&self) -> Plane {
        let (h, wt, wb) = (self.bottom, self.window_top, self.window_bottom);
        // How much bigger the table is than the screen, end to end.
        // 10.8 takes every table to start at 0 here.
        let long = if self.format == Format::V10_8 { h } else { h - self.top };
        let slope = (wt - wb).atan2(long);
        let r2v = (long / CM / slope.cos()) / self.screen;
        let inc = (wt - wb).atan2(h);
        // The eyes, turned from the room's axes to the playfield's.
        let a = inc - self.inclination.to_radians();
        let (py, pz) = (self.player_y * CM, self.player_z * CM);
        let vy = py * a.cos() - pz * a.sin();
        let vz = py * a.sin() + pz * a.cos() + wb * self.scale_y / r2v;
        let mut p = Plane { k: 1.0 / r2v, mid: 0.5 * h, wbot: wb, eye_y: vy + h, eye_z: vz, sin: inc.sin(), cos: inc.cos(), centre: 0.0, half: 1.0 };
        // The screen's edges: where the unscaled table's window ends land.
        let (t, b) = (p.slope(self.top, wt), p.slope(h, wb));
        p.half = 0.5 * (t - b).abs();
        p.centre = 0.5 * (t + b) + (t - b).abs() / (self.screen * r2v / self.scale_y) * self.vofs;
        p.k = self.scale_y / r2v;
        p
    }

    /// Where the point at `y`, `z` shows: 0 is the screen's top edge, 1 its bottom.
    pub fn screen_pos(&self, y: f64, z: f64) -> f64 {
        self.plane().pos(y, z)
    }

    /// The point at height `z` that shows at `pos` (outside 0..1 too).
    fn table_y(&self, pos: f64, z: f64) -> f64 {
        let p = self.plane();
        let (mut lo, mut hi) = (-2.0 * self.bottom, 3.0 * self.bottom);
        for _ in 0..60 {
            let m = 0.5 * (lo + hi);
            if p.pos(m, z) < pos {
                lo = m;
            } else {
                hi = m;
            }
        }
        0.5 * (lo + hi)
    }

    /// Where `other`'s screen edges (the same table and screen, another scale
    /// or offset) show in this view, for marks that start from it.
    pub fn edges_of(&self, other: &CabView) -> (f64, f64) {
        let zt = TOP_HEIGHT * self.window_top;
        (self.screen_pos(other.table_y(0.0, zt), zt), self.screen_pos(other.table_y(1.0, 0.0), 0.0))
    }

    /// The view that puts what now shows at `top` on the screen's top edge
    /// and what shows at `bottom` on its bottom edge (0..1 down the screen;
    /// a little outside it reaches past what the picture shows). `stretch`
    /// is the width's scale over the length's (1 keeps the table's shape).
    pub fn fitted(&self, top: f64, bottom: f64, stretch: f64) -> Result<CabView> {
        if !(top.is_finite() && bottom.is_finite() && stretch.is_finite()) || bottom - top < 0.3 {
            bail!("The top and bottom edges are too close together");
        }
        let zt = TOP_HEIGHT * self.window_top;
        let (yt, yb) = (self.table_y(top, zt), self.table_y(bottom, 0.0));
        // For each scale one offset puts the top line right (the picture
        // moves evenly with it); the scale then puts the bottom line right.
        let with_scale = |s: f64| {
            let v = CabView { scale_x: s * stretch, scale_y: s, vofs: 0.0, ..*self };
            let at0 = v.screen_pos(yt, zt);
            let at1 = CabView { vofs: 1.0, ..v }.screen_pos(yt, zt);
            CabView { vofs: -at0 / (at1 - at0), ..v }
        };
        let (mut lo, mut hi) = (0.2, 5.0);
        for _ in 0..50 {
            let m = 0.5 * (lo + hi);
            if with_scale(m).screen_pos(yb, 0.0) < 1.0 {
                lo = m;
            } else {
                hi = m;
            }
        }
        let v = with_scale(0.5 * (lo + hi));
        let within = |x: f64, r: (f64, f64)| x.is_finite() && x >= r.0 && x <= r.1;
        let (scale, offset) = limits(self.format);
        if !within(v.scale_y, scale) || !within(v.scale_x, scale) {
            bail!("That needs a scale of {:.2} x {:.2}, and it can only be {} to {}", v.scale_x, v.scale_y, scale.0, scale.1);
        }
        if !within(v.vofs, offset) {
            bail!("That needs a vertical offset of {:.1} cm, and it can only be {} to {}", v.vofs, offset.0, offset.1);
        }
        Ok(v)
    }

    /// The view `table` (a `.vpx`) starts with, from its own settings file
    /// over VPX's (`main`). Says in plain words why when it can't be fitted.
    pub fn read(table: &Path, format: Format, table_ini: &Ini, main: &Ini) -> Result<CabView> {
        let get = |section: &str, key: &str| table_ini.get(section, key).or_else(|| main.get(section, key));
        // 10.8 takes a decimal comma too.
        let parsed = |v: &str| if format == Format::V10_8 { v.replacen(',', ".", 1).parse::<f64>().ok() } else { v.parse::<f64>().ok() };
        let num = |section: &str, key: &str, default: f64| -> Result<f64> {
            match get(section, key) {
                Some(v) => parsed(v).filter(|v| v.is_finite()).with_context(|| format!("{key} = {v} isn't a number")),
                None => Ok(default),
            }
        };
        if num("Player", "BGSet", 0.0)? != 1.0 {
            bail!("VPX isn't set to its Cabinet view (F12, View Mode)");
        }
        if format == Format::V10_9 && num("Player", "CabinetAutofitMode", 0.0)? != 0.0 {
            bail!("VPX's Cabinet Autofit is on, which replaces each table's own view. Turn it off first");
        }
        let own = |key: &str| table_ini.get(VIEW_SECTION, key).and_then(parsed).filter(|v| v.is_finite());
        let (Some(scale_x), Some(scale_y), Some(vofs), Some(window_top), Some(window_bottom)) = (own("ViewCabScaleX"), own("ViewCabScaleY"), own("ViewCabVOfs"), own("ViewCabWindowTop"), own("ViewCabWindowBot")) else {
            bail!("This table has no saved cabinet view yet. In the table, press F12 and save its view once");
        };
        if num(VIEW_SECTION, "ViewCabMode", 2.0)? != 2.0 {
            bail!("This table's cabinet view isn't in Window mode");
        }
        if num(VIEW_SECTION, "ViewCabRotation", 0.0)? != 0.0 {
            bail!("This table's view is rotated, which isn't supported");
        }
        let (top, bottom) = table_ends(table)?;
        let v = CabView {
            top,
            bottom,
            scale_x,
            scale_y,
            vofs,
            window_top,
            window_bottom,
            // (10.8 has no size of its own to go by.)
            screen: num("Player", "ScreenWidth", if format == Format::V10_8 { 0.0 } else { 95.89 })?,
            inclination: num("Player", "ScreenInclination", 0.0)?,
            player_y: num("Player", "ScreenPlayerY", if format == Format::V10_8 { 0.0 } else { -10.0 })?,
            player_z: num("Player", "ScreenPlayerZ", 70.0)?,
            format,
        };
        if v.screen <= 1.0 {
            bail!("VPX doesn't know your screen's size. Set it in VPX first");
        }
        if v.bottom - v.top < 100.0 || v.scale_x <= 0.0 || v.scale_y <= 0.0 {
            bail!("This table's size or view doesn't make sense");
        }
        Ok(v)
    }
}

impl Plane {
    /// Tangent of the angle at which the eyes see a point, along the screen.
    fn slope(&self, y: f64, z: f64) -> f64 {
        let y = (y - self.mid) * self.k + self.mid - self.eye_y;
        let z = (z - self.wbot) * self.k + self.wbot - self.eye_z;
        (y * self.cos - z * self.sin) / (y * self.sin + z * self.cos)
    }

    fn pos(&self, y: f64, z: f64) -> f64 {
        0.5 * (1.0 - (self.slope(y, z) - self.centre) / self.half)
    }
}

/// A `.vpx` table's far and near ends (its `TOPX` and `BOTM`), in VPX units.
pub fn table_ends(table: &Path) -> Result<(f64, f64)> {
    let (top, bottom) = ends_in(&game_data(table)?);
    Ok((top.unwrap_or(0.0), bottom.context("The table file doesn't say how long the table is")?))
}

/// A `.vpx` table's own data: its settings and script.
pub(crate) fn game_data(table: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut data = Vec::new();
    let mut file = cfb::open(table).context("The table file couldn't be read")?;
    file.open_stream("/GameStg/GameData").and_then(|s| s.take(64 << 20).read_to_end(&mut data)).context("The table file couldn't be read")?;
    Ok(data)
}

/// `TOPX` and `BOTM` in a table's GameData.
fn ends_in(data: &[u8]) -> (Option<f64>, Option<f64>) {
    let float = |body: &[u8]| body.first_chunk().map(|b| f64::from(f32::from_le_bytes(*b))).filter(|v| v.is_finite());
    let (mut top, mut bottom) = (None, None);
    for (tag, body) in records(data) {
        match &tag {
            b"TOPX" => top = float(body),
            b"BOTM" => bottom = float(body),
            _ => {}
        }
    }
    (top, bottom)
}

/// GameData's records: a length (the tag and data), a four-letter tag and
/// the data. `CODE`'s data, the script, follows its record after a length of
/// its own.
pub(crate) fn records(data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let word = |at: usize| data.get(at..at.checked_add(4)?).and_then(|b| b.first_chunk::<4>().copied());
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let (len, tag) = (word(at)?, word(at.checked_add(4)?)?);
        let mut from = at + 8;
        let mut next = (at + 4).saturating_add(u32::from_le_bytes(len).max(4) as usize);
        if &tag == b"CODE" {
            from = next.saturating_add(4);
            next = from.saturating_add(u32::from_le_bytes(word(next)?) as usize);
        }
        at = if &tag == b"ENDB" { usize::MAX } else { next };
        Some((tag, data.get(from..next.min(data.len())).unwrap_or_default()))
    })
}

/// `bytes` (an `.ini`) with each `key` of `section` set to its value, and
/// every other byte as it was. `None` if the section lacks one of the keys
/// or the file isn't plain text (UTF-16).
pub fn set_ini_values(bytes: &[u8], section: &str, values: &[(&str, String)]) -> Option<Vec<u8>> {
    let edits: Vec<(&str, Option<&str>)> = values.iter().map(|(k, v)| (*k, Some(v.as_str()))).collect();
    let (out, found) = edited(bytes, section, &edits)?;
    found.iter().all(|&f| f).then_some(out)
}

/// `bytes` (an `.ini`, or nothing yet) with each `key` of `section` set to
/// its value, added if it's new, or taken out (`None`); every other byte
/// stays as it was. `None` if the file isn't plain text (UTF-16).
pub fn edit_ini(bytes: &[u8], section: &str, edits: &[(&str, Option<&str>)]) -> Option<Vec<u8>> {
    let (mut out, found) = edited(bytes, section, edits)?;
    let end: &[u8] = if bytes.contains(&b'\n') && !bytes.windows(2).any(|w| w == b"\r\n") { b"\n" } else { b"\r\n" };
    let mut new = Vec::new();
    for ((k, v), _) in edits.iter().zip(&found).filter(|(_, &found)| !found) {
        if let Some(v) = v {
            new.extend_from_slice(format!("{k} = {v}").as_bytes());
            new.extend_from_slice(end);
        }
    }
    if new.is_empty() {
        return Some(out);
    }
    // After the section's last line that isn't blank; else in a new section.
    let (mut at, mut inside, mut last) = (0, false, None);
    for line in out.split_inclusive(|&b| b == b'\n') {
        at += line.len();
        if let Some(name) = section_of(line) {
            inside = name.eq_ignore_ascii_case(section.as_bytes());
        }
        if inside && !line.trim_ascii().is_empty() {
            last = Some(at);
        }
    }
    let at = last.unwrap_or(out.len());
    let mut add = Vec::new();
    if at > 0 && out[at - 1] != b'\n' {
        add.extend_from_slice(end);
    }
    if last.is_none() {
        if !out.is_empty() {
            add.extend_from_slice(end);
        }
        add.extend_from_slice(format!("[{section}]").as_bytes());
        add.extend_from_slice(end);
    }
    add.extend(new);
    out.splice(at..at, add);
    Some(out)
}

/// The section a line opens, if it's a `[section]` line.
fn section_of(line: &[u8]) -> Option<&[u8]> {
    let text = line.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(line).trim_ascii();
    text.strip_prefix(b"[").and_then(|l| l.strip_suffix(b"]")).map(<[u8]>::trim_ascii)
}

/// `bytes` with the keys it already has changed (or taken out), and which
/// those were.
fn edited(bytes: &[u8], section: &str, values: &[(&str, Option<&str>)]) -> Option<(Vec<u8>, Vec<bool>)> {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() + 64);
    let mut found = vec![false; values.len()];
    let mut inside = false;
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        if let Some(name) = section_of(line) {
            inside = name.eq_ignore_ascii_case(section.as_bytes());
        } else if inside && !line.trim_ascii().starts_with(b";") {
            if let Some(eq) = line.iter().position(|&b| b == b'=') {
                let key = line[..eq].trim_ascii();
                if let Some(i) = values.iter().position(|(k, _)| key.eq_ignore_ascii_case(k.as_bytes())) {
                    found[i] = true;
                    let Some(value) = values[i].1 else { continue };
                    let rest = &line[eq + 1..];
                    let lead = rest.iter().take_while(|&&b| b == b' ' || b == b'\t').count();
                    let end = rest.iter().rposition(|&b| b != b'\n' && b != b'\r').map_or(0, |p| p + 1);
                    out.extend_from_slice(&line[..eq + 1 + lead.min(end)]);
                    out.extend_from_slice(value.as_bytes());
                    out.extend_from_slice(&rest[end..]);
                    continue;
                }
            }
        }
        out.extend_from_slice(line);
    }
    Some((out, found))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guardians of the Galaxy on the cabinet the maths was checked on.
    fn guardians() -> CabView {
        CabView { top: 0.0, bottom: 2246.0, scale_x: 1.069539, scale_y: 1.069539, vofs: 0.004402, window_top: 370.287964, window_bottom: 0.666, screen: 105.400002, inclination: 12.5, player_y: 7.6, player_z: 76.199997, format: Format::V10_9 }
    }

    #[test]
    fn edits_adds_and_removes_ini_lines() {
        let edit = |s: &str, e: &[(&str, Option<&str>)]| String::from_utf8(edit_ini(s.as_bytes(), "TableOption", e).unwrap()).unwrap();
        assert_eq!(edit("", &[("A", Some("1"))]), "[TableOption]\r\nA = 1\r\n");
        assert_eq!(edit("", &[("A", None)]), "");
        assert_eq!(edit("[P]\nx=1", &[("A", Some("1"))]), "[P]\nx=1\n\n[TableOption]\nA = 1\n");
        let ini = "[TableOption]\r\nA = 0\r\nB=2\r\n\r\n[P]\r\nA = 9\r\n";
        assert_eq!(edit(ini, &[("a", Some("1")), ("C", Some("-3")), ("B", None)]), "[TableOption]\r\nA = 1\r\nC = -3\r\n\r\n[P]\r\nA = 9\r\n");
        // The section last, without a line end.
        assert_eq!(edit("[tableoption]\nA=0", &[("B", Some("1"))]), "[tableoption]\nA=0\nB = 1\n");
        assert!(edit_ini(&[0xFF, 0xFE, 0], "S", &[]).is_none());
    }

    #[test]
    fn shows_points_where_vpx_does() {
        // From the matrix version of the projection that matched VPX's pictures.
        let v = CabView { bottom: 2162.0, scale_x: 1.2, scale_y: 1.2, vofs: 0.0, window_top: 400.0, window_bottom: 210.0, screen: 105.4, player_z: 76.2, ..guardians() };
        for (y, z, want) in [(0.0, 0.0, 0.1962), (2162.0, 0.0, 1.1155), (0.0, 400.0, -0.1159), (2162.0, 210.0, 1.0985)] {
            assert!((v.screen_pos(y, z) - want).abs() < 6e-5, "{y} {z}: {}", v.screen_pos(y, z));
        }
    }

    #[test]
    fn puts_the_marked_lines_on_the_edges() {
        let v = guardians();
        for (t, b) in [(0.04, 0.95), (0.0, 0.9), (0.1, 1.0), (-0.03, 1.05)] {
            let n = v.fitted(t, b, 1.0).unwrap();
            let zt = TOP_HEIGHT * v.window_top;
            assert!(n.screen_pos(v.table_y(t, zt), zt).abs() < 1e-9 && (n.screen_pos(v.table_y(b, 0.0), 0.0) - 1.0).abs() < 1e-9, "{t} {b}");
            assert_eq!(n.scale_x, n.scale_y);
        }
        // Edges left where they are: nothing changes.
        let same = v.fitted(0.0, 1.0, 1.0).unwrap();
        assert!((same.scale_y - v.scale_y).abs() < 1e-6 && (same.vofs - v.vofs).abs() < 1e-5, "{same:?}");
        // A tuned view's own edges, marked in a shrunk picture, bring it back.
        let small = CabView { scale_x: v.scale_x * 0.9, scale_y: v.scale_y * 0.9, ..v };
        let (t, b) = small.edges_of(&v);
        let back = small.fitted(t, b, 1.0).unwrap();
        assert!(t > 0.03 && b < 0.97 && (back.scale_y - v.scale_y).abs() < 1e-6 && (back.vofs - v.vofs).abs() < 1e-5, "{t} {b} {back:?}");
        let wide = v.fitted(0.0, 1.0, 1.05).unwrap();
        assert!((wide.scale_x / wide.scale_y - 1.05).abs() < 1e-9 && (wide.scale_y - v.scale_y).abs() < 1e-6);
    }

    #[test]
    fn two_rounds_find_a_tuned_view_again() {
        // The tuned view shrunk 10%, its own edges marked (the back wall at
        // the top is really 290 high), then once more from the new picture.
        let tuned = guardians();
        let (yt, yb) = (tuned.table_y(0.0, 290.0), tuned.table_y(1.0, 0.0));
        let mut v = CabView { scale_x: tuned.scale_x * 0.9, scale_y: tuned.scale_y * 0.9, ..tuned };
        for limit in [0.003, 0.0003] {
            v = v.fitted(v.screen_pos(yt, 290.0), v.screen_pos(yb, 0.0), 1.0).unwrap();
            assert!((v.scale_y - tuned.scale_y).abs() < limit, "{v:?}");
        }
    }

    #[test]
    fn refuses_what_vpx_cant_take() {
        let v = guardians();
        assert!(v.fitted(0.5, 0.6, 1.0).is_err());
        assert!(v.fitted(0.2, 0.7, 1.0).unwrap_err().to_string().contains("scale"));
        assert!(v.fitted(f64::NAN, 1.0, 1.0).is_err());
    }

    fn record(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [&(4 + data.len() as u32).to_le_bytes()[..], tag, data].concat()
    }

    #[test]
    fn reads_the_table_length() {
        let script = b"BOTM not this one";
        let data = [record(b"LEFT", &0f32.to_le_bytes()), record(b"TOPX", &0f32.to_le_bytes()), [&record(b"CODE", b"")[..], &(script.len() as u32).to_le_bytes(), script].concat(), record(b"BOTM", &2162.5f32.to_le_bytes()), record(b"ENDB", b"")].concat();
        assert_eq!(ends_in(&data), (Some(0.0), Some(2162.5)));
        // Cut short or nonsense: no answer, and no panic.
        for n in 0..data.len() {
            let _ = ends_in(&data[..n]);
        }
        assert_eq!(ends_in(&[0xFF; 64]), (None, None));

        let path = std::env::temp_dir().join(format!("rp-view-{}.vpx", std::process::id()));
        let mut f = cfb::create(&path).unwrap();
        f.create_storage("/GameStg").unwrap();
        std::io::Write::write_all(&mut f.create_stream("/GameStg/GameData").unwrap(), &data).unwrap();
        f.flush().unwrap();
        drop(f);
        assert_eq!(table_ends(&path).unwrap(), (0.0, 2162.5));

        let main = Ini::parse("[Player]\nBGSet=1\nCabinetAutofitMode=0\nScreenWidth=105.4\nScreenInclination=12.5\nScreenPlayerY=7.6\nScreenPlayerZ=76.2\n[TableOverride]\nViewCabMode=2\nViewCabScaleX=\n");
        let own = "[Player]\nScreenPlayerZ=80\n[TableOverride]\nViewCabScaleX=1.1\nViewCabScaleY=1.2\nViewCabVOfs=-3\nViewCabWindowTop=370\nViewCabWindowBot=0.6\n";
        let v = CabView::read(&path, Format::V10_9, &Ini::parse(own), &main).unwrap();
        assert_eq!((v.scale_x, v.scale_y, v.vofs, v.player_y, v.player_z, v.bottom), (1.1, 1.2, -3.0, 7.6, 80.0, 2162.5));
        let why = |own: &str, main: &Ini| CabView::read(&path, Format::V10_9, &Ini::parse(own), main).unwrap_err().to_string();
        assert!(why("", &main).contains("no saved cabinet view"));
        assert!(why(own, &Ini::default()).contains("Cabinet view"));
        assert!(why(&own.replace("[Player]", "[Player]\nCabinetAutofitMode=1"), &main).contains("Autofit"));
        assert!(why(&own.replace("ViewCabVOfs", "ViewCabMode=1\nViewCabVOfs"), &main).contains("Window mode"));
        // VPX 10.8: no Autofit, and no screen size unless it was set.
        let old = |main: &str| CabView::read(&path, Format::V10_8, &Ini::parse(own), &Ini::parse(main));
        let v = old("[Player]\nBGSet=1\nCabinetAutofitMode=1\nScreenWidth=61,8\n").unwrap();
        assert_eq!((v.screen, v.player_y, v.player_z, v.format), (61.8, 0.0, 80.0, Format::V10_8));
        assert!(old("[Player]\nBGSet=1\n").unwrap_err().to_string().contains("screen's size"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn vpx_108_sees_a_table_the_same_way() {
        // Alike for a table that starts at 0, as nearly all do...
        let new = CabView { screen: 61.8, player_y: -5.0, player_z: 80.0, ..guardians() };
        let old = CabView { format: Format::V10_8, ..new };
        assert_eq!(old.screen_pos(300.0, 50.0), new.screen_pos(300.0, 50.0));
        // ...and not for one that doesn't.
        let (new, old) = (CabView { top: 200.0, ..new }, CabView { top: 200.0, ..old });
        assert!((old.screen_pos(300.0, 50.0) - new.screen_pos(300.0, 50.0)).abs() > 1e-3);
        for v in [new, old] {
            let same = v.fitted(0.0, 1.0, 1.0).unwrap();
            assert!((same.scale_y - v.scale_y).abs() < 1e-6 && (same.vofs - v.vofs).abs() < 1e-5, "{same:?}");
        }
        // 10.8 takes a scale 10.9 wouldn't.
        assert!(new.fitted(0.2, 0.8, 1.0).is_err() && old.fitted(0.2, 0.8, 1.0).is_ok());
    }

    #[test]
    fn changes_only_the_named_values() {
        let ini = b"\xEF\xBB\xBF[Player]\r\nViewCabScaleX = 9\r\n[TableOverride]\r\n; ViewCabScaleX = 8\r\nViewCabScaleX = 1.069539\r\nviewcabvofs=\r\nName = caf\xE9\r\n[Other]\r\nViewCabVOfs = 7";
        let out = set_ini_values(ini, VIEW_SECTION, &[("ViewCabScaleX", "1.2".into()), ("ViewCabVOfs", "-3.5".into())]).unwrap();
        assert_eq!(out, b"\xEF\xBB\xBF[Player]\r\nViewCabScaleX = 9\r\n[TableOverride]\r\n; ViewCabScaleX = 8\r\nViewCabScaleX = 1.2\r\nviewcabvofs=-3.5\r\nName = caf\xE9\r\n[Other]\r\nViewCabVOfs = 7");
        assert_eq!(set_ini_values(ini, VIEW_SECTION, &[("ViewCabScaleY", "1".into())]), None);
        assert_eq!(set_ini_values(b"\xFF\xFE[\0", VIEW_SECTION, &[]), None);
    }
}
