//! Fonts built into the binary, read with skrifa, and drawing text as glyph outlines.
//!
//! Text is drawn as paths, one glyph per character, on the monospace grid. Code lines can be
//! shaped with `calt` and `liga` (see `shape`), which joins `=>` and `===` in the fonts that
//! have such ligatures. Those fonts keep one glyph per cell, so the grid stays valid.

use skrifa::instance::{LocationRef, Size};
use skrifa::metrics::GlyphMetrics;
use skrifa::outline::{DrawSettings, OutlinePen};
use rustybuzz::ttf_parser::Tag;
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider, OutlineGlyphCollection};
use std::fmt::Write;
use std::sync::LazyLock;

/// A parsed font, read in font units and scaled by hand.
pub struct Face {
    font: FontRef<'static>,
    outlines: OutlineGlyphCollection<'static>,
    widths: GlyphMetrics<'static>,
    upem: f32,
    /// Set only when the font has `calt` or `liga`, so other fonts skip shaping.
    shaper: Option<rustybuzz::Face<'static>>,
}

impl Face {
    fn parse(data: &'static [u8]) -> Self {
        let font = FontRef::new(data).expect("built-in font parses");
        Face {
            outlines: font.outline_glyphs(),
            widths: font.glyph_metrics(Size::unscaled(), LocationRef::default()),
            upem: font.metrics(Size::unscaled(), LocationRef::default()).units_per_em as f32,
            shaper: has_ligatures(&font).then(|| rustybuzz::Face::from_slice(data, 0)).flatten(),
            font,
        }
    }

    fn glyph(&self, c: char) -> GlyphId {
        self.font.charmap().map(c).unwrap_or(GlyphId::NOTDEF)
    }
}

fn has_ligatures(font: &FontRef) -> bool {
    let Ok(features) = font.gsub().and_then(|g| g.feature_list()) else { return false };
    features.feature_records().iter().any(|r| matches!(r.feature_tag().into_bytes(), [b'c', b'a', b'l', b't'] | [b'l', b'i', b'g', b'a']))
}

pub struct Font {
    pub id: &'static str,
    regular: &'static [u8],
    bold: &'static [u8],
}

macro_rules! font {
    ($id:literal) => {
        Font {
            id: $id,
            regular: include_bytes!(concat!("../fonts/", $id, "-400.ttf")),
            bold: include_bytes!(concat!("../fonts/", $id, "-700.ttf")),
        }
    };
}

/// ray.so's font list, minus Söhne Mono, which is commercial.
pub static FONTS: [Font; 9] = [
    font!("jetbrains-mono"),
    font!("geist-mono"),
    font!("ibm-plex-mono"),
    font!("fira-code"),
    font!("roboto-mono"),
    font!("commit-mono"),
    font!("space-mono"),
    font!("source-code-pro"),
    font!("google-sans-code"),
];

pub static INTER: LazyLock<Face> = LazyLock::new(|| Face::parse(include_bytes!("../fonts/inter-500.ttf")));

pub fn find(id: &str) -> Option<&'static Font> {
    FONTS.iter().find(|f| f.id == id)
}

impl Font {
    pub fn face(&self, bold: bool) -> Face {
        Face::parse(if bold { self.bold } else { self.regular })
    }
}

/// Font-unit metrics scaled to a pixel size.
pub struct Metrics {
    pub ascent: f32,
    pub descent: f32,
    pub cap_height: f32,
}

pub fn metrics(face: &Face, size: f32) -> Metrics {
    let m = face.font.metrics(Size::new(size), LocationRef::default());
    Metrics { ascent: m.ascent, descent: m.descent, cap_height: m.cap_height.unwrap_or(m.ascent * 0.7) }
}

pub fn advance(face: &Face, c: char, size: f32) -> f32 {
    face.widths.advance_width(face.glyph(c)).unwrap_or(face.upem / 2.0) * size / face.upem
}

