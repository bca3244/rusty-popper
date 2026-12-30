//! The options a VPX 10.8 or 10.9 table offers in its F12 menu ("Table Options"),
//! read from the table's script without running it.
//!
//! A script declares each one as it asks for its value:
//!
//! ```vbs
//! x = Table1.Option("Outpost Difficulty", 0, 2, 1, 1, 0, Array("Easy", "Medium", "Hard"))
//! '                 name                 min max step default unit  choices
//! ```
//!
//! VPX saves the choices in `[TableOption]` of the table's `.ini`. The rules
//! here (keys, kinds of option, how a value is written) are VPX's own, and
//! differ between the two versions (`PinTable::RegisterOption` in 10.9,
//! `PinTable::get_Option` in 10.8). A call is left out when its arguments can't
//! be worked out from the text (names made up while the table runs, say), or
//! when it sits in an `If` that a `Const` turns off, or that is for VR.

use crate::view::records;
use crate::vpx::{table_stem, Ini};
use anyhow::{Context, Result};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The section of a table's `.ini` that holds its options.
pub const OPTION_SECTION: &str = "TableOption";

/// Whose rules a table's options follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Format {
    /// VPX 10.8.0: options go by their plain names, and each is saved as the
    /// script's own number ("1.000000").
    V10_8,
    /// VPX 10.9: names with `_` for all but letters and digits, whole numbers
    /// for all but an option in steps, and 0/1 for an Off/On one.
    #[default]
    V10_9,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Off/On, Hide/Show or False/True (0/1 here, whatever the script has).
    Toggle,
    /// One of these, saved as `min` plus its place in the list.
    Choice(Vec<String>),
    /// A whole number.
    Whole,
    /// A number in steps.
    Steps,
}

/// One option.
#[derive(Debug, Clone, PartialEq)]
pub struct TableOption {
    /// Its name in the `.ini`.
    pub key: String,
    pub label: String,
    pub kind: Kind,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    /// 0 none, 1 percent, 2 degrees.
    pub unit: u8,
    format: Format,
    /// The script's own numbers for a toggle's off and on.
    off_on: (f64, f64),
}

impl TableOption {
    /// A volume of VPX's own: a whole percentage, 0 to 100, under this name
    /// in either version's `.ini`.
    pub fn volume(key: &str, label: &str, default: f64) -> TableOption {
        TableOption { key: key.into(), label: label.into(), kind: Kind::Whole, min: 0.0, max: 100.0, step: 1.0, default: default.clamp(0.0, 100.0), unit: 1, format: Format::V10_9, off_on: (0.0, 1.0) }
    }

    /// A volume in whole decibels, -32 to 0 (or to `now`, if that's more).
    pub fn decibels(key: &str, label: &str, default: f64, now: f64) -> TableOption {
        TableOption { min: -32.0, max: now.clamp(0.0, 32.0), default: default.clamp(-32.0, 32.0), unit: 3, ..TableOption::volume(key, label, 0.0) }
    }

    /// How loud one source of sound is in VPX 10.9: 0 to 2, where 1 leaves it as it is.
    pub fn gain(key: &str, label: &str, default: f64) -> TableOption {
        TableOption { kind: Kind::Steps, max: 2.0, step: 0.01, default: default.clamp(0.0, 2.0), ..TableOption::volume(key, label, 0.0) }
    }

    /// An Off/On setting that isn't VPX's: 0 or 1, and off without one.
    pub fn switch(key: &str, label: &str) -> TableOption {
        TableOption { kind: Kind::Toggle, max: 1.0, unit: 0, ..TableOption::volume(key, label, 0.0) }
    }

    /// What `saved` (the `.ini`'s text) means to VPX; its default when
    /// there's none or it makes no sense.
    pub fn value(&self, saved: Option<&str>) -> f64 {
        let Some(s) = saved.map(str::trim) else { return self.default };
        if self.format == Format::V10_8 {
            // Any number is taken to the nearest the option can be; anything
            // else counts as 0 (C's `atof`).
            let n = s.replacen(',', ".", 1).parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.0);
            return match self.kind {
                Kind::Toggle => {
                    let (off, on) = self.off_on;
                    // Halfway goes to the higher one.
                    f64::from(if on > off { n - off >= on - n } else { n - on < off - n })
                }
                _ => self.stepped(n),
            };
        }
        // Only a plain whole number counts, but for an option in steps: VPX
        // passes over a "1.000000" left from 10.8.
        let number = match self.kind {
            Kind::Steps => s.parse::<f64>().ok().filter(|n| n.is_finite()),
            _ => s.parse::<i32>().ok().map(f64::from),
        };
        match &self.kind {
            Kind::Toggle => match (number, s.to_ascii_lowercase().as_str()) {
                (Some(n), _) => f64::from(n != 0.0),
                (_, "true" | "on" | "enable") => 1.0,
                (_, "false" | "off" | "disable") => 0.0,
                _ => self.default,
            },
            Kind::Choice(names) => number.filter(|n| (self.min..=self.max).contains(n)).or_else(|| names.iter().position(|c| c == s).map(|i| self.min + i as f64)).unwrap_or(self.default),
            Kind::Whole => number.map_or(self.default, |n| n.clamp(self.min, self.max)),
            Kind::Steps => number.map_or(self.default, |n| self.stepped(n)),
        }
    }

    /// What VPX takes `saved` for when it doesn't keep the option to its steps,
    /// as with a gain set in its F12 menu ("0.505523").
    pub fn exact(&self, saved: Option<&str>) -> Option<f64> {
        let number = saved.and_then(|s| s.trim().parse::<f64>().ok()).filter(|n| n.is_finite());
        (self.kind == Kind::Steps).then(|| number.unwrap_or(self.default).clamp(self.min, self.max))
    }

    /// Whether it's about sound, going by the words in its name ("Ball Roll
    /// Volume", "Music", "Shaker SSF"): the phone's Table Sound & Volume page has
    /// those, Table Options the rest.
    pub fn is_sound(&self) -> bool {
        const WORDS: &[&str] = &[
            "volume", "volumes", "vol", "sound", "sounds", "soundtrack", "audio", "music", "song", "songs", "callout", "callouts", "shoutout", "shoutouts", "voice", "voices", "speech", "noise", "noises", "ssf", "altsound",
            "mute", "loudness",
        ];
        // Lights that go with the music, not the music.
        const NOT: &[&str] = &["light", "lights", "lighting", "led", "leds", "flasher", "flashers"];
        let label = self.label.to_ascii_lowercase();
        let has = |list: &[&str]| label.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| list.contains(&w));
        has(WORDS) && !has(NOT)
    }

    fn stepped(&self, n: f64) -> f64 {
        (self.min + ((n - self.min) / self.step).round() * self.step).clamp(self.min, self.max)
    }

    /// `n` as VPX would save it, or `None` if the option can't be that.
    pub fn text(&self, n: f64) -> Option<String> {
        let slack = self.step * 1e-3;
        if !n.is_finite() || n < self.min - slack || n > self.max + slack {
            return None;
        }
        if self.format == Format::V10_8 {
            let n = match self.kind {
                Kind::Steps => self.stepped(n),
                _ if n.fract() != 0.0 => return None,
                Kind::Toggle => if n == 0.0 { self.off_on.0 } else { self.off_on.1 },
                _ => n,
            };
            return Some(format!("{n:.6}"));
        }
        Some(match self.kind {
            Kind::Steps => {
                let t = format!("{:.6}", self.stepped(n));
                let t = t.trim_end_matches('0');
                if t.ends_with('.') { format!("{t}0") } else { t.to_string() }
            }
            _ if n.fract() != 0.0 => return None,
            _ => format!("{n:.0}"),
        })
    }
}

