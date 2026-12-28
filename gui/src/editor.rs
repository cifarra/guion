//! Fountain typing rules. This mirrors micro/plug/screenplay/screenplay.lua;
//! tests/*.keys run against both.
//!
//! Fountain ignores leading spaces on everything but action, so the layout is
//! real text and the file stays portable.
use crate::text::{byte, len, pos, Buffer, Pos};

pub const DIALOGUE: usize = 10;
pub const PAREN: usize = 15;
pub const CHARACTER: usize = 20;
pub const WIDTH: usize = 60; // action width / right edge
pub const EDGE: usize = DIALOGUE + 35; // dialogue right edge

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Blank,
    Scene,
    Action,
    Character,
    Paren,
    Dialogue,
    Transition,
}

pub fn sp(n: usize) -> String {
    " ".repeat(n)
}
pub fn blank(s: &str) -> bool {
    s.trim().is_empty()
}
pub fn indent(s: &str) -> usize {
    s.bytes().take_while(|&b| b == b' ').count()
}
fn is_upper(s: &str) -> bool {
    let u = s.to_uppercase();
    u == s && u != s.to_lowercase()
}

pub fn is_scene(s: &str) -> bool {
    let s: String = s.chars().take(9).collect::<String>().to_lowercase();
    if let Some(rest) = s.strip_prefix('.') {
        return rest.chars().next().is_some_and(|c| c != '.');
    }
    ["int./ext", "int/ext", "int", "ext", "est", "i/e"]
        .iter()
        .any(|p| s.strip_prefix(p).is_some_and(|r| r.starts_with(['.', ' '])))
}

pub fn is_transition(s: &str) -> bool {
    is_upper(s) && s.ends_with(" TO:")
}

pub fn kind(s: &str) -> Kind {
    if blank(s) {
        return Kind::Blank;
    }
    match indent(s) {
        30.. => Kind::Transition,
        CHARACTER => Kind::Character,
        PAREN => Kind::Paren,
        DIALOGUE => Kind::Dialogue,
        _ if is_scene(s) => Kind::Scene,
        _ => Kind::Action,
    }
}

const KEYS: [&str; 9] = [
    "title", "credit", "author", "authors", "source", "draft date", "contact", "copyright", "notes",
];

/// How many lines at the top are the title page.
pub fn title_lines(lines: &[String]) -> usize {
    let key = lines.first().and_then(|l| l.split_once(':')).map(|(k, _)| k.to_lowercase());
    if !key.is_some_and(|k| KEYS.contains(&k.as_str())) {
        return 0;
    }
    lines.iter().take_while(|l| !blank(l)).count()
}

/// Split at the last space that keeps the head within `w` columns.
fn split(s: &str, w: usize) -> (String, String) {
    let first = s.len() - s.trim_start().len();
    let cut = s.char_indices().take(w + 1).filter(|&(i, c)| c == ' ' && i > first).last();
    match cut {
        Some((i, _)) => (s[..i].trim_end().to_string(), s[i..].trim().to_string()),
        None => (s.to_string(), String::new()),
    }
}

fn right_aligned(t: &str) -> String {
    sp(WIDTH.saturating_sub(len(t)).max(30)) + t
}

