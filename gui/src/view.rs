//! Wrapping, scrolling and painting into a pixel buffer. No window needed.
use crate::editor::{indent, WIDTH};
use crate::font::{Fonts, Glyph, BOLD, BOLD_ITALIC, ITALIC, REGULAR};
use crate::md;
use crate::pages::{starts, LINES};
use crate::style::{mix, styles, Element, Style, Theme};
use crate::text::{len, pos, Buffer, Pos, Syntax};
use std::collections::HashMap;
use std::rc::Rc;

/// One line on screen: chars start..end of `line`, shifted right by `pad`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub pad: usize,
}

/// Wrap at spaces, which may hang past the edge. `hang` is the column where
/// the text of a line starts; its other rows line up with that.
pub fn wrap(lines: &[String], cols: usize, hang: fn(&str) -> usize) -> Vec<Row> {
    let mut rows = Vec::with_capacity(lines.len());
    for (line, l) in lines.iter().enumerate() {
        let n = len(l);
        if n <= cols {
            rows.push(Row { line, start: 0, end: n, pad: 0 });
            continue;
        }
        let c: Vec<char> = l.chars().collect();
        let text = hang(l);
        let hang = text.min(cols / 2);
        let (mut start, mut pad) = (0, 0);
        loop {
            let room = cols - pad;
            if n - start <= room {
                rows.push(Row { line, start, end: n, pad });
                break;
            }
            let lead = if start == 0 { text } else { 0 };
            let cut = (start + lead + 1..=start + room).rev().find(|&i| c[i] == ' ' || c[i - 1] == ' ');
            let mut end = cut.unwrap_or(start + room);
            while end < n && c[end] == ' ' {
                end += 1;
            }
            rows.push(Row { line, start, end, pad });
            if end == n {
                break;
            }
            (start, pad) = (end, hang);
        }
    }
    rows
}

pub struct Bar<'a> {
    pub left: &'a str,
    pub right: &'a str,
    /// Draw a caret after `left` and light it up: the user is typing there.
    pub prompt: bool,
    /// False in the dark half of a blink.
    pub lit: bool,
}

pub struct View {
    fonts: Rc<Fonts>,
    theme: Theme,
    glyphs: HashMap<(char, usize), Glyph>,
    px: f32,
    line: f32,
    pub cw: usize,
    pub ch: usize,
    base: i32,
    w: usize,
    h: usize,
    cols: usize,
    rows: Vec<Row>,
    styles: Vec<Vec<Style>>,
    pages: Vec<usize>, // the line each one starts on
    rev: Option<(u64, Syntax)>,
    pub scroll: f32,
    goal: Option<usize>,
}

impl View {
    pub fn new(fonts: Rc<Fonts>, theme: Theme) -> Self {
        View {
            fonts,
            theme,
            glyphs: HashMap::new(),
            px: 0.0,
            line: 0.0,
            cw: 1,
            ch: 1,
            base: 0,
            w: 0,
            h: 0,
            cols: WIDTH,
            rows: vec![],
            styles: vec![],
            pages: vec![],
            rev: None,
            scroll: 0.0,
            goal: None,
        }
    }

    /// Another empty view that looks the same.
    pub fn like(&self) -> View {
        let mut v = View::new(self.fonts.clone(), self.theme.clone());
        if self.px > 0.0 {
            v.resize(self.w, self.h, self.px, self.line);
        }
        v
    }
    pub fn dress(&mut self, fonts: Rc<Fonts>, theme: Theme) {
        (self.fonts, self.theme) = (fonts, theme);
        self.px = 0.0; // measure and draw everything again
        self.rev = None;
    }

    /// Set the window size and font size, both in real pixels, and the line
    /// height in font sizes.
    pub fn resize(&mut self, w: usize, h: usize, px: f32, line: f32) {
        if (px, line) != (self.px, self.line) {
            (self.px, self.line) = (px, line);
            self.glyphs.clear();
            self.cw = (self.fonts.width(px).round() as usize).max(1);
            self.ch = ((px * line).round() as usize).max(1);
            self.base = (px * (1.02 + (line - 1.5) / 2.0)).round() as i32;
        }
        (self.w, self.h) = (w, h);
        let cols = ((w / self.cw).saturating_sub(4)).clamp(8, WIDTH);
        if cols != self.cols {
            self.cols = cols;
            self.rev = None;
        }
    }