/// What a script declares.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Options {
    pub list: Vec<TableOption>,
    /// Calls whose arguments couldn't be worked out.
    pub unread: usize,
    /// The game a script starts in Visual PinMAME, by the name it gives.
    pub rom: Option<String>,
    /// It plays music files through VPX.
    pub music: bool,
    pub game: Game,
    /// How the game's own volume is changed, if it has one.
    pub service: Option<Service>,
    /// It starts PinUP Player.
    pub pup: bool,
    /// It plays music with Windows Media Player.
    pub wmp: bool,
    /// The names it gives its game (`cGameName`, `pGameName`, `B2ScGameName`):
    /// a sound or PuP pack's folder has one of them.
    pub names: Vec<String>,
}

/// What runs the game's own program (its ROM), if it has one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Game {
    /// An original table, or an electromechanical one.
    #[default]
    None,
    PinMame,
    /// VPMUnleashed's plugin, for Stern Spike 2 and some remakes.
    Vpmu,
}

/// How the volume a game keeps itself is changed, on the buttons inside the
/// coin door of the real machine. Older games have a knob there instead,
/// which isn't emulated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    /// Back, Minus, Plus and Select, between games and with the door open:
    /// Stern Spike and the remakes.
    Door,
    /// The same four, for Bally / Williams from 1990 on. Their manuals don't
    /// limit it to between games.
    Wpc,
    /// The same four, between games, and the door doesn't matter: Stern S.A.M.
    Sam,
    /// Menu, Up, Down and Back, at any time and without a door: Spooky's Evil
    /// Dead, in a table that has its buttons on 7 8 9 0 in that order.
    MenuUpDownBack,
    /// Black, Green and Red: Sega and Stern Whitestar.
    Whitestar,
    /// The door opens a menu, which the flippers and Start work.
    Capcom,
}

/// The table's options, from the script VPX would run.
pub fn table_options(table: &Path, format: Format, vpx_scripts: Option<&Path>) -> Result<Options> {
    let bytes = match script_file(table, format, vpx_scripts) {
        Some(p) => std::fs::read(&p).with_context(|| format!("reading {}", p.display()))?,
        None => embedded_script(table)?,
    };
    Ok(parse(&decode(&bytes), format))
}

/// The script file that takes the place of the table's own, if there is one:
/// named after the table, else after its folder. VPX 10.8 looks beside the table, then in its own scripts
/// folder (`vpx_scripts`).
pub fn script_file(table: &Path, format: Format, vpx_scripts: Option<&Path>) -> Option<PathBuf> {
    let dir = table.parent()?;
    let own = format!("{}.vbs", table_stem(table));
    if format == Format::V10_8 {
        return [Some(dir), vpx_scripts].into_iter().flatten().map(|d| d.join(&own)).find(|p| p.is_file());
    }
    let mut tries: Vec<PathBuf> = ["", "user", "scripts"].iter().map(|sub| dir.join(sub).join(&own)).collect();
    if let Some(folder) = dir.file_name() {
        tries.push(dir.join(format!("{}.vbs", folder.to_string_lossy())));
    }
    tries.into_iter().find(|p| p.is_file())
}

fn embedded_script(table: &Path) -> Result<Vec<u8>> {
    let data = crate::view::game_data(table)?;
    let script = records(&data).find(|(tag, _)| tag == b"CODE").map(|(_, script)| script.to_vec());
    script.context("The table file has no script")
}

/// Scripts are UTF-8 or, the older ones, Windows-1252.
fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| cp1252(b)).collect(),
    }
}

fn cp1252(b: u8) -> char {
    const HIGH: [u16; 32] = [
        0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122,
        0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
    ];
    match b {
        0x80..=0x9F => char::from_u32(u32::from(HIGH[usize::from(b) - 0x80])).unwrap_or('?'),
        _ => char::from(b),
    }
}

/// How many options the `.ini` has saved that aren't in `known` (VPX's own
/// core scripts add some while the table runs: DIP switches, ROM volume).
/// Names with a space or such are left from VPX 10.8, and mean nothing now.
pub fn others_saved(ini: &Ini, known: &[TableOption]) -> usize {
    let known: HashSet<String> = known.iter().map(|o| o.key.to_ascii_lowercase()).collect();
    ini.keys(OPTION_SECTION).filter(|k| !known.contains(*k) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).count()
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Text(String),
    Number(f64),
    Name(String),
    Mark(char),
    /// `:`, between two statements of a line.
    Colon,
    /// The end of a line.
    End,
}

/// Whether a statement ends here (or the script does).
fn ends(t: Option<&Token>) -> bool {
    matches!(t, None | Some(Token::Colon | Token::End))
}

