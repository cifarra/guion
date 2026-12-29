//! Text buffer: lines, cursor, selection, undo. Columns count chars, not bytes.

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Pos {
    pub y: usize,
    pub x: usize,
}

pub fn pos(x: usize, y: usize) -> Pos {
    Pos { y, x }
}

pub fn len(s: &str) -> usize {
    s.chars().count()
}

/// Byte offset of char column `x`, clamped to the end.
pub fn byte(s: &str, x: usize) -> usize {
    s.char_indices().nth(x).map_or(s.len(), |(i, _)| i)
}

struct Edit {
    at: Pos,
    removed: String,
    inserted: String,
}

struct Group {
    edits: Vec<Edit>,
    before: Pos,
    after: Pos,
}

/// What the text is, which decides the typing rules and the colors.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Syntax {
    #[default]
    Fountain,
    Markdown,
    /// Headings indented two spaces a level, for the outline.
    Outline,
}

pub struct Buffer {
    lines: Vec<String>,
    pub syntax: Syntax,
    pub cur: Pos,
    pub anchor: Option<Pos>,
    /// Bumped on every change, so views know when to rebuild.
    pub rev: u64,
    undo: Vec<Group>,
    redo: Vec<Group>,
    saved: Option<usize>, // undo depth that matches the file
    before: Pos,
    fresh: bool,
    typing: bool,
}

impl Buffer {
    pub fn new(text: &str) -> Self {
        Buffer {
            lines: text.split('\n').map(String::from).collect(),
            syntax: Syntax::default(),
            cur: Pos::default(),
            anchor: None,
            rev: 0,
            undo: vec![],
            redo: vec![],
            saved: Some(0),
            before: Pos::default(),
            fresh: true,
            typing: false,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }
    pub fn lines(&self) -> &[String] {
        &self.lines
    }
    pub fn count(&self) -> usize {
        self.lines.len()
    }
    pub fn line(&self, y: usize) -> &str {
        self.lines.get(y).map_or("", |s| s)
    }
    /// The line above, or "" at the top.
    pub fn above(&self, y: usize) -> &str {
        if y == 0 { "" } else { self.line(y - 1) }
    }
    pub fn clamp(&self, p: Pos) -> Pos {
        let y = p.y.min(self.count() - 1);
        pos(p.x.min(len(self.line(y))), y)
    }
    pub fn end(&self) -> Pos {
        let y = self.count() - 1;
        pos(len(self.line(y)), y)
    }

    // selection

    pub fn selection(&self) -> Option<(Pos, Pos)> {
        let a = self.anchor?;
        (a != self.cur).then(|| (a.min(self.cur), a.max(self.cur)))
    }
    pub fn slice(&self, a: Pos, b: Pos) -> String {
        let (a, b) = (self.clamp(a), self.clamp(b));
        let first = self.line(a.y);
        if a.y == b.y {
            return first[byte(first, a.x)..byte(first, b.x)].to_string();
        }
        let mut out = first[byte(first, a.x)..].to_string();
        for y in a.y + 1..b.y {
            out.push('\n');
            out += self.line(y);
        }
        let last = self.line(b.y);
        out.push('\n');
        out += &last[..byte(last, b.x)];
        out
    }
    pub fn delete_selection(&mut self) -> bool {
        let sel = self.selection();
        self.anchor = None;
        if let Some((a, b)) = sel {
            self.replace(a, b, "");
        }
        sel.is_some()
    }
    pub fn go(&mut self, p: Pos) {
        self.cur = self.clamp(p);
        self.anchor = None;
    }

    // edits and undo

    /// Start a command. Consecutive `typing` commands undo together.
    pub fn begin(&mut self, typing: bool) {
        self.fresh = self.fresh || !(typing && self.typing);
        self.typing = typing;
        self.before = self.cur;
    }
    /// Stop merging, e.g. after moving the cursor.
    pub fn seal(&mut self) {
        self.typing = false;
    }

    /// Replace a..b and leave the cursor after the new text.
    pub fn replace(&mut self, a: Pos, b: Pos, text: &str) {
        let (a, b) = (self.clamp(a), self.clamp(b));
        if a == b && text.is_empty() {
            self.cur = a;
            return;
        }
        if self.fresh {
            if self.saved.is_some_and(|s| s > self.undo.len()) {
                self.saved = None;
            }
            self.undo.push(Group { edits: vec![], before: self.before, after: a });
            self.fresh = false;
        }
        self.redo.clear();
        let removed = self.slice(a, b);
        self.cur = self.splice(a, b, text);
        if let Some(g) = self.undo.last_mut() {
            g.edits.push(Edit { at: a, removed, inserted: text.to_string() });
        }
    }
    /// Record where a command left the cursor, for redo.
    pub fn finish(&mut self) {
        let cur = self.cur;
        if !self.fresh {
            if let Some(g) = self.undo.last_mut() {
                g.after = cur;
            }
        }
    }

    fn splice(&mut self, a: Pos, b: Pos, text: &str) -> Pos {
        let head = &self.lines[a.y][..byte(&self.lines[a.y], a.x)];
        let tail = &self.lines[b.y][byte(&self.lines[b.y], b.x)..];
        let mut new: Vec<String> = text.split('\n').map(String::from).collect();
        let n = new.len();
        new[0].insert_str(0, head);
        let end = pos(len(&new[n - 1]), a.y + n - 1);
        new[n - 1].push_str(tail);
        self.lines.splice(a.y..=b.y, new);
        self.rev += 1;
        end
    }

    pub fn undo(&mut self) -> bool {
        let Some(g) = self.undo.pop() else { return false };
        for e in g.edits.iter().rev() {
            self.splice(e.at, after(e.at, &e.inserted), &e.removed);
        }
        self.settle(g.before);
        self.redo.push(g);
        true
    }
    pub fn redo(&mut self) -> bool {
        let Some(g) = self.redo.pop() else { return false };
        for e in &g.edits {
            self.splice(e.at, after(e.at, &e.removed), &e.inserted);
        }
        self.settle(g.after);
        self.undo.push(g);
        true
    }
    fn settle(&mut self, p: Pos) {
        self.go(p);
        self.typing = false;
        self.fresh = true;
    }

    pub fn dirty(&self) -> bool {
        self.saved != Some(self.undo.len())
    }
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
        self.typing = false;
        self.fresh = true;
    }

