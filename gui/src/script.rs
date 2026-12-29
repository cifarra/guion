//! Reading Fountain for print: what each line is, without the marks, notes,
//! cuts, sections and synopses. Works on laid-out and flush-left scripts.
use crate::editor::{blank, indent, is_scene, is_transition, is_upper, kind, title_lines};
use crate::style::Marks;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDER: u8 = 4;

/// Characters and how each one looks.
pub type Rich = Vec<(char, u8)>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Scene,
    Action,
    Center,
    Lyric,
    Transition,
    Name,
    Paren,
    Dialogue,
    Break,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Line {
    pub kind: Kind,
    pub y: usize, // in the source
    pub text: Rich,
}

/// A paragraph or a whole speech.
#[derive(Clone, PartialEq, Debug)]
pub struct Part {
    pub lines: Vec<Line>,
    /// Blank lines above it.
    pub gap: usize,
    /// Spoken at the same time as the speech before.
    pub dual: bool,
    pub number: String,
}

#[derive(Default)]
pub struct Script {
    pub title: Vec<(String, Vec<Rich>)>,
    pub parts: Vec<Part>,
}

impl Script {
    /// The lines under a title page key.
    pub fn entry(&self, key: &str) -> &[Rich] {
        self.title.iter().find(|t| t.0 == key).map_or(&[], |t| &t.1)
    }
}

pub fn plain(s: &str) -> Rich {
    s.chars().map(|c| (c, 0)).collect()
}

/// Turn emphasis marks into looks.
fn rich(s: &str, marks: &Marks) -> Rich {
    let c: Vec<char> = s.chars().filter(|c| !c.is_control() || *c == '\n').collect();
    if !s.contains(['*', '_', '\\']) {
        return c.into_iter().map(|c| (c, 0)).collect();
    }
    let looks = marks.read(&c);
    let escapes = |i: usize| c[i] == '\\' && c.get(i + 1).is_some_and(|n| "*_\\".contains(*n));
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        i += escapes(i) as usize;
        if let Some(l) = looks[i] {
            out.push((c[i], l));
        }
        i += 1;
    }
    out
}

/// The lines that print, with their numbers. Notes and cuts that are never
/// closed are text: better a stray [[ on paper than half a script missing.
fn printed(lines: &[String], skip: usize) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = vec![];
    let mut open: Option<&str> = None;
    let mut last = [("]]", 0), ("*/", 0)]; // the last line each of them closes on
    for (y, l) in lines.iter().enumerate() {
        for e in &mut last {
            if l.contains(e.0) {
                e.1 = y + 1;
            }
        }
    }
    let mut drop_blanks = false;
    for (y, l) in lines.iter().enumerate().skip(skip) {
        let (mut kept, mut rest, mut cut) = (String::new(), l.as_str(), open.is_some());
        loop {
            if let Some(end) = open {
                let Some(i) = rest.find(end) else { break };
                (rest, open) = (&rest[i + 2..], None);
                if kept.is_empty() || kept.ends_with(' ') {
                    rest = rest.trim_start_matches(' ');
                }
                continue;
            }
            let at = |(m, end): (&str, usize)| {
                let i = rest.find(m)?;
                (end > y + 1 || rest[i + 2..].contains(last_of(m))).then_some((i, last_of(m)))
            };
            let first = [at(("[[", last[0].1)), at(("/*", last[1].1))].into_iter().flatten().min();
            let Some((i, end)) = first else {
                kept += rest;
                break;
            };
            kept += &rest[..i];
            (rest, open, cut) = (&rest[i + 2..], Some(end), true);
        }
        let head = indent(&kept) == 0 && (kept.starts_with('#') || kept.starts_with('=') && !is_break(&kept));
        let none = out.last().is_none_or(|l| blank(&l.1));
        if head || cut && blank(&kept) {
            if head && !none {
                out.push((y, String::new()));
            }
            // the blank lines on both sides become one
            drop_blanks = head || none;
        } else if !blank(&kept) || !drop_blanks {
            drop_blanks &= blank(&kept);
            out.push((y, if cut { kept.trim_end().into() } else { kept }));
        }
    }
    out
}
fn last_of(open: &str) -> &'static str {
    if open == "[[" { "]]" } else { "*/" }
}

fn is_break(s: &str) -> bool {
    let t = s.trim();
    t.starts_with("===") && t.bytes().all(|b| b == b'=')
}

/// The scene heading and its number, from `INT. CAR - DAY #12A#`.
fn number(t: &str) -> (&str, &str) {
    let cut = t.strip_suffix('#').and_then(|h| h.rsplit_once('#'));
    cut.filter(|(_, n)| !blank(n)).map_or((t, ""), |(h, n)| (h.trim_end(), n.trim()))
}

