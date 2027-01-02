//! Markdown tables. Columns line up on screen only, and long text wraps inside
//! its cell: the file stays as it was typed.
use crate::md::{blocks, item, Block};
use crate::text::{byte, len};
use crate::view::{wrap, Row};
use std::ops::Range;

/// Something drawn that is not in the text: row, column, what.
pub type Extra = (usize, usize, char);

/// Where the cells of a line are, without their bars. `\|` is not a bar.
pub fn cells(l: &str) -> Vec<Range<usize>> {
    let (mut out, mut from, mut skip) = (vec![], 0, false);
    for (i, c) in l.chars().enumerate() {
        if c == '|' && !skip {
            out.push(from..i);
            from = i + 1;
        }
        skip = c == '\\' && !skip;
    }
    if from == 0 {
        return vec![];
    }
    out.push(from..len(l));
    let blank = |r: &Range<usize>| inside(l, r).is_empty();
    if out.last().is_some_and(blank) {
        out.pop();
    }
    if out.first().is_some_and(blank) && len(l) > 1 {
        out.remove(0);
    }
    out
}

/// The text of a cell, as a range without the spaces around it.
pub fn inside(l: &str, cell: &Range<usize>) -> Range<usize> {
    let s = &l[byte(l, cell.start)..byte(l, cell.end)];
    let start = cell.start + len(s) - len(s.trim_start());
    start..start + len(s.trim())
}

fn is_ruler(l: &str) -> bool {
    let c = cells(l);
    let dashes = |r: &Range<usize>| {
        let r = inside(l, r);
        let t = &l[byte(l, r.start)..byte(l, r.end)];
        let t = t.strip_prefix(':').unwrap_or(t);
        let t = t.strip_suffix(':').unwrap_or(t);
        !t.is_empty() && t.bytes().all(|b| b == b'-')
    };
    !c.is_empty() && c.iter().all(dashes)
}

/// The lines of every table. The second line of each is the ruler.
pub fn tables(lines: &[String]) -> Vec<Range<usize>> {
    let (mut out, mut y) = (vec![], 0);
    if !lines.iter().any(|l| is_ruler(l)) {
        return out;
    }
    let kinds = blocks(lines);
    let row = |y: usize| kinds.get(y) == Some(&Block::Text) && lines[y].contains('|') && item(&lines[y]).is_none();
    while y + 1 < lines.len() {
        let n = cells(&lines[y]).len();
        if n > 0 && row(y) && row(y + 1) && is_ruler(&lines[y + 1]) && cells(&lines[y + 1]).len() == n {
            let end = (y + 2..lines.len()).find(|&y| !row(y)).unwrap_or(lines.len());
            out.push(y..end);
            y = end;
        } else {
            y += 1;
        }
    }
    out
}

/// Put the tables among the other rows, and number all of them.
pub fn lay(lines: &[String], plain: Vec<Row>, cols: usize) -> (Vec<Row>, Vec<Extra>) {
    let (mut out, mut extra) = (Vec::with_capacity(plain.len()), vec![]);
    let mut todo = tables(lines).into_iter().peekable();
    let (mut y, mut skip) = (0, 0);
    for r in plain {
        if r.line < skip {
            continue;
        }
        if let Some(t) = todo.next_if(|t| t.start == r.line) {
            if let Some(h) = one(lines, t.clone(), cols, y, &mut out, &mut extra) {
                (y, skip) = (y + h, t.end);
                continue;
            }
        }
        out.push(Row { y, ..r });
        y += 1;
    }
    (out, extra)
}

/// Lay out one table from row `top` on. Returns its height, or None if it has
/// too many columns to fit.
fn one(lines: &[String], t: Range<usize>, cols: usize, top: usize, out: &mut Vec<Row>, extra: &mut Vec<Extra>) -> Option<usize> {
    let all: Vec<_> = lines[t.clone()].iter().map(|l| cells(l)).collect();
    let n = all.iter().map(Vec::len).max()?;
    let base = crate::editor::indent(&lines[t.start]);
    let room = cols.checked_sub(base + 3 * n + 1).filter(|r| *r >= 3 * n)?;

    // as wide as the text, then the widest give way
    let mut wide = vec![3; n];
    for (k, c) in all.iter().enumerate().filter(|(k, _)| *k != 1) {
        for (w, c) in wide.iter_mut().zip(c) {
            *w = inside(&lines[t.start + k], c).len().clamp(*w, room);
        }
    }
    while wide.iter().sum::<usize>() > room {
        *wide.iter_mut().max()? -= 1;
    }
    let edge: Vec<usize> = (0..=n).map(|i| base + wide[..i].iter().map(|w| w + 3).sum::<usize>()).collect();
    let ruler: Vec<char> = lines[t.start + 1].chars().collect();
    let side = |i: usize, colon: fn(&[char]) -> Option<&char>| {
        all[1].get(i).is_some_and(|c| colon(&ruler[inside(&lines[t.start + 1], c)]) == Some(&':'))
    };

    let mut y = top;
    for (k, cells) in all.iter().enumerate() {
        let (line, l) = (t.start + k, &lines[t.start + k]);
        let (mut at, mut high, mut bars) = (0, 1, vec![false; n + 1]);
        for (i, c) in cells.iter().enumerate() {
            let text = inside(l, c);
            let lead = if text.is_empty() { c.end } else { text.start };
            if lead > at {
                // the bar, with the spaces around it
                let bar = c.start.saturating_sub(1);
                let stop = if text.is_empty() { (bar + 2).min(lead) } else { lead - 1 };
                out.push(Row { line, start: at, end: lead, pad: (edge[i] + at).saturating_sub(bar), y, stop });
                bars[i] = c.start > 0;
            }
            at = c.end;
            if text.is_empty() {
                continue;
            }
            let (x, w) = (edge[i] + 2, wide[i]);
            if k == 1 {
                // stretch the dashes to the width of the column
                let seen = (text.len() - 1).min(w - 1);
                out.push(Row { line, start: text.start, end: text.start + seen, pad: x, y, stop: text.end });
                extra.extend((seen..w - 1).map(|d| (y, x + d, '-')));
                extra.push((y, x + w - 1, ruler[text.end - 1]));
                continue;
            }
            let s = l[byte(l, text.start)..byte(l, text.end)].to_string();
            let parts = wrap(std::slice::from_ref(&s), w, |_| 0);
            high = high.max(parts.len());
            for (j, p) in parts.iter().enumerate() {
                let free = w.saturating_sub(len(s[byte(&s, p.start)..byte(&s, p.end)].trim_end()));
                let pad = x + match (side(i, |c| c.first()), side(i, |c| c.last())) {
                    (true, true) => free / 2,
                    (false, true) => free,
                    _ => 0,
                };
                let last = j + 1 == parts.len();
                let (end, stop) = if last { (c.end, text.end) } else { (text.start + p.end, text.start + p.stop) };
                out.push(Row { line, start: text.start + p.start, end, pad, y: y + j, stop });
            }
        }
        let n_chars = len(l);
        if at < n_chars {
            out.push(Row { line, start: at, end: n_chars, pad: edge[cells.len()], y, stop: (at + 2).min(n_chars) });
            bars[cells.len()] = true;
        }
        for j in 0..high {
            extra.extend(edge.iter().zip(&bars).filter(|(_, b)| j > 0 || !**b).map(|(x, _)| (y + j, *x, '|')));
        }
        y += high;
    }
    Some(y - top)
}