/// VBScript's words, numbers, strings and marks; comments and the breaks of
/// continued lines left out.
fn tokens(script: &str) -> Vec<Token> {
    let mut out: Vec<Token> = Vec::new();
    let mut chars = script.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' | '\r' => out.push(Token::End),
            ':' => out.push(Token::Colon),
            '\'' => while chars.next_if(|&c| c != '\n' && c != '\r').is_some() {},
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next_if(|&c| c != '\n' && c != '\r') {
                    if c == '"' && chars.next_if_eq(&'"').is_none() {
                        break;
                    }
                    s.push(c);
                }
                out.push(Token::Text(s));
            }
            '_' => {
                // The line goes on in the next one.
                while chars.next_if(|&c| c == ' ' || c == '\t').is_some() {}
                let cr = chars.next_if_eq(&'\r').is_some();
                let _ = chars.next_if_eq(&'\n').is_some() || cr;
            }
            '&' if chars.peek().is_some_and(|c| c.eq_ignore_ascii_case(&'h')) => {
                let mut ahead = chars.clone();
                ahead.next();
                let mut hex = String::new();
                while let Some(d) = ahead.next_if(char::is_ascii_hexdigit) {
                    hex.push(d);
                }
                match i64::from_str_radix(&hex, 16) {
                    Ok(n) => {
                        ahead.next_if_eq(&'&');
                        chars = ahead;
                        out.push(Token::Number(n as f64));
                    }
                    Err(_) => out.push(Token::Mark('&')),
                }
            }
            c if c.is_ascii_digit() || (c == '.' && chars.peek().is_some_and(char::is_ascii_digit)) => {
                let mut s = String::from(c);
                loop {
                    if let Some(d) = chars.next_if(|&c| c.is_ascii_digit() || c == '.') {
                        s.push(d);
                    } else if chars.peek().is_some_and(|c| c.eq_ignore_ascii_case(&'e')) {
                        let mut ahead = chars.clone();
                        ahead.next();
                        let sign = ahead.next_if(|&c| c == '-' || c == '+');
                        if s.contains('e') || !ahead.peek().is_some_and(char::is_ascii_digit) {
                            break;
                        }
                        s.push('e');
                        s.extend(sign);
                        chars = ahead;
                    } else {
                        break;
                    }
                }
                out.push(s.parse().map_or(Token::Mark('?'), Token::Number));
            }
            c if c.is_alphabetic() => {
                let mut s = String::from(c);
                while let Some(c) = chars.next_if(|&c| c.is_alphanumeric() || c == '_') {
                    s.push(c);
                }
                s.make_ascii_lowercase();
                if s == "rem" && ends(out.last()) {
                    while chars.next_if(|&c| c != '\n' && c != '\r').is_some() {}
                } else {
                    out.push(Token::Name(s));
                }
            }
            c if c.is_whitespace() => {}
            c => out.push(Token::Mark(c)),
        }
    }
    out.push(Token::End);
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Text(String),
    Number(f64),
    List(Vec<Value>),
}

impl Value {
    fn number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Text(s) => s.trim().parse().ok().filter(|n: &f64| n.is_finite()),
            Value::List(_) => None,
        }
    }

    fn text(&self) -> Option<String> {
        match self {
            Value::Text(s) => Some(s.clone()),
            Value::Number(n) => Some(format!("{n}")),
            Value::List(_) => None,
        }
    }
}

/// How deep brackets may nest (a script is anyone's text).
const MAX_DEPTH: u32 = 40;
/// How many tokens one expression, call or condition may take, how many `If`s
/// may be open at once and how many calls are looked at: far more than real
/// scripts have, so an odd one can't keep the phone waiting.
const MAX_TOKENS: usize = 1000;
const MAX_OPEN: usize = 200;
const MAX_CALLS: usize = 2000;

/// Works out constant expressions: literals, `&`, `+ - * /`, brackets,
/// `Array(...)`, `Split(...)` and names that only ever get one value.
struct Reader<'a> {
    tokens: &'a [Token],
    at: usize,
    names: &'a HashMap<String, Value>,
    depth: u32,
}

impl<'a> Reader<'a> {
    fn new(tokens: &'a [Token], at: usize, names: &'a HashMap<String, Value>) -> Self {
        Reader { tokens: &tokens[..tokens.len().min(at + MAX_TOKENS)], at, names, depth: 0 }
    }

    fn eat(&mut self, mark: char) -> bool {
        let hit = self.tokens.get(self.at) == Some(&Token::Mark(mark));
        self.at += usize::from(hit);
        hit
    }

    fn value(&mut self) -> Option<Value> {
        let mut left = self.sum()?;
        while self.eat('&') {
            left = Value::Text(left.text()? + &self.sum()?.text()?);
        }
        Some(left)
    }

    fn sum(&mut self) -> Option<Value> {
        let mut left = self.product()?;
        loop {
            if self.eat('+') {
                left = match (left, self.product()?) {
                    (Value::Text(a), Value::Text(b)) => Value::Text(a + &b),
                    (a, b) => Value::Number(a.number()? + b.number()?),
                };
            } else if self.eat('-') {
                left = Value::Number(left.number()? - self.product()?.number()?);
            } else {
                return Some(left);
            }
        }
    }

    fn product(&mut self) -> Option<Value> {
        let mut left = self.single()?;
        loop {
            if self.eat('*') {
                left = Value::Number(left.number()? * self.single()?.number()?);
            } else if self.eat('/') {
                left = Value::Number(left.number()? / self.single()?.number()?).number().filter(|n| n.is_finite()).map(Value::Number)?;
            } else {
                return Some(left);
            }
        }
    }

    fn single(&mut self) -> Option<Value> {
        self.depth += 1;
        let value = if self.depth > MAX_DEPTH { None } else { self.single_inner() };
        self.depth -= 1;
        value
    }

    fn single_inner(&mut self) -> Option<Value> {
        if self.eat('-') {
            return Some(Value::Number(-self.single()?.number()?));
        }
        if self.eat('+') {
            return self.single();
        }
        if self.eat('(') {
            let v = self.value()?;
            return self.eat(')').then_some(v);
        }
        let token = self.tokens.get(self.at)?;
        self.at += 1;
        match token {
            Token::Text(s) => Some(Value::Text(s.clone())),
            Token::Number(n) => Some(Value::Number(*n)),
            Token::Name(n) if self.tokens.get(self.at) == Some(&Token::Mark('(')) => {
                self.at += 1;
                let args: Vec<Value> = self.arguments()?.into_iter().collect::<Option<_>>()?;
                match (n.as_str(), args.as_slice()) {
                    ("array", _) => Some(Value::List(args)),
                    ("split", [Value::Text(s), Value::Text(by)]) if !by.is_empty() => Some(Value::List(s.split(by.as_str()).map(|p| Value::Text(p.into())).collect())),
                    ("cint" | "clng" | "csng" | "cdbl", [v]) => {
                        let n = v.number()?;
                        Some(Value::Number(if n_is_whole(token) { n.round_ties_even() } else { n }))
                    }
                    ("ubound", [Value::List(l)]) => Some(Value::Number(l.len() as f64 - 1.0)),
                    _ => None,
                }
            }
            Token::Name(n) => match n.as_str() {
                "true" => Some(Value::Number(-1.0)),
                "false" => Some(Value::Number(0.0)),
                "vbnullstring" => Some(Value::Text(String::new())),
                _ => self.names.get(n).cloned(),
            },
            _ => None,
        }
    }

    /// A call's arguments, past its opening bracket and up to (and past) the
    /// closing one: `None` for each that can't be worked out, and for all of
    /// it when the statement ends first.
    fn arguments(&mut self) -> Option<Vec<Option<Value>>> {
        let mut out = Vec::new();
        if self.eat(')') {
            return Some(out);
        }
        loop {
            let start = self.at;
            let value = self.value();
            let clean = matches!(self.tokens.get(self.at), Some(Token::Mark(',' | ')')));
            if value.is_none() || !clean {
                self.at = start;
                self.skip_argument()?;
            }
            out.push(value.filter(|_| clean));
            if self.eat(')') {
                return Some(out);
            }
            if !self.eat(',') {
                return None;
            }
        }
    }

