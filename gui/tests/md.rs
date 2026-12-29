use guion::config;
use guion::editor::Editor;
use guion::md::{blocks, Block};
use guion::style::{styles, Element, Theme};
use guion::text::{len, pos, Buffer, Syntax};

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
    let bits = ["- ", "1. ", "> ", "#", " ", "*", "_", "`", "```", "[", "](", ")", "\\", "<!--", "-->", "---", "é", "http://", "x", "~", "\n"];
    let t = config::load(None).0.dark;
    let mut seed = 7u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for _ in 0..300 {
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
        }
        while e.buf.undo() {}
        assert_eq!(e.buf.text(), "");
    }
}
