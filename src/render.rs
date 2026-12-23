//! Lays out a ray.so-style window as SVG and rasterizes it with resvg.
//! Sizes follow ray.so's CSS: 15px code on a 22.5px line, an 18px-radius window, 14px controls.

use crate::backdrop::{self, Rect};
use crate::color::{self, Rgba};
use crate::fonts::{self, Font};
use crate::frames::{self, Background};
use crate::looks;
use crate::theme::{Frame, Theme};
use resvg::tiny_skia::{Pixmap, Transform};
use std::fmt::Write;
use std::sync::LazyLock;
use syntect::easy::HighlightLines;
use syntect::highlighting::FontStyle;
use syntect::parsing::{SyntaxReference, SyntaxSet};
use syntect::util::LinesWithEndings;

pub const PADDINGS: [u32; 4] = [16, 32, 64, 128];
const LETTER_SPACING: f32 = 0.1;
/// The Brick knot, from www/public/brand/logo.svg (viewBox 0 0 1254 1254).
const LOGO: [&str; 2] = [
    "M870 412 L869 697 L739 771 L916 877 L1071 788 L1070 527 Z",
    "M626 150 L183 403 L183 722 L372 846 L372 514 L626 371 L627 505 L410 629 L410 842 L783 1073 L920 995 L919 902 L470 633 L630 540 L830 658 L830 266 Z",
];

pub static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

pub struct Options<'a> {
    pub code: &'a str,
    pub syntax: &'a SyntaxReference,
    pub theme: &'a Theme,
    pub dark: Option<bool>,
    pub title: Option<&'a str>,
    pub padding: u32,
    pub background: bool,
    pub line_numbers: Option<bool>,
    pub highlight: &'a [(usize, usize)],
    pub font: Option<&'a str>,
    pub scale: f32,
    pub ligatures: bool,
}

/// Finds a language by name or extension, as Shiki's ids do (`ts`, `tsx`, `bash`, `rust`).
pub fn syntax(lang: &str) -> Option<&'static SyntaxReference> {
    let lang = lang.to_ascii_lowercase();
    SYNTAXES
        .find_syntax_by_token(&lang)
        .or_else(|| SYNTAXES.syntaxes().iter().find(|s| s.name.eq_ignore_ascii_case(&lang)))
}

/// Parses "2,5-7" into inclusive 1-based ranges. Ranges stay ranges, so "1-999999999" costs nothing.
pub fn parse_ranges(spec: &str) -> Result<Vec<(usize, usize)>, String> {
    spec.split(',')
        .map(|part| {
            let (a, b) = part.split_once('-').unwrap_or((part, part));
            match (a.trim().parse::<usize>(), b.trim().parse::<usize>()) {
                (Ok(a), Ok(b)) if a >= 1 && b >= a => Ok((a, b)),
                _ => Err(format!("bad line range \"{part}\"")),
            }
        })
        .collect()
}

/// A laid-out image: SVG for what goes under and over the window's shadows, which `png` paints itself.
pub struct Drawing {
    under: String,
    over: String,
    w: f32,
    h: f32,
    window: Rect,
    look: frames::Look,
}