    fn skip_argument(&mut self) -> Option<()> {
        let mut open = 0u32;
        loop {
            match self.tokens.get(self.at)? {
                Token::Colon | Token::End => return None,
                Token::Mark('(') => open += 1,
                Token::Mark(')') if open > 0 => open -= 1,
                Token::Mark(',' | ')') if open == 0 => return Some(()),
                _ => {}
            }
            self.at += 1;
        }
    }
}

fn n_is_whole(t: &Token) -> bool {
    matches!(t, Token::Name(n) if n == "cint" || n == "clng")
}

/// The script's own `Const` names only: the ones an `If` can be judged by.
fn consts(tokens: &[Token]) -> HashMap<String, Value> {
    let mut names = HashMap::new();
    let mut inside = false;
    for i in 0..tokens.len() {
        let Token::Name(word) = &tokens[i] else { continue };
        if matches!(word.as_str(), "sub" | "function" | "property") {
            inside = !matches!(i.checked_sub(1).map(|p| &tokens[p]), Some(Token::Name(p)) if p == "end");
        }
        // One in a Sub is that Sub's own.
        if word != "const" || inside {
            continue;
        }
        let mut at = i + 1;
        while let (Some(Token::Name(n)), Some(Token::Mark('='))) = (tokens.get(at), tokens.get(at + 1)) {
            let mut r = Reader::new(tokens, at + 2, &names);
            let Some(v) = r.value() else { break };
            at = r.at + 1;
            let more = tokens.get(r.at) == Some(&Token::Mark(','));
            names.insert(n.clone(), v);
            if !more {
                break;
            }
        }
    }
    // Not in VR: that has no phone in hand, and no cabinet.
    names.insert("renderingmode".into(), Value::Number(0.0));
    names
}

/// `tokens` without the branches of `If`s that never run.
fn live(tokens: Vec<Token>) -> Vec<Token> {
    /// One open `If`: whether it takes a whole block (not just its line),
    /// whether this branch may run, and whether an earlier one always does.
    struct Branch {
        block: bool,
        runs: bool,
        done: bool,
    }
    let names = consts(&tokens);
    // The condition from `at`: its answer, if there's one, and where `Then` is.
    let judge = |at: usize| -> (Option<bool>, usize) {
        let then = tokens[at..].iter().take(MAX_TOKENS).position(|t| matches!(t, Token::Name(n) if n == "then") || *t == Token::End).map_or(tokens.len().min(at + MAX_TOKENS), |p| at + p);
        let not = tokens.get(at) == Some(&Token::Name("not".into()));
        let mut r = Reader::new(&tokens, at + usize::from(not), &names);
        let answer = r.value().and_then(|a| {
            let same = r.eat('=');
            let differs = !same && r.eat('<') && r.eat('>');
            if !same && !differs {
                return Some(a.number()? != 0.0);
            }
            let b = r.value()?;
            let equal = match (&a, &b) {
                (Value::Text(a), Value::Text(b)) => a == b,
                _ => a.number()? == b.number()?,
            };
            Some(equal == same)
        });
        (answer.filter(|_| r.at == then).map(|a| a != not), then)
    };
    let mut open: Vec<Branch> = Vec::new();
    let mut keep = vec![true; tokens.len()];
    let mut i = 0;
    while i < tokens.len() {
        let mut next = i + 1;
        if open.len() > MAX_OPEN {
            open.clear();
        }
        match &tokens[i] {
            Token::Name(n) if n == "if" && !matches!(i.checked_sub(1).map(|p| &tokens[p]), Some(Token::Name(p)) if p == "end") => {
                let (answer, then) = judge(i + 1);
                let block = tokens.get(then + 1).is_none_or(|t| *t == Token::End);
                open.push(Branch { block, runs: answer != Some(false), done: answer == Some(true) });
                next = (then + 1).min(tokens.len());
            }
            Token::Name(n) if n == "elseif" => {
                let (answer, then) = judge(i + 1);
                if let Some(b) = open.last_mut() {
                    b.runs = !b.done && answer != Some(false);
                    b.done |= answer == Some(true);
                }
                next = (then + 1).min(tokens.len());
            }
            Token::Name(n) if n == "else" => {
                // Not `Case Else`.
                if !matches!(i.checked_sub(1).map(|p| &tokens[p]), Some(Token::Name(p)) if p == "case") {
                    if let Some(b) = open.last_mut() {
                        b.runs = !b.done;
                    }
                }
            }
            Token::Name(n) if n == "end" && tokens.get(i + 1) == Some(&Token::Name("if".into())) => {
                open.pop();
                next = i + 2;
            }
            // Never opened by a script that runs: start afresh.
            Token::Name(n) if n == "end" && matches!(tokens.get(i + 1), Some(Token::Name(w)) if w == "sub" || w == "function") => open.clear(),
            Token::End => {
                while open.last().is_some_and(|b| !b.block) {
                    open.pop();
                }
            }
            _ => {}
        }
        if open.iter().any(|b| !b.runs) {
            keep[i..next].fill(false);
        }
        i = next;
    }
    let mut keep = keep.into_iter();
    let mut tokens = tokens;
    tokens.retain(|_| keep.next().unwrap_or(true));
    tokens
}

/// Names that only ever get one, constant value: `Const a = 1`, `b = "x"`.
fn constants(tokens: &[Token]) -> HashMap<String, Value> {
    let mut names: HashMap<String, Value> = HashMap::new();
    let mut unsure: HashSet<String> = HashSet::new();
    let mut inside_const = false;
    for i in 0..tokens.len() {
        let Token::Name(name) = &tokens[i] else {
            inside_const &= !ends(Some(&tokens[i]));
            continue;
        };
        let before = i.checked_sub(1).map(|p| &tokens[p]);
        let word = |t: Option<&Token>, w: &[&str]| matches!(t, Some(Token::Name(n)) if w.contains(&n.as_str()));
        if name == "const" {
            inside_const = true;
        }
        // A parameter, a loop's counter or a function's result: any value.
        if word(before, &["byval", "byref", "each", "for", "function", "sub"]) {
            unsure.insert(name.clone());
        }
        if word(before, &["function", "sub"]) && tokens.get(i + 1) == Some(&Token::Mark('(')) {
            for t in tokens[i + 1..].iter().take(MAX_TOKENS).take_while(|t| !ends(Some(t)) && **t != Token::Mark(')')) {
                if let Token::Name(n) = t {
                    unsure.insert(n.clone());
                }
            }
        }
        if tokens.get(i + 1) != Some(&Token::Mark('=')) {
            continue;
        }
        let starts = ends(before) || word(before, &["then", "else", "const", "set"]) || (inside_const && before == Some(&Token::Mark(',')));
        if !starts {
            continue; // a comparison, or an object's property
        }
        let mut r = Reader::new(tokens, i + 2, &names);
        let value = r.value().filter(|_| match tokens.get(r.at) {
            t if ends(t) => true,
            Some(Token::Mark(',')) => inside_const,
            t => word(t, &["else", "end"]),
        });
        match (value, names.get(name)) {
            (Some(v), None) => {
                names.insert(name.clone(), v);
            }
            (Some(v), Some(old)) if v == *old => {}
            _ => {
                unsure.insert(name.clone());
            }
        }
    }
    names.retain(|n, _| !unsure.contains(n));
    names
}

