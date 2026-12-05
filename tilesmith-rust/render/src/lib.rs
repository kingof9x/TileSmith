//! Draws a canvas (the output raster) at full LED resolution: background, each wall's test pattern, overlays.
//! Ported from render() and patRaw() in index.html. Patterns are drawn by the same rules as today's app; text uses
//! Liberation Sans, which has the same letter widths as Arial (the "sans-serif" of today's app on Windows).
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use serde_json::{Map, Value};
use std::sync::OnceLock;
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::project::Canvas;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub mod text;
pub use tiny_skia;

/// an RGBA picture of the whole canvas
pub fn render(c: &Canvas) -> Pixmap {
    let mut pm = Pixmap::new(c.cw.max(1) as u32, c.ch.max(1) as u32).expect("canvas size");
    pm.fill(Color::BLACK);
    for w in &c.walls {
        wall(&mut pm, w);
    }
    pm
}

fn num(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

pub fn rgb(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let n = u32::from_str_radix(h, 16).unwrap_or(0);
    let (r, g, b) = if h.len() == 3 { (((n >> 8) & 15) * 17, ((n >> 4) & 15) * 17, (n & 15) * 17) } else { ((n >> 16) & 255, (n >> 8) & 255, n & 255) };
    Color::from_rgba8(r as u8, g as u8, b as u8, 255)
}

/// mixW(h, t): the colour h mixed towards white by t (0 = h, 1 = white)
pub fn mix_w(hex: &str, t: f64) -> Color {
    let c = rgb(hex).to_color_u8();
    let m = |q: u8| (q as f64 + (255.0 - q as f64) * t).round() as u8;
    Color::from_rgba8(m(c.red()), m(c.green()), m(c.blue()), 255)
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub fn fill_rect(pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Color, t: Transform) {
    if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
        // like canvas fillRect: edges on fractions of a pixel are smoothed
        pm.fill_rect(r, &paint(c), t, None);
    }
}

/// one wall's test pattern, clipped to the wall's tiles
fn wall(pm: &mut Pixmap, m: &Map<String, Value>) {
    let w = W::of(m);
    let p = pieces(&w);
    let (ox, oy) = (num(m, "ox"), num(m, "oy"));
    let (ww, wh) = (p.bw as f64, p.bh as f64);
    // draw the pattern into its own picture, then copy it onto the canvas through a mask of the wall's tiles
    let Some(mut q) = Pixmap::new(p.bw.max(1) as u32, p.bh.max(1) as u32) else { return };
    let pat = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
    pattern(&mut q, m, pat, ww, wh);
    let mut mask = tiny_skia::Mask::new(q.width(), q.height()).unwrap();
    let mut pb = PathBuilder::new();
    for t in &p.list {
        if let Some(r) = Rect::from_xywh(t.x as f32, t.y as f32, t.w as f32, t.h as f32) {
            pb.push_rect(r);
        }
    }
    if let Some(path) = pb.finish() {
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
    }
    q.apply_mask(&mask);
    pm.draw_pixmap(ox as i32, oy as i32, q.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
}

/// patRaw(): the generated patterns. Not every pattern is ported yet: the rest draw black.
pub fn pattern(c: &mut Pixmap, m: &Map<String, Value>, p: &str, w: f64, h: f64) {
    let id = Transform::identity();
    match p {
        "ramp" => {
            for i in 0..16 {
                let g = (i as f64 * 255.0 / 15.0).round() as u8;
                fill_rect(c, i as f64 * w / 16.0, 0.0, w / 16.0 + 1.0, h, Color::from_rgba8(g, g, g, 255), id);
            }
        }
        "tileshade" | "tileshade-clean" => tileshade(c, m, p == "tileshade-clean", w, h),
        "white" | "red" | "green" | "blue" | "black" | "gray50" => {
            let col = match p { "white" => "#fff", "red" => "#f00", "green" => "#0f0", "blue" => "#00f", "black" => "#000", _ => "#808080" };
            fill_rect(c, 0.0, 0.0, w, h, rgb(col), id);
        }
        _ => fill_rect(c, 0.0, 0.0, w, h, Color::BLACK, id),
    }
}

/// the tile-shade pattern: tiles in the wall's shade and the shade mixed half way to white, a cross and a circle,
/// the wall name and size in the middle and the footer line
fn tileshade(c: &mut Pixmap, m: &Map<String, Value>, clean: bool, w: f64, h: f64) {
    let id = Transform::identity();
    let wl = W::of(m);
    let shade = m.get("shadeC").and_then(|v| v.as_str()).unwrap_or("#3f8080");
    let (tw, th) = (wl.tw as f64, wl.th as f64);
    // wOff: a half-tile layout's offset inside its grid
    let pc = pieces(&wl);
    let (gx, gy) = if pc.lay { (pc.x0 as f64, pc.y0 as f64) } else { (0.0, 0.0) };
    for r in 0..wl.rows {
        for q in 0..wl.cols {
            let col = if (q + r) % 2 != 0 { mix_w(shade, 0.5) } else { rgb(shade) };
            fill_rect(c, q as f64 * tw - gx, r as f64 * th - gy, tw, th, col, id);
        }
    }
    let lw = (h / 700.0).max(1.5);
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 0.0);
    pb.line_to(w as f32, h as f32);
    pb.move_to(w as f32, 0.0);
    pb.line_to(0.0, h as f32);
    pb.push_circle((w / 2.0) as f32, (h / 2.0) as f32, (h / 4.0) as f32);
    if let Some(path) = pb.finish() {
        let st = Stroke { width: lw as f32, ..Default::default() };
        c.stroke_path(&path, &paint(Color::WHITE), &st, id, None);
    }
    let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("LED Wall");
    if !clean {
        // shadeBoxes: wall name (light box) and W x H (dark box)
        let f = 12f64.max((h / 22.0).min(w / 30.0));
        let boxes = [(name.to_string(), h / 2.0 - f * 0.65, Color::from_rgba8(235, 240, 240, 235), Color::from_rgba8(17, 17, 17, 255)), (format!("W {} X H {}", w as i64, h as i64), h / 2.0 + f * 0.6, Color::from_rgba8(17, 17, 17, 255), Color::WHITE)];
        for (t, y, bg, fg) in boxes {
            let tw_ = text::width(&t, f) + f * 0.5;
            fill_rect(c, w / 2.0 - tw_ / 2.0, y - f * 0.6, tw_, f * 1.2, bg, id);
            text::draw(c, &t, w / 2.0, y, f, fg, text::Align::Center);
        }
    }
    footer(c, m, name, w, h);
}

/// shadeFooter: wall name, position, columns x rows, tile count, resolution and aspect ratio, shrunk to fit the wall
fn footer(c: &mut Pixmap, m: &Map<String, Value>, name: &str, w: f64, h: f64) {
    let wl = W::of(m);
    let pc = pieces(&wl);
    let n = pc.list.len();
    let ft = format!(
        "{} / Position: X {}, Y {} / {}.0 Columns X {}.0 Rows - {} Cabinets Total{} / Resolution: {} x {} ( {} ) / Aspect Ratio: {:.2}",
        if name.is_empty() { "LED Wall" } else { name },
        num(m, "ox") as i64,
        num(m, "oy") as i64,
        wl.cols,
        wl.rows,
        n,
        if pc.nh > 0 { format!(" ({} half)", pc.nh) } else { String::new() },
        w as i64,
        h as i64,
        (w * h) as i64,
        w / h
    );
    let th = wl.th as f64;
    let mut fs = 10f64.max((h / 50.0).min(th * 0.1));
    let fw = text::width(&ft, fs) + fs * 0.5;
    if fw > w * 0.98 {
        fs *= w * 0.98 / fw;
    }
    let pad = 2f64.max((h / 300.0).min(th * 0.02));
    let tw_ = text::width(&ft, fs) + fs * 0.5;
    let y = h - fs * 0.6 - pad;
    fill_rect(c, w / 2.0 - tw_ / 2.0, y - fs * 0.6, tw_, fs * 1.2, Color::from_rgba8(235, 240, 240, 235), Transform::identity());
    text::draw(c, &ft, w / 2.0, y, fs, Color::from_rgba8(17, 17, 17, 255), text::Align::Center);
}

pub(crate) fn font() -> &'static FontRef<'static> {
    static F: OnceLock<FontRef<'static>> = OnceLock::new();
    F.get_or_init(|| FontRef::try_from_slice(include_bytes!("../../fonts/LiberationSans-Regular.ttf")).unwrap())
}

pub(crate) fn scale(px: f64) -> PxScale {
    let f = font();
    let upm = f.units_per_em().unwrap_or(2048.0);
    PxScale::from((px * f.height_unscaled() as f64 / upm as f64) as f32)
}

#[allow(dead_code)]
fn ascent(px: f64) -> f64 {
    font().as_scaled(scale(px)).ascent() as f64
}
