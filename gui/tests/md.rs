use guion::config;
use guion::editor::Editor;
use guion::font::Fonts;
use guion::md::{blocks, Block};
use guion::style::{styles, Element, Theme};
use guion::table::lay;
use guion::text::{len, pos, Buffer, Syntax};
use guion::view::{wrap, View};
use std::rc::Rc;

fn md(text: &str) -> Editor {
    let mut e = Editor::new(text);
    e.buf.syntax = Syntax::Markdown;
    e.buf.go(e.buf.end());
    e
}

/// Arrows are Tab and Shift-Tab; anything unmarked is typed.
fn keys(e: &mut Editor, keys: &str) {
    for k in keys.chars() {
        match k {
            '⏎' => e.enter(),
            '→' => e.tab(),
            '←' => e.back_tab(),
            '⌫' => e.backspace(false),
            c => e.type_text(&c.to_string()),
        }
    }
}

#[test]
fn typing() {
    for (start, press, want) in [
        // no screenplay rules
        ("", "int. a - day⏎cut TO:⏎x", "int. a - day\ncut TO:\nx"),
        ("                    ", "mara", "                    mara"),
        ("          ", &"word ".repeat(12), &(" ".repeat(10) + &"word ".repeat(12))),
        ("    ", "⌫", "   "),
        // lists
        ("", "- a⏎b⏎⏎c", "- a\n- b\nc"),
        ("", "* a⏎b", "* a\n* b"),
        ("", "9. a⏎b⏎⏎", "9. a\n10. b\n"),
        ("", "1) a⏎b", "1) a\n2) b"),
        ("", "- [x] a⏎b", "- [x] a\n- [ ] b"),
        ("", "> a⏎b⏎⏎c", "> a\n> b\nc"),
        // nesting, and stepping out one level at a time
        ("", "- a⏎→b⏎c⏎⏎d⏎⏎e", "- a\n  - b\n  - c\n- d\ne"),
        ("", "1. a⏎→b⏎⏎c", "1. a\n   1. b\n2. c"),
        ("", "1. a⏎→b⏎c⏎←d", "1. a\n   1. b\n   2. c\n2. d"),
        ("- a\n  - b", "→", "- a\n  - b"),
        ("- a\n- b", "→←←", "- a\n- b"),
        ("- a\n  - b\n    - c", "←", "- a\n  - b\n  - c"),
        // tables: the ruler comes by itself, Tab walks the cells, Enter adds rows
        ("", "| a | b |⏎c→d⏎⏎e", "| a | b |\n| --- | --- |\n| c | d |\ne"),
        ("", "| a | b |⏎c→d→e→f", "| a | b |\n| --- | --- |\n| c | d |\n| e | f |"),
        ("", "| a | b |⏎c→d→→→x", "| a | b |\n| --- | --- |\n| c | d |\n|  | x |"),
        ("a|b\n-|-\nc|d", "→", "a|b\n-|-\nc|d\n|  |  |"),
        ("a|b\n-|-\nc|d", "←←1←2", "a2|b1\n-|-\nc|d"),
        ("| a | b |\n|---|---|\n| c | d |", "⌫⌫⌫x |⏎y", "| a | b |\n|---|---|\n| c | x |\n| y |  |"),
        ("", "| a |⏎b", "| a |\nb"),
        ("", "a | b⏎c", "a | b\nc"),
        ("```\n| a | b |", "⏎c", "```\n| a | b |\nc"),
        // not lists
        ("", "-a⏎b", "-a\nb"),
        ("", "2026 was⏎x", "2026 was\nx"),
        ("", "**b** x⏎y", "**b** x\ny"),
        ("", "---⏎x", "---\nx"),
        ("", "a→b", "a   b"),
        ("```\n- a", "⏎b", "```\n- a\nb"),
        ("    x", "←", "x"),
    ] {
        let mut e = md(start);
        keys(&mut e, press);
        assert_eq!(e.buf.text(), want, "{start:?} {press:?}");
        while e.buf.undo() {}
        assert_eq!(e.buf.text(), start);
    }
}

#[test]
fn splitting_and_selections() {
    let mut e = md("- one two");
    e.buf.go(pos(5, 0));
    e.enter();
    assert_eq!((e.buf.text().as_str(), e.buf.cur), ("- one\n- two", pos(2, 1)));
    let mut e = md("- a\n- b\n- c\n");
    e.buf.anchor = Some(pos(0, 1));
    e.buf.cur = pos(0, 3);
    e.tab();
    assert_eq!(e.buf.text(), "- a\n  - b\n  - c\n");
    e.back_tab();
    assert_eq!(e.buf.text(), "- a\n- b\n- c\n");
    // layout commands leave it alone
    let mut e = md("BOB\nhello\n\nCUT TO:");
    e.format();
    e.reflow();
    assert!(!e.buf.dirty());
}