/// The options `script` declares, in its order; the first of a name counts.
/// Whether the script calls one of `names`, rather than only having a Sub of
/// its own by that name.
fn calls_to(tokens: &[Token], names: &[&str]) -> bool {
    tokens.iter().enumerate().any(|(i, t)| {
        matches!(t, Token::Name(n) if names.contains(&n.as_str())) && !matches!(i.checked_sub(1).map(|p| &tokens[p]), Some(Token::Name(p)) if p == "sub" || p == "function")
    })
}

/// Whether the script has one of these texts (names of what it starts).
fn has_text(tokens: &[Token], texts: &[&str]) -> bool {
    tokens.iter().any(|t| matches!(t, Token::Text(s) if texts.iter().any(|x| s.eq_ignore_ascii_case(x))))
}

fn game(tokens: &[Token], names: &HashMap<String, Value>) -> Game {
    // The switch in scripts that can do without VPMU too.
    let switch = names.get("spike2usevpmu").and_then(Value::number).map(|n| n != 0.0);
    if has_text(tokens, &["VPMU.Controller"]) || switch.unwrap_or_else(|| has_text(tokens, &["spike2.vbs", "cgc.vbs"])) {
        Game::Vpmu
    } else if calls_to(tokens, &["loadvpm", "loadvpmalt", "loadvpinmame"]) || has_text(tokens, &["VPinMAME.Controller"]) {
        Game::PinMame
    } else {
        Game::None
    }
}

/// Whether it's a table of Evil Dead that works the game's Menu, Up, Down and
/// Back switches (91 to 94) itself, with `Sw 83 + k` for the keys 7 8 9 0 (key
/// codes 8 to 11). VPMU's own order for them is that of its other games.
fn evil_dead(tokens: &[Token]) -> bool {
    tokens.iter().any(|t| matches!(t, Token::Text(s) if s.trim().to_ascii_lowercase().starts_with("evildead")))
        && tokens.windows(3).any(|w| matches!(w, [Token::Number(n), Token::Mark('+'), Token::Name(_)] if *n == 83.0))
}

/// By the system script it loads.
fn service(tokens: &[Token], game: Game) -> Option<Service> {
    match game {
        Game::None => None,
        Game::Vpmu if evil_dead(tokens) => Some(Service::MenuUpDownBack),
        Game::Vpmu => Some(Service::Door),
        Game::PinMame => tokens.iter().find_map(|t| match t {
            Token::Text(s) => match s.trim().to_ascii_lowercase().as_str() {
                "wpc.vbs" => Some(Service::Wpc),
                "p2k.vbs" | "spike1.vbs" => Some(Service::Door),
                "sam.vbs" => Some(Service::Sam),
                "sega.vbs" => Some(Service::Whitestar),
                "capcom.vbs" => Some(Service::Capcom),
                _ => None,
            },
            _ => None,
        }),
    }
}

/// The game a script starts in Visual PinMAME. Tables that don't use it may
/// have a `cGameName` too, for the cabinet's lights.
fn rom(game: Game, names: &HashMap<String, Value>) -> Option<String> {
    match names.get("cgamename") {
        Some(Value::Text(name)) if game == Game::PinMame => Some(name.trim().to_string()),
        _ => None,
    }
}

pub fn parse(script: &str, format: Format) -> Options {
    let tokens = live(tokens(script));
    let names = constants(&tokens);
    let game = game(&tokens, &names);
    let named = |(k, v): (&String, &Value)| match v {
        Value::Text(name) if k.ends_with("gamename") && !name.trim().is_empty() => Some(name.trim().to_string()),
        _ => None,
    };
    let mut out = Options {
        rom: rom(game, &names),
        music: calls_to(&tokens, &["playmusic"]),
        game,
        service: service(&tokens, game),
        pup: has_text(&tokens, &["PinUpPlayer.PinDisplay"]),
        wmp: has_text(&tokens, &["WMPlayer.OCX"]),
        names: names.iter().filter_map(named).collect(),
        ..Options::default()
    };
    let mut keys = HashSet::new();
    let mut unread = HashSet::new();
    let mut calls = 0;
    for i in 0..tokens.len() {
        // `Table1.Option(`, also `.Option(` inside a With.
        if tokens[i] != Token::Mark('.') || tokens.get(i + 1) != Some(&Token::Name("option".into())) || tokens.get(i + 2) != Some(&Token::Mark('(')) {
            continue;
        }
        let mut r = Reader::new(&tokens, i + 3, &names);
        calls += 1;
        if calls > MAX_CALLS {
            break;
        }
        let args = r.arguments().unwrap_or_default();
        match option(&args, format) {
            Ok(o) => {
                if keys.insert(o.key.to_ascii_lowercase()) {
                    out.list.push(o);
                }
            }
            Err(Bad::Unknown(name)) => {
                unread.insert(name.map_or_else(|| format!("#{i}"), |n| key_of(&n, format).to_ascii_lowercase()));
            }
            Err(Bad::Refused) => {}
        }
    }
    unread.retain(|k| !keys.contains(k));
    out.unread = unread.len();
    out
}

enum Bad {
    /// An argument couldn't be worked out (and the name, if that could).
    Unknown(Option<String>),
    /// VPX itself turns this call down.
    Refused,
}

/// The option's name in the `.ini`, as VPX makes it: byte for byte.
fn key_of(name: &str, format: Format) -> String {
    if format == Format::V10_8 {
        return name.trim().to_string();
    }
    name.trim().bytes().map(|b| if b.is_ascii_alphanumeric() { char::from(b) } else { '_' }).collect()
}

