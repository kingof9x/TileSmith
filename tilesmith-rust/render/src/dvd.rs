//! DVD screensaver (Animation Options › DVD screensaver, spec section 13): a logo bounces inside each LED wall (or
//! across the whole canvas) like the DVD screensaver, drawn over the wall's pattern and under its borders and labels.
//!
//! Free bounce: after every bounce the logo may set course for a corner; "Corner hit chance" is the chance of that per
//! bounce. Aiming unfolds the reflections: a corner is any point where the straight unfolded path crosses whole
//! multiples of the free width and the free height. Otherwise the logo keeps its angle and is nudged a few degrees
//! whenever its next wall hit would land near a corner, so at 0% it never touches one.
//! Each area's bounce state is kept here, shared by every picture drawn of it (viewport, displays, NDI®), and moved
//! on to the latest clock asked for, so they all show the logo in the same place.
//!
//! Perfect loop: over a loop of T seconds the logo crosses the free width 2m times and the free height 2n times (m, n
//! with no common factor), so it is back where it started, moving the same way, exactly after T seconds.
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::{Color, Pixmap, PixmapPaint, Transform};

const DEG: f64 = PI / 180.0;
/// the corner-hit slider tops out here: at 100% about 45% of bounces hit a corner
const DVD_MAX: f64 = 0.45;

fn sf(s: &Map<String, Value>, k: &str, d: f64) -> f64 {
    s.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
}
fn sb(s: &Map<String, Value>, k: &str, d: bool) -> bool {
    s.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
}
fn ss<'a>(s: &'a Map<String, Value>, k: &str, d: &'a str) -> &'a str {
    s.get(k).and_then(|v| v.as_str()).unwrap_or(d)
}

/// is the DVD screensaver on
pub fn on(s: &Map<String, Value>) -> bool {
    sb(s, "dvdOn", false) && sprite(s, None).is_some()
}

pub fn whole(s: &Map<String, Value>) -> bool {
    ss(s, "dvdArea", "Each LED wall") == "Whole canvas"
}

// ---------- the uploaded logo (kept by the app from the project file)
fn upload() -> &'static Mutex<Option<(u64, Arc<Pixmap>)>> {
    static U: OnceLock<Mutex<Option<(u64, Arc<Pixmap>)>>> = OnceLock::new();
    U.get_or_init(|| Mutex::new(None))
}

/// the logo picture for "Uploaded image" (a data: URL, or None)
pub fn set_upload(url: Option<&str>) {
    let mut g = upload().lock().unwrap();
    let id = url.map(|u| {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        u.hash(&mut h);
        h.finish()
    });
    if g.as_ref().map(|x| x.0) == id {
        return;
    }
    *g = url.and_then(|u| Some((id?, crate::img::data_url(u)?)));
}

// ---------- the sprite
fn sprites() -> &'static Mutex<HashMap<String, Arc<Pixmap>>> {
    static S: OnceLock<Mutex<HashMap<String, Arc<Pixmap>>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// hsl(h, 100%, 55%)
fn hue_col(h: f64) -> [u8; 3] {
    let (s, l) = (1.0, 0.55);
    let c = (1.0 - (2.0f64 * l - 1.0).abs()) * s;
    let hp = (h.rem_euclid(360.0)) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    let f = |v: f64| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [f(r), f(g), f(b)]
}