#[test]
fn headings() {
    let text = "---\ntitle: x\n---\n## A\n\n```sh\n# no\n```\n\nB\n---\n\n#no\n\n- x\n---\n\n#### C ##";
    let e = md(text);
    let got: Vec<_> = e.outline().into_iter().map(|(y, d, t)| format!("{y} {d} {t}")).collect();
    assert_eq!(got, ["3 0 A", "9 0 B", "17 2 C"]);
    let b = blocks(e.buf.lines());
    assert_eq!((b[1], b[6], b[15]), (Block::Front, Block::Code, Block::Rule));
    let mut e = md(text);
    e.buf.go(pos(0, 9));
    assert_eq!((e.scene(true), e.scene(false)), (Some(pos(0, 3)), Some(pos(0, 17))));
    // a script
    let e = Editor::new("Title: x\n\n# One\n\n## Two\n\nINT. A - DAY\n\n/*\nINT. CUT - DAY\n*/\n\n# Three\n\n.FORCED");
    let got: Vec<_> = e.outline().into_iter().map(|(y, d, t)| format!("{y} {d} {t}")).collect();
    assert_eq!(got, ["2 0 One", "4 1 Two", "6 2 INT. A - DAY", "12 0 Three", "14 1 .FORCED"]);
}

/// b bold, i italic, x both, c code, l link, - markup, s status, q quote, n note
fn marks(text: &str) -> String {
    let t = config::load(None).0.dark;
    let mut b = Buffer::new(text);
    b.syntax = Syntax::Markdown;
    let is = |s, e| s == t.of(e);
    let last = styles(&b, &t).pop().unwrap();
    last.into_iter()
        .map(|s| match (s.bold, s.italic) {
            _ if is(s, Element::List) => 's',
            _ if is(s, Element::Markup) => '-',
            _ if is(s, Element::Status) => 's',
            _ if is(s, Element::Quote) => 'q',
            _ if is(s, Element::Note) => 'n',
            _ if s.under => 'l',
            _ if is(s, Element::Code) => 'c',
            (true, true) => 'x',
            (true, _) => 'b',
            (_, true) => 'i',
            _ => '.',
        })
        .collect()
}

#[test]
fn colors() {
    for (text, want) in [
        ("a _b_ c", "..-i-.."),
        ("a __b__ c", "..--b--.."),
        ("snake_case_x _a_b_", ".............-iii-"),
        ("a `*b*` c", "..-ccc-.."),
        ("a ``b`c`` *d*", "..--ccc--.-i-"),
        ("a ` b *c*", "......-i-"),
        ("[a](b) c", "-l--s-.."),
        ("[a][b] [c]", ".........."),
        ("**[a](b)**", "---l--s---"),
        ("https://a.b/_c_d_.", "lllllllllllllllll."),
        ("- *a*", "ss-i-"),
        ("* a *b*", "ss..-i-"),
        ("- [x] ab", "ssssssss"),
        ("- [ ] ab", "ssssss.."),
        ("> a", "--q"),
        ("# a", "--b"),
        ("#a", ".."),
        ("a <!-- *b* --> c", "..nnnnnnnnnnnn.."),
        ("<!-- a\nb --> c", "nnnnn.."),
        ("```\n*a*", "ccc"),
        ("```\nx\n```\n*a*", "-i-"),
        ("***", "---"),
        ("\\*a\\*", "....."),
        ("é *ñ* ¿`ü`?", "..-i-..-c-."),
    ] {
        assert_eq!(marks(text), want, "{text}");
    }
    let t = Theme::new(0, 0xb4b4b4);
    assert!(t.section(1).fg > t.section(2).fg && t.section(2).fg > t.section(3).fg);
    assert_eq!(t.section(3), t.section(6));
}

/// Random text in, no panics; undo gets home and every char has a style.
#[test]
fn survives_anything() {
    let bits = ["- ", "1. ", "> ", "#", " ", "*", "_", "`", "```", "[", "](", ")", "\\", "<!--", "-->", "---", "|", "| a | b |\n|--|:-:|\n", "é", "http://", "x", "~", "\n"];
    let t = config::load(None).0.dark;
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut view = View::new(Rc::new(Fonts::built_in()), t.clone());
    view.resize(480, 600, 20.0, 1.5);
    for _ in 0..1500 {
        let mut e = md("");
        for _ in 0..60 {
            match next(12) {
                0 => e.enter(),
                1 => e.tab(),
                2 => e.back_tab(),
                3 => e.backspace(next(2) == 0),
                4 => {
                    e.buf.anchor = Some(e.buf.cur);
                    let y = next(e.buf.count());
                    e.buf.cur = e.buf.clamp(pos(next(20), y));
                }
                5 => e.buf.go(pos(next(20), next(9))),
                _ => e.paste(bits[next(bits.len())]),
            }
            for (s, l) in styles(&e.buf, &t).iter().zip(e.buf.lines()) {
                assert_eq!(s.len(), len(l));
            }
            e.outline();
            view.update(&e.buf);
            view.caret(e.buf.cur);
            let far = (next(700) as f64, next(900) as f64);
            for p in [view.hit(far.0, far.1), view.vertical(e.buf.cur, next(5) as isize - 2), view.row_ends(e.buf.cur).1] {
                assert_eq!(p, e.buf.clamp(p));
            }
        }
        while e.buf.undo() {}
        assert_eq!(e.buf.text(), "");
    }
}

