//! pat(), drawImgPat() and the scrolling of patterns from index.html: the picture patterns (SMPTE bars, the four
//! built-in test cards and the user's own picture) with their image fit and centre box, and scrolling for every
//! pattern.
use crate::text::{self, Align, Face};
use crate::{fill_rect, pattern_at, rgb, Ctx};
use serde_json::{Map, Value};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::{Color, FilterQuality, Paint, Pattern, Pixmap, Rect, SpreadMode, Transform};

/// image fit choices, in the order of PFIT
const PFIT: [&str; 5] = [
    "Stretch to wall",
    "Fit inside wall",
    "Fill wall (crops edges)",
    "Original size on canvas",
    "Original size on wall",
];

/// black centre box of the branded patterns, in image pixels [x, y, width, height] (PATIMG_BOX)
fn pat_box(p: &str) -> Option<[f64; 4]> {
    match p {
        "branded test pattern 16:9" => Some([549.0, 249.0, 823.0, 115.0]),
        "branded test pattern 4:3" => Some([293.0, 173.0, 438.0, 88.0]),
        _ => None,
    }
}

/// scroll directions (SCRV)
fn scrv(d: &str) -> Option<(f64, f64)> {
    match d {
        "diagonal ↘" => Some((1.0, 1.0)),
        "diagonal ↗" => Some((1.0, -1.0)),
        "horizontal →" => Some((1.0, 0.0)),
        "vertical ↓" => Some((0.0, 1.0)),
        _ => None,
    }
}

fn s<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn n(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

pub fn is_img(p: &str) -> bool {
    p == "SMPTEbars" || p == "custom" || builtin(p).is_some()
}

pub(crate) fn scrolls(m: &Map<String, Value>) -> bool {
    n(m, "pspd") > 0.0 && scrv(s(m, "pdir")).is_some()
}

/// how far a scrolling pattern has moved at time t, wrapped to the pattern size (scrollOff)
pub(crate) fn scroll_off(m: &Map<String, Value>, w: f64, h: f64, t: f64) -> (f64, f64) {
    let v = scrv(s(m, "pdir")).unwrap_or((0.0, 0.0));
    let sp = n(m, "pspd") * w.min(h) * 0.2;
    (((v.0 * t * sp) % w + w) % w, ((v.1 * t * sp) % h + h) % h)
}

/// pat(): a wall's test pattern of w x h pixels at time t, with image fit and scrolling
pub fn pat(c: &mut Pixmap, ctx: &Ctx, m: &Map<String, Value>, p: &str, w: f64, h: f64, t: f64) {
    if p == "cabinet IDs" {
        return crate::cid::cid_pat(c, ctx, m, w, h);
    }
    if is_img(p) {
        return draw_img_pat(c, m, p, w, h, t);
    }
    if !scrolls(m) {
        return pattern_at(c, m, p, w, h, t);
    }
    let Some(mut q) = Pixmap::new(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32) else {
        return;
    };
    pattern_at(&mut q, m, p, w, h, t);
    blit_wrap(c, &q, w, h, scroll_off(m, w, h, t));
}

/// draws the picture four times, moved by o, so a scrolling pattern wraps without a seam at every edge (blitWrap)
fn blit_wrap(c: &mut Pixmap, cv: &Pixmap, w: f64, h: f64, o: (f64, f64)) {
    for a in [-1.0, 0.0] {
        for b in [-1.0, 0.0] {
            draw_image(c, cv, o.0 + a * w, o.1 + b * h, w, h, true);
        }
    }
}

/// drawImage(im, x, y, w, h): the picture scaled into the rectangle, smoothed or with hard pixels
fn draw_image(c: &mut Pixmap, im: &Pixmap, x: f64, y: f64, w: f64, h: f64, smooth: bool) {
    let (iw, ih) = (im.width() as f64, im.height() as f64);
    let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) else {
        return;
    };
    let tr = Transform::from_row(
        (w / iw) as f32,
        0.0,
        0.0,
        (h / ih) as f32,
        x as f32,
        y as f32,
    );
    // the same size at a whole-pixel position needs no filtering
    let same =
        (w - iw).abs() < 1e-9 && (h - ih).abs() < 1e-9 && x.fract() == 0.0 && y.fract() == 0.0;
    let q = if !smooth || same {
        FilterQuality::Nearest
    } else {
        FilterQuality::Bicubic
    };
    let mut pt = Paint::default();
    pt.shader = Pattern::new(im.as_ref(), SpreadMode::Pad, q, 1.0, tr);
    pt.anti_alias = true;
    c.fill_rect(r, &pt, Transform::identity(), None);
}

/// a picture to draw: the SMPTE bars are drawn as shapes at any size, the rest are pixels
enum Src {
    Smpte,
    Px(Arc<Pixmap>),
}

impl Src {
    fn size(&self) -> (f64, f64) {
        match self {
            Src::Smpte => (672.0, 504.0),
            Src::Px(p) => (p.width() as f64, p.height() as f64),
        }
    }
}

