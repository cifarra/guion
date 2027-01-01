use guion::config::*;
use guion::font::Library;
use guion::style::{chroma, contrast, plain, Element, Style};
use std::fs;

#[test]
fn settings_and_themes() {
    let d = std::env::temp_dir().join(format!("guion-config-{}/guion", std::process::id()));
    fs::create_dir_all(d.join("themes")).unwrap();
    let load_with = |s: &str| {
        fs::write(d.join("config"), s).unwrap();
        load(Some(&d))
    };
    let err = |s: &str| load_with(s).1.unwrap_or_default();

    // no file, an empty one and the template all mean the same
    let (base, e) = load(Some(&d));
    assert_eq!(e, None);
    assert_eq!(load_with("").0, base);
    assert_eq!(load_with(TEMPLATE), (base.clone(), None));
    assert_eq!((base.dark.bg, base.dark.of(Element::Action)), (0x111111, plain(0xb4b4b4)));
    assert_eq!(base.dark.of(Element::Scene), Style { bold: true, ..plain(0xffffff) });

    // a terminal theme with CRLF and keys that mean nothing here
    fs::write(d.join("themes/My Theme"), "palette = 0=#000000\r\nbackground = 282828\r\nforeground = \"#ebdbb2\"\r\ncursor-color = cell-foreground\r\nselection-background = #665c54\r\n").unwrap();
    let (c, e) = load_with("theme = My Theme\nnote = #f00 underline\nscene = plain\nfont-size=20");
    assert_eq!(e, None);
    assert_eq!((c.dark.bg, c.dark.select, c.dark.size), (0x282828, 0x665c54, 20.0));
    assert_eq!(c.dark.of(Element::Note), Style { fg: 0xff0000, bold: false, italic: true, under: true });
    assert!(!c.dark.of(Element::Scene).bold);

    // shades move away from the text in the right direction
    let lum = |c: u32| (c >> 16 & 255) + (c >> 8 & 255) + (c & 255);
    let paper = load_with("theme = paper").0.dark;
    let fg = |t: &guion::style::Theme, e| lum(t.of(e).fg);
    assert!(fg(&paper, Element::Scene) < fg(&paper, Element::Action));
    assert!(fg(&paper, Element::Note) > fg(&paper, Element::Action) && fg(&paper, Element::Note) < lum(paper.bg));

    let (c, e) = load_with("theme = light:paper, dark:amber");
    assert_eq!(e, None);
    assert!(c.auto && c.light == paper && c.dark.bg == 0x14100a);

    // every theme of an installed Ghostty
    for t in theme_names() {
        assert_eq!(load_with(&format!("theme = {t}")).1, None, "{t}");
    }

    // color is off unless asked for, and only touches the structure
    let pal = "background = #282828\nforeground = #ebdbb2\npalette = 3=#d79921\npalette = 11=#fabd2f\npalette = 4=#458588\npalette = 12=#839496\n";
    fs::write(d.join("themes/Pal"), pal).unwrap();
    let off = load_with("theme = Pal").0.dark;
    let (on, e) = load_with("theme = Pal\ncolor = on\naccent-4 = #123456\ncharacter = #ffffff");
    let on = on.dark;
    assert_eq!((e, off.color, on.color, base.dark.color), (None, Some(false), Some(true), None));
    assert!(chroma(off.of(Element::Scene).fg) < 60 && chroma(on.of(Element::Scene).fg) > 100);
    assert!(on.of(Element::Scene).bold);
    // the bright blue is a grey, so the normal one is used
    assert!(chroma(on.of(Element::List).fg) > 40);
    assert_eq!((on.of(Element::Link).fg, on.of(Element::Character).fg), (0x123456, 0xffffff));
    for e in [Element::Action, Element::Dialogue, Element::Section, Element::Note, Element::Strong] {
        assert_eq!(on.of(e), off.of(e));
    }
    assert_eq!(load_with("theme = night").0.dark.color, Some(true));
    assert_eq!(load_with("theme = night\ncolor = off").0.dark.color, Some(false));
    assert_eq!(load_with("theme = mono\ncolor = on").0.dark, base.dark);
    assert_eq!(err("color = maybe"), "config line 1: color must be on or off");

    // every accent of every theme can be read
    let (mut worst, mut n) = ((99.0, String::new()), 0);
    for t in theme_names() {
        let c = load_with(&format!("theme = {t}\ncolor = on")).0.dark;
        if c.color.is_none() {
            continue;
        }
        n += 1;
        let text = contrast(c.of(Element::Action).fg, c.bg);
        for e in [Element::Scene, Element::Character, Element::Section, Element::Link] {
            let k = contrast(c.of(e).fg, c.bg);
            if k < worst.0 {
                worst = (k, format!("{t} {e:?}, text {text:.1}"));
            }
            assert!(k >= text.min(4.5) - 0.1, "{t} {e:?} {k}, text {text}");
        }
    }
    println!("{n} themes in color, faintest accent {worst:?}");

    // mistakes are named and change nothing else
    assert_eq!(err("\nscene = purplish"), "config line 2: unknown color purplish");
    assert_eq!(err("colour = #fff"), "config line 1: unknown setting colour");
    assert_eq!(err("just words"), "config line 1: expected key = value");
    assert_eq!(err("font-size = big"), "config line 1: font-size must be 6 to 72");
    assert_eq!(err("line-height = nan"), "config line 1: line-height must be 1 to 3");
    assert_eq!(err("cursor-blink = no"), "config line 1: cursor-blink must be on or off");
    assert_eq!(err("theme = nope"), "no theme called nope");
    assert_eq!(err("theme = ../config"), "no theme called ../config");
    assert_eq!(err("background = #12345é"), "config line 1: unknown color #12345é");
    assert_eq!(load_with("scene = purplish\nfont-size = 999").0, base);
    fs::write(d.join("config"), [0xff, 0xfe]).unwrap();
    assert_eq!(load(Some(&d)).0, base);
    fs::remove_dir_all(d.parent().unwrap()).unwrap();
}

