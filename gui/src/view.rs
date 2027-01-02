//! Wrapping, scrolling and painting into a pixel buffer. No window needed.
use crate::editor::{indent, WIDTH};
use crate::font::{Fonts, Glyph, BOLD, BOLD_ITALIC, ITALIC, REGULAR};
use crate::md;
use crate::pages::{starts, LINES};
use crate::style::{mix, styles, Element, Style, Theme};
use crate::table::{self, Extra};
use crate::text::{len, pos, Buffer, Pos, Syntax};
use std::collections::HashMap;
use std::rc::Rc;

/// Chars start..end of `line` on screen row `y`, shifted right by `pad`. Rows
/// are in text order; only the cells of a table share a `y`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Row {
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub pad: usize,
    pub y: usize,
    /// The last place for the caret.
    pub stop: usize,
}

/// Wrap at spaces, which may hang past the edge. `hang` is the column where
/// the text of a line starts; its other rows line up with that.
pub fn wrap(lines: &[String], cols: usize, hang: fn(&str) -> usize) -> Vec<Row> {
    let mut rows = Vec::with_capacity(lines.len());
    for (line, l) in lines.iter().enumerate() {
        let n = len(l);
        if n <= cols {
            rows.push(Row { line, start: 0, end: n, pad: 0, y: rows.len(), stop: n });
            continue;
        }
        let c: Vec<char> = l.chars().collect();
        let text = hang(l);
        let hang = text.min(cols / 2);
        let (mut start, mut pad) = (0, 0);
        loop {
            let room = cols - pad;
            if n - start <= room {
                rows.push(Row { line, start, end: n, pad, y: rows.len(), stop: n });
                break;
            }
            let lead = if start == 0 { text } else { 0 };
            let cut = (start + lead + 1..=start + room).rev().find(|&i| c[i] == ' ' || c[i - 1] == ' ');
            let mut end = cut.unwrap_or(start + room);
            while end < n && c[end] == ' ' {
                end += 1;
            }
            let stop = if end == n { n } else { end - 1 };
            rows.push(Row { line, start, end, pad, y: rows.len(), stop });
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
    extra: Vec<Extra>,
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
            extra: vec![],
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
            (self.rows, self.extra) = match b.syntax {
                Syntax::Markdown => table::lay(b.lines(), wrap(b.lines(), self.cols, md::hang), self.cols),
                _ => (wrap(b.lines(), self.cols, indent), vec![]),
            };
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
        let all = self.top() + self.height() * self.ch + self.body() / 2;
        all.saturating_sub(self.body()) as f32
    }
    /// In screen rows. The cells of a table's last line can end at different ones.
    fn height(&self) -> usize {
        let line = self.rows.last().map(|r| r.line);
        self.rows.iter().rev().take_while(|r| Some(r.line) == line).map(|r| r.y + 1).max().unwrap_or(0)
    }
    pub fn page_rows(&self) -> usize {
        (self.body() / self.ch).saturating_sub(3).max(1)
    }

    fn row_of(&self, p: Pos) -> usize {
        let i = self.rows.partition_point(|r| (r.line, r.start) <= (p.y, p.x));
        let i = i.saturating_sub(1);
        // between a cell and its bar: still in the cell
        let ends = i > 0 && self.rows[i].start == p.x && self.rows[i - 1].line == p.y && self.rows[i - 1].stop == p.x;
        i - ends as usize
    }
    fn col(&self, i: usize, x: usize) -> usize {
        let r = self.rows[i];
        r.pad + x - r.start
    }
    fn at(&self, i: usize, col: usize) -> Pos {
        let r = self.rows[i];
        pos((r.start + col.saturating_sub(r.pad)).min(r.stop), r.line)
    }
    /// The text position nearest to a screen row and column.
    fn spot(&self, y: usize, col: usize) -> Pos {
        // a line starts on the row after the one above it ends
        let line = self.rows[self.rows.partition_point(|r| r.y <= y).min(self.rows.len()) - 1].line;
        let (mut at, mut i) = (None, self.rows.partition_point(|r| r.line < line));
        while let Some(r) = self.rows.get(i).filter(|r| r.line == line) {
            if r.y == y && (at.is_none() || r.pad <= col) {
                at = Some(i);
            }
            i += 1;
        }
        self.at(at.unwrap_or(0), col)
    }

    /// Up or down by screen rows, remembering the column.
    pub fn vertical(&mut self, p: Pos, by: isize) -> Pos {
        let i = self.row_of(p);
        let goal = self.goal.unwrap_or(self.col(i, p.x));
        self.goal = Some(goal);
        let (y, end) = (self.rows[i].y, self.height() - 1);
        match y.checked_add_signed(by) {
            None if y == 0 => pos(0, 0),
            None => self.spot(0, goal),
            Some(to) if to > end => self.spot(end, if y == end { usize::MAX / 2 } else { goal }),
            Some(to) => self.spot(to, goal),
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
        let y = (row.max(0.0) as usize).min(self.height() - 1);
        self.spot(y, col.round().max(0.0) as usize)
    }

    /// Scroll just enough to keep the cursor a few lines from the edges.
    pub fn follow(&mut self, p: Pos) {
        let y = (self.top() + self.rows[self.row_of(p)].y * self.ch) as f32;
        let gap = (self.ch * 3).min(self.body() / 4) as f32;
        let (lo, hi) = (y + self.ch as f32 + gap - self.body() as f32, y - gap);
        self.scroll = self.scroll.max(lo).min(hi).clamp(0.0, self.max_scroll());
    }

    /// Pixel box of the caret, for input method popups.
    pub fn caret(&self, p: Pos) -> (i32, i32) {
        let i = self.row_of(p);
        let x = self.left() + self.col(i, p.x) * self.cw;
        (x as i32, (self.top() + self.rows[i].y * self.ch) as i32 - self.scroll as i32)
    }

    /// The page the cursor is on and how many there are, as in the PDF.
    pub fn pages(&self, p: Pos) -> (usize, usize) {
        if !self.pages.is_empty() {
            return (self.pages.partition_point(|&y| y <= p.y).max(1), self.pages.len());
        }
        (self.rows[self.row_of(p)].y / LINES + 1, self.height().div_ceil(LINES).max(1))
    }

    // painting

    pub fn paint(&mut self, out: &mut [u32], b: &Buffer, caret: bool, preedit: &str, bar: &Bar) {
        self.update(b);
        let theme = self.theme.clone();
        out.fill(theme.bg);
        let (left, top, bottom) = (self.left() as i32, self.top() as i32, self.body() as i32);
        let sel = b.selection();
        let first = ((self.scroll as i32 - top).max(0) as usize) / self.ch;
        let last = first + self.h / self.ch + 1;
        let to_y = |row: usize| top + (row * self.ch) as i32 - self.scroll as i32;
        let extra: Vec<_> = self.extra.iter().filter(|e| (first..=last).contains(&e.0)).map(|&(y, x, c)| (to_y(y), x, c)).collect();
        let rows: Vec<_> = self.rows.iter().filter(|r| (first..=last).contains(&r.y)).map(|r| (to_y(r.y), *r)).collect();
        for (y, x, c) in extra {
            self.glyph(out, left + (x * self.cw) as i32, y, c, theme.of(Element::Markup), bottom);
        }
        for (y, r) in rows {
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