/// the four built-in test cards
fn builtin(p: &str) -> Option<&'static Pixmap> {
    static I: [OnceLock<Pixmap>; 4] = [
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
        OnceLock::new(),
    ];
    let (i, png): (usize, &[u8]) = match p {
        "disguise test pattern 16:9" => (
            0,
            include_bytes!("../../data/patterns/disguise_test_pattern_16x9.png"),
        ),
        "disguise test pattern 4:3" => (
            1,
            include_bytes!("../../data/patterns/disguise_test_pattern_4x3.png"),
        ),
        "branded test pattern 16:9" => (
            2,
            include_bytes!("../../data/patterns/branded_test_pattern_16x9.png"),
        ),
        "branded test pattern 4:3" => (
            3,
            include_bytes!("../../data/patterns/branded_test_pattern_4x3.png"),
        ),
        _ => return None,
    };
    Some(I[i].get_or_init(|| Pixmap::decode_png(png).expect("built-in test pattern")))
}

/// a picture saved in the project as a data: URL (PNG, JPEG, WebP, GIF or BMP), decoded once and kept while in use
pub fn data_url(u: &str) -> Option<Arc<Pixmap>> {
    static CACHE: Mutex<Vec<(u64, Arc<Pixmap>)>> = Mutex::new(Vec::new());
    let mut hs = DefaultHasher::new();
    u.hash(&mut hs);
    let key = hs.finish();
    if let Some((_, p)) = CACHE.lock().ok()?.iter().find(|(k, _)| *k == key) {
        return Some(p.clone());
    }
    let (head, body) = u.split_once(',')?;
    if !head.to_ascii_lowercase().starts_with("data:image/") {
        return None;
    }
    let bytes = if head.ends_with(";base64") {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(body.trim())
            .ok()?
    } else {
        body.as_bytes().to_vec()
    };
    let im = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let mut pm = Pixmap::new(im.width(), im.height())?;
    for (d, s) in pm.pixels_mut().iter_mut().zip(im.pixels()) {
        let [r, g, b, a] = s.0;
        *d = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
    }
    let pm = Arc::new(pm);
    let mut c = CACHE.lock().ok()?;
    if c.len() >= 8 {
        c.remove(0);
    }
    c.push((key, pm.clone()));
    Some(pm)
}

/// the picture of a picture pattern; None for a custom pattern without a picture yet
fn source(m: &Map<String, Value>, p: &str) -> Option<Src> {
    match p {
        "SMPTEbars" => Some(Src::Smpte),
        "custom" => data_url(s(m, "patImg")).map(Src::Px),
        _ => builtin(p).map(|b| Src::Px(Arc::new(b.clone()))),
    }
}

/// the SMPTE colour bars (672 x 504) drawn into the rectangle
fn smpte(c: &mut Pixmap, x: f64, y: f64, w: f64, h: f64) {
    let t = Transform::from_row(
        (w / 672.0) as f32,
        0.0,
        0.0,
        (h / 504.0) as f32,
        x as f32,
        y as f32,
    );
    let bars: [(&str, f64, f64, f64, f64); 17] = [
        ("#131313", 0.0, 0.0, 672.0, 504.0),
        ("#c0c0c0", 0.0, 0.0, 96.0, 336.0),
        ("#c0c000", 96.0, 0.0, 96.0, 336.0),
        ("#00c0c0", 192.0, 0.0, 96.0, 336.0),
        ("#00c000", 288.0, 0.0, 96.0, 336.0),
        ("#c000c0", 384.0, 0.0, 96.0, 336.0),
        ("#c00000", 480.0, 0.0, 96.0, 336.0),
        ("#0000c0", 576.0, 0.0, 96.0, 336.0),
        ("#0000c0", 0.0, 336.0, 96.0, 42.0),
        ("#c000c0", 192.0, 336.0, 96.0, 42.0),
        ("#00c0c0", 384.0, 336.0, 96.0, 42.0),
        ("#c0c0c0", 576.0, 336.0, 96.0, 42.0),
        ("#00214c", 0.0, 378.0, 120.0, 126.0),
        ("#ffffff", 120.0, 378.0, 120.0, 126.0),
        ("#32006a", 240.0, 378.0, 120.0, 126.0),
        ("#090909", 480.0, 378.0, 32.0, 126.0),
        ("#1d1d1d", 544.0, 378.0, 32.0, 126.0),
    ];
    for (col, bx, by, bw, bh) in bars {
        fill_rect(c, bx, by, bw, bh, rgb(col), t);
    }
}