/// the logo, 200 px tall, recoloured to a hue (None = its own colours); None when there is no logo to show
pub fn sprite(s: &Map<String, Value>, hue: Option<i32>) -> Option<Arc<Pixmap>> {
    let src = ss(s, "dvdSrc", "TileSmith logo");
    let txt = ss(s, "dvdText", "TILESMITH").trim();
    let txt = if txt.is_empty() { "TILESMITH" } else { txt };
    let up = upload().lock().unwrap().clone();
    let key = format!(
        "{src}|{}|{}",
        match src {
            "Text" => txt.to_string(),
            "Uploaded image" => up.as_ref().map(|u| u.0.to_string()).unwrap_or_default(),
            _ => String::new(),
        },
        hue.map(|h| h.to_string()).unwrap_or("o".into())
    );
    if let Some(p) = sprites().lock().unwrap().get(&key) {
        return Some(p.clone());
    }
    const H: f64 = 200.0;
    use crate::text::{draw_in, width_in, Align, Face};
    let mut pm = match src {
        "Uploaded image" => {
            let im = up?.1;
            let ar = im.width() as f64 / im.height().max(1) as f64;
            let (mut w, mut h) = ((H * ar).round(), H);
            if w > 2400.0 {
                w = 2400.0;
                h = (2400.0 / ar).round().max(1.0);
            }
            let mut pm = Pixmap::new(w.max(1.0) as u32, h as u32)?;
            let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bicubic, ..Default::default() };
            pm.draw_pixmap(
                0,
                0,
                im.as_ref().as_ref(),
                &paint,
                Transform::from_scale((w / im.width() as f64) as f32, (h / im.height() as f64) as f32),
                None,
            );
            pm
        }
        "Text" => {
            let px = H * 0.78;
            let w = (width_in(Face::Box, txt, px) + H * 0.2).ceil().min(4000.0);
            let mut pm = Pixmap::new(w as u32, H as u32)?;
            draw_in(&mut pm, Face::Box, txt, w / 2.0, H * 0.54, px, Color::WHITE, Align::Center, None);
            pm
        }
        _ => {
            let px = H * 0.5;
            let tw = width_in(Face::Box, "TILESMITH", px);
            let w = (H * 1.18 + tw + H * 0.05).ceil();
            let mut pm = Pixmap::new(w as u32, H as u32)?;
            let u = H / 10.0;
            for (x, y, c) in [
                (1.5, 1.5, "#22a0ac"),
                (6.3, 1.5, "#22a0ac"),
                (3.9, 3.9, "#22a0ac"),
                (1.5, 6.3, "#22a0ac"),
                (6.3, 6.3, "#ffb300"),
            ] {
                crate::fill_rect(&mut pm, x * u, y * u, 2.2 * u, 2.2 * u, crate::rgb(c), Transform::identity());
            }
            draw_in(&mut pm, Face::Box, "TILESMITH", H * 1.18, H * 0.53, px, Color::WHITE, Align::Left, None);
            pm
        }
    };
    if let Some(h) = hue {
        let c = hue_col(h as f64);
        for px in pm.data_mut().chunks_exact_mut(4) {
            let a = px[3] as u32;
            for j in 0..3 {
                px[j] = ((c[j] as u32 * a + 127) / 255) as u8;
            }
        }
    }
    let p = Arc::new(pm);
    let mut g = sprites().lock().unwrap();
    if g.len() > 40 {
        g.clear();
    }
    g.insert(key, p.clone());
    Some(p)
}

/// logo width and height in an area of W x H for aspect ratio ar (size % setting, never over 95% of the area)
fn size(s: &Map<String, Value>, w: f64, h: f64, ar: f64) -> (f64, f64) {
    let mut lh = (sf(s, "dvdSize", 20.0) / 100.0 * w.min(h)).max(4.0);
    let mut lw = lh * ar;
    if lw > w * 0.95 {
        lw = w * 0.95;
        lh = lw / ar;
    }
    if lh > h * 0.95 {
        lh = h * 0.95;
        lw = lh * ar;
    }
    (lw, lh)
}

// ---------- free bounce
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545F4914F6CDD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Free,
    Aim,
}

struct St {
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
    mode: Mode,
    hue: i32,
    /// bounces and corner hits
    b: u64,
    c: u64,
    key: String,
    wr: f64,
    hr: f64,
    lw: f64,
    lh: f64,
    /// the clock it was moved to
    t: f64,
    rng: Rng,
}

fn states() -> &'static Mutex<HashMap<(usize, usize), St>> {
    static S: OnceLock<Mutex<HashMap<(usize, usize), St>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

/// forgets every bounce (the logos start again from new places)
pub fn reset() {
    states().lock().unwrap().clear();
}

fn new_hue(r: &mut Rng, prev: Option<i32>) -> i32 {
    loop {
        let h = (r.f() * 360.0).floor() as i32;
        match prev {
            Some(p) if ((h - p + 540).rem_euclid(360) - 180).abs() < 70 => continue,
            _ => return h,
        }
    }
}

impl St {
    fn new(seed: u64) -> St {
        let mut rng = Rng(seed | 1);
        let a = (30.0 + rng.f() * 30.0) * DEG;
        let ux = if rng.f() < 0.5 { 1.0 } else { -1.0 } * a.cos();
        let uy = if rng.f() < 0.5 { 1.0 } else { -1.0 } * a.sin();
        let hue = new_hue(&mut rng, None);
        St { x: -1.0, y: -1.0, ux, uy, mode: Mode::Free, hue, b: 0, c: 0, key: String::new(), wr: 0.0, hr: 0.0, lw: 0.0, lh: 0.0, t: f64::NAN, rng }
    }