fn option(args: &[Option<Value>], format: Format) -> std::result::Result<TableOption, Bad> {
    let name = args.first().cloned().flatten().and_then(|v| v.text());
    let unknown = || Bad::Unknown(name.clone());
    let label = name.clone().ok_or_else(unknown)?;
    if !(6..=7).contains(&args.len()) {
        return Err(unknown());
    }
    // VPX takes these as 32-bit floats.
    let number = |i: usize| args[i].as_ref().and_then(Value::number).map(|n| f64::from(n as f32)).filter(|n| n.is_finite()).ok_or_else(unknown);
    let (min, max, step, default, unit) = (number(1)?, number(2)?, number(3)?, number(4)?, number(5)?);
    let choices = match args.get(6) {
        None => Vec::new(),
        Some(Some(Value::List(l))) => l.iter().map(Value::text).collect::<Option<Vec<_>>>().ok_or_else(unknown)?,
        Some(Some(_)) => return Err(Bad::Refused),
        Some(None) => return Err(unknown()),
    };
    let key = key_of(&label, format);
    if min >= max || step <= 0.0 || default < min || default > max || key.is_empty() {
        return Err(Bad::Refused);
    }
    // 10.8 writes the name as it is, in Windows' own code page: one that
    // isn't plain text, or that the file would take for something else, is
    // left alone.
    if format == Format::V10_8 && (key.starts_with(['[', ';', '#']) || !key.bytes().all(|b| (b' '..=b'~').contains(&b) && b != b'=')) {
        return Err(unknown());
    }
    let made = |kind, min, max, step, default| TableOption {
        key: key.clone(),
        label: label.trim().to_string(),
        kind,
        min,
        max,
        step,
        default,
        unit: if unit == 1.0 { 1 } else if unit == 2.0 { 2 } else { 0 },
        format,
        off_on: (0.0, 1.0),
    };
    if args.len() == 7 {
        if step != 1.0 || min.fract() != 0.0 || max.fract() != 0.0 || choices.len() as f64 != max - min + 1.0 {
            return Err(Bad::Refused);
        }
        if let [a, b] = choices.as_slice() {
            // The one that means "on" may come first.
            let on = match (a.trim().to_lowercase().as_str(), b.trim().to_lowercase().as_str()) {
                ("off", "on") | ("hide", "show") | ("false", "true") => Some(max),
                ("on", "off") | ("show", "hide") | ("true", "false") => Some(min),
                _ => None,
            };
            if let Some(on) = on {
                let off = if on == max { min } else { max };
                return Ok(TableOption { off_on: (off, on), ..made(Kind::Toggle, 0.0, 1.0, 1.0, f64::from(default == on)) });
            }
        }
        let default = if format == Format::V10_8 { min + (default - min).round() } else { default.trunc() };
        return Ok(made(Kind::Choice(choices), min, max, 1.0, default));
    }
    let whole = match format {
        Format::V10_8 => step == 1.0 && [min, max, default].iter().all(|n| n.fract() == 0.0),
        Format::V10_9 => step.round() == 1.0 && min.fract() == 0.0,
    };
    if whole {
        return Ok(made(Kind::Whole, min, max.trunc(), 1.0, default.trunc()));
    }
    let mut o = made(Kind::Steps, min, max, step, default);
    o.default = o.stepped(default);
    Ok(o)
}

#[cfg(test)]
mod tests {
    use super::Format::{V10_8, V10_9};
    use super::*;

    const SCRIPT: &str = r#"
Option Explicit
Const cName = "Side Rails", cMax = 100
Dim words : words = Array("Low", "Mid", "High")
Dim either
If x Then either = 1 Else either = 2
' old = Table1.Option("Gone", 0, 1, 1, 0, 0, Array("Off","On"))
REM Table1.Option("Gone too", 0, 1, 1, 0, 0)
Sub Table1_OptionEvent(ByVal eventId)
    Dim v: v = Table1.Option("Ball ""Glow""", 0, 1, 1, 1, 0, Array("Off", "On")) : If v = 1 Then Glow
    v = Table1.Option("Rails", 0, 1, 1, 1, 0, Array("Show", "Hide"))
    v = Table1.Option("LUT", 1, 3, 1, 2, 0, _
        Array("Warm", "Neutral, plain", 3))
    With Table1
        v = .Option("Ramp Volume", 0, 1, 0.01, 0.5, 1)
    End With
    v = CInt(Table1.Option(cName & " Height", -10, cMax, 1, -(2+3), 0))
    v = table1.option("Level", 0, 2, 1, 0, 0, words)
    v = Table1.Option("Tilt", 0, 6.5, .1, 6, 2)
    v = Table1.Option("LUT", 1, 9, 1, 2, 0)
    v = Table1.Option("Either", 0, 5, 1, either, 0)
    v = Table1.Option(MadeUp(3), 0, 5, 1, 1, 0)
    v = Table1.Option("Broken", 5, 0, 1, 1, 0)
End Sub
"#;

    #[test]
    fn knows_the_rom_and_whether_it_plays_music() {
        let of = |s: &str| {
            let o = parse(s, Format::V10_8);
            (o.rom, o.music)
        };
        assert_eq!(of("LoadVPM \"03060000\", \"Capcom.VBS\", 3.10\nConst cGameName = \"bbb109\""), (Some("bbb109".into()), false));
        assert_eq!(of("Const cGameName=\"mm_109c\",UseSolenoids=2\nSet Controller = CreateObject(\"VPinMAME.Controller\")"), (Some("mm_109c".into()), false));
        // An original table: the name is for the lights.
        assert_eq!(of("Const cGameName = \"rock\"\nSub Table1_Init\nPlayMusic \"a.mp3\"\nEnd Sub"), (None, true));
        assert_eq!(of("Sub PlayMusic(x)\nEnd Sub\nLoadVPM \"1\", \"WPC.VBS\", 3\n'cGameName = \"x\""), (None, false));
    }

    #[test]
    fn knows_how_the_games_own_volume_is_changed() {
        let of = |s: &str| parse(s, Format::V10_8).service;
        assert_eq!(of("LoadVPM \"03060000\", \"Capcom.VBS\", 3.10"), Some(Service::Capcom));
        assert_eq!(of("LoadVPM \"01560000\", \"WPC.VBS\", 3.26"), Some(Service::Wpc));
        assert_eq!(of("LoadVPM \"01560000\", \"sam.VBS\", 3.10"), Some(Service::Sam));
        assert_eq!(of("LoadVPM \"01560000\", \"SEGA.VBS\", 3.10"), Some(Service::Whitestar));
        assert_eq!(of("Set Controller = CreateObject(\"VPMU.Controller\")"), Some(Service::Door));
        // Evil Dead's buttons are the other way round, unless the table puts them right.
        let evil = |sw: &str| of(&format!("Set mCtl = CreateObject(\"VPMU.Controller\")\nmCtl.GameName = \"evildead_261030\"\nSub Table1_KeyDown(ByVal k)\nIf k >= 8 And k <= 11 Then Sw {sw}, True      ' keys\nEnd Sub"));
        assert_eq!(evil("83 + k"), Some(Service::MenuUpDownBack));
        assert_eq!(evil("102 - k"), Some(Service::Door));
        // A knob, and tables without a ROM.
        assert_eq!(of("LoadVPM \"01560000\", \"S11.VBS\", 3.10"), None);
        assert_eq!(of("Const cGameName = \"rock\", other = \"sam.vbs\""), None);
    }