#[test]
fn fonts() {
    let mut lib = Library::default();
    assert!(lib.load("ibm plex mono").is_ok());
    assert_eq!(lib.load("No Such Font 123").err().unwrap(), "no font called No Such Font 123");
    // four different faces
    let ink: Vec<_> = (0..4).map(|f| lib.load("IBM Plex Mono").unwrap().draw('k', f, 40.0).ink).collect();
    assert!((0..4).all(|a| (0..a).all(|b| ink[a] != ink[b])));
    let t = std::time::Instant::now();
    let names = lib.monospaced();
    println!("{} monospaced fonts in {:?}: {names:?}", names.len(), t.elapsed());
    for n in &names {
        if let Err(e) = lib.load(n) {
            println!("listed but refused: {e}");
        }
    }
    if cfg!(target_os = "macos") {
        assert!(names.iter().any(|n| n == "Menlo") && !names.iter().any(|n| n == "Helvetica"));
        assert_eq!(lib.load("Helvetica").err().unwrap(), "Helvetica is not monospaced");
        let menlo = lib.load("Menlo").unwrap();
        assert!((menlo.width(100.0) - 60.2).abs() < 0.5);
        for (c, face) in [('é', 0), ('G', 1), ('g', 2)] {
            assert!(menlo.draw(c, face, 30.0).ink.iter().any(|&a| a > 200));
        }
    }
}

#[test]
fn settings_are_all_listed() {
    for k in ["theme", "color", "font", "font-size", "line-height", "cursor-blink", "background", "foreground", "cursor-color"]
        .into_iter()
        .chain(["selection-background", "selection-foreground", "accent-1", "accent-2", "accent-3", "accent-4"])
        .chain(guion::style::NAMES.iter().map(|n| n.0))
    {
        assert!(TEMPLATE.split(|c: char| !c.is_ascii_alphanumeric() && c != '-').any(|w| w == k), "{k}");
    }
    assert_eq!(fill(TEMPLATE), TEMPLATE);
    assert_eq!(fill(""), TEMPLATE.split_once("\n\n").unwrap().1);

    // an older file keeps its own lines, in order, and gains what is new
    let old = "# mine\ntheme = day\n\nfont-family = Menlo\nline-height = 2\nscene = #ff0000\n";
    let new = fill(old);
    let mut rest = new.lines();
    assert!(old.lines().all(|l| rest.any(|n| n == l)), "{new}");
    assert!(new.contains("line-height = 2\n# font-size = 16\n") && new.contains("\n\n# on or off."), "{new}");
    assert!(new.contains("# color = on\n") && new.contains("\ncursor-blink = on\n") && !new.contains("# note ="), "{new}");
    assert_eq!(new.matches("theme = ").count(), 1);
    assert_eq!(fill(&new), new);
    assert!(fill("cursor-blink = off\n").starts_with("cursor-blink = off\n"));
    assert_eq!(fill("cursor-blink = off\n").matches("cursor-blink").count(), 1);
}
