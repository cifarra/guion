//! Where the pages break. 55 lines of 60 columns, as on screen.
use crate::editor::{CHARACTER, DIALOGUE, EDGE, PAREN, WIDTH};
use crate::script::{plain, Kind, Line, Part, Rich, Script};
use crate::view::wrap;

pub const LINES: usize = 55;
const HALF: usize = 28; // column width when two people speak at once

#[derive(Clone, Debug)]
pub struct Row {
    /// Line of the page, column, and line of the source.
    pub at: usize,
    pub x: usize,
    pub y: usize,
    pub text: Rich,
    /// Scene number, for the margins.
    pub number: String,
}

fn rows(l: &Line, x: usize, width: usize) -> Vec<Row> {
    let row = |start: usize, end: usize| {
        let end = l.text[start..end].iter().rposition(|c| c.0 != ' ').map_or(start, |i| start + i + 1);
        let text = l.text[start..end].to_vec();
        let free = width.saturating_sub(text.len());
        let x = match l.kind {
            Kind::Center => x + free / 2,
            Kind::Transition => x + free,
            _ => x,
        };
        Row { at: 0, x, y: l.y, text, number: String::new() }
    };
    if l.text.len() <= width {
        return vec![row(0, l.text.len())];
    }
    let s: String = l.text.iter().map(|c| c.0).collect();
    wrap(&[s], width, |_| 0).into_iter().map(|r| row(r.start, r.end)).collect()
}

/// The rows of a part and what each one is.
fn lay(p: &Part) -> Vec<(Kind, Row)> {
    let speech = p.lines[0].kind == Kind::Name;
    let mut out = vec![];
    for l in &p.lines {
        let (x, width) = match l.kind {
            Kind::Break => continue,
            Kind::Name => (CHARACTER, WIDTH - CHARACTER),
            Kind::Paren => (PAREN, EDGE - PAREN),
            Kind::Dialogue => (DIALOGUE, EDGE - DIALOGUE),
            Kind::Lyric if speech => (DIALOGUE, EDGE - DIALOGUE),
            _ => (0, WIDTH),
        };
        out.extend(rows(l, x, width).into_iter().map(|r| (l.kind, r)));
    }
    if let Some(r) = out.first_mut() {
        r.1.number.clone_from(&p.number);
    }
    out
}

/// One of two speeches side by side.
fn narrow(p: &Part, x: usize) -> Vec<Row> {
    let mut lines: Vec<Line> = vec![];
    for l in &p.lines {
        match lines.last_mut() {
            // undo the breaks made for the full width
            Some(last) if last.kind == Kind::Dialogue && l.kind == Kind::Dialogue => {
                last.text.push((' ', 0));
                last.text.extend(&l.text);
            }
            _ => lines.push(l.clone()),
        }
    }
    let place = |l: &Line| match l.kind {
        Kind::Name => rows(l, x + 8, HALF - 8),
        Kind::Paren => rows(l, x + 3, HALF - 3),
        _ => rows(l, x, HALF),
    };
    let mut out: Vec<Row> = lines.iter().flat_map(place).collect();
    out.iter_mut().enumerate().for_each(|(i, r)| r.at = i);
    out
}

/// How many of these rows can stay when `room` are free: at least two on each
/// side of the break, and no parenthetical left hanging.
fn split(all: &[(Kind, Row)], room: usize) -> Option<usize> {
    let most = room.min(all.len().saturating_sub(2));
    (2..=most).rev().find(|&k| all[k - 1].0 != Kind::Paren)
}

/// The fewest rows a part can start with at the bottom of a page.
fn least(p: &Part) -> usize {
    let all = lay(p);
    match all.first() {
        Some((Kind::Name, _)) => {
            let first = (4..all.len()).find(|&n| split(&all[1..], n - 2).is_some());
            first.unwrap_or(all.len()).min(all.len())
        }
        Some((Kind::Action, _)) if all.len() > 3 => 2,
        _ => all.len(),
    }
}

#[derive(Default)]
struct Flow {
    pages: Vec<Vec<Row>>,
    at: usize,
}

