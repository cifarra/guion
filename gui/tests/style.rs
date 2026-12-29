use guion::style::{plain, styles, Element, Theme};
use guion::text::Buffer;

/// b bold, i italic, x both, u underlined, - markup, . plain
fn marks(line: &str) -> String {
    let t = Theme::new(0x111111, 0xb4b4b4);
    let markup = t.of(Element::Markup);
    styles(&Buffer::new(&format!("x\n{line}")), &t)[1]
        .iter()
        .map(|s| match (s.bold, s.italic, s.under) {
            _ if *s == markup => '-',
            (true, true, _) => 'x',
            (true, ..) => 'b',
            (_, true, _) => 'i',
            (.., true) => 'u',
            _ if *s == plain(0xb4b4b4) => '.',
            _ => '?',
        })
        .collect()
}

#[test]
fn emphasis() {
    for (line, want) in [
        ("a *b* c", "..-i-.."),
        ("a **b** c", "..--b--.."),
        ("a ***b*** c", "..---x---.."),
        ("a _b_ c", "..-u-.."),
        ("*a **b** c*", "-ii--x--ii-"),
        ("**a *b* c**", "--bb-x-bb--"),
        ("**a *b***", "--bb-x---"),
        ("*a **b***", "-ii--x---"),
        ("*a* **b** *c*", "-i-.--b--.-i-"),
        ("2 * 3 * 4", "........."),
        ("\\\\*a\\\\*", "......"),
        ("**open", "......"),
        ("***", "..."),
    ] {
        let line = line.replace("\\\\", "\\");
        assert_eq!(marks(&line), want[..want.len().min(line.len())], "{line}");
    }
}