    /// how far from the corner (along the edge) the next wall hit lands, going (ux, uy)
    fn miss(&self, ux: f64, uy: f64) -> f64 {
        let dx = if ux > 0.0 { (self.wr - self.x) / ux } else if ux < 0.0 { -self.x / ux } else { f64::INFINITY };
        let dy = if uy > 0.0 { (self.hr - self.y) / uy } else if uy < 0.0 { -self.y / uy } else { f64::INFINITY };
        if dx < dy {
            let y = self.y + uy * dx;
            if uy > 0.0 { self.hr - y } else { y }
        } else {
            let x = self.x + ux * dy;
            if ux > 0.0 { self.wr - x } else { x }
        }
    }

    fn avoid(&mut self) {
        let m = (0.3 * self.lw.min(self.lh)).min(0.4 * self.wr.min(self.hr)).max(2.0);
        if self.miss(self.ux, self.uy) >= m {
            return;
        }
        let (sx, sy) = (sgn(self.ux), sgn(self.uy));
        let a0 = self.uy.abs().atan2(self.ux.abs());
        for k in 1..=60 {
            for sg in [1.0, -1.0] {
                let a = a0 + sg * k as f64 * DEG;
                if !(8.0 * DEG..=82.0 * DEG).contains(&a) {
                    continue;
                }
                let (ux, uy) = (sx * a.cos(), sy * a.sin());
                if self.miss(ux, uy) >= m {
                    self.ux = ux;
                    self.uy = uy;
                    return;
                }
            }
        }
    }

    /// heads for a corner: on the next leg if the angle is sensible, otherwise via one side bounce
    fn aim(&mut self, hx: bool, hy: bool, any: bool) {
        let (sx, sy) = (sgn(self.ux), sgn(self.uy));
        let a0 = self.uy.abs().atan2(self.ux.abs());
        let mut o: Vec<(f64, f64, f64, f64)> = vec![];
        let mut add = |sx2: f64, sy2: f64, kx: f64, ky: f64| {
            let dx = (if sx2 > 0.0 { self.wr - self.x } else { self.x }) + (kx - 1.0) * self.wr;
            let dy = (if sy2 > 0.0 { self.hr - self.y } else { self.y }) + (ky - 1.0) * self.hr;
            if dx <= 0.5 || dy <= 0.5 {
                return;
            }
            let a = dy.atan2(dx);
            if !(2.0 * DEG..=88.0 * DEG).contains(&a) {
                return;
            }
            let sc = (kx + ky - 2.0) * 10.0
                + if !(12.0 * DEG..=78.0 * DEG).contains(&a) { 5.0 } else { 0.0 }
                + if sx2 != sx || sy2 != sy { 1.0 } else { 0.0 }
                + (a - a0).abs();
            o.push((sc, a, sx2, sy2));
        };
        let sxs: Vec<f64> = if any || (hy && !hx) { vec![sx, -sx] } else { vec![sx] };
        let sys: Vec<f64> = if any || (hx && !hy) { vec![sy, -sy] } else { vec![sy] };
        for &a in &sxs {
            for &b in &sys {
                add(a, b, 1.0, 1.0);
            }
        }
        add(sx, sy, 2.0, 1.0);
        add(sx, sy, 1.0, 2.0);
        if o.is_empty() {
            self.mode = Mode::Free;
            self.avoid();
            return;
        }
        o.sort_by(|p, q| p.0.total_cmp(&q.0));
        let (_, a, sx2, sy2) = o[0];
        self.ux = sx2 * a.cos();
        self.uy = sy2 * a.sin();
        self.mode = Mode::Aim;
    }

    fn decide(&mut self, s: &Map<String, Value>, hx: bool, hy: bool, any: bool) {
        let ch = sf(s, "dvdCorner", 10.0);
        if ch > 0.0 && self.rng.f() * 100.0 < ch * DVD_MAX {
            self.aim(hx, hy, any);
        } else {
            self.mode = Mode::Free;
            self.avoid();
        }
    }