pub fn parse(lines: &[String]) -> Script {
    let marks = Marks::new();
    let top = title_lines(lines);
    let mut title: Vec<(String, Vec<Rich>)> = vec![];
    for l in &lines[..top] {
        let key = l.split_once(':').filter(|(k, _)| indent(l) == 0 && !l.starts_with('\t') && !k.contains("//"));
        let value = match key {
            Some((k, v)) => {
                title.push((k.trim().to_lowercase(), vec![]));
                v
            }
            None => l,
        };
        if let (false, Some(t)) = (blank(value), title.last_mut()) {
            t.1.push(rich(value.trim(), &marks));
        }
    }

    let v = printed(lines, top);
    let mut parts: Vec<Part> = vec![];
    let (mut i, mut gap) = (0, 1);
    while let Some((y, s)) = v.get(i) {
        let (y, t) = (*y, s.trim());
        i += 1;
        if blank(s) {
            gap += 1;
            continue;
        }
        let first = gap > 0;
        let more = v.get(i).is_some_and(|n| !blank(&n.1));
        let k = kind(s);
        let mut part = Part { lines: vec![], gap, dual: false, number: String::new() };
        let mut add = |kind, y, text| part.lines.push(Line { kind, y, text });
        gap = 0;

        if is_break(s) {
            add(Kind::Break, y, vec![]);
        } else if t.len() > 1 && t.starts_with('>') && t.ends_with('<') {
            add(Kind::Center, y, rich(t[1..t.len() - 1].trim(), &marks));
        } else if let Some(t) = t.strip_prefix('>') {
            add(Kind::Transition, y, rich(&t.trim().to_uppercase(), &marks));
        } else if let Some(t) = t.strip_prefix('~') {
            add(Kind::Lyric, y, rich(t.trim(), &marks));
        } else if first && is_scene(t) {
            let (t, n) = number(t.strip_prefix('.').unwrap_or(t));
            add(Kind::Scene, y, rich(&t.trim().to_uppercase(), &marks));
            part.number = n.into();
        } else if first && !more && (k == crate::editor::Kind::Transition || is_transition(t)) {
            add(Kind::Transition, y, rich(t, &marks));
        } else if first && more && speaks(t, k) {
            let name = t.strip_prefix('@').unwrap_or(t);
            part.dual = name.ends_with('^');
            add(Kind::Name, y, plain(name.trim_end_matches('^').trim()));
            // the editor breaks long lines, so emphasis may run over several
            let mut said: Vec<(usize, &str)> = vec![];
            let flush = |said: &mut Vec<(usize, &str)>, add: &mut dyn FnMut(Kind, usize, Rich)| {
                let all: Vec<&str> = said.iter().map(|s| s.1).collect();
                let all = rich(&all.join("\n"), &marks);
                for ((y, _), l) in said.drain(..).zip(all.split(|c| c.0 == '\n')) {
                    add(Kind::Dialogue, y, l.to_vec());
                }
            };
            while let Some((y, s)) = v.get(i).filter(|n| !blank(&n.1) || n.1 == "  ") {
                let t = s.trim();
                i += 1;
                if t.starts_with('(') && (t.ends_with(')') || kind(s) == crate::editor::Kind::Paren) {
                    flush(&mut said, &mut add);
                    add(Kind::Paren, *y, rich(t, &marks));
                } else if let Some(t) = t.strip_prefix('~') {
                    flush(&mut said, &mut add);
                    add(Kind::Lyric, *y, rich(t.trim(), &marks));
                } else {
                    said.push((*y, t));
                }
            }
            flush(&mut said, &mut add);
        } else {
            let s = s.replace('\t', "    ");
            let s = if t.starts_with('!') { s.replacen('!', "", 1) } else { s };
            add(Kind::Action, y, rich(s.trim_end(), &marks));
        }

        for l in part.lines.iter_mut().filter(|l| l.kind == Kind::Lyric) {
            l.text.iter_mut().for_each(|c| c.1 |= ITALIC);
        }
        let prose = |p: &Part| matches!(p.lines[0].kind, Kind::Action | Kind::Center | Kind::Lyric);
        match parts.last_mut() {
            Some(last) if prose(last) && prose(&part) => {
                if part.gap == 0 { last.lines.append(&mut part.lines) } else { parts.push(part) }
            }
            // extra blank lines count only between paragraphs
            _ => parts.push(Part { gap: 1, ..part }),
        }
        if !prose(&parts[parts.len() - 1]) {
            gap = 1;
        }
    }
    Script { title, parts }
}

fn speaks(t: &str, k: crate::editor::Kind) -> bool {
    let name = t.split('(').next().unwrap_or("");
    t.starts_with('@') || !t.starts_with('!') && (is_upper(name) || k == crate::editor::Kind::Character)
}