/// drawImgPat(): a picture pattern with the wall's image fit, plus the centre box
fn draw_img_pat(c: &mut Pixmap, m: &Map<String, Value>, p: &str, w: f64, h: f64, t: f64) {
    let Some(im) = source(m, p) else {
        fill_rect(c, 0.0, 0.0, w, h, rgb("#161c22"), Transform::identity());
        let msg = if p == "custom" {
            "Upload a test pattern image"
        } else {
            "Loading…"
        };
        // weight 600 of sans-serif: Arial has no 600, so the browser uses its bold
        text::draw_in(
            c,
            Face::Bold,
            msg,
            w / 2.0,
            h / 2.0,
            14f64.max(h / 30.0),
            rgb("#8a9aa8"),
            Align::Center,
            None,
        );
        return;
    };
    let fit = s(m, "pfit");
    let fi = PFIT.iter().position(|f| *f == fit).unwrap_or(match fit {
        "contain" => 1,
        "cover" => 2,
        _ => 0,
    });
    // very big walls draw the picture smaller, then stretch it (at most 25 million pixels)
    let cs = 1f64.min((2.5e7 / (w * h)).sqrt());
    let (cw, ch) = ((w * cs).ceil(), (h * cs).ceil());
    let Some(mut cv) = Pixmap::new(cw.max(1.0) as u32, ch.max(1.0) as u32) else {
        return;
    };
    cv.fill(Color::BLACK);
    let (iw, ih) = im.size();
    let (mut dw, mut dh, mut dx, mut dy) = (cw, ch, 0.0, 0.0);
    if fi == 1 || fi == 2 {
        let k = if fi == 2 {
            (cw / iw).max(ch / ih)
        } else {
            (cw / iw).min(ch / ih)
        };
        dw = iw * k;
        dh = ih * k;
        dx = (cw - dw) / 2.0;
        dy = (ch - dh) / 2.0;
    } else if fi >= 3 {
        dw = iw * cs;
        dh = ih * cs;
        if fi == 3 {
            dx = -n(m, "ox") * cs;
            dy = -n(m, "oy") * cs;
        }
    }
    match &im {
        Src::Smpte => smpte(&mut cv, dx, dy, dw, dh),
        Src::Px(px) => draw_image(&mut cv, px, dx, dy, dw, dh, fi < 3 || cs < 1.0),
    }
    pat_box_draw(&mut cv, m, p, dx, dy, dw, dh, iw, ih);
    if scrolls(m) {
        blit_wrap(c, &cv, w, h, scroll_off(m, w, h, t));
    } else {
        draw_image(c, &cv, 0.0, 0.0, w, h, true);
    }
}

/// drawPatBox(): the wall's text or logo in the black centre box of the branded patterns. The box is scaled with the
/// picture; logos keep their shape and text is never stretched.
#[allow(clippy::too_many_arguments)]
fn pat_box_draw(
    q: &mut Pixmap,
    m: &Map<String, Value>,
    p: &str,
    dx: f64,
    dy: f64,
    dw: f64,
    dh: f64,
    iw: f64,
    ih: f64,
) {
    let Some(b) = pat_box(p) else { return };
    let mode = s(m, "boxMode");
    if mode == "Nothing" {
        return;
    }
    let (sx, sy) = (dw / iw, dh / ih);
    let (x, y, w, h) = (dx + b[0] * sx, dy + b[1] * sy, b[2] * sx, b[3] * sy);
    if mode == "Logo" {
        if let Some(im) = data_url(s(m, "boxImg")) {
            let (nw, nh) = (im.width() as f64, im.height() as f64);
            let k = (w * 0.9 / nw).min(h * 0.8 / nh);
            let (lw, lh) = (nw * k, nh * k);
            // clipped to the box
            if let Some(mut tmp) = Pixmap::new(q.width(), q.height()) {
                draw_image(
                    &mut tmp,
                    &im,
                    x + (w - lw) / 2.0,
                    y + (h - lh) / 2.0,
                    lw,
                    lh,
                    true,
                );
                let mut mask = tiny_skia::Mask::new(q.width(), q.height()).unwrap();
                if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
                    mask.fill_path(
                        &tiny_skia::PathBuilder::from_rect(r),
                        tiny_skia::FillRule::Winding,
                        true,
                        Transform::identity(),
                    );
                }
                q.draw_pixmap(
                    0,
                    0,
                    tmp.as_ref(),
                    &tiny_skia::PixmapPaint::default(),
                    Transform::identity(),
                    Some(&mask),
                );
            }
        }
        return;
    }
    let t = s(m, "boxText");
    if t.is_empty() {
        return;
    }
    let mut fs = h * 0.58;
    let mw = text::width_in(Face::Box, t, fs);
    if mw > w * 0.9 {
        fs *= w * 0.9 / mw;
    }
    let col = match s(m, "boxCol") {
        "" => "#fff",
        c => c,
    };
    text::draw_in(
        q,
        Face::Box,
        t,
        x + w / 2.0,
        y + h / 2.0,
        fs,
        rgb(col),
        Align::Center,
        Some((x, y, w, h)),
    );
}

/// loadImgFile(): a picture file as a PNG data: URL, scaled down to fit inside max × max pixels
pub fn file_data_url(bytes: &[u8], max: u32) -> Result<String, String> {
    use base64::Engine;
    let im = image::load_from_memory(bytes)
        .map_err(|e| format!("not a picture TileSmith can read ({e})"))?;
    let im = if im.width() > max || im.height() > max {
        im.resize(max, max, image::imageops::FilterType::Triangle)
    } else {
        im
    };
    let mut out = std::io::Cursor::new(Vec::new());
    im.write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}
