//! Writing the pages as a PDF. Every reader has Courier, so nothing is
//! embedded unless the script has letters it lacks; then all of it is set in
//! the built-in font.
use crate::font::{plex_glyph, plex_metrics, PLEX};
use crate::pages::{pages, Row, LINES};
use crate::script::{Rich, Script, UNDER};
use std::collections::BTreeMap;
use std::fmt::Write;

const PRODUCER: &str = "/Producer (Guion)";
const W: f32 = 612.0; // US Letter
const H: f32 = 792.0;
const CELL: f32 = 7.2;
const SIZE: f32 = 12.0;
const LEFT: f32 = 108.0;
const TOP: f32 = H - 72.0;

/// Whether these are the bytes of a PDF made here.
pub fn is_ours(pdf: &[u8]) -> bool {
    pdf.windows(PRODUCER.len()).any(|w| w == PRODUCER.as_bytes())
}

/// The byte for a letter in Courier's encoding.
fn courier(c: char) -> Option<u8> {
    const HIGH: &str = "€\0‚ƒ„…†‡ˆ‰Š‹Œ\0Ž\0\0‘’“”•–—˜™š›œ\0žŸ";
    match c {
        ' '..='~' | '\u{a0}'..='ÿ' => Some(c as u32 as u8),
        '\0' => None,
        c => HIGH.chars().position(|h| h == c).map(|i| 0x80 + i as u8),
    }
}

struct Ink {
    /// Glyphs used of each built-in face, or none to use Courier.
    plex: Option<[BTreeMap<u16, char>; 4]>,
    missing: usize,
    out: String,
}

impl Ink {
    /// Write a string with its left edge and baseline here.
    fn text(&mut self, x: f32, y: f32, text: &Rich) {
        let mut x = x;
        for run in text.chunk_by(|a, b| a.1 == b.1) {
            let (look, face) = (run[0].1, (run[0].1 & 3) as usize);
            let mut s = String::new();
            for &(c, _) in run {
                match &mut self.plex {
                    Some(used) => {
                        let g = plex_glyph(face, c);
                        self.missing += (g == 0) as usize;
                        used[face].insert(g, c);
                        let _ = write!(s, "{g:04x}");
                    }
                    None => {
                        let b = courier(c);
                        self.missing += b.is_none() as usize;
                        let _ = write!(s, "{:02x}", b.unwrap_or(b'?'));
                    }
                }
            }
            let wide = run.len() as f32 * CELL;
            let _ = writeln!(self.out, "BT /F{face} {SIZE} Tf {x:.1} {y:.1} Td <{s}> Tj ET");
            if look & UNDER != 0 {
                let _ = writeln!(self.out, "{x:.1} {:.1} {wide:.1} 0.6 re f", y - 2.0);
            }
            x += wide;
        }
    }
    fn center(&mut self, y: f32, text: &Rich) {
        self.text((W - text.len() as f32 * CELL) / 2.0, y, text);
    }
}

fn baseline(row: usize) -> f32 {
    TOP - (row + 1) as f32 * SIZE + 3.0
}

fn title(s: &Script, ink: &mut Ink) {
    let mut row = LINES / 3;
    for (key, gap) in [("title", 0), ("credit", 3), ("author", 1), ("authors", 1), ("source", 2)] {
        let lines = s.entry(key);
        row += if lines.is_empty() { 0 } else { gap };
        for l in lines {
            ink.center(baseline(row), l);
            row += 1;
        }
    }
    let low = ["notes", "copyright", "draft date", "contact"];
    let low: Vec<&[Rich]> = low.iter().map(|k| s.entry(k)).filter(|l| !l.is_empty()).collect();
    let low = low.join(&vec![]);
    for (i, l) in low.iter().enumerate() {
        ink.text(LEFT, baseline((LINES + i).saturating_sub(low.len())), l);
    }
}

fn page(n: usize, rows: &[Row], ink: &mut Ink) {
    let plain = crate::script::plain;
    if n > 1 {
        let s = plain(&format!("{n}."));
        ink.text(LEFT + (60 - s.len().min(60)) as f32 * CELL, H - 42.0, &s);
    }
    for r in rows {
        let y = baseline(r.at);
        if !r.number.is_empty() {
            let s = plain(&r.number);
            ink.text((LEFT - (s.len() + 2) as f32 * CELL).max(18.0), y, &s);
            ink.text(LEFT + 62.0 * CELL, y, &s);
        }
        ink.text(LEFT + r.x as f32 * CELL, y, &r.text);
    }
}

/// Text outside the pages, in the one encoding that covers everything.
fn info(key: &str, lines: &[Rich]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let text: Vec<String> = lines.iter().map(|l| l.iter().map(|c| c.0).collect()).collect();
    text.join(" ").encode_utf16().fold(format!("/{key} <feff"), |s, u| format!("{s}{u:04x}")) + "> "
}

#[derive(Default)]
struct File {
    bytes: Vec<u8>,
    at: Vec<usize>, // where each object starts
}

