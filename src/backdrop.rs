//! What lies behind the window, painted straight onto the pixels: the brickkit.dev dither and the
//! box-shadows. resvg can draw both, but each costs it full-canvas layers.

use crate::color::Rgba;
use resvg::tiny_skia::{Pixmap, PremultipliedColorU8};

/// A rounded rectangle in pixels.
#[derive(Clone, Copy)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
}

impl Rect {
    /// How far the corners pull a row's ends in, at `y`.
    fn inset(&self, y: f32) -> f32 {
        let k = (self.y + self.r - y).max(y - (self.y + self.h - self.r)).clamp(0.0, self.r);
        self.r - (self.r * self.r - k * k).sqrt()
    }

    /// The share of the pixel centered at (`x`, `y`) that is inside.
    fn coverage(&self, x: f32, y: f32) -> f32 {
        let dx = (x - self.x - self.w / 2.0).abs() - self.w / 2.0 + self.r;
        let dy = (y - self.y - self.h / 2.0).abs() - self.h / 2.0 + self.r;
        let outside = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - self.r;
        (0.5 - outside).clamp(0.0, 1.0)
    }
}

/// How far each dither level goes from the page color to the accent.
const STEPS: [f32; 5] = [0.0, 0.14, 0.28, 0.46, 0.68];

/// The dither level of each cell in row `y`: `glow * g` with some noise, against a Bayer matrix.
fn dither_row(levels: &mut [u8], glow: &[f32], g: f32, y: u32) {
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let max = (STEPS.len() - 1) as f32;
    // Looked up outside the loop: with `BAYER[..]` inside it, LLVM 22 vectorizes the loop wrongly
    // (rustc 1.95, aarch64), and 12 cells in 16 get another cell's threshold.
    let thresholds = BAYER[(y & 3) as usize].map(|b| (b as f32 + 0.5) / 16.0);
    for (x, (level, gx)) in levels.iter_mut().zip(glow).enumerate() {
        let noise = ((x as u32).wrapping_mul(0x1656_67b1) ^ y.wrapping_mul(0x27d4_eb2f)) % 1024;
        let jitter = (noise as f32 / 1024.0 - 0.5) * 0.06;
        let v = (g * gx + jitter).clamp(0.0, 1.0) * max;
        *level = if v - v.floor() > thresholds[x & 3] { (v.floor() + 1.0).min(max) } else { v.floor() } as u8;
    }
}

/// The brickkit.dev hero background (www/src/components/pixel-field.tsx and heroField in
/// www/src/routes/index.tsx): a 4x4 Bayer dither of a glow, in 3px cells, from the page color
/// toward the brick accent, under the hero's fades to the page color (.brick-hero::after).
pub fn dither(pixmap: &mut Pixmap, bg: Rgba, accent: Rgba, scale: f32) {
    const CELL: f32 = 3.0;

    let (pw, ph) = (pixmap.width(), pixmap.height());
    let cell = CELL * scale;
    let (cols, rows) = ((pw as f32 / cell).ceil() as u32, (ph as f32 / cell).ceil() as u32);
    let glow: Vec<f32> = (0..cols).map(|x| 0.25 + 0.75 * (x as f32 / cols as f32).powf(1.4)).collect();
    let cell_of: Vec<u32> = (0..pw).map(|px| (px as f32 / cell) as u32).collect();
    let mut levels = vec![0u8; cols as usize];
    let mut painted = None;
    let w = pw as usize;
    let pixels = pixmap.pixels_mut();
    for py in 0..ph {
        let y = (py as f32 / cell) as u32;
        // The fades: opaque at the top edge to clear at 18%, and at the bottom from 6% to 52%.
        let t = (py as f32 + 0.5) / ph as f32;
        let (top, bottom) = (1.0 - t / 0.18, 1.0 - (1.0 - t - 0.06) / 0.46);
        let fade = 1.0 - (1.0 - top.clamp(0.0, 1.0)) * (1.0 - bottom.clamp(0.0, 1.0));
        let at = py as usize * w;
        if painted == Some((y, fade)) {
            pixels.copy_within(at - w..at, at);
            continue;
        }
        if painted.is_none_or(|(row, _)| row != y) {
            let g = (-((y as f32 / rows as f32 - 0.5) / 0.26).powi(2)).exp();
            dither_row(&mut levels, &glow, g, y);
        }
        painted = Some((y, fade));
        let mix = |a: u8, b: u8, t: f32| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        let shade = STEPS.map(|t| t * (1.0 - fade)).map(|t| {
            PremultipliedColorU8::from_rgba(mix(bg.r, accent.r, t), mix(bg.g, accent.g, t), mix(bg.b, accent.b, t), 255).expect("opaque")
        });
        for (p, &c) in pixels[at..at + w].iter_mut().zip(&cell_of) {
            *p = shade[levels[c as usize] as usize];
        }
    }
}

