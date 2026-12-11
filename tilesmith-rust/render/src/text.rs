//! Canvas-style text: measureText and fillText with textBaseline 'middle'.
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use std::sync::OnceLock;
use tiny_skia::{Color, Pixmap};

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
}

/// the typefaces the canvas uses: "sans-serif" (Arial on Windows; Liberation Sans has the same letter widths) and
/// its bold weight
#[derive(Clone, Copy, PartialEq)]
pub enum Face {
    Sans,
    Bold,
    /// the centre-box text of the branded patterns: Barlow, "Segoe UI", Arial at weight 700. Barlow is not part of
    /// the app, so on Windows this is Segoe UI Bold, elsewhere Arial Bold (Liberation Sans Bold here)
    Box,
}

pub(crate) fn face(f: Face) -> &'static FontRef<'static> {
    static R: OnceLock<FontRef<'static>> = OnceLock::new();
    static B: OnceLock<FontRef<'static>> = OnceLock::new();
    static X: OnceLock<FontRef<'static>> = OnceLock::new();
    let bold =
        || FontRef::try_from_slice(include_bytes!("../../fonts/LiberationSans-Bold.ttf")).unwrap();
    match f {
        Face::Sans => R.get_or_init(|| {
            FontRef::try_from_slice(include_bytes!("../../fonts/LiberationSans-Regular.ttf"))
                .unwrap()
        }),
        Face::Bold => B.get_or_init(bold),
        Face::Box => X.get_or_init(|| system_segoe_bold().unwrap_or_else(bold)),
    }
}

/// Segoe UI Bold from the Windows fonts folder, when there is one
fn system_segoe_bold() -> Option<FontRef<'static>> {
    if !cfg!(windows) {
        return None;
    }
    let dir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let bytes = std::fs::read(
        std::path::Path::new(&dir)
            .join("Fonts")
            .join("segoeuib.ttf"),
    )
    .ok()?;
    FontRef::try_from_slice(Box::leak(bytes.into_boxed_slice())).ok()
}

/// the ab_glyph scale for a CSS font size of `px` (CSS sizes are the em size, ab_glyph's are ascent minus descent)
pub(crate) fn scale_of(f: &FontRef, px: f64) -> PxScale {
    let upm = f.units_per_em().unwrap_or(2048.0);
    PxScale::from((px * f.height_unscaled() as f64 / upm as f64) as f32)
}

/// the width of `t` at a font size of `px` (like measureText().width)
pub fn width(t: &str, px: f64) -> f64 {
    width_in(Face::Sans, t, px)
}

pub fn width_in(fc: Face, t: &str, px: f64) -> f64 {
    let fr = face(fc);
    let f = fr.as_scaled(scale_of(fr, px));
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
    draw_in(pm, Face::Sans, t, x, y, px, col, al, None)
}

/// draws `t` in typeface `fc`, optionally only inside the rectangle `clip` (x, y, w, h)
#[allow(clippy::too_many_arguments)]
pub fn draw_in(
    pm: &mut Pixmap,
    fc: Face,
    t: &str,
    x: f64,
    y: f64,
    px: f64,
    col: Color,
    al: Align,
    clip: Option<(f64, f64, f64, f64)>,
) {
    draw_max(pm, fc, t, x, y, px, col, al, clip, None)
}

/// fillText with a maxWidth: text wider than `max_w` is squeezed sideways to fit, like the canvas does
#[allow(clippy::too_many_arguments)]
pub fn draw_max(
    pm: &mut Pixmap,
    fc: Face,
    t: &str,
    x: f64,
    y: f64,
    px: f64,
    col: Color,
    al: Align,
    clip: Option<(f64, f64, f64, f64)>,
    max_w: Option<f64>,
) {
    let fr = face(fc);
    let full = width_in(fc, t, px);
    let sx = match max_w {
        Some(m) if m > 0.0 && full > m => m / full,
        Some(m) if m <= 0.0 => return,
        _ => 1.0,
    };
    let mut sc = scale_of(fr, px);
    sc.x *= sx as f32;
    let f = fr.as_scaled(sc);
    let x0 = if al == Align::Center {
        x - full * sx / 2.0
    } else {
        x
    };
    // 'middle' in Chromium is half the font's x-height above the baseline: for Liberation Sans 0.27578 of the font
    // size (measured with measureText().alphabeticBaseline), in steps of 1/64 px like Chromium
    let base = y + (px * 0.27578 * 64.0).round() / 64.0;
    let (pw, ph) = (pm.width() as i64, pm.height() as i64);
    let (cx0, cy0, cx1, cy1) = match clip {
        Some((a, b, w, h)) => (
            a.floor() as i64,
            b.floor() as i64,
            (a + w).ceil() as i64,
            (b + h).ceil() as i64,
        ),
        None => (0, 0, pw, ph),
    };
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
        let Some(o) = fr.outline_glyph(g) else {
            continue;
        };
        let b = o.px_bounds();
        o.draw(|gx, gy, a| {
            let (px_, py_) = (b.min.x as i64 + gx as i64, b.min.y as i64 + gy as i64);
            if px_ < 0.max(cx0) || py_ < 0.max(cy0) || px_ >= pw.min(cx1) || py_ >= ph.min(cy1) {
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
            if let Some(p) =
                tiny_skia::PremultipliedColorU8::from_rgba(r.min(aa), gg.min(aa), bb.min(aa), aa)
            {
                *d = p;
            }
        });
    }
}