    pub fn update(&mut self, b: &Buffer) {
        if self.rev != Some((b.rev, b.syntax)) {
            self.rows = wrap(b.lines(), self.cols, if b.syntax == Syntax::Markdown { md::hang } else { indent });
            self.styles = styles(b, &self.theme);
            self.pages = if b.syntax == Syntax::Fountain { starts(b.lines()) } else { vec![] };
            self.rev = Some((b.rev, b.syntax));
        }
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }
    /// The next update belongs to a different document.
    pub fn reset(&mut self) {
        self.rev = None;
        self.scroll = 0.0;
        self.goal = None;
    }

    fn top(&self) -> usize {
        self.ch * 2
    }
    fn bar(&self) -> usize {
        self.ch * 2
    }
    fn left(&self) -> usize {
        self.w.saturating_sub(self.cols * self.cw) / 2
    }
    fn body(&self) -> usize {
        self.h.saturating_sub(self.bar())
    }
    fn max_scroll(&self) -> f32 {
        // leave half a screen of air under the last line
        let all = self.top() + self.rows.len() * self.ch + self.body() / 2;
        all.saturating_sub(self.body()) as f32
    }
    pub fn page_rows(&self) -> usize {
        (self.body() / self.ch).saturating_sub(3).max(1)
    }

    fn row_of(&self, p: Pos) -> usize {
        let i = self.rows.partition_point(|r| (r.line, r.start) <= (p.y, p.x));
        i.saturating_sub(1)
    }
    fn col(&self, i: usize, x: usize) -> usize {
        let r = self.rows[i];
        r.pad + x - r.start
    }
    fn at(&self, i: usize, col: usize) -> Pos {
        let r = self.rows[i];
        let last = self.rows.get(i + 1).is_none_or(|n| n.line != r.line);
        let end = if last { r.end } else { r.end - 1 };
        pos((r.start + col.saturating_sub(r.pad)).min(end), r.line)
    }

    /// Up or down by screen rows, remembering the column.
    pub fn vertical(&mut self, p: Pos, by: isize) -> Pos {
        let i = self.row_of(p);
        let goal = self.goal.unwrap_or(self.col(i, p.x));
        self.goal = Some(goal);
        match i.checked_add_signed(by) {
            None if i == 0 => pos(0, 0),
            None => self.at(0, goal),
            Some(j) if j >= self.rows.len() => self.at(self.rows.len() - 1, if i + 1 == self.rows.len() { usize::MAX / 2 } else { goal }),
            Some(j) => self.at(j, goal),
        }
    }
    pub fn forget_column(&mut self) {
        self.goal = None;
    }
    pub fn row_ends(&self, p: Pos) -> (Pos, Pos) {
        let i = self.row_of(p);
        (self.at(i, 0), self.at(i, usize::MAX / 2))
    }

    /// Text position under a pixel.
    pub fn hit(&self, x: f64, y: f64) -> Pos {
        let row = (y as f32 + self.scroll - self.top() as f32) / self.ch as f32;
        let col = (x as f32 - self.left() as f32) / self.cw as f32;
        let i = (row.max(0.0) as usize).min(self.rows.len().saturating_sub(1));
        self.at(i, col.round().max(0.0) as usize)
    }

    /// Scroll just enough to keep the cursor a few lines from the edges.
    pub fn follow(&mut self, p: Pos) {
        let y = (self.top() + self.row_of(p) * self.ch) as f32;
        let gap = (self.ch * 3).min(self.body() / 4) as f32;
        let (lo, hi) = (y + self.ch as f32 + gap - self.body() as f32, y - gap);
        self.scroll = self.scroll.max(lo).min(hi).clamp(0.0, self.max_scroll());
    }

    /// Pixel box of the caret, for input method popups.
    pub fn caret(&self, p: Pos) -> (i32, i32) {
        let i = self.row_of(p);
        let x = self.left() + self.col(i, p.x) * self.cw;
        (x as i32, (self.top() + i * self.ch) as i32 - self.scroll as i32)
    }

    /// The page the cursor is on and how many there are, as in the PDF.
    pub fn pages(&self, p: Pos) -> (usize, usize) {
        if !self.pages.is_empty() {
            return (self.pages.partition_point(|&y| y <= p.y).max(1), self.pages.len());
        }
        (self.row_of(p) / LINES + 1, self.rows.len().div_ceil(LINES).max(1))
    }

    // painting