    #[test]
    fn knows_what_plays_the_sound() {
        let of = |s: &str| {
            let o = parse(s, Format::V10_9);
            (o.game, o.pup, o.wmp)
        };
        assert_eq!(of("Const Spike2UseVPMU = True\nSet Controller = CreateObject(\"VPMU.Controller\")"), (Game::Vpmu, false, false));
        assert_eq!(of("LoadVPMALT \"1\", \"spike2.vbs\", 3\nSet P = CreateObject(\"PinUpPlayer.PinDisplay\")"), (Game::Vpmu, true, false));
        // VPMU turned off in the script.
        let off = parse("Const Spike2UseVPMU = False, cGameName = \"jw\"\nLoadVPM \"1\", \"sam.VBS\", 3", Format::V10_8);
        assert_eq!((off.game, off.rom.as_deref()), (Game::PinMame, Some("jw")));
        let mut names = parse("Const cGameName = \"mm_109c\"\nDim pGameName : pGameName = \"mm\"\nConst cOther = \"x\"", Format::V10_9).names;
        names.sort();
        assert_eq!(names, ["mm", "mm_109c"]);
        assert_eq!(of("LoadVPM \"01560000\", \"WPC.VBS\", 3.26 ' not VPMU.Controller"), (Game::PinMame, false, false));
        assert_eq!(of("Sub LoadVPM(a, b, c)\nEnd Sub\nSet M = CreateObject(\"WMPlayer.OCX\")"), (Game::None, false, true));
    }

    #[test]
    fn a_gain_is_written_as_vpx_does() {
        let g = TableOption::gain("AudioSource.PUP.Gain", "PUP", 0.505523);
        assert_eq!((g.value(None), g.text(0.73).as_deref(), g.text(2.0).as_deref(), g.text(2.01)), (0.505523, Some("0.73"), Some("2.0"), None));
        assert_eq!([None, Some("0.712345"), Some("x")].map(|s| g.exact(s).unwrap()), [0.505523, 0.712345, 0.505523]);
    }

    #[test]
    fn sound_options_go_by_their_names() {
        let is = |label: &str| TableOption::volume("k", label, 100.0).is_sound();
        for yes in ["Mech Volume", "Ball Roll Volume", "Music", "Sound Volqme", "Shoutout Volume", "Silly noises On/Off", "Shaker SSF Intensity", "Shepard audio lines", "Music for nonPup users On/Off: RESTART REQUIRED", "--- AUDIO SETTINGS ---"] {
            assert!(is(yes), "{yes}");
        }
        for no in ["Speaker Ring", "Stern Speaker Experience Lighting", "Music Reactive Lights", "Outpost Difficulty", "Volumetric Fog", "Side Blades"] {
            assert!(!is(no), "{no}");
        }
    }

    #[test]
    fn reads_the_options_a_script_declares() {
        let o = parse(SCRIPT, V10_9);
        let names: Vec<(&str, &str)> = o.list.iter().map(|o| (o.key.as_str(), o.label.as_str())).collect();
        assert_eq!(
            names,
            [("Ball__Glow_", "Ball \"Glow\""), ("Rails", "Rails"), ("LUT", "LUT"), ("Ramp_Volume", "Ramp Volume"), ("Side_Rails_Height", "Side Rails Height"), ("Level", "Level"), ("Tilt", "Tilt")]
        );
        assert_eq!(o.unread, 2); // Either, MadeUp
        let [glow, rails, lut, volume, height, level, tilt] = &o.list[..] else { panic!() };
        assert_eq!((&glow.kind, glow.default), (&Kind::Toggle, 1.0));
        // "Show" comes first and is the "on" one; the default is Hide.
        assert_eq!((&rails.kind, rails.default), (&Kind::Toggle, 0.0));
        assert_eq!(lut.kind, Kind::Choice(vec!["Warm".into(), "Neutral, plain".into(), "3".into()]));
        assert_eq!((lut.min, lut.max, lut.default), (1.0, 3.0, 2.0));
        assert_eq!((&volume.kind, volume.unit), (&Kind::Steps, 1));
        assert_eq!((&height.kind, height.min, height.max, height.default), (&Kind::Whole, -10.0, 100.0, -5.0));
        assert_eq!(level.kind, Kind::Choice(vec!["Low".into(), "Mid".into(), "High".into()]));
        assert_eq!((&tilt.kind, tilt.unit, tilt.max), (&Kind::Steps, 2, 6.5));
    }

    #[test]
    fn leaves_out_what_a_const_turns_off() {
        let o = parse(
            r#"
Const DEBUG = False, PUP = False ' off
Const MODE = "a"
Dim limit
limit = .80 : bloom = .25
If RenderingMode=2 Then limit = .65 : bloom = 0
Sub Opts
    If DEBUG Then x = T.Option("No 1", 0, 1, 1, 0, 0) : x = T.Option("No 2", 0, 1, 1, 0, 0)
    If DEBUG Then ' a block
        If other Then
            x = T.Option("No 3", 0, 1, 1, 0, 0)
        End If
        If other Then y = 1
        x = T.Option("No 4", 0, 1, 1, 0, 0)
    ElseIf MODE = "a" Then
        x = T.Option("Yes 1", 0, 1, 1, 0, 0)
    Else
        x = T.Option("No 5", 0, 1, 1, 0, 0)
    End If
    If Not PUP Then x = T.Option("Yes 2", 0, 1, 1, 0, 0)
    If other Then x = T.Option("Yes 3", 0, 1, 1, 0, 0) Else x = T.Option("Yes 4", 0, 1, 1, 0, 0)
    If DEBUG Then x = 1 Else x = T.Option("Yes 5", 0, 1, 1, 0, 0)
    If MODE <> "a" Then x = T.Option("No 6", 0, 1, 1, 0, 0)
    Select Case x
        Case Else x = T.Option("Yes 6", 0, 1, 1, 0, 0)
    End Select
    Style T.Option("Max", 0.25, 1, 0.05, limit, 1), T.Option("Bloom", 0, 1, 0.05, bloom, 1)
End Sub
"#,
            V10_9,
        );
        assert_eq!(parse("Sub A\nConst Q = 0\nEnd Sub\nSub B\nIf Q Then x = T.Option(\"R\", 0, 1, 1, 0, 0)\nEnd Sub", V10_9).list.len(), 1);
        let names: Vec<&str> = o.list.iter().map(|o| o.label.as_str()).collect();
        assert_eq!(names, ["Yes 1", "Yes 2", "Yes 3", "Yes 4", "Yes 5", "Yes 6", "Max", "Bloom"]);
        assert!((o.list[6].default - 0.8).abs() < 1e-6 && (o.list[7].default - 0.25).abs() < 1e-6 && o.unread == 0);
    }

