//! Fountain typing rules. This mirrors micro/plug/screenplay/screenplay.lua;
//! tests/*.keys run against both.
//!
//! Fountain ignores leading spaces on everything but action, so the layout is
//! real text and the file stays portable.
use crate::md;
use crate::table;
use crate::text::{byte, len, pos, Buffer, Pos, Syntax};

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
pub fn is_upper(s: &str) -> bool {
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
    fn md(&self) -> bool {
        self.buf.syntax == Syntax::Markdown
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
        if self.md() {
            return self.buf.replace(at, at, r);
        }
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
        if self.md() {
            return self.next_item();
        }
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
        if !self.md() && x > 0 && blank(&s) {
            self.set_lines(y, y, ""); // empty slot: back to the margin
            return;
        }
        let p = self.buf.above(y);
        if !self.md() && x == DIALOGUE && kind(&s) == Kind::Dialogue && kind(p) == Kind::Dialogue {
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
        self.cmd(false, |e| if e.md() { e.shift(false) } else { e.do_tab() });
    }
    pub fn back_tab(&mut self) {
        self.cmd(false, |e| if e.md() { e.shift(true) } else { e.do_tab() });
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

    // Markdown lists

    fn in_code(&self, y: usize) -> bool {
        matches!(md::blocks(self.buf.lines())[y], md::Block::Code | md::Block::Fence | md::Block::Front)
    }
    /// The nearest list item above `y` that is indented less than `n`.
    fn item_above(&self, y: usize, n: usize) -> Option<md::Item> {
        let above = (0..y).rev().map(|y| self.buf.line(y)).filter(|l| !blank(l));
        above
            .map(|l| (l, md::item(l).filter(|i| i.list)))
            .take_while(|(l, i)| i.is_some() || indent(l) > 0)
            .find_map(|(_, i)| i.filter(|i| i.indent < n))
    }
    /// Enter: another item, or out of the list if this one is empty.
    fn next_item(&mut self) {
        let Pos { x, y } = self.buf.cur;
        if self.next_row() {
            return;
        }
        let s = self.buf.line(y).to_string();
        let item = md::item(&s).filter(|i| x >= i.text && !self.in_code(y));
        let Some(i) = item else { return self.newline() };
        let rest = &s[byte(&s, i.text)..];
        if blank(rest) {
            let up = self.item_above(y, i.indent).filter(|_| i.list);
            let to = up.map_or(String::new(), |u| sp(u.indent) + &u.next);
            return self.set_lines(y, y, &to);
        }
        let skip = indent(&s[byte(&s, x)..]);
        self.buf.replace(pos(x, y), pos(x + skip, y), &format!("\n{}{}", sp(i.indent), i.next));
    }
    /// Tab and Shift-Tab: nest list items, indent anything else.
    fn shift(&mut self, back: bool) {
        let cur = self.buf.cur;
        let (a, b) = self.buf.selection().unwrap_or((cur, cur));
        if a.y == b.y && self.next_cell(back) {
            return;
        }
        let many = a.y != b.y;
        let last = if many && b.x == 0 { b.y - 1 } else { b.y };
        let s = self.buf.line(a.y);
        let n = indent(s);
        let list = md::item(s).is_some_and(|i| i.list) && !self.in_code(a.y);
        if !list && !many && !back {
            self.buf.delete_selection();
            return self.buf.replace(a, a, &sp(4 - a.x % 4));
        }
        let by = match (list, back) {
            (true, true) => n - self.item_above(a.y, n).map_or(0, |i| i.indent),
            (true, false) => self.item_above(a.y, n + 1).map_or(2, |i| i.nest.saturating_sub(n)),
            _ => 4,
        };
        let shifted = |l: &str| match back {
            true => l[indent(l).min(by)..].to_string(),
            false if blank(l) => l.to_string(),
            false => sp(by) + l,
        };
        let new: Vec<String> = (a.y..=last).map(|y| shifted(self.buf.line(y))).collect();
        if (a.y..=last).all(|y| self.buf.line(y) == new[y - a.y]) {
            return;
        }
        self.set_lines(a.y, last, &new.join("\n"));
        if many {
            self.buf.anchor = Some(pos(0, a.y));
            self.buf.cur = pos(len(self.buf.line(last)), last);
        } else {
            let x = if back { cur.x.saturating_sub(n.min(by)) } else { cur.x + by };
            self.go(x, cur.y);
            if list {
                self.renumber(cur.y);
            }
        }
    }

    // Markdown tables

    fn table(&self, y: usize) -> Option<std::ops::Range<usize>> {
        table::tables(self.buf.lines()).into_iter().find(|t| t.contains(&y))
    }
    /// Enter in a table: a row below, or out of it if this one is empty. After
    /// a line like `| a | b |` it starts one.
    fn next_row(&mut self) -> bool {
        let Pos { x, y } = self.buf.cur;
        let s = self.buf.line(y).to_string();
        let (t, cells) = (self.table(y), table::cells(&s));
        let full = cells.iter().any(|c| !table::inside(&s, c).is_empty());
        let (n, start) = match &t {
            Some(t) => (table::cells(self.buf.line(t.start)).len(), false),
            None => (cells.len(), true),
        };
        if start {
            let bars = s.trim_start().starts_with('|') && s.trim_end().ends_with('|');
            if !full || n < 2 || !bars || x < len(&s) || self.buf.above(y).contains('|') || self.in_code(y) {
                return false;
            }
        } else if !full {
            self.set_lines(y, y, "");
            return true;
        }
        let n_indent = indent(&s);
        let line = |cell: &str| format!("\n{}|{}", sp(n_indent), cell.repeat(n));
        // a new row goes below the ruler
        let y = t.map_or(y, |t| y.max(t.start + 1));
        let at = pos(len(self.buf.line(y)), y);
        self.buf.replace(at, at, &((if start { line(" --- |") } else { String::new() }) + &line("  |")));
        self.go(n_indent + 2, y + 1 + start as usize);
        true
    }
    /// Tab and Shift-Tab in a table. Past the last cell comes a new row.
    fn next_cell(&mut self, back: bool) -> bool {
        let Pos { x, y } = self.buf.cur;
        let Some(t) = self.table(y) else { return false };
        let all = t.clone().filter(|y| *y != t.start + 1);
        let all: Vec<_> = all.flat_map(|y| table::cells(self.buf.line(y)).into_iter().map(move |c| (y, c))).collect();
        let to = if back {
            let before = all.iter().take_while(|(v, c)| (*v, c.end) < (y, x)).count();
            all.get(before.wrapping_sub(1)).or(all.first())
        } else {
            all.iter().find(|(v, c)| (*v, c.start) > (y, x))
        };
        match to {
            Some((y, c)) => {
                let text = table::inside(self.buf.line(*y), c);
                let x = if text.is_empty() { (c.start + 1).min(c.end) } else { text.end };
                self.go(x, *y);
            }
            None => {
                self.buf.cur = pos(0, t.end - 1);
                self.buf.anchor = None;
                let empty = table::cells(self.buf.line(t.end - 1)).iter().all(|c| table::inside(self.buf.line(t.end - 1), c).is_empty());
                if empty {
                    self.go(x, y); // one empty row is enough
                } else {
                    self.next_row();
                }
            }
        }
        true
    }
    /// Give a numbered item that moved the number its new place calls for.
    fn renumber(&mut self, y: usize) {
        let count = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
        let (cur, s) = (self.buf.cur, self.buf.line(y));
        let n = indent(s);
        let old = count(&s[n..]);
        let new = match self.item_above(y, n + 1) {
            Some(i) if i.indent == n => i.next[..count(&i.next)].to_string(),
            _ => "1".into(),
        };
        if old > 0 && !new.is_empty() && s[n..n + old] != new {
            self.buf.replace(pos(n, y), pos(n + old, y), &new);
            self.go((cur.x + new.len()).saturating_sub(old), y);
        }
    }

    // finding the way

    /// Sections and scenes, or headings: line, depth from 0, text.
    pub fn outline(&self) -> Vec<(usize, usize, String)> {
        let lines = self.buf.lines();
        if self.md() {
            let all = md::headings(lines);
            let top = all.iter().map(|h| h.1).min().unwrap_or(1);
            return all.into_iter().map(|(y, n, t)| (y, n - top, t)).collect();
        }
        let (mut out, mut depth, mut cut) = (vec![], 0, false);
        for (y, l) in lines.iter().enumerate().skip(title_lines(lines)) {
            if !cut && l.starts_with('#') {
                let t = l.trim_start_matches('#');
                depth = l.len() - t.len();
                out.push((y, depth - 1, t.trim().to_string()));
            } else if !cut && kind(l) == Kind::Scene {
                out.push((y, depth, l.trim().to_string()));
            }
            cut = (cut || l.contains("/*")) && !l.contains("*/");
        }
        out
    }

    /// Previous or next scene heading, or any heading in Markdown.
    pub fn scene(&self, back: bool) -> Option<Pos> {
        let y = self.buf.cur.y;
        if self.md() {
            let mut all = md::headings(self.buf.lines()).into_iter().map(|h| h.0);
            let y = if back { all.take_while(|h| *h < y).last() } else { all.find(|h| *h > y) };
            return y.map(|y| pos(0, y));
        }
        let hit = |y: &usize| kind(self.buf.line(*y)) == Kind::Scene;
        let y = if back { (0..y).rev().find(hit) } else { (y + 1..self.buf.count()).find(hit) };
        y.map(|y| pos(0, y))
    }

    // layout

    /// Re-wrap the speech under the cursor.
    pub fn reflow(&mut self) {
        let y = self.buf.cur.y;
        if self.md() || blank(self.buf.line(y)) || self.in_title(y) {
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
        if self.md() {
            return;
        }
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
