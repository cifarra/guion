//! From Fountain to pages to PDF.
use guion::pages::{pages, starts, Row, LINES};
use guion::pdf::{is_ours, pdf};
use guion::script::{parse, Kind, Script, BOLD, ITALIC};
use guion::text::Buffer;

fn read(s: &str) -> Script {
    parse(Buffer::new(s).lines())
}
fn text(r: &[(char, u8)]) -> String {
    r.iter().map(|c| c.0).collect()
}
fn list(s: &str) -> Vec<(Kind, String)> {
    read(s).parts.iter().flat_map(|p| &p.lines).map(|l| (l.kind, text(&l.text))).collect()
}

#[test]
fn reading() {
    use Kind::*;
    let l = |k, s: &str| (k, s.to_string());
    // laid out or flush left, it is the same script
    let laid = "INT. CAR - DAY #4#\n\nRain [[why?]] falls.\n\n                    MARA (V.O.)\n               (low)\n          Hi, *you\n          there*.\n\n                                                     CUT TO:";
    let flush = "INT. CAR - DAY #4#\n\nRain [[why?]] falls.\n\nMARA (V.O.)\n(low)\nHi, *you\nthere*.\n\nCUT TO:";
    let want = [
        l(Scene, "INT. CAR - DAY"), l(Action, "Rain falls."), l(Name, "MARA (V.O.)"), l(Paren, "(low)"),
        l(Dialogue, "Hi, you"), l(Dialogue, "there."), l(Transition, "CUT TO:"),
    ];
    assert_eq!(list(laid), want);
    assert_eq!(list(flush), want);
    let s = read(laid);
    assert_eq!(s.parts[0].number, "4");
    assert_eq!(s.parts[2].lines[2].text[4], ('y', ITALIC));
    assert_eq!(s.parts[2].lines[3].text[0], ('t', ITALIC));

    // forced elements lose their marks
    assert_eq!(
        list(".van\n\n!BANG\nHe falls.\n\n@McX ^\n~la\n\n> fade out.\n\n> The End <\n\n===\n\n5\\* \\_ a_b"),
        [
            l(Scene, "VAN"), l(Action, "BANG"), l(Action, "He falls."), l(Name, "McX"), l(Lyric, "la"),
            l(Transition, "FADE OUT."), l(Center, "The End"), l(Break, ""), l(Action, "5* _ a_b"),
        ]
    );
    // what does not print leaves no hole, and nothing is lost to a stray mark
    let s = read("One.\n\n# Act\n\n= Then.\n\n[[a\n\nb]]\n\n/* INT. X\n\ny */\n\nTwo [[open.\n\nThree /* too.");
    assert_eq!(s.parts.iter().map(|p| (text(&p.lines[0].text), p.gap)).collect::<Vec<_>>(), [
        ("One.".to_string(), 1), ("Two [[open.".to_string(), 1), ("Three /* too.".to_string(), 1),
    ]);
    assert_eq!(list("A [[b]] /* c */ d [[e]]"), [l(Action, "A d")]);
    assert_eq!(list(""), []);

    let s = read("Title: **Kettle**\nAuthor:\n    A: One\n    B\n\nHi.");
    assert_eq!(s.entry("title")[0][0], ('K', BOLD));
    assert_eq!(s.entry("author").iter().map(|l| text(l)).collect::<Vec<_>>(), ["A: One", "B"]);
}

/// A script that hits page ends in every way, the same each time.
fn long(seed: u64, n: usize) -> String {
    let mut x = seed;
    let mut any = |n: usize| {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 33) as usize % n
    };
    let (mut s, mut word) = (String::new(), 0);
    for _ in 0..n {
        let big = any(9) == 0;
        let mut say = |n: usize, w: usize| {
            let mut out = String::new();
            for i in 0..n {
                word += 1;
                out += &format!("w{word}{}", if (i + 1) % w == 0 { "\n" } else { " " });
            }
            out.trim_end().to_string()
        };
        s += &match any(9) {
            0 | 1 => format!("INT. {} - DAY", say(1, 9)),
            2 => "CUT TO:".into(),
            3 => format!("(x)\n{}", say(4, 9)),
            4 => format!("BOB\n(a)\n(b)\n{}\n(c)\n{}", say(1 + any(20), 5), say(1 + any(9), 5)),
            5 => format!("ANN\n{}\n\nBOB ^\n{}", say(1 + any(60), 5), say(1 + any(60), 5)),
            6 => format!("ANN\n{}", say(1 + any(if big { 700 } else { 60 }), 5)),
            _ => say(1 + any(if big { 900 } else { 60 }), 999),
        };
        s += "\n\n";
    }
    s
}