pub struct Editor {
    pub buf: Buffer,
    hint: Option<Pos>,
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Editor { buf: Buffer::new(text), hint: None }
    }

    fn set_lines(&mut self, y1: usize, y2: usize, text: &str) {
        let end = len(self.buf.line(y2));
        self.buf.replace(pos(0, y1), pos(end, y2), text);
    }
    fn go(&mut self, x: usize, y: usize) {
        self.buf.go(pos(x, y));
    }
    fn in_title(&self, y: usize) -> bool {
        y < title_lines(self.buf.lines())
    }
    fn cmd(&mut self, typing: bool, f: impl FnOnce(&mut Self)) {
        self.buf.begin(typing);
        f(self);
        self.buf.finish();
    }

    // name suggestions: the rest of a known name is inserted selected

    fn hinted(&self) -> bool {
        self.hint == Some(self.buf.cur) && self.buf.selection().is_some()
    }
    fn accept(&mut self) {
        self.hint = None;
        let y = self.buf.cur.y;
        self.go(usize::MAX, y);
    }
    fn suggest(&mut self) {
        self.hint = None;
        let at = self.buf.cur;
        let s = self.buf.line(at.y);
        if at.x != len(s) || at.x <= CHARACTER || blank(s) {
            return;
        }
        let typed = s[CHARACTER..].to_string();
        let mut found: Option<String> = None;
        // nearest speaker above wins, then below
        for y in (0..at.y).rev().chain(at.y + 1..self.buf.count()) {
            let l = self.buf.line(y);
            if kind(l) != Kind::Character {
                continue;
            }
            let name = l.trim().split(['(', '^']).next().unwrap_or("").trim();
            if name == typed {
                return;
            }
            if found.is_none() && name.starts_with(&typed) {
                found = Some(name.to_string());
            }
        }
        let Some(name) = found else { return };
        self.buf.replace(at, at, &name[typed.len()..]);
        self.buf.anchor = Some(self.buf.cur);
        self.buf.cur = at;
        self.hint = Some(at);
    }

    // typing

    pub fn type_text(&mut self, r: &str) {
        self.cmd(true, |e| e.rune(r));
        if r.ends_with(' ') {
            self.buf.seal(); // undo word by word
        }
    }

    fn rune(&mut self, r: &str) {
        self.hint = None;
        self.buf.delete_selection();
        let at = self.buf.cur;
        let s = self.buf.line(at.y);
        if indent(s) == CHARACTER && at.x >= CHARACTER {
            let keep = s.trim().starts_with('@');
            let r = if keep { r.to_string() } else { r.to_uppercase() };
            self.buf.replace(at, at, &r);
            self.suggest();
            return;
        }
        self.buf.replace(at, at, r);
        self.after_rune();
    }

    fn after_rune(&mut self) {
        let Pos { x, y } = self.buf.cur;
        let s = self.buf.line(y).to_string();

        if indent(&s) == 0 && !self.in_title(y) && blank(self.buf.above(y))
            && is_scene(&s) && s.contains('.') && !s.starts_with('.')
        {
            let u = s.to_uppercase();
            if u != s && len(&u) == len(&s) {
                self.set_lines(y, y, &u);
                self.go(x, y);
            }
            return;
        }

        if kind(&s) != Kind::Dialogue || len(s.trim_end()) <= EDGE {
            return;
        }
        // push overflowing words down through the rest of the speech
        let mut out: Vec<String> = vec![];
        let (mut cur, mut last) = (s.clone(), y);
        loop {
            let (head, tail) = split(&cur, EDGE);
            if len(cur.trim_end()) <= EDGE || tail.is_empty() {
                out.push(cur);
                break;
            }
            out.push(head);
            cur = sp(DIALOGUE) + &tail;
            if out.len() == 1 && s.ends_with(' ') {
                cur.push(' ');
            }
            let next = self.buf.line(last + 1);
            if kind(next) == Kind::Dialogue && !next.trim().starts_with('~') {
                last += 1;
                cur = format!("{} {}", cur.trim_end(), next.trim());
            }
        }
        if out.len() == 1 {
            return;
        }
        self.set_lines(y, last, &out.join("\n"));
        let h = len(&out[0]);
        if x > h { self.go(DIALOGUE + x - h - 1, y + 1) } else { self.go(x, y) }
    }

    pub fn enter(&mut self) {
        self.cmd(false, |e| e.do_enter());
    }
    fn do_enter(&mut self) {
        if self.hinted() {
            self.accept();
        }
        self.buf.delete_selection();
        let Pos { x, y } = self.buf.cur;
        let mut s = self.buf.line(y).to_string();
        let (k, n) = (kind(&s), len(&s));

        if k == Kind::Blank && n > 0 {
            self.set_lines(y, y, "");
            return;
        }
        if k == Kind::Blank || self.in_title(y) {
            return self.newline();
        }
        if k == Kind::Paren && x + 1 >= n {
            if !s.trim_end().ends_with(')') {
                s.push(')');
            }
            self.set_lines(y, y, &format!("{s}\n{}", sp(DIALOGUE)));
            return;
        }
        if x < n {
            return self.newline();
        }
        if k == Kind::Character {
            let at = self.buf.cur;
            self.buf.replace(at, at, &format!("\n{}", sp(DIALOGUE)));
            return;
        }
        if k == Kind::Action && is_transition(s.trim()) {
            self.set_lines(y, y, &right_aligned(s.trim()));
        }
        let at = self.buf.cur;
        self.buf.replace(at, at, "\n\n");
    }

    /// Plain line break that keeps the indent.
    fn newline(&mut self) {
        let at = self.buf.cur;
        let n = indent(self.buf.line(at.y)).min(at.x);
        self.buf.replace(at, at, &format!("\n{}", sp(n)));
    }
    pub fn soft_break(&mut self) {
        self.cmd(false, |e| {
            e.buf.delete_selection();
            e.newline();
        });
    }

    pub fn backspace(&mut self, word: bool) {
        let one = !word && self.buf.selection().is_none();
        self.cmd(one, |e| e.do_backspace(word));
    }
    fn do_backspace(&mut self, word: bool) {
        self.hint = None;
        if self.buf.delete_selection() {
            return;
        }
        let at = self.buf.cur;
        let Pos { x, y } = at;
        let s = self.buf.line(y).to_string();
        if x > 0 && blank(&s) {
            self.set_lines(y, y, ""); // empty slot: back to the margin
            return;
        }
        let p = self.buf.above(y);
        if x == DIALOGUE && kind(&s) == Kind::Dialogue && kind(p) == Kind::Dialogue {
            let p = p.trim_end().to_string();
            self.set_lines(y - 1, y, &format!("{p} {}", s.trim()));
            self.go(len(&p), y - 1);
            return;
        }
        let a = if word { self.buf.word_left(at) } else { self.buf.left(at) };
        self.buf.replace(a, at, "");
    }
    pub fn delete(&mut self, word: bool) {
        self.cmd(false, |e| {
            if !e.buf.delete_selection() {
                let at = e.buf.cur;
                let b = if word { e.buf.word_right(at) } else { e.buf.right(at) };
                e.buf.replace(at, b, "");
            }
        });
    }

    pub fn tab(&mut self) {
        self.cmd(false, |e| e.do_tab());
    }
    fn do_tab(&mut self) {
        if self.hinted() {
            return self.accept();
        }
        let y = self.buf.cur.y;
        if self.buf.selection().is_some() || self.in_title(y) {
            return;
        }
        let s = self.buf.line(y).to_string();
        let (t, n) = (s.trim(), indent(&s));
        let above = kind(self.buf.above(y));
        if matches!(above, Kind::Character | Kind::Dialogue | Kind::Paren) {
            if t.is_empty() && n != PAREN {
                self.set_lines(y, y, &(sp(PAREN) + "()"));
                self.go(PAREN + 1, y);
            } else if t == "()" {
                self.set_lines(y, y, &sp(DIALOGUE));
            }
        } else if t.is_empty() {
            let to = if n == CHARACTER { 0 } else { CHARACTER };
            self.set_lines(y, y, &sp(to));
        } else if n == 0 && above == Kind::Blank && len(t) <= 35 && !is_scene(t)
            && !t.starts_with(['#', '=', '>', '~', '!', '[', '/']) && self.buf.cur.x == len(&s)
        {
            // typed the name first: promote it
            self.set_lines(y, y, &(sp(CHARACTER) + &t.to_uppercase()));
            self.suggest();
        }
    }

    pub fn paste(&mut self, text: &str) {
        let text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ");
        self.cmd(false, |e| {
            e.buf.delete_selection();
            let at = e.buf.cur;
            e.buf.replace(at, at, &text);
        });
    }

    /// Previous or next scene heading.
    pub fn scene(&self, back: bool) -> Option<Pos> {
        let y = self.buf.cur.y;
        let hit = |y: &usize| kind(self.buf.line(*y)) == Kind::Scene;
        let y = if back { (0..y).rev().find(hit) } else { (y + 1..self.buf.count()).find(hit) };
        y.map(|y| pos(0, y))
    }

    // layout

    /// Re-wrap the speech under the cursor.
    pub fn reflow(&mut self) {
        let y = self.buf.cur.y;
        if blank(self.buf.line(y)) || self.in_title(y) {
            return;
        }
        let (mut a, mut z) = (y, y);
        while a > 0 && !blank(self.buf.line(a - 1)) {
            a -= 1;
        }
        while !blank(self.buf.line(z + 1)) {
            z += 1;
        }
        let old = &self.buf.lines()[a..=z];
        let new = layout(old);
        if new != old {
            self.cmd(false, |e| {
                e.set_lines(a, z, &new.join("\n"));
                let y = y.min(e.buf.count() - 1);
                e.go(usize::MAX, y);
            });
        }
    }

    /// Lay out a whole script, e.g. a flush-left file from another app.
    pub fn format(&mut self) {
        let lines = self.buf.lines();
        let title = title_lines(lines);
        let mut out = lines[..title].to_vec();
        let mut boneyard = false;
        for block in lines[title..].split_inclusive(|l| blank(l)) {
            let ends_blank = block.last().is_some_and(|l| blank(l));
            let b = &block[..block.len() - ends_blank as usize];
            if boneyard || b.is_empty() { out.extend_from_slice(b) } else { out.extend(layout(b)) }
            for l in b {
                boneyard = (boneyard || l.contains("/*")) && !l.contains("*/");
            }
            if ends_blank {
                out.push(String::new());
            }
        }
        if out != lines {
            let (y, last) = (self.buf.cur.y, self.buf.count() - 1);
            self.cmd(false, |e| {
                e.set_lines(0, last, &out.join("\n"));
                e.go(0, y);
            });
        }
    }
}

