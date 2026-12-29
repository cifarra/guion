//! Paints without a window. GUION_SHOTS=dir also writes the pictures there.
use guion::config;
use guion::editor::Editor;
use guion::font::{Fonts, Library};
use guion::text::pos;
use guion::view::{wrap, Bar, View};
use std::io::Write;
use std::rc::Rc;

const SCRIPT: &str = "Title: Kettle\nAuthor: Someone\n\nINT. KITCHEN - NIGHT\n\nRain on the window. A kettle **screams** and nobody in the house gets up to stop it. It is *very* loud, _really_, \\*honest\\*.\n\n                    MARA\n               (quietly)\n          I told you not to come here again\n          and yet here you are.\n\n                    JOSÉ (V.O.)\n          ¿Qué? Señor, ***no*** **a *b* c** *d **e** f*.\n\n[[check this]] She turns. /* cut\nthis too */ Back.\n\n                                                     CUT TO:\n\n# Act two\n\n= She learns.\n\nEXT. ROAD - DAY\n\n";

fn view() -> View {
    View::new(Rc::new(Fonts::built_in()), config::load(None).0.dark)
}

fn shot(name: &str, v: &mut View, e: &Editor, w: usize, h: usize, bar: &Bar) -> Vec<u32> {
    let mut px = vec![0u32; w * h];
    v.paint(&mut px, &e.buf, !bar.prompt, "", bar);
    if let Ok(dir) = std::env::var("GUION_SHOTS") {
        let mut f = std::fs::File::create(format!("{dir}/{name}.ppm")).unwrap();
        writeln!(f, "P6 {w} {h} 255").unwrap();
        let b: Vec<u8> = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
        f.write_all(&b).unwrap();
    }
    px
}

#[test]
fn paints_at_any_size() {
    let mut e = Editor::new(SCRIPT);
    e.buf.go(e.buf.end());
    e.tab();
    e.type_text("m");
    let bar = Bar { left: "kettle.fountain +", right: "F1 help   1/1", prompt: false };
    let mut v = view();
    for (name, w, h, px) in [("full", 1440, 1640, 32.0), ("wide", 2400, 900, 32.0), ("small", 620, 700, 26.0)] {
        v.resize(w, h, px, 1.5);
        v.update(&e.buf);
        v.follow(e.buf.cur);
        shot(name, &mut v, &e, w, h, &bar);
    }
    v.resize(1300, 500, 28.0, 1.5);
    shot("picker", &mut v, &e, 1300, 500, &Bar { left: "theme: gruv", right: "Gruvbox Dark  3/12", prompt: true });
    for (w, h) in [(1, 1), (3, 500), (500, 3), (240, 160), (90, 90)] {
        v.resize(w, h, 64.0, 1.5);
        v.update(&e.buf);
        v.follow(e.buf.cur);
        shot("tiny", &mut v, &e, w, h, &Bar { left: "find: x", right: "", prompt: true });
    }
}

#[test]
fn clicks_and_arrows_agree_with_the_layout() {
    let e = Editor::new(SCRIPT);
    let mut v = view();
    v.resize(700, 900, 20.0, 1.5);
    v.update(&e.buf);
    for y in 0..e.buf.count() {
        for x in 0..=e.buf.line(y).chars().count() {
            v.scroll = 0.0;
            let (px, py) = v.caret(pos(x, y));
            assert_eq!(v.hit(px as f64, py as f64 + 3.0), pos(x, y));
        }
    }
    let mut p = pos(4, 0);
    for _ in 0..200 {
        p = v.vertical(p, 1);
    }
    assert_eq!(p, e.buf.end());
    for _ in 0..200 {
        p = v.vertical(p, -1);
    }
    assert_eq!(p, pos(0, 0));
}

#[test]
fn wraps_without_losing_text() {
    let l = ["", "word", "a b  c   dddddddddddddddddddddd e", "          speech that is long (V.O.)  ", "                         x y"];
    let l: Vec<String> = l.map(String::from).to_vec();
    for cols in 8..40 {
        let rows = wrap(&l, cols, guion::editor::indent);
        for (y, s) in l.iter().enumerate() {
            let got: String = rows.iter().filter(|r| r.line == y)
                .map(|r| s.chars().skip(r.start).take(r.end - r.start).collect::<String>()).collect();
            assert_eq!(&got, s, "cols {cols}");
        }
    }
}

#[test]
fn big_scripts_stay_fast() {
    let mut e = Editor::new(&SCRIPT.repeat(400)); // about 200 pages
    let mut v = view();
    v.resize(1440, 1640, 32.0, 1.5);
    v.update(&e.buf);
    e.buf.go(pos(0, 5000));
    let bar = Bar { left: "", right: "", prompt: false };
    let mut px = vec![0u32; 1440 * 1640];
    let t = std::time::Instant::now();
    for _ in 0..50 {
        e.type_text("x");
        v.update(&e.buf);
        v.follow(e.buf.cur);
        v.paint(&mut px, &e.buf, true, "", &bar);
    }
    let ms = t.elapsed().as_secs_f64() * 1000.0 / 50.0;
    println!("{} lines: {ms:.2} ms per keystroke", e.buf.count());
    if !cfg!(debug_assertions) {
        assert!(ms < 16.0);
    }
}

/// Every built-in theme and a few fonts, for GUION_SHOTS.
#[test]
fn themes_and_fonts() {
    let e = Editor::new(SCRIPT);
    let d = std::env::temp_dir().join(format!("guion-looks-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for (theme, font) in [("mono", "IBM Plex Mono"), ("paper", "IBM Plex Mono"), ("amber", "Menlo"), ("green", "Monaspace Argon")] {
        std::fs::write(d.join("config"), format!("theme = {theme}\n")).unwrap();
        let (c, err) = config::load(Some(&d));
        assert_eq!(err, None);
        let fonts = Library::default().load(font).unwrap_or_else(|_| Fonts::built_in()); // may not be installed
        let mut v = View::new(Rc::new(fonts), c.dark);
        v.resize(1300, 900, 28.0, 1.5);
        shot(theme, &mut v, &e, 1300, 900, &Bar { left: "kettle.fountain", right: "1/1", prompt: false });
    }
    std::fs::remove_dir_all(&d).unwrap();
}