impl File {
    fn add(&mut self, dict: &str, stream: Option<&[u8]>) -> usize {
        self.at.push(self.bytes.len());
        let n = self.at.len();
        let mut put = |s: &[u8]| self.bytes.extend_from_slice(s);
        put(format!("{n} 0 obj\n").as_bytes());
        match stream {
            Some(s) => {
                put(format!("<< {dict} /Length {} >>\nstream\n", s.len()).as_bytes());
                put(s);
                put(b"\nendstream");
            }
            None => put(format!("<< {dict} >>").as_bytes()),
        }
        put(b"\nendobj\n");
        n
    }
}

/// So that copied text comes out as letters.
fn unicode(used: &BTreeMap<u16, char>) -> String {
    let mut s = "/CIDInit /ProcSet findresource begin 12 dict begin begincmap /CMapName /G def /CMapType 2 def\n\
                 1 begincodespacerange <0000> <ffff> endcodespacerange\n".to_string();
    let used: Vec<_> = used.iter().filter(|u| *u.0 != 0).collect();
    for some in used.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", some.len());
        for (g, c) in some {
            let units: String = c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("{u:04x}")).collect();
            let _ = writeln!(s, "<{g:04x}> <{units}>");
        }
        s += "endbfchar\n";
    }
    s + "endcmap end end\n"
}

/// The PDF, its number of pages without the title page, and how many
/// characters no font had.
pub fn pdf(s: &Script) -> (Vec<u8>, usize, usize) {
    let all = pages(s);
    let text = all.iter().flatten().map(|r| &r.text).chain(s.title.iter().flat_map(|t| &t.1));
    let plex = text.flatten().any(|c| courier(c.0).is_none() && plex_glyph(0, c.0) != 0);
    let mut ink = Ink { plex: plex.then(Default::default), missing: 0, out: String::new() };
    let mut sheets = vec![];
    title(s, &mut ink);
    if !ink.out.is_empty() {
        sheets.push(std::mem::take(&mut ink.out));
    }
    for (i, rows) in all.iter().enumerate() {
        page(i + 1, rows, &mut ink);
        sheets.push(std::mem::take(&mut ink.out));
    }

    let mut f = File { bytes: b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec(), at: vec![] };
    let mut fonts = String::new();
    let names = ["", "-Bold", "-Oblique", "-BoldOblique"];
    for (i, name) in names.iter().enumerate() {
        let id = match &ink.plex {
            None => f.add(
                &format!("/Type /Font /Subtype /Type1 /BaseFont /Courier{name} /Encoding /WinAnsiEncoding"),
                None,
            ),
            Some(used) if used[i].is_empty() => continue,
            Some(used) => {
                let name = format!("IBMPlexMono{}", ["", "-Bold", "-Italic", "-BoldItalic"][i]);
                let (up, down, cap) = plex_metrics(i);
                let file = f.add(&format!("/Length1 {}", PLEX[i].len()), Some(PLEX[i]));
                let about = f.add(
                    &format!(
                        "/Type /FontDescriptor /FontName /{name} /Flags {} /FontBBox [-600 {down} 1200 {up}] \
                         /ItalicAngle {} /Ascent {up} /Descent {down} /CapHeight {cap} /StemV {} /FontFile2 {file} 0 R",
                        if i & 2 == 0 { 5 } else { 69 },
                        if i & 2 == 0 { 0 } else { -10 },
                        if i & 1 == 0 { 80 } else { 140 },
                    ),
                    None,
                );
                let map = f.add("", Some(unicode(&used[i]).as_bytes()));
                f.add(
                    &format!(
                        "/Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /ToUnicode {map} 0 R \
                         /DescendantFonts [<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /DW 600 \
                         /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
                         /CIDToGIDMap /Identity /FontDescriptor {about} 0 R >>]"
                    ),
                    None,
                )
            }
        };
        let _ = write!(fonts, "/F{i} {id} 0 R ");
    }
    // each page is two objects, then comes their parent
    let parent = f.at.len() + sheets.len() * 2 + 1;
    let mut kids = String::new();
    for sheet in &sheets {
        let content = f.add("", Some(sheet.as_bytes()));
        let id = f.add(&format!("/Type /Page /Parent {parent} 0 R /Contents {content} 0 R"), None);
        let _ = write!(kids, "{id} 0 R ");
    }
    f.add(
        &format!(
            "/Type /Pages /Count {} /MediaBox [0 0 {W} {H}] /Resources << /Font << {fonts}>> >> /Kids [{kids}]",
            sheets.len()
        ),
        None,
    );
    let root = f.add(&format!("/Type /Catalog /Pages {parent} 0 R"), None);
    let author = [s.entry("author"), s.entry("authors")].concat();
    let about = f.add(&(info("Title", s.entry("title")) + &info("Author", &author) + PRODUCER), None);
    let (n, xref) = (f.at.len() + 1, f.bytes.len());
    let mut end = format!("xref\n0 {n}\n0000000000 65535 f \n");
    for at in &f.at {
        let _ = writeln!(end, "{at:010} 00000 n ");
    }
    let _ = write!(end, "trailer\n<< /Size {n} /Root {root} 0 R /Info {about} 0 R >>\nstartxref\n{xref}\n%%EOF\n");
    f.bytes.extend_from_slice(end.as_bytes());
    (f.bytes, all.len(), ink.missing)
}
