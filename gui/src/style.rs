//! The mono theme and Fountain highlighting (see micro/colorschemes/mono.micro).
use crate::editor::{indent, is_scene, is_transition, kind, title_lines, Kind};

pub const BG: u32 = 0x111111;
pub const TEXT: u32 = 0xb4b4b4;
pub const WHITE: u32 = 0xffffff;
pub const SPEECH: u32 = 0xe4e4e4;
pub const DIM: u32 = 0x8a8a8a;
pub const NOTE: u32 = 0x6a6a6a;
pub const STATUS: u32 = 0x5c5c5c;
pub const MARK: u32 = 0x404040;
pub const SELECT: u32 = 0xc8c8c8;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Style {
    pub fg: u32,
    pub bold: bool,
    pub italic: bool,
    pub under: bool,
}

pub const fn plain(fg: u32) -> Style {
    Style { fg, bold: false, italic: false, under: false }
}

/// One style per char, for every line.
pub fn styles(lines: &[String]) -> Vec<Vec<Style>> {
    let title = title_lines(lines);
    let mut open: Option<&str> = None; // closing mark of the note or cut we are in
    lines
        .iter()
        .enumerate()
        .map(|(y, l)| {
            let c: Vec<char> = l.chars().collect();
            let (base, inline) = if y < title { (plain(DIM), false) } else { element(l) };
            let mut st = vec![base; c.len()];
            if inline {
                emphasis(&c, 0, &mut st);
            }
            let note = Style { italic: true, ..plain(NOTE) };
            let mut i = 0;
            while i < c.len() {
                let at = |m: &str| m.chars().enumerate().all(|(k, m)| c.get(i + k) == Some(&m));
                if let Some(end) = open {
                    st[i] = note;
                    if at(end) {
                        st[i + 1] = note;
                        open = None;
                        i += 1;
                    }
                } else if at("[[") || at("/*") {
                    open = Some(if at("[[") { "]]" } else { "*/" });
                    st[i] = note;
                    st[i + 1] = note;
                    i += 1;
                }
                i += 1;
            }
            st
        })
        .collect()
}

fn element(l: &str) -> (Style, bool) {
    let bold = |fg| Style { bold: true, ..plain(fg) };
    let t = l.trim();
    match kind(l) {
        Kind::Blank => (plain(TEXT), false),
        Kind::Character => (plain(WHITE), false),
        Kind::Dialogue => (plain(SPEECH), true),
        Kind::Paren => (Style { italic: true, ..plain(DIM) }, false),
        Kind::Transition => (plain(DIM), false),
        Kind::Scene => (bold(WHITE), false),
        Kind::Action if indent(l) > 0 => (plain(TEXT), true),
        Kind::Action if t.starts_with("===") && t.chars().all(|c| c == '=') => (plain(MARK), false),
        Kind::Action if t.starts_with('=') => (Style { italic: true, ..plain(NOTE) }, false),
        Kind::Action if t.starts_with('#') => (bold(DIM), false),
        Kind::Action if t.starts_with('>') && t.ends_with('<') => (plain(TEXT), true),
        Kind::Action if t.starts_with('>') || is_transition(t) => (plain(DIM), false),
        Kind::Action => (plain(TEXT), !is_scene(l)),
    }
}

fn emphasis(c: &[char], from: usize, st: &mut [Style]) {
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        let run = c[i..].iter().take_while(|&&k| k == c[i]).count();
        let n = match c[i] {
            '*' => run.min(3),
            '_' => 1,
            _ => 0,
        };
        let close = (n > 0 && c.get(i + n).is_some_and(|k| !k.is_whitespace()))
            .then(|| {
                (i + n + 1..(c.len() + 1).saturating_sub(n)).find(|&j| {
                    c[j..j + n].iter().all(|&k| k == c[i])
                        && !c[j - 1].is_whitespace()
                        && c[j - 1] != '\\'
                })
            })
            .flatten();
        let Some(j) = close else {
            i += n.max(1);
            continue;
        };
        for s in &mut st[from + i + n..from + j] {
            s.fg = if n >= 2 { WHITE } else { s.fg.max(SPEECH) };
            s.bold |= n >= 2;
            s.italic |= c[i] == '*' && n != 2;
            s.under |= c[i] == '_';
        }
        for k in (i..i + n).chain(j..j + n) {
            st[from + k] = plain(MARK);
        }
        emphasis(&c[i + n..j], from + i + n, st);
        i = j + n;
    }
}