#[test]
fn breaking() {
    for seed in 0..60 {
        let src = long(seed, 120);
        let all = pages(&read(&src));
        let mut said: Vec<String> = vec![];
        for (i, p) in all.iter().enumerate() {
            assert!(!p.is_empty() && p.iter().all(|r| r.at < LINES && r.x + r.text.len() <= 60), "page {i}");
            let line = |r: &Row| text(&r.text);
            let low = p.iter().map(|r| r.at).max().unwrap();
            let last: Vec<String> = p.iter().filter(|r| r.at == low).map(line).collect();
            if i + 1 < all.len() {
                for l in &last {
                    assert!(!["ANN", "BOB", "ANN (CONT'D)", "(a)", "(b)", "(c)"].contains(&l.as_str()), "{seed} {i} {l}");
                    assert!(!l.starts_with("INT.") || all[i + 1][0].text.starts_with(&[('C', 0)]) || line(&all[i + 1][0]).starts_with("INT."), "{seed} {i} {l}");
                }
                assert_eq!(last == ["(MORE)"], line(&all[i + 1][0]).ends_with("(CONT'D)"), "{seed} {i}");
            }
            assert_eq!(p.iter().map(|r| r.at).min(), Some(0));
            said.extend(p.iter().map(line).filter(|l| l != "(MORE)" && !l.ends_with("(CONT'D)")));
        }
        // every word once
        let words = |s: &str| {
            let w = s.split_whitespace().filter_map(|w| w.trim_start_matches('W').trim_start_matches('w').parse().ok());
            let mut w: Vec<u32> = w.collect();
            w.sort();
            w
        };
        assert_eq!(words(&said.join(" ")), words(&src));
        // the status bar counts the same pages
        let at = starts(Buffer::new(&src).lines());
        assert!(at.len() == all.len() && at.is_sorted());
    }
    // no empty pages, whatever the breaks
    assert_eq!(pages(&read("===\n\nA\n\n===\n\n===\n\nB\n\n===")).len(), 2);
    assert_eq!(pages(&read("")).len(), 1);
    // scenes only
    assert!(pages(&read(&"INT. A - DAY\n\n".repeat(500))).len() > 17);
}

#[test]
fn writing() {
    let (b, n, missing) = pdf(&read("Title: Kettle\nAuthor: Ñu\n\nINT. A - DAY\n\n(_Hi_) **é** – “x”\\\n\n===\n\nB 你"));
    assert_eq!((n, missing, is_ours(&b)), (2, 1, true));
    let s: String = b.iter().map(|&b| b as char).collect();
    assert!(s.starts_with("%PDF-1.4") && s.ends_with("%%EOF\n") && !s.contains("FontFile"));
    assert!(s.contains("/Count 3") && s.contains("/Author <feff00d10075>"));
    // the table at the end points at every object
    let at: usize = s.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
    let mut table = s[at..].lines().skip(3).take_while(|l| l.ends_with(" n ")).enumerate();
    assert!(table.all(|(i, l)| s[l[..10].parse::<usize>().unwrap()..].starts_with(&format!("{} 0 obj", i + 1))));
    // letters Courier lacks bring the built-in font along, only as needed
    let (b, _, missing) = pdf(&read("Zażółć *gęślą*."));
    let s: String = b.iter().map(|&b| b as char).collect();
    assert_eq!((missing, s.matches("/FontFile2").count(), s.contains("Courier")), (0, 2, false));
}

/// Pages are counted on every key, so a whole feature has to be quick.
#[test]
fn speed() {
    let src = long(7, 1100);
    let b = Buffer::new(&src);
    let t = std::time::Instant::now();
    let n = (0..10).map(|_| starts(b.lines()).len()).max().unwrap();
    let all = t.elapsed() / 10;
    let t = std::time::Instant::now();
    let parts = (0..10).map(|_| parse(b.lines()).parts.len()).max().unwrap();
    println!("{n} pages in {all:?}, of which reading {parts} parts {:?}", t.elapsed() / 10);
    if !cfg!(debug_assertions) {
        assert!(all.as_millis() < 16);
    }
}
