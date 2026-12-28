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
    faces: [Face; 3],
    spare: Option<[Face; 3]>,
    scale: RefCell<ScaleContext>,
}

impl Fonts {
    pub fn built_in() -> Fonts {
        Fonts { faces: plex(), spare: None, scale: RefCell::new(ScaleContext::new()) }
    }

    pub fn load(name: &str) -> Result<Fonts, String> {
        if name.is_empty() || name.eq_ignore_ascii_case(BUILT_IN) {
            return Ok(Fonts::built_in());
        }
        let mut all = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        if all.family_id(name).is_none() {
            return Err(format!("no font called {name}"));
        }
        let mut cache = SourceCache::default();
        let mut face = |style, weight| {
            let mut q = all.query(&mut cache);
            q.set_families([QueryFamily::Named(name)]);
            q.set_attributes(Attributes { width: FontWidth::NORMAL, style, weight });
            let mut found = None;
            q.matches_with(|f| {
                let vars = f.synthesis.variation_settings().iter();
                let vars = vars.map(|&(t, v)| (u32::from_be_bytes(t.into_bytes()), v)).collect();
                found = Face::new(Data::Shared(f.blob.clone()), f.index as usize, vars);
                if found.is_some() { QueryStatus::Stop } else { QueryStatus::Continue }
            });
            found.ok_or_else(|| format!("cannot read the font {name}"))
        };
        let faces = [
            face(FontStyle::Normal, FontWeight::NORMAL)?,
            face(FontStyle::Normal, FontWeight::BOLD)?,
            face(FontStyle::Italic, FontWeight::NORMAL)?,
        ];
        let width = faces[0].advance('0');
        let even = |f: &Face| "iMW.0a".chars().all(|c| (f.advance(c) - width).abs() < 0.005);
        if width <= 0.0 || !faces.iter().all(even) {
            return Err(format!("{name} is not monospaced"));
        }
        Ok(Fonts { faces, spare: Some(plex()), scale: RefCell::new(ScaleContext::new()) })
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

fn plex() -> [Face; 3] {
    let face = |b| Face::new(Data::Static(b), 0, vec![]).expect("built-in font");
    [
        face(include_bytes!("../fonts/IBMPlexMono-Regular.ttf")),
        face(include_bytes!("../fonts/IBMPlexMono-Bold.ttf")),
        face(include_bytes!("../fonts/IBMPlexMono-Italic.ttf")),
    ]
}
