//! Finding fonts and drawing glyphs. IBM Plex Mono is built in, and also fills
//! in for characters another font lacks.
use fontique::{Attributes, Blob, Collection, CollectionOptions, FontStyle, FontWeight, FontWidth};
use fontique::{QueryFamily, QueryStatus, SourceCache};
use std::cell::RefCell;
use swash::scale::{Render, ScaleContext, Source};
use swash::zeno::Format;
use swash::{CacheKey, FontRef};

pub const BUILT_IN: &str = "IBM Plex Mono";
pub const REGULAR: usize = 0;
pub const BOLD: usize = 1;
pub const ITALIC: usize = 2;
pub const BOLD_ITALIC: usize = 3;

enum Data {
    Static(&'static [u8]),
    Shared(Blob<u8>),
}

struct Face {
    data: Data,
    offset: u32,
    key: CacheKey,
    vars: Vec<(swash::Tag, f32)>,
}

impl Face {
    fn new(data: Data, index: usize, vars: Vec<(swash::Tag, f32)>) -> Option<Face> {
        let bytes = match &data {
            Data::Static(b) => b,
            Data::Shared(b) => b.as_ref(),
        };
        let f = FontRef::from_index(bytes, index)?;
        let (offset, key) = (f.offset, f.key);
        Some(Face { data, offset, key, vars })
    }
    fn font(&self) -> FontRef<'_> {
        let data = match &self.data {
            Data::Static(b) => b,
            Data::Shared(b) => b.as_ref(),
        };
        FontRef { data, offset: self.offset, key: self.key }
    }
    /// Width of a character in ems.
    fn advance(&self, c: char) -> f32 {
        let f = self.font();
        let m = f.glyph_metrics(&[]);
        m.advance_width(f.charmap().map(c)) / m.units_per_em().max(1) as f32
    }
    /// Has letters, and all of them this wide.
    fn is_even(&self, width: f32) -> bool {
        let map = self.font().charmap();
        width > 0.0 && "iMW.0a".chars().all(|c| map.map(c) != 0 && (self.advance(c) - width).abs() < 0.005)
    }
}

#[derive(Default)]
pub struct Glyph {
    pub w: usize,
    pub h: usize,
    pub x: i32,
    pub y: i32, // top, relative to the baseline
    pub ink: Vec<u8>,
}

pub struct Fonts {
    faces: [Face; 4],
    spare: Option<[Face; 4]>,
    scale: RefCell<ScaleContext>,
}

impl Fonts {
    pub fn built_in() -> Fonts {
        Fonts { faces: plex(), spare: None, scale: RefCell::new(ScaleContext::new()) }
    }

    pub fn width(&self, px: f32) -> f32 {
        self.faces[0].advance('0') * px
    }

    pub fn draw(&self, c: char, face: usize, px: f32) -> Glyph {
        let mut f = &self.faces[face];
        if let (0, Some(spare)) = (f.font().charmap().map(c), &self.spare) {
            f = &spare[face];
        }
        let font = f.font();
        let mut ctx = self.scale.borrow_mut();
        let vars = f.vars.iter().map(|&(tag, value)| swash::Setting { tag, value });
        let mut scaler = ctx.builder(font).size(px).variations(vars).build();
        let id = font.charmap().map(c);
        let Some(i) = Render::new(&[Source::Outline]).format(Format::Alpha).render(&mut scaler, id) else {
            return Glyph::default();
        };
        let p = i.placement;
        Glyph { w: p.width as usize, h: p.height as usize, x: p.left, y: -p.top, ink: i.data }
    }
}

/// The fonts installed on this computer.
pub struct Library {
    all: Collection,
    cache: SourceCache,
}

impl Default for Library {
    fn default() -> Self {
        let options = CollectionOptions { shared: false, system_fonts: true };
        Library { all: Collection::new(options), cache: SourceCache::default() }
    }
}

impl Library {
    fn face(&mut self, name: &str, style: FontStyle, weight: FontWeight) -> Option<Face> {
        let mut q = self.all.query(&mut self.cache);
        q.set_families([QueryFamily::Named(name)]);
        q.set_attributes(Attributes { width: FontWidth::NORMAL, style, weight });
        let mut found = None;
        q.matches_with(|f| {
            let vars = f.synthesis.variation_settings().iter();
            let vars = vars.map(|&(t, v)| (u32::from_be_bytes(t.into_bytes()), v)).collect();
            found = Face::new(Data::Shared(f.blob.clone()), f.index as usize, vars);
            if found.is_some() { QueryStatus::Stop } else { QueryStatus::Continue }
        });
        found
    }

    pub fn load(&mut self, name: &str) -> Result<Fonts, String> {
        if name.eq_ignore_ascii_case(BUILT_IN) {
            return Ok(Fonts::built_in());
        }
        if self.all.family_id(name).is_none() {
            return Err(format!("no font called {name}"));
        }
        let faces = [
            self.face(name, FontStyle::Normal, FontWeight::NORMAL),
            self.face(name, FontStyle::Normal, FontWeight::BOLD),
            self.face(name, FontStyle::Italic, FontWeight::NORMAL),
            self.face(name, FontStyle::Italic, FontWeight::BOLD),
        ];
        let [Some(a), Some(b), Some(c), Some(d)] = faces else {
            return Err(format!("cannot read the font {name}"));
        };
        let width = a.advance('0');
        if ![&a, &b, &c, &d].iter().all(|f| f.is_even(width)) {
            return Err(format!("{name} is not monospaced"));
        }
        Ok(Fonts { faces: [a, b, c, d], spare: Some(plex()), scale: RefCell::new(ScaleContext::new()) })
    }

    /// Fonts that would work, built-in first.
    pub fn monospaced(&mut self) -> Vec<String> {
        let mut names: Vec<String> = self.all.family_names().map(String::from).collect();
        names.retain(|n| {
            !n.starts_with('.') && n != BUILT_IN && self.face(n, FontStyle::Normal, FontWeight::NORMAL)
                .is_some_and(|f| f.is_even(f.advance('0')))
        });
        names.sort_by_key(|n| n.to_lowercase());
        names.insert(0, BUILT_IN.into());
        self.cache.prune(0, false);
        names
    }
}

/// The files of the built-in font, by face.
pub const PLEX: [&[u8]; 4] = [
    include_bytes!("../fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Bold.ttf"),
    include_bytes!("../fonts/IBMPlexMono-Italic.ttf"),
    include_bytes!("../fonts/IBMPlexMono-BoldItalic.ttf"),
];

fn plex() -> [Face; 4] {
    PLEX.map(|b| Face::new(Data::Static(b), 0, vec![]).expect("built-in font"))
}

/// Glyph number of a character in the built-in font, 0 if it has none.
pub fn plex_glyph(face: usize, c: char) -> u16 {
    FontRef::from_index(PLEX[face], 0).map_or(0, |f| f.charmap().map(c))
}

/// Ascent, descent and capital height, in thousandths of the size.
pub fn plex_metrics(face: usize) -> (i32, i32, i32) {
    let Some(f) = FontRef::from_index(PLEX[face], 0) else { return (1000, -250, 700) };
    let m = f.metrics(&[]).scale(1000.0);
    (m.ascent as i32, -m.descent as i32, m.cap_height as i32)
}