/// Lay out one block (lines without blanks between them).
fn layout(b: &[String]) -> Vec<String> {
    let first = b[0].trim();
    if first.starts_with(['#', '=', '>', '~', '!', '[', '/', '(']) || is_scene(first) {
        return b.to_vec();
    }
    if b.len() == 1 {
        return vec![if is_transition(first) { right_aligned(first) } else { b[0].clone() }];
    }
    let name = first.split('(').next().unwrap_or("");
    if !is_upper(name) && !first.starts_with('@') {
        return b.to_vec();
    }
    let mut out = vec![sp(CHARACTER) + first];
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut Vec<String>| {
        while !text.is_empty() {
            let s = sp(DIALOGUE) + text;
            let (head, tail) = if len(&s) <= EDGE { (s, String::new()) } else { split(&s, EDGE) };
            out.push(head);
            *text = tail;
        }
    };
    for l in &b[1..] {
        let t = l.trim();
        if t.starts_with('(') && t.ends_with(')') {
            flush(&mut text, &mut out);
            out.push(sp(PAREN) + t);
        } else if t.starts_with('~') {
            flush(&mut text, &mut out);
            out.push(sp(DIALOGUE) + t);
        } else {
            text = format!("{text} {t}").trim().to_string();
        }
    }
    flush(&mut text, &mut out);
    out
}

/// Column slice of a line, for views.
pub fn cols(s: &str, a: usize, b: usize) -> &str {
    &s[byte(s, a)..byte(s, b)]
}