/// Paints `shape` blurred by a Gaussian of `sigma` pixels, everywhere but under `window`, as CSS
/// draws a box-shadow. A blur has no detail finer than its sigma, so it is worked out on a grid of
/// a third of that and read back with linear interpolation.
pub fn shadow(pixmap: &mut Pixmap, window: Rect, shape: Rect, sigma: f32, color: Rgba) {
    let (pw, ph) = (pixmap.width() as usize, pixmap.height() as usize);
    let step = ((sigma / 3.0) as usize).max(1);
    let d = step as f32;
    // One cell of margin on every side, for the interpolation at the edges.
    let (gw, gh) = (pw.div_ceil(step) + 2, ph.div_ceil(step) + 2);
    let mut grid = vec![0f32; gw * gh];
    for y in shape.y.floor().max(-d) as i32..(shape.y + shape.h).ceil().min(ph as f32 + d) as i32 {
        let y = y as f32;
        let inset = shape.inset(y + 0.5);
        let tall = ((y + 1.0).min(shape.y + shape.h) - y.max(shape.y)) / d;
        let (from, to) = ((shape.x + inset) / d + 1.0, (shape.x + shape.w - inset) / d + 1.0);
        let row = &mut grid[((y / d).floor() + 1.0) as usize * gw..][..gw];
        let first = from.max(0.0) as usize;
        for (i, c) in row.iter_mut().enumerate().take(to.ceil() as usize).skip(first) {
            *c += tall * (to.min(i as f32 + 1.0) - from.max(i as f32));
        }
    }

    // The grid's cells and the interpolation blur a little themselves: 1/12 + 1/6 of a cell squared.
    let variance = (sigma * sigma / (d * d) - 0.25).max(0.01);
    let reach = (3.0 * variance.sqrt()).ceil() as usize;
    let mut kernel: Vec<f32> = (0..=2 * reach).map(|i| (-(i as f32 - reach as f32).powi(2) / (2.0 * variance)).exp()).collect();
    let total: f32 = kernel.iter().sum();
    kernel.iter_mut().for_each(|k| *k /= total);
    let mut across = vec![0f32; gw * gh];
    for (out, row) in across.chunks_mut(gw).zip(grid.chunks(gw)) {
        for (i, k) in kernel.iter().enumerate() {
            // out[x] += k * row[x + i - reach]
            let (skip_out, skip_in) = (reach.saturating_sub(i), i.saturating_sub(reach));
            for (o, v) in out.iter_mut().skip(skip_out).zip(row.iter().skip(skip_in)) {
                *o += k * v;
            }
        }
    }
    grid.fill(0.0);
    for y in 0..gh {
        for (i, k) in kernel.iter().enumerate() {
            let Some(from) = (y + i).checked_sub(reach).filter(|&f| f < gh) else { continue };
            for (o, v) in grid[y * gw..][..gw].iter_mut().zip(&across[from * gw..][..gw]) {
                *o += k * v;
            }
        }
    }

    // Each pixel's cell and how far it is toward the next one.
    let place = |i: usize| {
        let at = (i as f32 + 0.5) / d + 0.5;
        (at as usize, at.fract())
    };
    let columns: Vec<(usize, f32)> = (0..pw).map(place).collect();
    let mut row = vec![0f32; gw];
    let source = [color.r, color.g, color.b, 255].map(f32::from);
    for (py, line) in pixmap.data_mut().chunks_mut(pw * 4).enumerate() {
        let (gy, fy) = place(py);
        for (x, v) in row.iter_mut().enumerate() {
            *v = (grid[gy * gw + x] * (1.0 - fy) + grid[(gy + 1) * gw + x] * fy) * color.a;
        }
        let y = py as f32 + 0.5;
        let beside = y + 0.5 <= window.y || y - 0.5 >= window.y + window.h;
        // Pixels wholly under the window are left alone; those on its edge get their uncovered share.
        let inset = window.inset(y) + if window.r > 0.0 { 1.0 } else { 0.0 };
        let edge_row = !beside && (y - 0.5 < window.y || y + 0.5 > window.y + window.h);
        let under = if beside || edge_row { pw..pw } else {
            let from = ((window.x + inset).ceil().max(0.0) as usize).min(pw);
            from..((window.x + window.w - inset).floor() as usize).clamp(from, pw)
        };
        let bounds = if beside { pw..pw } else { window.x.floor().max(0.0) as usize..(window.x + window.w).ceil() as usize };
        for x in (0..under.start).chain(under.end..pw) {
            let (gx, fx) = columns[x];
            let mut a = row[gx] * (1.0 - fx) + row[gx + 1] * fx;
            if bounds.contains(&x) {
                a *= 1.0 - window.coverage(x as f32 + 0.5, y);
            }
            for (p, s) in line[x * 4..x * 4 + 4].iter_mut().zip(source) {
                *p = (*p as f32 + (s - *p as f32) * a + 0.5) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A long row, which the compiler vectorizes, against rows too short for that. Only
    /// `cargo test --release` can catch a loop vectorized wrongly.
    #[test]
    fn a_dither_cell_does_not_depend_on_the_row_length() {
        let glow: Vec<f32> = (0..64).map(|x| 0.25 + 0.75 * x as f32 / 64.0).collect();
        for y in 0..16 {
            let mut row = [0; 64];
            dither_row(&mut row, &glow, 0.9, y);
            for x in 0..64 {
                let mut upto = vec![0; x + 1];
                dither_row(&mut upto, &glow, 0.9, y);
                assert_eq!(row[x], upto[x], "cell {x},{y}");
            }
        }
    }

    #[test]
    fn a_shadow_stays_outside_the_window_and_fades() {
        let mut p = Pixmap::new(200, 200).unwrap();
        let window = Rect { x: 50.0, y: 50.0, w: 100.0, h: 100.0, r: 0.0 };
        shadow(&mut p, window, window, 10.0, Rgba::hex(0, 0, 0, 1.0));
        let a = |x, y| p.pixel(x, y).unwrap().alpha();
        assert_eq!((a(50, 100), a(100, 100), a(149, 149)), (0, 0, 0), "nothing under the window");
        // Half the shadow's strength at its edge, and symmetric around it.
        assert!((120..=128).contains(&a(49, 100)), "{}", a(49, 100));
        assert_eq!((a(49, 100), a(100, 49)), (a(150, 100), a(100, 150)));
        assert!(a(40, 100) > a(30, 100) && a(30, 100) > a(20, 100) && a(5, 100) == 0);
    }
}