/// Width of `text` laid out glyph by glyph with `spacing` after each.
pub fn width(face: &Face, text: &str, size: f32, spacing: f32) -> f32 {
    text.chars().map(|c| advance(face, c, size) + spacing).sum()
}

/// Appends the outline of `c` at (`x`, `baseline`) to `d`. A missing glyph draws the font's
/// .notdef box, so it shows instead of vanishing.
pub fn glyph(d: &mut String, face: &Face, c: char, x: f32, baseline: f32, size: f32) {
    glyph_id(d, face, face.glyph(c), x, baseline, size);
}

/// Appends the outline of glyph `id` at (`x`, `baseline`) to `d`.
pub fn glyph_id(d: &mut String, face: &Face, id: GlyphId, x: f32, baseline: f32, size: f32) {
    if let Some(g) = face.outlines.get(id) {
        let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
        let _ = g.draw(settings, &mut Path { d, x, y: baseline, scale: size / face.upem });
    }
}

/// Shapes `chars` (one code line) with `calt` and `liga`. Returns each glyph with the index of the
/// first character it covers, so a ligature glyph sits at its first cell and the cells it
/// replaces get no glyph. A font without those features gets one glyph per character.
pub fn shape(face: &Face, chars: &[char]) -> Vec<(usize, GlyphId)> {
    let Some(shaper) = &face.shaper else { return chars.iter().enumerate().map(|(i, &c)| (i, face.glyph(c))).collect() };
    let mut buf = rustybuzz::UnicodeBuffer::new();
    for (i, &c) in chars.iter().enumerate() {
        buf.add(c, i as u32);
    }
    buf.set_direction(rustybuzz::Direction::LeftToRight);
    let features = [rustybuzz::Feature::new(Tag::from_bytes(b"calt"), 1, ..), rustybuzz::Feature::new(Tag::from_bytes(b"liga"), 1, ..)];
    let out = rustybuzz::shape(shaper, &features, buf);
    out.glyph_infos().iter().map(|g| (g.cluster as usize, GlyphId::new(g.glyph_id))).collect()
}

/// Appends `text` starting at `x`, each glyph advancing by its own width plus `spacing`.
pub fn text(d: &mut String, face: &Face, text: &str, mut x: f32, baseline: f32, size: f32, spacing: f32) {
    for c in text.chars() {
        glyph(d, face, c, x, baseline, size);
        x += advance(face, c, size) + spacing;
    }
}

struct Path<'a> {
    d: &'a mut String,
    x: f32,
    y: f32,
    scale: f32,
}

impl Path<'_> {
    fn pt(&mut self, x: f32, y: f32) {
        push_hundredths(self.d, self.x + x * self.scale);
        push_hundredths(self.d, self.y - y * self.scale);
    }
}

/// Appends `v` with two decimals and a space, as `{:.2} ` does but without its
/// exact-digits work: a page has tens of thousands of these.
fn push_hundredths(d: &mut String, v: f32) {
    let n = (v as f64 * 100.0).round_ties_even() as i64;
    let _ = write!(d, "{}{}.{:02} ", if n < 0 { "-" } else { "" }, n.unsigned_abs() / 100, n.unsigned_abs() % 100);
}

impl OutlinePen for Path<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.d.push('M');
        self.pt(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.d.push('L');
        self.pt(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.d.push('Q');
        self.pt(x1, y1);
        self.pt(x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.d.push('C');
        self.pt(x1, y1);
        self.pt(x2, y2);
        self.pt(x, y);
    }
    fn close(&mut self) {
        self.d.push('Z');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hundredths_read_as_two_decimals() {
        for i in -40_000..40_000 {
            let v = i as f32 * 0.037;
            let mut d = String::new();
            push_hundredths(&mut d, v);
            assert_eq!(d.trim_end().parse::<f32>().unwrap(), format!("{v:.2}").parse::<f32>().unwrap(), "{v}");
        }
    }
}