    fn bounce(&mut self, s: &Map<String, Value>, hx: bool, hy: bool) {
        let corner = hx && hy;
        self.b += 1;
        if corner {
            self.c += 1;
        }
        if sb(s, "dvdTint", true) {
            self.hue = new_hue(&mut self.rng, Some(self.hue));
        }
        if self.mode == Mode::Aim && !corner {
            return;
        }
        self.decide(s, hx, hy, false);
    }

    /// moves the logo dt seconds on in an area of W x H
    fn run(&mut self, s: &Map<String, Value>, w: f64, h: f64, ar: f64, dt: f64) {
        let (lw, lh) = size(s, w, h, ar);
        let (wr, hr) = ((w - lw).max(0.0), (h - lh).max(0.0));
        let key = format!("{w}|{h}|{}|{}", lw.round(), lh.round());
        if self.key != key {
            self.wr = wr;
            self.hr = hr;
            self.lw = lw;
            self.lh = lh;
            self.key = key;
            if self.x < 0.0 {
                self.x = self.rng.f() * wr;
                self.y = self.rng.f() * hr;
            }
            self.x = self.x.clamp(0.0, wr);
            self.y = self.y.clamp(0.0, hr);
            self.decide(s, false, false, true);
        }
        if wr < 1.0 || hr < 1.0 {
            return;
        }
        if sf(s, "dvdCorner", 10.0) <= 0.0 && self.mode == Mode::Aim {
            self.mode = Mode::Free;
            self.avoid();
        }
        let mut t = dt * sf(s, "dvdSpeed", 1.0) * 0.25 * w.min(h);
        for _ in 0..16 {
            if t <= 1e-9 {
                break;
            }
            let dx = if self.ux > 0.0 { (wr - self.x) / self.ux } else if self.ux < 0.0 { -self.x / self.ux } else { f64::INFINITY };
            let dy = if self.uy > 0.0 { (hr - self.y) / self.uy } else if self.uy < 0.0 { -self.y / self.uy } else { f64::INFINITY };
            let d = dx.min(dy);
            if d > t {
                self.x += self.ux * t;
                self.y += self.uy * t;
                break;
            }
            self.x += self.ux * d;
            self.y += self.uy * d;
            t -= d;
            let (hx, hy) = (dx - d < 0.5, dy - d < 0.5);
            if hx {
                self.ux = -self.ux;
                self.x = if self.ux > 0.0 { 0.0 } else { wr };
            }
            if hy {
                self.uy = -self.uy;
                self.y = if self.uy > 0.0 { 0.0 } else { hr };
            }
            self.bounce(s, hx, hy);
        }
    }
}

fn sgn(v: f64) -> f64 {
    if v < 0.0 {
        -1.0
    } else {
        1.0
    }
}

// ---------- perfect loop
pub struct Plan {
    pub lw: f64,
    pub lh: f64,
    pub wr: f64,
    pub hr: f64,
    /// loop length (s), speed in x and y (px/s), start offsets
    pub t: f64,
    vx: f64,
    vy: f64,
    u0: f64,
    v0: f64,
    /// bounce times, bounces and corner hits per loop, colours
    ev: Vec<f64>,
    pub b: usize,
    pub c: usize,
    hues: Vec<i32>,
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn tri(u: f64, l: f64) -> f64 {
    l - ((u.rem_euclid(2.0 * l)) - l).abs()
}

fn plans() -> &'static Mutex<HashMap<String, Arc<Plan>>> {
    static P: OnceLock<Mutex<HashMap<String, Arc<Plan>>>> = OnceLock::new();
    P.get_or_init(|| Mutex::new(HashMap::new()))
}

