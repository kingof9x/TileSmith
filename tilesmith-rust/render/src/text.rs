//! Canvas-style text: measureText and fillText with textBaseline 'middle'.
use crate::{font, scale};
use ab_glyph::{point, Font, ScaleFont};
use tiny_skia::{Color, Pixmap};

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
}

/// the width of `t` at a font size of `px` (like measureText().width)
pub fn width(t: &str, px: f64) -> f64 {
    let f = font().as_scaled(scale(px));
    let mut w = 0.0;
    let mut prev = None;
    for ch in t.chars() {
        let g = f.glyph_id(ch);
        if let Some(p) = prev {
            w += f.kern(p, g) as f64;
        }
        w += f.h_advance(g) as f64;
        prev = Some(g);
    }
    w
}

/// draws `t` with its vertical middle at y (textBaseline 'middle')
pub fn draw(pm: &mut Pixmap, t: &str, x: f64, y: f64, px: f64, col: Color, al: Align) {
    let f = font().as_scaled(scale(px));
    let x0 = if al == Align::Center { x - width(t, px) / 2.0 } else { x };
    // 'middle' in Chromium is half the font's x-height above the baseline: for Liberation Sans 0.27578 of the font
    // size (measured with measureText().alphabeticBaseline), in steps of 1/64 px like Chromium
    let base = y + (px * 0.27578 * 64.0).round() / 64.0;
    let (pw, ph) = (pm.width() as i64, pm.height() as i64);
    let c = col.to_color_u8();
    let data = pm.pixels_mut();
    let mut cx = x0;
    let mut prev = None;
    for ch in t.chars() {
        let id = f.glyph_id(ch);
        if let Some(p) = prev {
            cx += f.kern(p, id) as f64;
        }
        let g = id.with_scale_and_position(f.scale(), point(cx as f32, base as f32));
        cx += f.h_advance(id) as f64;
        prev = Some(id);
        let Some(o) = font().outline_glyph(g) else { continue };
        let b = o.px_bounds();
        o.draw(|gx, gy, a| {
            let (px_, py_) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
            if px_ < 0 || py_ < 0 || px_ >= pw || py_ >= ph {
                return;
            }
            let a = a.clamp(0.0, 1.0) * c.alpha() as f32 / 255.0;
            let d = &mut data[(py_ * pw + px_) as usize];
            // source-over on premultiplied pixels
            let k = 1.0 - a;
            let r = (c.red() as f32 * a + d.red() as f32 * k).round() as u8;
            let gg = (c.green() as f32 * a + d.green() as f32 * k).round() as u8;
            let bb = (c.blue() as f32 * a + d.blue() as f32 * k).round() as u8;
            let aa = (255.0 * a + d.alpha() as f32 * k).round() as u8;
            if let Some(p) = tiny_skia::PremultipliedColorU8::from_rgba(r.min(aa), gg.min(aa), bb.min(aa), aa) {
                *d = p;
            }
        });
    }
}