    // movement

    pub fn left(&self, p: Pos) -> Pos {
        match p {
            Pos { x: 0, y: 0 } => p,
            Pos { x: 0, y } => pos(len(self.line(y - 1)), y - 1),
            Pos { x, y } => pos(x - 1, y),
        }
    }
    pub fn right(&self, p: Pos) -> Pos {
        if p.x < len(self.line(p.y)) {
            pos(p.x + 1, p.y)
        } else if p.y + 1 < self.count() {
            pos(0, p.y + 1)
        } else {
            p
        }
    }
    pub fn word_left(&self, p: Pos) -> Pos {
        if p.x == 0 {
            return self.left(p);
        }
        let c: Vec<char> = self.line(p.y).chars().collect();
        let mut x = p.x;
        while x > 0 && !c[x - 1].is_alphanumeric() {
            x -= 1;
        }
        while x > 0 && c[x - 1].is_alphanumeric() {
            x -= 1;
        }
        pos(x, p.y)
    }
    pub fn word_right(&self, p: Pos) -> Pos {
        let c: Vec<char> = self.line(p.y).chars().collect();
        if p.x >= c.len() {
            return self.right(p);
        }
        let mut x = p.x;
        while x < c.len() && !c[x].is_alphanumeric() {
            x += 1;
        }
        while x < c.len() && c[x].is_alphanumeric() {
            x += 1;
        }
        pos(x, p.y)
    }
    /// The word (or run of other characters) around `p`.
    pub fn word_at(&self, p: Pos) -> (Pos, Pos) {
        let c: Vec<char> = self.line(p.y).chars().collect();
        if c.is_empty() {
            return (p, p);
        }
        let at = p.x.min(c.len() - 1);
        let word = c[at].is_alphanumeric();
        let (mut a, mut b) = (at, at);
        while a > 0 && c[a - 1].is_alphanumeric() == word {
            a -= 1;
        }
        while b < c.len() && c[b].is_alphanumeric() == word {
            b += 1;
        }
        (pos(a, p.y), pos(b, p.y))
    }

    /// Next match from `from`, wrapping around. Case is ignored.
    pub fn find(&self, what: &str, from: Pos, back: bool) -> Option<(Pos, Pos)> {
        let fold = |s: &str| -> Vec<char> {
            s.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect()
        };
        let what = fold(what);
        if what.is_empty() {
            return None;
        }
        let n = self.count();
        for i in 0..=n {
            let y = if back { (from.y + 2 * n - i) % n } else { (from.y + i) % n };
            let l = fold(self.line(y));
            let mut hits = (0..(l.len() + 1).saturating_sub(what.len()))
                .filter(|&x| l[x..x + what.len()] == what[..])
                .filter(|&x| match (i == 0, back) {
                    (true, false) => x >= from.x,
                    (true, true) => x < from.x,
                    _ => true,
                });
            let hit = if back { hits.next_back() } else { hits.next() };
            if let Some(x) = hit {
                return Some((pos(x, y), pos(x + what.len(), y)));
            }
        }
        None
    }
}

fn after(a: Pos, text: &str) -> Pos {
    match text.rsplit_once('\n') {
        None => pos(a.x + len(text), a.y),
        Some((head, last)) => pos(len(last), a.y + 1 + head.matches('\n').count()),
    }
}
