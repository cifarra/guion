//! Markdown: what each line is, list markers, highlighting.
use crate::style::{emphasis, Element, Style, Theme};
use crate::table::{cells, tables};
use crate::text::len;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Block {
    Front, // front matter
    Fence,
    Code,
    Head(usize),
    Rule, // also the line under an underlined heading
    Text,
}

/// The start of a list item or quote: `  - `, `12. `, `- [ ] `, `> `.
pub struct Item {
    pub indent: usize,
    /// Column where nested items go.
    pub nest: usize,
    /// Column where the text starts.
    pub text: usize,
    /// Marker of the item after this one.
    pub next: String,
    pub list: bool,
    pub done: bool,
}

pub fn item(l: &str) -> Option<Item> {
    let t = l.trim_start_matches(' ');
    let indent = l.len() - t.len();
    if let Some(r) = t.strip_prefix('>') {
        let text = indent + 1 + r.starts_with(' ') as usize;
        return Some(Item { indent, nest: text, text, next: "> ".into(), list: false, done: false });
    }
    if is_rule(t) {
        return None;
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let (mark, mut next) = match t.as_bytes().get(digits)? {
        b @ (b'.' | b')') if (1..10).contains(&digits) => {
            (digits + 1, format!("{}{}", t[..digits].parse::<u64>().ok()? + 1, *b as char))
        }
        b @ (b'-' | b'*' | b'+') if digits == 0 => (1, (*b as char).to_string()),
        _ => return None,
    };
    let rest = &t[mark..];
    let gap = match rest.len() - rest.trim_start_matches(' ').len() {
        0 => return None,
        n if n > 4 || n == rest.len() => 1,
        n => n,
    };
    next += &" ".repeat(gap);
    let nest = indent + mark + gap;
    let task = ["[ ] ", "[x] ", "[X] "].iter().position(|b| rest[gap..].starts_with(b));
    if task.is_some() {
        next += "[ ] ";
    }
    let text = nest + if task.is_some() { 4 } else { 0 };
    Some(Item { indent, nest, text, next, list: true, done: task.is_some_and(|n| n > 0) })
}

/// Where wrapped rows of a line start.
pub fn hang(l: &str) -> usize {
    item(l).map_or_else(|| crate::editor::indent(l), |i| i.text)
}

fn is_rule(t: &str) -> bool {
    let mut c = t.chars().filter(|c| *c != ' ');
    let first = c.next();
    matches!(first, Some('-' | '*' | '_')) && c.clone().count() >= 2 && c.all(|k| Some(k) == first)
}

pub fn blocks(lines: &[String]) -> Vec<Block> {
    let front = match lines.first() {
        Some(l) if l.trim_end() == "---" => lines.iter().skip(1).position(|l| l.trim_end() == "---").map_or(0, |n| n + 2),
        _ => 0,
    };
    let mut out: Vec<Block> = vec![Block::Front; front];
    let mut open: Option<(char, usize)> = None;
    for (y, l) in lines.iter().enumerate().skip(front) {
        let t = l.trim();
        let mark = t.chars().next().unwrap_or(' ');
        let run = t.chars().take_while(|&c| c == mark).count();
        if let Some((m, n)) = open {
            let ends = mark == m && run >= n && run == len(t);
            open = open.filter(|_| !ends);
            out.push(if ends { Block::Fence } else { Block::Code });
            continue;
        }
        if run >= 3 && (mark == '~' || mark == '`' && !t[run..].contains('`')) {
            open = Some((mark, run));
            out.push(Block::Fence);
            continue;
        }
        let near = crate::editor::indent(l) <= 3;
        if near && mark == '#' && run <= 6 && matches!(t[run..].chars().next(), None | Some(' ')) {
            out.push(Block::Head(run));
            continue;
        }
        if near && run >= 3 && run == len(t) && (mark == '=' || mark == '-') && y > front {
            let above = &lines[y - 1];
            if out[y - 1] == Block::Text && !above.trim().is_empty() && item(above).is_none() {
                out[y - 1] = Block::Head(if mark == '=' { 1 } else { 2 });
                out.push(Block::Rule);
                continue;
            }
        }
        out.push(if near && is_rule(t) { Block::Rule } else { Block::Text });
    }
    out
}

/// Line, level and text of every heading.
pub fn headings(lines: &[String]) -> Vec<(usize, usize, String)> {
    let blocks = blocks(lines);
    let head = |(y, b): (usize, &Block)| match b {
        Block::Head(n) => {
            let t = lines[y].trim();
            Some((y, *n, t.trim_start_matches('#').trim_end_matches('#').trim().to_string()))
        }
        _ => None,
    };
    blocks.iter().enumerate().filter_map(head).collect()
}

pub fn styles(lines: &[String], theme: &Theme) -> Vec<Vec<Style>> {
    let mut comment = false;
    let tables = tables(lines);
    blocks(lines)
        .iter()
        .zip(lines)
        .enumerate()
        .map(|(y, (b, l))| {
            let table = tables.iter().find(|t| t.contains(&y));
            let c: Vec<char> = l.chars().collect();
            let all = |e| vec![theme.of(e); c.len()];
            let (mut st, from) = match b {
                Block::Front => return all(Element::Title),
                Block::Fence | Block::Rule => return all(Element::Markup),
                Block::Code => return all(Element::Code),
                Block::Head(n) => {
                    let marks = c.iter().take_while(|k| matches!(k, ' ' | '#')).count();
                    let mut st = vec![theme.heading(*n); c.len()];
                    st[..marks].fill(theme.of(Element::Markup));
                    (st, marks)
                }
                Block::Text => match item(l) {
                    Some(i) => {
                        let (mark, text) = match (i.list, i.done) {
                            (false, _) => (Element::Markup, Element::Quote),
                            (_, true) => (Element::Status, Element::Status),
                            _ => (Element::List, Element::Action),
                        };
                        let from = i.text.min(c.len());
                        let mut st = all(text);
                        st[..from].fill(theme.of(mark));
                        (st, from)
                    }
                    None if table.is_some_and(|t| y == t.start + 1) => return all(Element::Markup),
                    None if table.is_some_and(|t| y == t.start) => (all(Element::Strong), 0),
                    None => (all(Element::Action), 0),
                },
            };
            let seen = inline(&c[from..], &mut st[from..], theme);
            let mut i = 0;
            while i < seen.len() {
                let at = |m: &str| m.chars().enumerate().all(|(k, m)| seen.get(i + k) == Some(&m));
                let (ends, starts) = (at("-->"), at("<!--"));
                comment |= starts;
                let n = if comment && ends { 3 } else { 1 };
                if comment {
                    st[from + i..from + i + n].fill(theme.of(Element::Note));
                }
                comment &= !ends;
                i += n;
            }
            if table.is_some() {
                for c in cells(l) {
                    for bar in [c.start.wrapping_sub(1), c.end] {
                        st.get_mut(bar).into_iter().for_each(|s| *s = theme.of(Element::Markup));
                    }
                }
            }
            st
        })
        .collect()
}

/// Style code, links and emphasis. Returns the text with code and addresses
/// blanked out, because marks inside them mean nothing.
fn inline(c: &[char], st: &mut [Style], theme: &Theme) -> Vec<char> {
    let mut seen = c.to_vec();
    let mut paint: Vec<(usize, usize, Element)> = vec![];
    let mut links: Vec<(usize, usize)> = vec![]; // `](` and `)` of the links we are in
    let mut i = 0;
    while i < c.len() {
        if let Some(&(a, z)) = links.last().filter(|l| l.0 == i) {
            links.pop();
            paint.extend([(a, a + 2, Element::Markup), (a + 2, z, Element::Status), (z, z + 1, Element::Markup)]);
            seen[a..=z].fill('x');
            i = z + 1;
            continue;
        }
        match c[i] {
            '\\' => i += 1,
            '`' => {
                let run = |i: usize| c[i..].iter().take_while(|&&k| k == '`').count();
                let n = run(i);
                let mut j = i + n;
                while j < c.len() && run(j) != n {
                    j += run(j).max(1);
                }
                if j < c.len() {
                    paint.extend([(i, i + n, Element::Markup), (i + n, j, Element::Code), (j, j + n, Element::Markup)]);
                    seen[i..j + n].fill('x');
                    i = j + n - 1;
                } else {
                    i += n - 1;
                }
            }
            '[' => {
                let shut = pair(c, i, '[', ']').filter(|&a| c.get(a + 1) == Some(&'('));
                if let Some((a, z)) = shut.and_then(|a| Some((a, pair(c, a + 1, '(', ')')?))) {
                    paint.extend([(i, i + 1, Element::Markup), (i + 1, a, Element::Link)]);
                    links.push((a, z));
                }
            }
            'h' if i == 0 || !c[i - 1].is_alphanumeric() => {
                let web = |p: &str| p.chars().enumerate().all(|(k, p)| c.get(i + k) == Some(&p));
                if web("https://") || web("http://") {
                    let stop = |k: &char| k.is_whitespace() || "<>()[]\"`".contains(*k);
                    let mut j = c[i..].iter().position(stop).map_or(c.len(), |n| i + n);
                    while ".,;:!?*'".contains(c[j - 1]) {
                        j -= 1;
                    }
                    paint.push((i, j, Element::Link));
                    seen[i..j].fill('x');
                    i = j - 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    emphasis(&seen, 0, st, theme, true);
    for (a, z, e) in paint {
        let to = theme.of(e);
        for s in &mut st[a..z] {
            // links and code keep the emphasis around them
            let keep = matches!(e, Element::Link | Element::Code);
            *s = Style { bold: to.bold || keep && s.bold, italic: to.italic || keep && s.italic, ..to };
        }
    }
    seen
}

/// The bracket that closes the one at `i`.
fn pair(c: &[char], i: usize, open: char, shut: char) -> Option<usize> {
    let mut depth = 0;
    let mut j = i;
    while j < c.len() {
        if c[j] == '\\' {
            j += 1;
        } else if c[j] == open {
            depth += 1;
        } else if c[j] == shut {
            depth -= 1;
            if depth == 0 {
                return Some(j);
            }
        }
        j += 1;
    }
    None
}