    #[test]
    fn reads_and_writes_values_as_vpx_does() {
        let o = parse(SCRIPT, V10_9).list;
        let (glow, lut, volume, height) = (&o[0], &o[2], &o[3], &o[4]);
        assert_eq!((glow.value(None), glow.value(Some("0")), glow.value(Some("on")), glow.value(Some("?"))), (1.0, 0.0, 1.0, 1.0));
        assert_eq!((lut.value(Some("3")), lut.value(Some("Warm")), lut.value(Some("7"))), (3.0, 1.0, 2.0));
        assert_eq!(height.value(Some("250")), 100.0);
        assert!((volume.value(Some("0.330000")) - 0.33).abs() < 1e-6);
        assert_eq!(volume.text(0.33).as_deref(), Some("0.33"));
        assert_eq!((volume.text(1.0).as_deref(), volume.text(0.0).as_deref()), (Some("1.0"), Some("0.0")));
        assert_eq!((height.text(-7.0).as_deref(), height.text(0.5), height.text(101.0)), (Some("-7"), None, None));
        assert_eq!((glow.text(1.0).as_deref(), glow.text(2.0), lut.text(f64::NAN)), (Some("1"), None, None));
        // VPX passes over 10.8's way of writing these.
        assert_eq!((glow.value(Some("0.000000")), lut.value(Some("3.000000")), height.value(Some("7.0"))), (1.0, 2.0, -5.0));
        let ini = Ini::parse("[TableOption]\nLUT = 1\nDIP_4=1\nOld name=1\n[Other]\nx=1\n");
        assert_eq!(others_saved(&ini, &o), 1);
    }

    #[test]
    fn vpx_108_saves_the_scripts_own_numbers() {
        let o = parse(SCRIPT, V10_8);
        assert_eq!(o.unread, 2);
        let [glow, rails, lut, volume, height, _, tilt] = &o.list[..] else { panic!() };
        assert_eq!((glow.key.as_str(), volume.key.as_str(), height.key.as_str()), ("Ball \"Glow\"", "Ramp Volume", "Side Rails Height"));
        // Show is 0 in this script, and "on" here.
        assert_eq!((&rails.kind, rails.default, rails.value(Some("0.000000")), rails.value(Some("1.000000"))), (&Kind::Toggle, 0.0, 1.0, 0.0));
        assert_eq!((rails.text(1.0).as_deref(), rails.text(0.0).as_deref(), rails.text(0.5)), (Some("0.000000"), Some("1.000000"), None));
        assert_eq!((glow.text(1.0).as_deref(), glow.value(Some("1"))), (Some("1.000000"), 1.0));
        assert_eq!((lut.value(None), lut.value(Some("3.000000")), lut.value(Some("9")), lut.value(Some("?"))), (2.0, 3.0, 3.0, 1.0));
        assert_eq!((lut.text(3.0).as_deref(), lut.text(4.0), height.text(-7.0).as_deref()), (Some("3.000000"), None, Some("-7.000000")));
        assert!((volume.value(Some("0,333")) - 0.33).abs() < 1e-6 && (tilt.value(Some("6.500000")) - 6.5).abs() < 1e-6);
        assert_eq!(volume.text(0.33).as_deref(), Some("0.330000"));
        // An Off/On of 1 and 2, and names the file can't hold as they are.
        let o = parse("x = T.Option(\"Cab - 5% (a)\",1,2,1,2,0,Array(\"Off\",\"On\")) : x = T.Option(\"a=b\",0,1,1,0,0) : x = T.Option(\"\u{e9}\",0,1,1,0,0)", V10_8);
        assert_eq!((o.list.len(), o.unread, o.list[0].key.as_str(), o.list[0].default), (1, 2, "Cab - 5% (a)", 1.0));
        assert_eq!((o.list[0].text(0.0).as_deref(), o.list[0].value(Some("2.000000"))), (Some("1.000000"), 1.0));
        let o = parse("x = T.Option(\"a\",1,2,1,1.5,0,Array(\"Low\",\"High\"))", V10_8);
        assert_eq!(o.list[0].default, 2.0);
        // Steps of 1 from a part number stay as they are.
        assert_eq!(parse("x = T.Option(\"a\",0.5,3.5,1,1.5,0)", V10_8).list[0].text(2.5).as_deref(), Some("2.500000"));
    }

    #[test]
    fn odd_scripts_do_no_harm() {
        let deep = format!("x = T.Option({}1", "(".repeat(100_000));
        for s in ["", "\"", "T.Option(", "T.Option(\"a\"", "x = 1 / 0", "a.Option(\"é\",0,1e999,1,0,0)", "_", "&h", deep.as_str()] {
            assert!(parse(s, V10_9).list.is_empty(), "{s:.20}");
        }
        // Endless lines and blocks take no longer than any other script.
        let start = std::time::Instant::now();
        for s in ["x.Option(", "x.Option(1, _\n", "sub x(", "if a then ", "if x then\n", "x.Option(a(a(a(", "x = a(a("] {
            parse(&s.repeat(50_000 / s.len()), V10_9);
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
        assert_eq!(parse("a.Option(\"é1\",0,1,1,0,0)", V10_9).list[0].key, "__1");
        assert_eq!(decode(b"caf\xE9 \x93x\x94"), "café \u{201C}x\u{201D}");
    }

    #[test]
    fn a_script_file_beats_the_tables_own() {
        let root = std::env::temp_dir().join(format!("rp-options-{}", std::process::id())).join("My Folder");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        let table = root.join("T v1.2.vpx");
        // A table file with only a GameData stream.
        let script = b"x = T.Option(\"Inside\",0,1,1,0,0)";
        let mut data = Vec::new();
        for (tag, body) in [(b"BOTM", &2000f32.to_le_bytes()[..]), (b"CODE", &[][..])] {
            data.extend((4 + body.len() as u32).to_le_bytes());
            data.extend(tag);
            data.extend(body);
        }
        data.extend((script.len() as u32).to_le_bytes());
        data.extend(script);
        data.extend(4u32.to_le_bytes());
        data.extend(b"ENDB");
        let mut file = cfb::create(&table).unwrap();
        file.create_storage("/GameStg").unwrap();
        std::io::Write::write_all(&mut file.create_stream("/GameStg/GameData").unwrap(), &data).unwrap();
        file.flush().unwrap();
        drop(file);
        let first_in = |format| table_options(&table, format, None).unwrap().list[0].label.clone();
        let first = || first_in(V10_9);
        assert_eq!(first(), "Inside");
        for (file, name) in [("My Folder.vbs", "Folder"), ("scripts/T v1.2.vbs", "Scripts"), ("T v1.2.vbs", "Beside")] {
            std::fs::write(root.join(file), format!("x = T.Option(\"{name}\",0,1,1,0,0)")).unwrap();
            assert_eq!(first(), name);
            // VPX 10.8 looks beside the table, then in its own folder.
            assert_eq!(first_in(V10_8), if name == "Beside" { name } else { "Inside" });
        }
        std::fs::remove_file(root.join("T v1.2.vbs")).unwrap();
        assert_eq!(table_options(&table, V10_8, Some(&root.join("scripts"))).unwrap().list[0].label, "Scripts");
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }
}