    pub fn paint(&mut self, out: &mut [u32], b: &Buffer, caret: bool, preedit: &str, bar: &Bar) {
        self.update(b);
        let theme = self.theme.clone();
        out.fill(theme.bg);
        let (left, top, bottom) = (self.left() as i32, self.top() as i32, self.body() as i32);
        let sel = b.selection();
        let first = ((self.scroll as i32 - top).max(0) as usize) / self.ch;
        for i in first..self.rows.len() {
            let y = top + (i * self.ch) as i32 - self.scroll as i32;
            if y >= bottom {
                break;
            }
            let r = self.rows[i];
            let text = b.line(r.line).chars().skip(r.start).take(r.end - r.start);
            for (k, c) in text.enumerate() {
                let x = left + ((r.pad + k) * self.cw) as i32;
                let mut st = self.styles[r.line][r.start + k];
                let p = pos(r.start + k, r.line);
                if sel.is_some_and(|(a, b)| a <= p && p < b) {
                    self.fill(out, x, y, self.cw, self.ch, bottom, theme.select);
                    st.fg = theme.select_text.unwrap_or(st.fg);
                }
                self.glyph(out, x, y, c, st, bottom);
            }
        }
        if caret {
            let (mut x, y) = self.caret(b.cur);
            for c in preedit.chars() {
                self.fill(out, x, y, self.cw, self.ch, bottom, theme.bg);
                self.glyph(out, x, y, c, Style { under: true, ..theme.of(Element::Prompt) }, bottom);
                x += self.cw as i32;
            }
            if bar.lit {
                self.bar_caret(out, x, y, bottom);
            }
        }

        // status bar
        let (h, y) = (self.h as i32, bottom + self.ch as i32 / 4);
        let room = self.w / self.cw;
        let left = if room >= WIDTH + 4 { left } else { self.cw as i32 * 2 };
        let fits = room.saturating_sub(4).min(WIDTH);
        let keep = if bar.prompt { fits } else { fits.saturating_sub(len(bar.right) + 2) };
        let skip = if bar.prompt { len(bar.left).saturating_sub(keep) } else { 0 };
        let mut x = left;
        let st = theme.of(if bar.prompt { Element::Prompt } else { Element::Status });
        for c in bar.left.chars().skip(skip).take(keep) {
            self.glyph(out, x, y, c, st, h);
            x += self.cw as i32;
        }
        if bar.prompt && bar.lit {
            self.bar_caret(out, x, y, h);
        }
        let used = if bar.prompt { len(bar.left) + 2 } else { 0 };
        if used + len(bar.right) <= fits {
            let st = theme.of(Element::Status);
            let mut x = left + ((fits - len(bar.right)) * self.cw) as i32;
            for c in bar.right.chars() {
                self.glyph(out, x, y, c, st, h);
                x += self.cw as i32;
            }
        }
    }

    fn bar_caret(&self, out: &mut [u32], x: i32, y: i32, bottom: i32) {
        let w = (self.px / 9.0).round().max(1.0) as usize;
        self.fill(out, x - w as i32 / 2, y + self.ch as i32 / 8, w, self.ch * 3 / 4, bottom, self.theme.cursor);
    }

    #[allow(clippy::too_many_arguments)]
    fn fill(&self, out: &mut [u32], x: i32, y: i32, w: usize, h: usize, bottom: i32, color: u32) {
        let (x0, x1) = (x.clamp(0, self.w as i32), (x + w as i32).clamp(0, self.w as i32));
        for row in y.max(0)..(y + h as i32).min(bottom) {
            let at = row as usize * self.w;
            out[at + x0 as usize..at + x1 as usize].fill(color);
        }
    }

    fn glyph(&mut self, out: &mut [u32], x: i32, y: i32, c: char, st: Style, bottom: i32) {
        if st.under {
            let t = (self.px / 16.0).round().max(1.0) as usize;
            self.fill(out, x, y + self.base + 2 * t as i32, self.cw, t, bottom, st.fg);
        }
        if c.is_whitespace() || c.is_control() {
            return;
        }
        let face = match (st.bold, st.italic) {
            (true, true) => BOLD_ITALIC,
            (true, false) => BOLD,
            (false, true) => ITALIC,
            _ => REGULAR,
        };
        let (fonts, px) = (&self.fonts, self.px);
        let g = self.glyphs.entry((c, face)).or_insert_with(|| fonts.draw(c, face, px));
        for gy in 0..g.h {
            let py = y + self.base + g.y + gy as i32;
            if py < 0 || py >= bottom {
                continue;
            }
            for gx in 0..g.w {
                let px = x + g.x + gx as i32;
                let a = g.ink[gy * g.w + gx];
                if a > 0 && px >= 0 && (px as usize) < self.w {
                    let d = &mut out[py as usize * self.w + px as usize];
                    *d = mix(*d, st.fg, a as f32 / 255.0);
                }
            }
        }
    }
}