impl Flow {
    fn next(&mut self) {
        self.pages.push(vec![]);
        self.at = 0;
    }
    fn put(&mut self, mut r: Row) {
        if self.at >= LINES {
            self.next();
        }
        r.at = self.at;
        self.at += 1;
        if let Some(p) = self.pages.last_mut() {
            p.push(r);
        }
    }
    /// Free rows below a gap.
    fn room(&self, gap: usize) -> usize {
        LINES.saturating_sub(self.at + if self.at > 0 { gap } else { 0 })
    }
    fn skip(&mut self, gap: usize) {
        self.at += if self.at > 0 { gap } else { 0 };
    }

    /// Prose or speech, over as many pages as it takes.
    fn run(&mut self, all: &[(Kind, Row)], gap: usize) {
        let name = (all[0].0 == Kind::Name).then(|| all[0].1.clone());
        let mut rest = &all[name.is_some() as usize..];
        let mut head = name.clone();
        let mut gap = gap;
        loop {
            let room = self.room(gap).saturating_sub(head.is_some() as usize);
            let more = head.is_some() as usize;
            let k = if rest.len() <= room {
                rest.len()
            } else if let Some(k) = split(rest, room.saturating_sub(more)) {
                k
            } else if self.at > 0 {
                self.next();
                continue;
            } else {
                room - more // nothing but parentheticals: break anywhere
            };
            self.skip(gap);
            if let Some(h) = head.take() {
                self.put(h);
            }
            rest[..k].iter().for_each(|r| self.put(r.1.clone()));
            rest = &rest[k..];
            let Some(next) = rest.first() else { return };
            if let Some(n) = &name {
                self.put(Row { text: plain("(MORE)"), ..n.clone() });
                let said: String = n.text.iter().map(|c| c.0).collect();
                let again = if said.to_uppercase().contains("(CONT") { said } else { said + " (CONT'D)" };
                head = Some(Row { text: plain(&again), y: next.1.y, ..n.clone() });
            }
            self.next();
            gap = 0;
        }
    }
}

pub fn pages(s: &Script) -> Vec<Vec<Row>> {
    let mut f = Flow::default();
    f.next();
    let mut i = 0;
    while let Some(p) = s.parts.get(i) {
        i += 1;
        let next = s.parts.get(i);
        let kind = p.lines[0].kind;
        if kind == Kind::Break {
            if f.at > 0 {
                f.at = LINES;
            }
            continue;
        }
        if let (Kind::Name, Some(q)) = (kind, next.filter(|q| q.dual)) {
            let mut both = narrow(p, 0);
            both.extend(narrow(q, WIDTH - HALF));
            let tall = both.iter().map(|r| r.at + 1).max().unwrap_or(0);
            if tall <= LINES {
                if tall > f.room(p.gap) {
                    f.next();
                }
                f.skip(p.gap);
                both.iter_mut().for_each(|r| r.at += f.at);
                f.at += tall;
                if let Some(page) = f.pages.last_mut() {
                    page.append(&mut both);
                }
                i += 1;
                continue;
            }
        }
        let all = lay(p);
        if matches!(kind, Kind::Name | Kind::Action) {
            f.run(&all, p.gap);
            continue;
        }
        // a heading stays with what follows
        let keep = match next {
            Some(q) if kind == Kind::Scene && q.lines[0].kind != Kind::Break => {
                let q2 = s.parts.get(i + 1).filter(|q2| q2.dual && q.lines[0].kind == Kind::Name);
                let both = q2.map_or(0, |q2| narrow(q, 0).len().max(narrow(q2, 0).len()));
                q.gap + if both > 0 { both } else { least(q) }
            }
            _ => 0,
        };
        if all.len() + keep > f.room(p.gap) {
            f.next();
        }
        f.skip(p.gap);
        all.into_iter().for_each(|r| f.put(r.1));
    }
    f.pages
}

/// The source line each page starts on.
pub fn starts(lines: &[String]) -> Vec<usize> {
    let first = |p: Vec<Row>| p.iter().map(|r| r.y).min().unwrap_or(0);
    pages(&crate::script::parse(lines)).into_iter().map(first).collect()
}
