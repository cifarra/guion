//! Replays tests/*.keys. tests/micro.sh replays the same files in micro.
use scribe::editor::Editor;
use scribe::text::{len, pos};

#[test]
fn key_scripts() {
    let mut n = 0;
    for f in std::fs::read_dir("tests").unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|e| e == "keys") {
            let src = std::fs::read_to_string(&path).unwrap();
            let (keys, want) = src.split_once("\n---\n").unwrap();
            let start: Vec<&str> = keys.lines().filter_map(|l| l.strip_prefix('|')).collect();
            let mut e = Editor::new(&start.join("\n"));
            for l in keys.lines().filter(|l| !l.starts_with(['|', '#'])) {
                run(&mut e, l);
            }
            assert_eq!(e.buf.text().trim_end(), want.trim_end(), "{}", path.display());
            let after = e.buf.text();
            while e.buf.undo() {}
            assert_eq!(e.buf.text(), start.join("\n"), "undo {}", path.display());
            assert!(!e.buf.dirty());
            while e.buf.redo() {}
            assert_eq!(e.buf.text(), after, "redo {}", path.display());
            n += 1;
        }
    }
    assert!(n > 5);
}

fn run(e: &mut Editor, l: &str) {
    if let Some(t) = l.strip_prefix("type ") {
        return t.chars().for_each(|c| e.type_text(&c.to_string()));
    }
    let c = e.buf.cur;
    match l {
        "Enter" => e.enter(),
        "Tab" => e.tab(),
        "Backspace" => e.backspace(false),
        "ShiftEnter" => e.soft_break(),
        "Reflow" => e.reflow(),
        "Format" => e.format(),
        "Down" => e.buf.go(pos(c.x, c.y + 1)),
        "End" => e.buf.go(pos(len(e.buf.line(c.y)), c.y)),
        "DocEnd" => e.buf.go(e.buf.end()),
        "SceneDown" => { if let Some(p) = e.scene(false) { e.buf.go(p) } }
        "SceneUp" => { if let Some(p) = e.scene(true) { e.buf.go(p) } }
        _ => panic!("unknown key {l:?}"),
    }
}

#[test]
fn undo_goes_word_by_word_and_tracks_saves() {
    let mut e = Editor::new("");
    "one two".chars().for_each(|c| e.type_text(&c.to_string()));
    e.buf.mark_saved();
    e.type_text("!");
    assert!(e.buf.dirty());
    e.buf.undo();
    assert!(!e.buf.dirty());
    e.buf.undo();
    assert_eq!(e.buf.text(), "one ");
    e.type_text("x"); // the saved state is now unreachable
    e.type_text("y");
    assert!(e.buf.dirty());
    e.buf.undo();
    assert!(e.buf.dirty());
}

/// Hammer the editor with random commands: no panics, undo always gets home.
#[test]
fn random_commands() {
    let mut seed = 42u64;
    let mut rnd = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let words = ["int. ", "é", "a", " ", "long words here ", "(", ")", "~", "*", "TO:", "@", "ß", "日", "/*", "."];
    for round in 0..300 {
        let start = "INT. A - DAY\n\n                    JOSÉ (V.O.)\n          Hola señor.\n\nEnd.";
        let mut e = Editor::new(start);
        for _ in 0..120 {
            match rnd(16) {
                0 => e.enter(),
                1 | 2 => e.tab(),
                3 => e.backspace(rnd(4) == 0),
                4 => e.delete(rnd(2) == 0),
                5 => e.soft_break(),
                6 => e.reflow(),
                7 => e.format(),
                8 => e.paste("x\r\nBOB\nhi\tthere"),
                9 => {
                    let p = pos(rnd(50), rnd(12));
                    e.buf.go(p);
                    if rnd(2) == 0 {
                        e.buf.anchor = Some(e.buf.clamp(pos(rnd(50), rnd(12))));
                    }
                }
                10 => { e.buf.undo(); }
                11 => { e.buf.redo(); }
                _ => e.type_text(words[rnd(words.len())]),
            }
            assert_eq!(e.buf.cur, e.buf.clamp(e.buf.cur), "round {round}");
        }
        while e.buf.undo() {}
        assert_eq!(e.buf.text(), start, "round {round}");
    }
}

#[test]
fn find_wraps_both_ways() {
    let e = Editor::new("Mara\nxx MARA mara\nend");
    let at = |p, back| e.buf.find("mara", p, back).unwrap().0;
    assert_eq!(at(pos(1, 0), false), pos(3, 1));
    assert_eq!(at(pos(4, 1), false), pos(8, 1));
    assert_eq!(at(pos(9, 1), false), pos(0, 0));
    assert_eq!(at(pos(8, 1), true), pos(3, 1));
    assert_eq!(at(pos(0, 0), true), pos(8, 1));
    assert!(e.buf.find("zz", pos(0, 0), false).is_none());
}