/// the loop for area idx of W x H: m, n crossings so position and colour repeat after the loop length
pub fn plan(s: &Map<String, Value>, w: f64, h: f64, ar: f64, idx: usize) -> Arc<Plan> {
    let (lw, lh) = size(s, w, h, ar);
    let (wr, hr) = ((w - lw).max(0.0), (h - lh).max(0.0));
    let tl = sf(s, "dvdLoopLen", 30.0).round().max(4.0);
    let v = (sf(s, "dvdSpeed", 1.0) * 0.25 * w.min(h)).max(1.0);
    let cor = sb(s, "dvdLoopCorners", true);
    let key = format!("{w}|{h}|{lw:.3}|{lh:.3}|{tl}|{cor}|{v:.3}|{idx}");
    if let Some(p) = plans().lock().unwrap().get(&key) {
        return p.clone();
    }
    let mut p = Plan { lw, lh, wr, hr, t: tl, vx: 0.0, vy: 0.0, u0: wr / 2.0, v0: hr / 2.0, ev: vec![], b: 0, c: 0, hues: vec![200] };
    if wr >= 1.0 && hr >= 1.0 {
        let mut best: Option<(u32, u32, f64, f64, f64)> = None;
        for m in 1..=240u32 {
            for n in 1..=240u32 {
                if gcd(m, n) != 1 {
                    continue;
                }
                let (vx, vy) = (2.0 * wr * m as f64 / tl, 2.0 * hr * n as f64 / tl);
                let a = vy.atan2(vx);
                let sc = ((vx.hypot(vy)) / v).ln().abs() + (25.0 * DEG - a).max(0.0) * 2.0 + (a - 65.0 * DEG).max(0.0) * 2.0;
                if best.is_none_or(|b| sc < b.4) {
                    best = Some((m, n, vx, vy, sc));
                }
            }
        }
        let (m, n, vx, vy, _) = best.unwrap();
        let u0 = ((0.37 + 0.29 * idx as f64) % 1.0) * 2.0 * wr;
        let v0 = hr * ((u0 / wr) * (n as f64 / m as f64) + if cor { 0.0 } else { 1.0 / (2.0 * m as f64) });
        p.vx = vx;
        p.vy = vy;
        p.u0 = u0;
        p.v0 = v0;
        let mut ev: Vec<f64> = vec![];
        let mut ix = |u0: f64, vel: f64, l: f64| {
            let mut j = (u0 / l - 1e-9).ceil() as i64;
            loop {
                let t = (j as f64 * l - u0) / vel;
                if t >= tl - 1e-9 {
                    break;
                }
                if t >= -1e-9 {
                    ev.push(t.max(0.0));
                }
                j += 1;
            }
        };
        ix(u0, vx, wr);
        ix(v0, vy, hr);
        ev.sort_by(|a, b| a.total_cmp(b));
        for t in ev {
            if p.ev.last().is_some_and(|l| t - l < 1e-6 * tl) {
                p.c += 1;
            } else {
                p.ev.push(t);
            }
        }
        p.b = p.ev.len();
        // the colours: from a fixed seed, so the loop is the same each time
        let mut seed: u32 = (key.len() as u32)
            .wrapping_mul(2654435761)
            .wrapping_add(idx as u32 * 97 + m * 131 + n * 7);
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f64 / 4294967296.0
        };
        let far = |a: i32, b: i32| ((a - b + 540).rem_euclid(360) - 180).abs() >= 70;
        p.hues = vec![];
        for i in 0..p.b.max(1) {
            let mut h = 0;
            for _ in 0..80 {
                h = (rnd() * 360.0).floor() as i32;
                if (i == 0 || far(h, p.hues[i - 1])) && (i + 1 < p.b || p.b < 3 || far(h, p.hues[0])) {
                    break;
                }
            }
            p.hues.push(h);
        }
    }
    let p = Arc::new(p);
    let mut g = plans().lock().unwrap();
    if g.len() > 60 {
        g.clear();
    }
    g.insert(key, p.clone());
    p
}

/// position and colour of the logo at time t on plan p
fn loop_at(p: &Plan, t: f64) -> (f64, f64, i32) {
    let t = t.rem_euclid(p.t);
    if p.vx == 0.0 {
        return (p.wr / 2.0, p.hr / 2.0, p.hues[0]);
    }
    let lo = p.ev.partition_point(|&e| e <= t);
    let hue = p.hues[if p.b > 0 { lo % p.b } else { 0 }];
    (tri(p.u0 + p.vx * t, p.wr), tri(p.v0 + p.vy * t, p.hr), hue)
}

thread_local! {
    /// video export: the loop's own clock, while the patterns are held still at another
    static LOOP_T: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
}

/// this thread's set_loop_time() (for drawing threads started from it)
pub(crate) fn loop_time() -> Option<f64> {
    LOOP_T.with(|c| c.get())
}

/// sets (or clears) the perfect loop's clock for pictures drawn on this thread
pub fn set_loop_time(t: Option<f64>) {
    LOOP_T.with(|c| c.set(t));
}