pub fn svg(o: &Options) -> Result<Drawing, String> {
    let theme = o.theme;
    let dark = theme.is_dark(o.dark);
    let fg = theme.foreground(dark);
    let look = frames::look(theme, dark)?;
    let st = &look.style;
    // Themes may name a font that isn't built in (Söhne Mono is commercial).
    let font: &Font = o.font.or(theme.font.as_deref()).and_then(fonts::find).unwrap_or(&fonts::FONTS[0]);
    let (regular, bold) = (font.face(false), font.face(true));
    let size = st.font_size;
    let m = fonts::metrics(&regular, size);
    let adv = fonts::advance(&regular, '0', size) + LETTER_SPACING;
    let p = o.padding as f32;

    let code = o.code.replace('\t', "  ");
    let code = code.trim_end();
    let syn = theme.syntect(dark);
    let mut hl = HighlightLines::new(o.syntax, &syn);
    let mut lines = Vec::new();
    for line in LinesWithEndings::from(code) {
        lines.push(hl.highlight_line(line, &SYNTAXES).map_err(|e| format!("highlighting failed: {e}"))?);
    }
    if lines.is_empty() {
        lines.push(vec![]);
    }

    // shortcut: every character takes one cell, so CJK and emoji overlap; measure wide chars if that matters.
    let cols = code.lines().map(|l| l.chars().count()).max().unwrap_or(0);
    let digits = lines.len().to_string().len();
    let gutter = if o.line_numbers.unwrap_or(theme.line_numbers) { digits as f32 * adv + 20.0 } else { 0.0 };
    let title_face = if st.title_mono { &regular } else { &*fonts::INTER };
    let title = o.title.filter(|_| st.show_title && st.bar > 0.0);
    let title_w = title.map_or(0.0, |t| fonts::width(title_face, t, st.title_size, st.title_spacing));
    let label = st.label.as_ref().map(|l| {
        let face = l.font.and_then(fonts::find).map(|f| f.face(false));
        let w = fonts::width(face.as_ref().unwrap_or(&fonts::INTER), &o.syntax.name, l.size, 0.0);
        (l, face, w)
    });
    // Room right of the title: the label and its inset after a 12px gap, as ray.so's flex header leaves.
    let right = label.as_ref().map_or(14.0, |(l, _, w)| 12.0 + w + l.inset);
    let title_room = match st.title_x {
        Some(x) => x + title_w + right,
        None => (2.0 * 92.0 + title_w).max(title_w + 2.0 * right),
    };
    let win_w = (2.0 * st.pad_x + (gutter + cols as f32 * adv).max(28.0 * adv)).max(title_room);
    let win_h = st.bar + st.pad_top + lines.len() as f32 * st.line + st.pad_bottom;
    // The page ends on a whole pixel, with the window taking up the rest: a background that covers
    // only part of the last row or column would leave it see-through. A hundredth of a pixel over is
    // rounding noise, not a reason for one more. As pageSize() in web/src/plaq/page.ts.
    let snap = |v: f32| (v * o.scale - 0.01).ceil() / o.scale;
    let (w, h) = (snap(win_w + 2.0 * p), snap(win_h + 2.0 * p));
    let (win_w, win_h) = (w - 2.0 * p, h - 2.0 * p);
    let (wx, wy) = (p, p);
    let r = st.radius;

    let open = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#);
    let mut s = open.clone();

    let cy = wy + st.bar_cy;
    let title = title.map(|text| frames::Title {
        text,
        x: st.title_x.map_or(wx + (win_w - title_w) / 2.0, |x| wx + x),
        baseline: cy + fonts::metrics(title_face, st.title_size).cap_height / 2.0,
        w: title_w,
        size: st.title_size,
    });
    let geom = frames::Geom { title, dark, background: o.background, w, h, padding: p, wx, wy, win_w, win_h };
    let (under, over) = (looks::draw(&look.under, &geom, "u"), looks::draw(&look.over, &geom, "o"));

    if o.background {
        s.push_str("<defs>");
        match look.background {
            Background::Gradient => {
                let from = color::parse(&theme.background.from).ok_or("bad theme background")?;
                let to = color::parse(&theme.background.to).ok_or("bad theme background")?;
                // CSS linear-gradient(140deg): the line runs at 140° from "to top", long enough to reach the corners.
                let (sin, cos) = 140f32.to_radians().sin_cos();
                let half = (w * sin.abs() + h * cos.abs()) / 2.0;
                let (cx, cy, dx, dy) = (w / 2.0, h / 2.0, sin * half, -cos * half);
                let _ = write!(
                    s,
                    r#"<linearGradient id="bg" gradientUnits="userSpaceOnUse" x1="{}" y1="{}" x2="{}" y2="{}"><stop offset="0" {}/><stop offset="1" {}/></linearGradient>"#,
                    cx - dx, cy - dy, cx + dx, cy + dy, from.stop(), to.stop()
                );
            }
            Background::Dither | Background::Solid(_) | Background::Custom => {}
        }
        s.push_str("</defs>");
        match look.background {
            Background::Gradient => {
                let _ = write!(s, r#"<rect width="{w}" height="{h}" fill="url(#bg)"/>"#);
            }
            Background::Solid(c) => {
                let _ = write!(s, r#"<rect width="{w}" height="{h}" {}/>"#, c.fill());
            }
            Background::Dither | Background::Custom => {}
        }
    }
    s.push_str(&under);
    s.push_str("</svg>");
    let under = std::mem::replace(&mut s, open);
    let _ = write!(s, r#"<rect x="{wx}" y="{wy}" width="{win_w}" height="{win_h}" rx="{r}" {}/>"#, st.window.fill());
    for (out, width, c) in &st.rings {
        let _ = write!(
            s,
            r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}" fill="none" stroke-width="{width}" {}/>"#,
            wx - out, wy - out, win_w + 2.0 * out, win_h + 2.0 * out, (r + out).max(0.0), c.stroke()
        );
    }
    if let Some(c) = st.bar_rule {
        let _ = write!(s, r#"<rect x="{wx}" y="{}" width="{win_w}" height="1" {}/>"#, wy + st.bar - 1.0, c.fill());
    }

    for i in 0..if st.dot_r > 0.0 { 3 } else { 0 } {
        let _ = write!(s, r#"<circle cx="{}" cy="{cy}" r="{}" {}/>"#, wx + st.dot_x + i as f32 * st.dot_step, st.dot_r, st.dot_color.fill());
    }
    if let Some(t) = &geom.title {
        let mut d = String::new();
        fonts::text(&mut d, title_face, t.text, t.x, t.baseline, t.size, st.title_spacing);
        let _ = write!(s, r#"<path d="{d}" {}/>"#, st.title_color.fill());
    }
    if let Some((l, face, lw)) = &label {
        let face = face.as_ref().unwrap_or(&fonts::INTER);
        let mut d = String::new();
        let baseline = wy + l.cy + fonts::metrics(face, l.size).cap_height / 2.0;
        fonts::text(&mut d, face, &o.syntax.name, wx + win_w - l.inset - lw, baseline, l.size, 0.0);
        let _ = write!(s, r#"<path d="{d}" {}/>"#, l.color.fill());
    }

    let code_x = wx + st.pad_x + gutter;
    for (i, tokens) in lines.iter().enumerate() {
        let top = wy + st.bar + st.pad_top + i as f32 * st.line;
        let baseline = top + (st.line - (m.ascent - m.descent)) / 2.0 + m.ascent;
        let highlighted = o.highlight.iter().any(|&(a, b)| (a..=b).contains(&(i + 1)));
        if highlighted {
            let _ = write!(s, r#"<rect x="{wx}" y="{top}" width="{win_w}" height="{}" {}/>"#, st.line, st.highlight_bg.fill());
            let _ = write!(s, r#"<rect x="{wx}" y="{top}" width="2" height="{}" {}/>"#, st.line, st.highlight_bar.fill());
        }
        let dim = st.dim_others.filter(|_| !highlighted && !o.highlight.is_empty());
        if let Some(a) = dim {
            let _ = write!(s, r#"<g opacity="{a}">"#);
        }
        if gutter > 0.0 {
            let n = (i + 1).to_string();
            let mut d = String::new();
            fonts::text(&mut d, &regular, &n, code_x - 20.0 - n.len() as f32 * adv, baseline, size, LETTER_SPACING);
            let _ = write!(s, r#"<path d="{d}" {}/>"#, st.line_number.unwrap_or(Rgba { a: fg.a * 0.35, ..fg }).fill());
        }
        let mut col = 0;
        if o.ligatures {
            // Shape the whole line, so a ligature may span tokens; each cell keeps its own token's color and face.
            let mut chars = Vec::new();
            let mut token = Vec::new();
            for (t, (_, text)) in tokens.iter().enumerate() {
                for c in text.trim_end_matches(['\n', '\r']).chars() {
                    chars.push(c);
                    token.push(t);
                }
            }
            let bold_of = |t: usize| tokens[t].0.font_style.contains(FontStyle::BOLD);
            let shaped = |face| fonts::shape(face, &chars);
            let (reg, bol) = (shaped(&regular), if token.iter().any(|&t| bold_of(t)) { shaped(&bold) } else { vec![] });
            let mut paths = vec![String::new(); tokens.len()];
            for (face, glyphs, want) in [(&regular, &reg, false), (&bold, &bol, true)] {
                for &(i, id) in glyphs {
                    if bold_of(token[i]) == want && !chars[i].is_whitespace() {
                        fonts::glyph_id(&mut paths[token[i]], face, id, code_x + i as f32 * adv, baseline, size);
                    }
                }
            }
            for ((style, _), d) in tokens.iter().zip(paths) {
                if !d.is_empty() {
                    let c = style.foreground;
                    let _ = write!(s, r#"<path d="{d}" {}/>"#, Rgba::hex(c.r, c.g, c.b, c.a as f32 / 255.0).fill());
                }
            }
        } else {
            for (style, text) in tokens {
                let face = if style.font_style.contains(FontStyle::BOLD) { &bold } else { &regular };
                let mut d = String::new();
                for c in text.trim_end_matches(['\n', '\r']).chars() {
                    if !c.is_whitespace() {
                        fonts::glyph(&mut d, face, c, code_x + col as f32 * adv, baseline, size);
                    }
                    col += 1;
                }
                if !d.is_empty() {
                    let c = style.foreground;
                    let _ = write!(s, r#"<path d="{d}" {}/>"#, Rgba::hex(c.r, c.g, c.b, c.a as f32 / 255.0).fill());
                }
            }
        }
        if dim.is_some() {
            s.push_str("</g>");
        }
    }

    s.push_str(&over);

    if o.background && theme.watermark && o.padding >= 32 {
        // The mark sits on the background: the Brick theme's follows its mode, the others' are fixed.
        let mark = if theme.frame == Frame::Brick {
            Rgba { a: 0.85, ..fg }
        } else if theme.prefers.as_deref() == Some("light") {
            Rgba::hex(0x17, 0x17, 0x16, 0.85)
        } else {
            Rgba::hex(255, 255, 255, 0.85)
        };
        let size = (p * 0.4).min(22.0);
        let text_size = size * 0.62;
        let text_w = fonts::width(&fonts::INTER, "brickkit.dev", text_size, 0.0);
        let center = h - p / 2.0;
        let text_x = w - p - text_w;
        let logo_x = text_x - 8.0 - size;
        let k = size / 1254.0;
        let _ = write!(s, r#"<g transform="translate({logo_x} {}) scale({k})" {}>"#, center - size / 2.0, mark.fill());
        for d in LOGO {
            let _ = write!(s, r#"<path d="{d}"/>"#);
        }
        let mut d = String::new();
        let im = fonts::metrics(&fonts::INTER, text_size);
        fonts::text(&mut d, &fonts::INTER, "brickkit.dev", text_x, center + im.cap_height / 2.0, text_size, 0.0);
        let _ = write!(s, r#"</g><path d="{d}" {}/>"#, mark.fill());
    }

    s.push_str("</svg>");
    let window = Rect { x: wx, y: wy, w: win_w, h: win_h, r };
    Ok(Drawing { under, over: s, w, h, window, look })
}

pub fn png(o: &Options) -> Result<Vec<u8>, String> {
    let d = svg(o)?;
    let (pw, ph) = ((d.w * o.scale).round() as u32, (d.h * o.scale).round() as u32);
    let mut pixmap = Pixmap::new(pw, ph).ok_or("image too large")?;
    if o.background && matches!(d.look.background, Background::Dither) {
        let dark = o.theme.is_dark(o.dark);
        let bg = o.theme.color(dark, "--brick-background").unwrap_or(o.theme.foreground(dark));
        let accent = o.theme.color(dark, "--brick-dither").or(o.theme.color(dark, "--brick-accent")).unwrap_or(o.theme.foreground(dark));
        backdrop::dither(&mut pixmap, bg, accent, o.scale);
    }
    paint(&mut pixmap, &d.under, o.scale)?;
    let st = &d.look.style;
    if o.background || st.shadows_without_background {
        let k = o.scale;
        let Rect { x, y, w, h, r } = d.window;
        let window = Rect { x: x * k, y: y * k, w: w * k, h: h * k, r: r * k };
        for &(dy, blur, spread, color) in &st.shadows {
            let shape = Rect { x: (x - spread) * k, y: (y + dy - spread) * k, w: (w + 2.0 * spread) * k, h: (h + 2.0 * spread) * k, r: r * k };
            backdrop::shadow(&mut pixmap, window, shape, blur / 2.0 * k, color);
        }
    }
    paint(&mut pixmap, &d.over, o.scale)?;
    encode(&pixmap).map_err(|e| format!("png: {e}"))
}

fn paint(pixmap: &mut Pixmap, svg: &str, scale: f32) -> Result<(), String> {
    let tree = resvg::usvg::Tree::from_str(svg, &Default::default(), &Default::default()).map_err(|e| format!("svg: {e}"))?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(())
}

/// An opaque image goes out as RGB, a quarter less for the compressor to read. These images are flat
/// colors and repeated glyphs, which deflate finds better in unfiltered rows.
fn encode(pixmap: &Pixmap) -> Result<Vec<u8>, png::EncodingError> {
    if pixmap.pixels().iter().any(|p| p.alpha() < 255) {
        return pixmap.encode_png();
    }
    let mut rgb = vec![0; pixmap.pixels().len() * 3];
    for (to, from) in rgb.chunks_exact_mut(3).zip(pixmap.data().chunks_exact(4)) {
        to.copy_from_slice(&from[..3]);
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, pixmap.width(), pixmap.height());
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_filter(png::Filter::NoFilter);
    e.set_deflate_compression(png::DeflateCompression::Level(4));
    e.write_header()?.write_image_data(&rgb)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    const CODE: &str = "const a = 1;\nif (a === 1) console.log(\"ok\");";
    const PNG: [u8; 4] = [0x89, b'P', b'N', b'G'];

    fn opts(theme: &'static Theme) -> Options<'static> {
        Options {
            code: CODE,
            syntax: syntax("ts").unwrap(),
            theme,
            dark: None,
            title: Some("a.ts"),
            padding: 64,
            background: true,
            line_numbers: None,
            highlight: &[(2, 2)],
            font: None,
            scale: 1.0,
            ligatures: true,
        }
    }

    #[test]
    fn every_theme_renders_in_both_modes() {
        for theme in THEMES.iter() {
            for dark in [true, false] {
                let png = png(&Options { dark: Some(dark), ..opts(theme) }).unwrap();
                assert_eq!(png[..4], PNG, "{}", theme.id);
            }
        }
    }

    #[test]
    fn a_background_reaches_the_last_pixel() {
        for theme in THEMES.iter() {
            for scale in [1.0, 1.5, 2.0] {
                let p = Pixmap::decode_png(&png(&Options { scale, ..opts(theme) }).unwrap()).unwrap();
                let (w, h) = (p.width(), p.height());
                let edge = (0..w).map(|x| (x, h - 1)).chain((0..h).map(|y| (w - 1, y)));
                for (x, y) in edge {
                    assert_eq!(p.pixel(x, y).unwrap().alpha(), 255, "{} at {scale}: {x},{y} of {w}x{h}", theme.id);
                }
            }
        }
    }

    #[test]
    fn every_font_renders() {
        for f in fonts::FONTS.iter() {
            let png = png(&Options { font: Some(f.id), line_numbers: Some(true), ..opts(&THEMES[0]) }).unwrap();
            assert_eq!(png[..4], PNG, "{}", f.id);
        }
    }

    #[test]
    fn code_is_colored_by_scope() {
        let Drawing { over: svg, .. } = svg(&opts(crate::theme::find("candy").unwrap())).unwrap();
        // candy dark: keyword #FF659C, string #DFD473.
        assert!(svg.contains("#ff659c"), "keyword color");
        assert!(svg.contains("#dfd473"), "string color");
    }

    #[test]
    fn brick_uses_the_docs_palette() {
        let Drawing { over: svg, .. } = svg(&opts(crate::theme::find("brick").unwrap())).unwrap();
        // Dark: keywords in the accent #DA916E, strings muted #A5A59C, the rest ink #F3F3EE.
        for c in ["#da916e", "#a5a59c", "#f3f3ee"] {
            assert!(svg.contains(c), "{c}");
        }
        assert!(!svg.contains(r#"rx="18""#), "the docs window has square corners");
    }

    const LIG: &str = "a => b !== c";

    fn lig(font: &str, ligatures: bool) -> String {
        let o = Options { code: LIG, font: Some(font), ligatures, ..opts(crate::theme::find("candy").unwrap()) };
        svg(&o).unwrap().over
    }

    #[test]
    fn ligatures_change_ligature_fonts_only() {
        for font in ["fira-code", "jetbrains-mono"] {
            assert_ne!(lig(font, true), lig(font, false), "{font}");
        }
        // No calt or liga: shaping gives the plain glyphs, so the image is the same.
        assert_eq!(lig("geist-mono", true), lig("geist-mono", false));
    }

    #[test]
    fn a_ligature_glyph_differs_from_its_characters() {
        let face = fonts::find("fira-code").unwrap().face(false);
        let joined = fonts::shape(&face, &['=', '>']);
        let (mut a, mut b) = (String::new(), String::new());
        fonts::glyph_id(&mut a, &face, joined[0].1, 0.0, 0.0, 10.0);
        fonts::glyph(&mut b, &face, '=', 0.0, 0.0, 10.0);
        assert_ne!(a, b);
        // Cells stay one per character, at their own index.
        assert_eq!(joined.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 1]);
    }

    #[test]
    fn shaped_glyphs_keep_their_token_colors() {
        // The keyword, the `===` and the string differ in color; every color of the plain render survives.
        let theme = crate::theme::find("candy").unwrap();
        let o = |ligatures| Options { code: "if (a === \"b\") {}", font: Some("fira-code"), ligatures, ..opts(theme) };
        let fills = |svg: String| {
            let mut v: Vec<String> = svg.split("<path d=\"").skip(1).filter_map(|p| p.split("fill=\"").nth(1)?.split('"').next().map(String::from)).collect();
            v.sort();
            v.dedup();
            v
        };
        let (on, off) = (fills(svg(&o(true)).unwrap().over), fills(svg(&o(false)).unwrap().over));
        assert_eq!(on, off);
        assert!(on.len() >= 3);
    }

    #[test]
    fn ranges_parse_and_refuse_bad_input() {
        assert_eq!(parse_ranges("2,5-7"), Ok(vec![(2, 2), (5, 7)]));
        assert_eq!(parse_ranges("1-999999999"), Ok(vec![(1, 999_999_999)]));
        for bad in ["0", "5-3", "x", ""] {
            assert!(parse_ranges(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn languages_resolve_by_id_and_extension() {
        for lang in ["ts", "tsx", "typescript", "js", "bash", "sh", "json", "rust", "rs", "python", "go", "sql", "yaml", "md"] {
            assert!(syntax(lang).is_some(), "{lang}");
        }
        assert!(syntax("not-a-language").is_none());
    }
}