/// What the screen shows, without colors.
fn screen(text: &str, cols: usize) -> String {
    let b = Buffer::new(text);
    let (rows, extra) = lay(b.lines(), wrap(b.lines(), cols, guion::md::hang), cols);
    let mut out = vec![vec![]; rows.iter().map(|r| r.y + 1).max().unwrap()];
    let mut put = |y: usize, x: usize, c: char| {
        let row: &mut Vec<char> = &mut out[y];
        row.resize(row.len().max(x + 1), ' ');
        assert!(c == ' ' || row[x] == ' ', "{text:?} {cols}: {c} over {}", row[x]);
        if c != ' ' {
            row[x] = c;
        }
    };
    extra.into_iter().for_each(|(y, x, c)| put(y, x, c));
    for r in &rows {
        b.line(r.line).chars().skip(r.start).take(r.end - r.start).enumerate().for_each(|(k, c)| put(r.y, r.pad + k, c));
    }
    out.iter().map(|r| r.iter().collect::<String>().trim_end().to_string() + "\n").collect()
}

#[test]
fn tables_line_up() {
    let want = "x\n| Name | Age |\n| ---- | --: |\n| José |   7 |\n| Al   | 120 |\ny\n";
    for text in [
        "x\n|Name|Age|\n|-|-:|\n|José|7|\n|Al|120|\ny",
        "x\n| Name | Age |\n|:-----------|---:|\n| José       | 7   |\n| Al         | 120 |\ny",
        "x\nName | Age\n--- | --:\nJosé | 7\nAl | 120\ny",
    ] {
        assert_eq!(screen(text, 60).replace(":--", "---"), want, "{text}");
    }
    // centered, short and long rows, a bar that is not one
    assert_eq!(screen("|a|b|\n|:-:|-|\n|12345|x\\|y|\n|c|", 60), "|   a   | b    |\n| :---: | ---- |\n| 12345 | x\\|y |\n|   c   |      |\n");
    // long text wraps in its cell
    assert_eq!(
        screen("| a | b |\n|---|---|\n| one | two words and more |\n| c | d |", 24),
        "| a   | b              |\n| --- | -------------- |\n| one | two words and  |\n|     | more           |\n| c   | d              |\n"
    );
    // too many columns, and things that are not tables
    for text in ["|a|b|c|\n|-|-|-|\n", "a | b\nc | d\n", "|a|b|\n|-|\n", "```\n|a|b|\n|-|-|\n```\n", "- a | b\n  --- | ---\n", "a\n---\n"] {
        assert_eq!(screen(text.trim_end(), 15), text);
    }
}

#[test]
fn moving_in_tables() {
    let b = md("top\n|a|bb|\n|-|-|\n|one|two words and more|\n| c | d |\nend").buf;
    let mut v = View::new(Rc::new(Fonts::built_in()), config::load(None).0.dark);
    v.resize(480, 900, 20.0, 1.5); // 36 columns
    v.update(&b);
    let (left, top) = v.caret(pos(0, 0));
    let cell = |p| {
        let (x, y) = v.caret(p);
        ((x - left) / v.cw as i32, (y - top) / v.ch as i32)
    };
    // every place in the text has its own on screen, in order
    for y in 0..b.count() {
        for x in 0..len(b.line(y)) {
            assert!(cell(pos(x, y)) != cell(pos(x + 1, y)), "{x} {y}");
        }
    }
    assert_eq!((cell(pos(2, 1)), cell(pos(3, 1))), ((3, 1), (8, 1))); // after a, before bb
    // clicking where the caret is drawn puts it there
    for p in [pos(1, 3), pos(4, 3), pos(5, 3), pos(8, 3), pos(23, 3), pos(2, 4), pos(3, 4), pos(7, 4), pos(1, 5)] {
        let (x, y) = v.caret(p);
        let got = v.hit(x as f64 + 1.0, y as f64 + 1.0);
        assert_eq!(cell(got), cell(p), "{p:?} {got:?}");
    }
    // down the second column and back up
    let mut v = v;
    let (mut p, mut seen) = (pos(4, 1), vec![]);
    for by in [1, 1, 1, 1, -1, -1, -1, -1] {
        p = v.vertical(p, by);
        seen.push(p.y);
    }
    assert_eq!(seen, [2, 3, 4, 5, 4, 3, 2, 1]);
    assert_eq!(v.vertical(pos(0, 5), 1), pos(3, 5));
    assert_eq!(v.vertical(pos(1, 0), -1), pos(0, 0));
}

#[test]
fn big_tables_stay_fast() {
    let b = md(&format!("|a|b|c|\n|-|-|-|\n{}", "|one|two *words* and quite a few more of them|three and then some|\n".repeat(2000))).buf;
    let t = config::load(None).0.dark;
    let start = std::time::Instant::now();
    for _ in 0..5 {
        lay(b.lines(), wrap(b.lines(), 60, guion::md::hang), 60);
        styles(&b, &t);
    }
    println!("a key in a table of 2000 rows: {:?}", start.elapsed() / 5);
    assert!(start.elapsed().as_millis() < 1000);
}