/// where the logo of area `idx` (a wall, or usize::MAX for the whole canvas) of canvas cc is at clock t:
/// (x, y, width, height, hue)
fn place(s: &Map<String, Value>, cc: usize, idx: usize, w: f64, h: f64, ar: f64, t: f64) -> Option<(f64, f64, f64, f64, i32)> {
    let lt = LOOP_T.with(|c| c.get());
    if sb(s, "dvdLoop", false) || lt.is_some() {
        let p = plan(s, w, h, ar, if idx == usize::MAX { 0 } else { idx });
        let (x, y, hue) = loop_at(&p, lt.unwrap_or(t));
        return Some((x, y, p.lw, p.lh, hue));
    }
    let mut g = states().lock().unwrap();
    let st = g.entry((cc, idx)).or_insert_with(|| {
        let seed = (t.to_bits() ^ ((cc as u64) << 32) ^ (idx as u64).wrapping_mul(0x9E3779B97F4A7C15)).wrapping_add(0x1234_5678);
        St::new(seed)
    });
    // moved on to the latest clock asked for (another picture of the same area may already have moved it)
    let dt = if st.t.is_nan() || t < st.t - 1.0 { 0.0 } else { (t - st.t).clamp(0.0, 0.1) };
    if st.t.is_nan() || t > st.t || t < st.t - 1.0 {
        st.t = t;
    }
    st.run(s, w, h, ar, dt);
    if st.key.is_empty() {
        return None;
    }
    Some((st.x, st.y, st.lw, st.lh, st.hue))
}

/// draws the logo of wall `i` (at ox, oy on a cw x ch canvas cc) into the wall's pattern picture q, at clock t
#[allow(clippy::too_many_arguments)]
pub fn draw(q: &mut Pixmap, s: &Map<String, Value>, cc: usize, i: usize, ox: f64, oy: f64, cw: f64, ch: f64, t: f64) {
    if !sb(s, "dvdOn", false) {
        return;
    }
    let Some(base) = sprite(s, None) else { return };
    let ar = base.width() as f64 / base.height() as f64;
    let wh = whole(s);
    let (w, h) = if wh { (cw, ch) } else { (q.width() as f64, q.height() as f64) };
    let Some((x, y, lw, lh, hue)) = place(s, cc, if wh { usize::MAX } else { i }, w, h, ar, t) else { return };
    let (x, y) = if wh { (x - ox, y - oy) } else { (x, y) };
    let spr = if sb(s, "dvdTint", true) { sprite(s, Some(hue)).unwrap_or(base) } else { base };
    let paint = PixmapPaint { quality: tiny_skia::FilterQuality::Bilinear, ..Default::default() };
    let tf = Transform::from_row(
        (lw / spr.width() as f64) as f32,
        0.0,
        0.0,
        (lh / spr.height() as f64) as f32,
        x as f32,
        y as f32,
    );
    q.draw_pixmap(0, 0, spr.as_ref().as_ref(), &paint, tf, None);
}

/// the status line: "Corner hits: 3 of 40 bounces (8%)", or the loop's numbers
pub fn stats(s: &Map<String, Value>, cc: usize, walls: usize) -> String {
    if sb(s, "dvdLoop", false) {
        let ps: Vec<Arc<Plan>> = {
            let g = plans().lock().unwrap();
            g.values().cloned().collect()
        };
        let Some(p) = ps.first() else { return String::new() };
        let tl = p.t;
        let (b, c): (usize, usize) = ps.iter().filter(|x| x.t == tl).fold((0, 0), |a, x| (a.0 + x.b, a.1 + x.c));
        let sp = p.vx.hypot(p.vy) / (0.25 * (p.wr + p.lw).min(p.hr + p.lh)).max(1.0);
        return format!(
            "Perfect loop: {tl} s · {b} bounces · {c} corner hit{} per loop · speed {sp:.1}×{}",
            if c == 1 { "" } else { "s" },
            if sp > sf(s, "dvdSpeed", 1.0) * 1.5 { " (use a longer loop to slow it down)" } else { "" }
        );
    }
    let g = states().lock().unwrap();
    let (mut b, mut c) = (0, 0);
    for ((k, i), st) in g.iter() {
        if *k == cc && (whole(s) == (*i == usize::MAX)) && (*i == usize::MAX || *i < walls) {
            b += st.b;
            c += st.c;
        }
    }
    format!(
        "Corner hits: {c} of {b} bounces{}",
        if b > 0 { format!(" ({}%)", (c as f64 / b as f64 * 100.0).round()) } else { String::new() }
    )
}
