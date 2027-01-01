//! Themes and highlighting. Markdown has its own rules in md.rs.
use crate::editor::{indent, is_scene, is_transition, kind, title_lines, Kind};
use crate::md;
use crate::text::{Buffer, Syntax};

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

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Element {
    Action,
    Scene,
    Character,
    Dialogue,
    Parenthetical,
    Transition,
    Section,
    Synopsis,
    Note,
    Title,
    Markup,
    Strong,
    Emphasis,
    Status,
    Prompt,
    Code,
    Link,
    Quote,
    List,
}

pub const NAMES: [(&str, Element); 19] = [
    ("action", Element::Action),
    ("scene", Element::Scene),
    ("character", Element::Character),
    ("dialogue", Element::Dialogue),
    ("parenthetical", Element::Parenthetical),
    ("transition", Element::Transition),
    ("section", Element::Section),
    ("synopsis", Element::Synopsis),
    ("note", Element::Note),
    ("title", Element::Title),
    ("markup", Element::Markup),
    ("strong", Element::Strong),
    ("emphasis", Element::Emphasis),
    ("status", Element::Status),
    ("prompt", Element::Prompt),
    ("code", Element::Code),
    ("link", Element::Link),
    ("quote", Element::Quote),
    ("list", Element::List),
];

impl Element {
    pub fn named(s: &str) -> Option<Element> {
        NAMES.iter().find(|n| n.0 == s).map(|n| n.1)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Theme {
    pub bg: u32,
    pub cursor: u32,
    pub select: u32,
    pub select_text: Option<u32>,
    pub font: String,
    pub size: f32,
    pub line: f32,
    /// Whether the cursor blinks.
    pub blink: bool,
    /// Whether color is on, if this theme has any.
    pub color: Option<bool>,
    elements: [Style; NAMES.len()],
}

/// `k` of the way from color `a` to color `b`.
pub fn mix(a: u32, b: u32, k: f32) -> u32 {
    let ch = |s: u32| {
        let (a, b) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((a + (b - a) * k).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

pub fn is_dark(c: u32) -> bool {
    let (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255);
    r * 299 + g * 587 + b * 114 < 128_000
}

fn luminance(c: u32) -> f32 {
    let ch = |s: u32| {
        let x = (c >> s & 255) as f32 / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}

/// From 1, the same, to 21, black on white.
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How far from grey, 0 to 255.
pub fn chroma(c: u32) -> u32 {
    let ch = [c >> 16 & 255, c >> 8 & 255, c & 255];
    ch.iter().max().unwrap() - ch.iter().min().unwrap()
}

/// Make a terminal's color fit for reading next to text: not louder than the
/// text, and not lost in the background.
pub fn soften(mut c: u32, bg: u32, fg: u32) -> u32 {
    let text = contrast(fg, bg);
    for _ in 0..8 {
        if chroma(c) > 150 || contrast(c, bg) > text * 1.2 {
            c = mix(c, fg, 0.1);
        }
    }
    let far = if luminance(fg) > luminance(bg) { 0xffffff } else { 0x000000 };
    for _ in 0..24 {
        if contrast(c, bg) < text.min(4.5) {
            c = mix(c, far, 0.1);
        }
    }
    c
}

impl Theme {
    /// Two colors are enough: the rest are stronger or fainter text.
    pub fn new(bg: u32, fg: u32) -> Theme {
        use Element::*;
        let far = if is_dark(bg) { 0xffffff } else { 0x000000 };
        let faint = |k| plain(mix(bg, fg, k));
        let strong = |k| plain(mix(fg, far, k));
        let bold = |s| Style { bold: true, ..s };
        let italic = |s| Style { italic: true, ..s };
        let mut t = Theme {
            bg,
            cursor: mix(fg, far, 0.7),
            select: mix(bg, fg, 0.3),
            select_text: None,
            font: crate::font::BUILT_IN.into(),
            size: 16.0,
            line: 1.5,
            blink: true,
            color: None,
            elements: [plain(fg); NAMES.len()],
        };
        for (e, s) in [
            (Scene, bold(strong(0.7))),
            (Character, strong(0.7)),
            (Dialogue, strong(0.4)),
            (Parenthetical, italic(faint(0.74))),
            (Transition, faint(0.74)),
            (Section, bold(plain(fg))),
            (Synopsis, italic(faint(0.55))),
            (Note, italic(faint(0.55))),
            (Title, faint(0.74)),
            (Markup, faint(0.29)),
            (Strong, bold(strong(0.7))),
            (Emphasis, strong(0.4)),
            (Status, faint(0.46)),
            (List, faint(0.46)),
            (Prompt, strong(0.7)),
            (Code, strong(0.4)),
            (Link, Style { under: true, ..strong(0.4) }),
            (Quote, italic(faint(0.74))),
        ] {
            *t.of_mut(e) = s;
        }
        t
    }
    pub fn of(&self, e: Element) -> Style {
        self.elements[e as usize]
    }
    pub fn of_mut(&mut self, e: Element) -> &mut Style {
        &mut self.elements[e as usize]
    }
    /// Color the structure and leave the prose alone.
    pub fn tint(&mut self, accents: [Option<u32>; 4]) {
        use Element::*;
        for (color, to) in accents.iter().zip([&[Scene][..], &[Character, List], &[Section], &[Transition, Link]]) {
            for e in to {
                let st = self.of_mut(*e);
                st.fg = color.unwrap_or(st.fg);
            }
        }
    }
    /// A section: deeper ones are fainter.
    pub fn section(&self, level: usize) -> Style {
        let st = self.of(Element::Section);
        let k = [1.0, 0.78, 0.6][level.clamp(1, 3) - 1];
        Style { fg: mix(self.bg, st.fg, k), ..st }
    }
    /// A Markdown heading: the first level looks like a scene heading.
    pub fn heading(&self, level: usize) -> Style {
        if level <= 1 { self.of(Element::Scene) } else { self.section(level - 1) }
    }
}

/// One style per char, for every line.
pub fn styles(b: &Buffer, theme: &Theme) -> Vec<Vec<Style>> {
    match b.syntax {
        Syntax::Fountain => fountain(b.lines(), theme),
        Syntax::Markdown => md::styles(b.lines(), theme),
        Syntax::Outline => {
            let style = |l: &String| {
                if is_scene(l.trim()) { theme.of(Element::Action) } else { theme.section(indent(l) / 2 + 1) }
            };
            b.lines().iter().map(|l| vec![style(l); l.chars().count()]).collect()
        }
    }
}

fn fountain(lines: &[String], theme: &Theme) -> Vec<Vec<Style>> {
    let title = title_lines(lines);
    let mut open: Option<&str> = None; // closing mark of the note or cut we are in
    lines
        .iter()
        .enumerate()
        .map(|(y, l)| {
            let c: Vec<char> = l.chars().collect();
            let (base, inline) = if y < title { (Element::Title, false) } else { element(l) };
            let to = match base {
                Element::Section => theme.section(c.iter().take_while(|&&k| k == '#').count()),
                e => theme.of(e),
            };
            let mut st = vec![to; c.len()];
            if inline {
                emphasis(&c, 0, &mut st, theme, false);
            }
            let note = theme.of(Element::Note);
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

/// What a line is, and whether emphasis works in it.
fn element(l: &str) -> (Element, bool) {
    let t = l.trim();
    match kind(l) {
        Kind::Blank => (Element::Action, false),
        Kind::Character => (Element::Character, false),
        Kind::Dialogue => (Element::Dialogue, true),
        Kind::Paren => (Element::Parenthetical, false),
        Kind::Transition => (Element::Transition, false),
        Kind::Scene => (Element::Scene, false),
        Kind::Action if indent(l) > 0 => (Element::Action, true),
        Kind::Action if t.starts_with("===") && t.chars().all(|c| c == '=') => (Element::Markup, false),
        Kind::Action if t.starts_with('=') => (Element::Synopsis, false),
        Kind::Action if t.starts_with('#') => (Element::Section, false),
        Kind::Action if t.starts_with('>') && t.ends_with('<') => (Element::Action, true),
        Kind::Action if t.starts_with('>') || is_transition(t) => (Element::Transition, false),
        Kind::Action => (Element::Action, !is_scene(l)),
    }
}

/// Reads emphasis apart from any theme, for print.
pub struct Marks(Theme);

impl Marks {
    pub fn new() -> Marks {
        let mut t = Theme::new(0, 0);
        *t.of_mut(Element::Markup) = plain(u32::MAX);
        *t.of_mut(Element::Strong) = Style { bold: true, ..plain(0) };
        *t.of_mut(Element::Emphasis) = plain(0);
        Marks(t)
    }
    /// 1 bold, 2 italic, 4 underlined, added up; nothing for the marks.
    pub fn read(&self, c: &[char]) -> Vec<Option<u8>> {
        let mut st = vec![plain(0); c.len()];
        emphasis(c, 0, &mut st, &self.0, false);
        let look = |s: &Style| s.bold as u8 | (s.italic as u8) << 1 | (s.under as u8) << 2;
        st.iter().map(|s| (s.fg != u32::MAX).then(|| look(s))).collect()
    }
}

impl Default for Marks {
    fn default() -> Self {
        Marks::new()
    }
}

/// In Markdown _ is another *, but not inside words.
pub fn emphasis(c: &[char], from: usize, st: &mut [Style], theme: &Theme, md: bool) {
    let word = |i: usize| c.get(i).is_some_and(|k| k.is_alphanumeric());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        let run = c[i..].iter().take_while(|&&k| k == c[i]).count();
        let n = match c[i] {
            '*' => run.min(3),
            '_' if md => run.min(3),
            '_' => 1,
            _ => 0,
        };
        let opens = n > 0 && c.get(i + n).is_some_and(|k| !k.is_whitespace());
        let inner = md && c[i] == '_';
        let opens = opens && !(inner && i > 0 && word(i - 1));
        let close = if opens { closing(c, i + n, c[i], n, inner) } else { None };
        let Some(j) = close else {
            i += n.max(1);
            continue;
        };
        for s in &mut st[from + i + n..from + j] {
            let to = theme.of(if n >= 2 { Element::Strong } else { Element::Emphasis });
            s.fg = to.fg;
            s.bold |= n >= 2 && to.bold;
            s.italic |= ((c[i] == '*' || md) && n != 2) || to.italic;
            s.under |= (c[i] == '_' && !md) || to.under;
        }
        for k in (i..i + n).chain(j..j + n) {
            st[from + k] = theme.of(Element::Markup);
        }
        emphasis(&c[i + n..j], from + i + n, st, theme, md);
        i = j + n;
    }
}

/// Where the `n` marks that end this emphasis start. Runs of another length
/// belong to emphasis inside it, except that *** can end two at once.
/// `inner` skips marks inside words.
fn closing(c: &[char], from: usize, mark: char, n: usize, inner: bool) -> Option<usize> {
    let mut j = from + 1;
    while j < c.len() {
        let run = c[j..].iter().take_while(|&&k| k == mark).count();
        let ends = run > 0 && !c[j - 1].is_whitespace() && c[j - 1] != '\\';
        let ends = ends && !(inner && c.get(j + run).is_some_and(|k| k.is_alphanumeric()));
        if ends && (run == n || run == 3) {
            return Some(j + run - n);
        }
        j += run.max(1);
    }
    None
}
