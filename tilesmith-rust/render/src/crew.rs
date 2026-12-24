//! The LED build crew in the Classic style: the technician (worker() in index.html, a flat vector person), the tile
//! they carry (cab()) and where they stand for each step of the build (drawWallTech()).
use crate::build::{Ph, WS, D};
use crate::c2d::{col, shade, C2};
use serde_json::{Map, Value};
use std::f64::consts::PI;
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::Pixmap;

/// one crew member: name, skin colour, face photo, hair colour
#[derive(Clone)]
pub struct Mem {
    pub name: String,
    pub skin: String,
    pub face: Option<Arc<Pixmap>>,
    pub hair: String,
}

const HAIR: [&str; 6] = ["#2b1d14", "#4a3020", "#6b4a2b", "#14100c", "#0f0f0f", "#1c1410"];

/// defCrew()
fn def_crew() -> Vec<Mem> {
    [
        ("Marcus", "#8d5524"),
        ("Elena", "#e0ac69"),
        ("David", "#f1c27d"),
        ("Chen", "#ffdbac"),
        ("Priya", "#c68642"),
        ("Malik", "#5c3a21"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (n, s))| Mem {
        name: n.to_string(),
        skin: s.to_string(),
        face: None,
        hair: HAIR[i].to_string(),
    })
    .collect()
}

struct Store {
    key: u64,
    crew: Arc<Vec<Mem>>,
    logo_key: u64,
    logo: Option<Arc<Pixmap>>,
}

fn store() -> &'static Mutex<Store> {
    static S: OnceLock<Mutex<Store>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(Store {
            key: u64::MAX,
            crew: Arc::new(def_crew()),
            logo_key: u64::MAX,
            logo: None,
        })
    })
}

fn hash_of<T: std::hash::Hash>(v: T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// the crew list from the project file (an empty list keeps the default crew, as today's app does)
pub fn set_crew(v: Option<&Value>) {
    let txt = v.map(|v| v.to_string()).unwrap_or_default();
    let key = hash_of(&txt);
    let mut st = store().lock().unwrap();
    if st.key == key {
        return;
    }
    st.key = key;
    let list = v.and_then(|v| v.as_array()).filter(|a| !a.is_empty());
    st.crew = Arc::new(match list {
        None => def_crew(),
        Some(a) => a
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let g = |k: usize| c.get(k).and_then(|x| x.as_str()).unwrap_or("");
                Mem {
                    name: g(0).to_string(),
                    skin: if g(1).is_empty() { "#e0ac69".into() } else { g(1).into() },
                    face: c.get(2).and_then(|x| x.as_str()).and_then(crate::img::data_url),
                    hair: if g(3).is_empty() { HAIR[i % HAIR.len()].into() } else { g(3).into() },
                }
            })
            .collect(),
    });
}

/// the uploaded vest logo (a data: URL, or None)
pub fn set_logo(url: Option<&str>) {
    let key = hash_of(url);
    let mut st = store().lock().unwrap();
    if st.logo_key == key {
        return;
    }
    st.logo_key = key;
    st.logo = url.and_then(crate::img::data_url);
}

pub fn crew() -> Arc<Vec<Mem>> {
    store().lock().unwrap().crew.clone()
}
fn logo() -> Option<Arc<Pixmap>> {
    store().lock().unwrap().logo.clone()
}

/// how the crew is dressed (Technicians settings)
pub struct Look {
    pub hat: String,
    pub vest: String,
    pub logo: String,
    pub logo_img: Option<Arc<Pixmap>>,
    /// crew details and name tags
    pub cd: bool,
}

impl Look {
    pub fn of(s: &Map<String, Value>) -> Look {
        let g = |k: &str, d: &str| s.get(k).and_then(|v| v.as_str()).unwrap_or(d).to_string();
        Look {
            hat: g("hat", "#ffcc00"),
            vest: g("vest", "#b6ff00"),
            logo: g("logo", "TILESMITH"),
            logo_img: logo(),
            cd: s.get("cd").and_then(|v| v.as_bool()).unwrap_or(true),
        }
    }
}

/// a technician's pose (the o of worker())
pub struct Pose<'a> {
    /// facing angle
    pub th: f64,
    /// how much they walk (0..1)
    pub mv: f64,
    /// gait phase
    pub g: f64,
    /// lift of the carried tile (place step)
    pub u: f64,
    pub carry: bool,
    pub lock: bool,
    pub shake: f64,
    pub hands: Option<[(f64, f64); 2]>,
    pub m: &'a Mem,
}

// STY: the Classic proportions
const HR: f64 = 0.1;
const HY: f64 = 0.1;
const VB: f64 = 1.0;
const SW: f64 = 1.05;
const ARM: f64 = 1.0;
const LEG: f64 = 1.0;
const SHIRT: &str = "#2b6cb0";
const PANTS: &str = "#1f2937";
const GLOVE: &str = "#fb923c";

/// worker(): the technician with their feet at x, y, size s
pub fn worker(c: &mut C2, x: f64, y: f64, s: f64, o: &Pose, lk: &Look, t: f64) {
    let th = o.th;
    let (sn, cs) = th.sin_cos();
    let (f, sd) = (sn.abs(), cs.abs());
    let l = if cs < 0.0 { -1.0 } else { 1.0 };
    let mv = o.mv;
    let m = o.m;
    let sk = m.skin.as_str();
    let hair = if m.hair.is_empty() { "#2b1d14" } else { m.hair.as_str() };
    let back = sn < -0.1;
    let bob = (o.g.sin()).abs() * 0.02 * s * mv + (t * 2.0).sin() * 0.004 * s;
    let w = (0.15 + 0.2 * f) * s * SW;
    // outlines are off in the Classic style (STY.out = 0)
    let lw = 0.5;
    let ol = col("rgba(0,0,0,0)");
    c.save();
    c.round_joins(true);
    c.line_width(lw);
    c.stroke_style(ol);
    // shadow
    c.save();
    c.translate(x, y);
    c.fill_hex("rgba(0,0,0,.3)");
    c.begin();
    c.ellipse(0.0, 0.0, 0.2 * s * (0.55 + 0.45 * f), 0.028 * s, 0.0);
    c.fill();
    c.restore();
    c.translate(x, y - bob);
    c.scale(l, 1.0);
    let hs: Option<[(f64, f64); 2]> = o.hands.map(|h| {
        let mut v = [((h[0].0 - x) * l, h[0].1 - (y - bob)), ((h[1].0 - x) * l, h[1].1 - (y - bob))];
        if v[1].0 < v[0].0 {
            v.swap(0, 1);
        }
        v
    });
    let leg = |c: &mut C2, i: usize| {
        let ph = o.g + i as f64 * PI;
        let a = ph.sin() * 0.55 * mv * sd;
        let bd = (-(ph + 0.7).sin()).max(0.0) * 0.8 * mv * sd;
        c.save();
        c.translate(if i == 1 { 1.0 } else { -1.0 } * 0.07 * s * f, -0.37 * s);
        c.rotate(a);
        c.fill_hex(PANTS);
        c.rr(-0.048 * s * LEG, -0.02 * s, 0.096 * s * LEG, 0.22 * s, 0.03 * s);
        c.fill();
        c.stroke();
        c.translate(0.0, 0.19 * s);
        c.rotate(bd);
        c.rr(-0.042 * s * LEG, 0.0, 0.084 * s * LEG, 0.19 * s, 0.025 * s);
        c.fill();
        c.stroke();
        c.fill_hex("#4a3524");
        c.rr(-0.05 * s + 0.02 * s * sd, 0.15 * s, 0.13 * s, 0.05 * s, 0.02 * s);
        c.fill();
        c.stroke();
        c.fill_hex("#1a1a1a");
        c.fill_rect(-0.05 * s + 0.02 * s * sd, 0.195 * s, 0.13 * s, 0.012 * s);
        c.restore();
    };
    let arm = |c: &mut C2, i: usize| {
        let ax = if i == 1 { 1.0 } else { -1.0 } * w / 2.0 * 0.9;
        let ay = -0.69 * s;
        let (l1, l2) = (0.16 * s, 0.155 * s);
        let (a1, a2);
        let mut k = 1.0;
        if let Some(tg) = hs.map(|h| h[i]) {
            let (dx, dy) = (tg.0 - ax, tg.1 - ay);
            let len = (0.06 * s).max(dx.hypot(dy));
            let a0 = dx.atan2(dy);
            if len >= (l1 + l2) * 0.999 {
                k = (len / (l1 + l2)).min(1.5);
                a1 = a0;
                a2 = a0;
            } else {
                let al = ((l1 * l1 + len * len - l2 * l2) / (2.0 * l1 * len)).clamp(-1.0, 1.0).acos();
                let tt = if (a0 + al).cos() >= (a0 - al).cos() { a0 + al } else { a0 - al };
                a1 = tt;
                a2 = (dx - tt.sin() * l1).atan2(dy - tt.cos() * l1);
            }
        } else {
            let mut a = (o.g + i as f64 * PI + PI).sin() * 0.6 * mv * sd;
            if o.carry {
                a = 1.25 + o.u * 1.6;
            }
            if o.lock {
                a = 2.85 + o.shake * 0.1;
            }
            a1 = a;
            a2 = a;
        }
        let (u1, u2) = (l1 * k, l2 * k);
        c.save();
        c.translate(ax, ay);
        c.rotate(-a1);
        c.fill_hex(SHIRT);
        c.rr(-0.036 * s * ARM, -0.02 * s, 0.072 * s * ARM, u1 + 0.04 * s, 0.03 * s);
        c.fill();
        c.stroke();
        c.translate(0.0, u1);
        c.rotate(-(a2 - a1));
        c.rr(-0.031 * s * ARM, -0.02 * s, 0.062 * s * ARM, u2 + 0.005 * s, 0.026 * s);
        c.fill();
        c.stroke();
        c.fill_hex(GLOVE);
        c.begin();
        c.circle(0.0, u2, 0.038 * s * ARM);
        c.fill();
        c.stroke();
        c.restore();
    };
    c.save();
    c.scale(1.0, VB);
    leg(c, 1);
    leg(c, 0);
    arm(c, 1);
    if back {
        arm(c, 0);
    }
    c.save();
    c.translate(0.0, -0.37 * s);
    c.rotate(0.07 * mv);
    c.translate(0.0, 0.37 * s);
    c.fill_hex(SHIRT);
    c.rr(-w / 2.0, -0.74 * s, w, 0.4 * s, 0.05 * s);
    c.fill();
    c.stroke();
    c.fill_hex(&lk.vest);
    c.rr(-w / 2.0, -0.73 * s, w, 0.36 * s, 0.04 * s);
    c.fill();
    c.stroke();
    if sn > 0.2 {
        c.fill_hex(SHIRT);
        c.begin();
        c.move_to(-0.05 * s * f, -0.73 * s);
        c.line_to(0.05 * s * f, -0.73 * s);
        c.line_to(0.0, -0.64 * s);
        c.close();
        c.fill();
        c.stroke();
        c.begin();
        c.move_to(0.0, -0.64 * s);
        c.line_to(0.0, -0.37 * s);
        c.stroke();
    }
    c.fill_hex("#d8dde2");
    c.fill_rect(-w / 2.0 + lw, -0.64 * s, w - 2.0 * lw, 0.026 * s);
    c.fill_rect(-w / 2.0 + lw, -0.47 * s, w - 2.0 * lw, 0.026 * s);
    c.save();
    c.scale(l, 1.0);
    if back && f > 0.35 {
        let (bw, bh, by) = (0.3 * s * f, 0.12 * s, -0.612 * s);
        if let Some(im) = &lk.logo_img {
            let r = (bw / im.width() as f64).min(bh / im.height() as f64);
            let (iw, ih) = (im.width() as f64 * r, im.height() as f64 * r);
            c.image(im, -iw / 2.0, by + (bh - ih) / 2.0, iw, ih);
        } else if !lk.logo.is_empty() {
            c.fill_hex("#111");
            c.text_mid(&lk.logo, 0.0, by + bh / 2.0, bh * 0.62, Some(bw));
        }
    } else if lk.cd && !m.name.is_empty() && sn > -0.1 {
        let tw = 0.21 * s * f.max(0.55);
        let tt = 0.12 * s;
        let tx = l * sd * w * 0.17;
        let ty = -0.64 * s;
        c.stroke_style(col("#8a8f96"));
        c.line_width((0.006 * s).max(1.0));
        c.begin();
        c.move_to(tx - tw * 0.3, -0.73 * s);
        c.line_to(tx - tw * 0.12, ty);
        c.move_to(tx + tw * 0.3, -0.73 * s);
        c.line_to(tx + tw * 0.12, ty);
        c.stroke();
        c.fill_hex("#fff");
        c.rr(tx - tw / 2.0, ty, tw, tt, 0.012 * s);
        c.fill();
        c.fill_hex("#0a8f4d");
        c.fill_rect(tx - tw / 2.0 + 0.004 * s, ty + 0.004 * s, tw - 0.008 * s, 0.026 * s);
        c.fill_hex("#000");
        c.text_mid(&m.name, tx, ty + 0.078 * s, 0.05 * s, Some(tw * 0.9));
        c.stroke_style(ol);
        c.line_width(lw);
    }
    c.restore();
    c.restore();
    c.restore();
    // head
    let hr = HR * s;
    let hx = 0.02 * s * sd;
    let hy = -(0.74 * VB + HY) * s;
    c.fill_style(shade(sk, 0.82));
    c.rr(-0.032 * s, -0.76 * VB * s, 0.064 * s, 0.07 * s, 0.015 * s);
    c.fill();
    c.stroke();
    c.fill_hex(sk);
    let ear = |c: &mut C2, ex: f64| {
        c.begin();
        c.ellipse(ex, hy + 0.012 * s, 0.022 * s, 0.03 * s, 0.0);
        c.fill();
        c.stroke();
    };
    if f > 0.6 {
        ear(c, hx - hr * 0.95);
        ear(c, hx + hr * 0.95);
    } else if sd > 0.5 {
        ear(c, hx - hr * (0.1 + 0.75 * f));
    }
    c.begin();
    c.ellipse(hx, hy, hr * 0.95, hr * 1.05, 0.0);
    c.fill();
    c.stroke();
    if sd > 0.55 && !back {
        c.begin();
        c.ellipse(hx + hr * 0.92 * sd, hy + 0.012 * s, hr * 0.17, hr * 0.2, 0.0);
        c.fill();
        c.stroke();
    }
    c.save();
    c.begin();
    c.ellipse(hx, hy, hr * 0.95, hr * 1.05, 0.0);
    c.clip();
    c.fill_hex(hair);
    if back {
        c.fill_rect(hx - hr, hy - hr * 1.1, hr * 2.0, hr * 2.2);
    } else {
        c.fill_rect(hx - hr, hy - hr * 1.1, hr * 2.0, hr * 0.72);
        c.fill_rect(hx - hr, hy - hr * 1.1, hr * (0.35 + 0.85 * (1.0 - f)), hr * 1.5);
        if f > 0.6 {
            c.fill_rect(hx + hr * 0.7, hy - hr * 1.1, hr * 0.35, hr);
        }
    }
    c.restore();
    if sn > 0.15 {
        c.save();
        c.scale(l, 1.0);
        c.translate(l * (hx + hr * 0.3 * sd), hy + 0.012 * s);
        c.scale(0.5 + 0.5 * f, 1.0);
        if let Some(fc) = &m.face {
            c.save();
            c.begin();
            c.ellipse(0.0, 0.0, hr * 0.9, hr * 1.0, 0.0);
            c.clip();
            let q = (2.0 * hr / fc.width() as f64).max(2.1 * hr / fc.height() as f64);
            let (iw, ih) = (fc.width() as f64 * q, fc.height() as f64 * q);
            c.image(fc, -iw / 2.0, -ih / 2.0, iw, ih);
            c.restore();
        } else {
            c.line_width((0.007 * s).max(1.0));
            c.fill_hex("#1a1a1a");
            for e in [-1.0, 1.0] {
                c.begin();
                c.circle(e * hr * 0.36, -hr * 0.1, hr * 0.09);
                c.fill();
            }
            c.stroke_style(col("#7a2e2e"));
            c.begin();
            c.arc(0.0, hr * 0.26, hr * 0.24, 0.2 * PI, 0.8 * PI);
            c.stroke();
        }
        c.restore();
    }
    // hard hat
    c.line_width(lw);
    c.stroke_style(ol);
    c.fill_hex(&lk.hat);
    c.begin();
    c.ellipse_arc(hx, hy - hr * 0.15, hr * 1.12, hr, 0.0, PI, 2.0 * PI);
    c.close();
    c.fill();
    c.stroke();
    c.rr(hx - hr * 1.22, hy - hr * 0.2, hr * 2.44 + 0.07 * s * sd, hr * 0.22, hr * 0.1);
    c.fill();
    c.stroke();
    c.fill_hex("rgba(255,255,255,.3)");
    c.rr(hx - hr * 0.12, hy - hr * 1.12, hr * 0.24, hr * 0.9, hr * 0.1);
    c.fill();
    c.fill_hex("rgba(255,255,255,.35)");
    c.begin();
    c.ellipse(hx - hr * 0.5, hy - hr * 0.75, hr * 0.18, hr * 0.1, -0.5);
    c.fill();
    if !back {
        c.save();
        c.scale(1.0, VB);
        arm(c, 0);
        c.restore();
    }
    c.restore();
}

/// cab(): the carried tile (dark face, frame, amber corner marks, handle), centred on x, y at scale k
pub fn cab(c: &mut C2, x: f64, y: f64, tw: f64, th: f64, k: f64) {
    let (w, h, pn) = (tw * k, th * k, (7.0 * k).max(2.0));
    c.fill_hex("#1b2028");
    c.fill_rect(x - w / 2.0, y - h / 2.0, w, h);
    c.stroke_style(col("#8ea0b0"));
    c.line_width((2.0 * k).max(1.0));
    c.stroke_rect(x - w / 2.0, y - h / 2.0, w, h);
    c.fill_hex("#e8c11c");
    for (qx, qy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        c.fill_rect(
            x + qx * w / 2.0 - if qx > 0.0 { pn } else { 0.0 },
            y + qy * h / 2.0 - if qy > 0.0 { pn } else { 0.0 },
            pn,
            pn,
        );
    }
    c.fill_hex("#000");
    c.fill_rect(x - w * 0.12, y - 4.0 * k, w * 0.24, 8.0 * k);
}

/// the wall a technician works on, in the coordinates of the picture drawn into (the wall's own rectangle)
pub struct Wall<'a> {
    pub ww: f64,
    pub wh: f64,
    /// tile size of the wall
    pub tw: f64,
    pub th: f64,
    pub corner: &'a str,
    /// the slot being filled (x, y, w, h), already moved by the flown wall's hang
    pub slot: (f64, f64, f64, f64),
    /// canvas height (the tech is never taller than 42% of it)
    pub ch: f64,
    /// the wall's left edge on the canvas (the walk's gait follows the place on the canvas)
    pub cx: f64,
}

/// techBox(): technician size, and the scale of the carried tile
pub(crate) fn tech_box(w: &Wall) -> (f64, f64) {
    let sz = 6f64.max((w.th * 2.4).min(w.ch * 0.42).min(w.wh / 1.05).min(w.ww / 0.85));
    (sz, 1f64.min(sz / (w.th * 2.4)).min(0.45 * sz / w.tw))
}

/// a box (x0, y0, x1, y1) that holds everything draw_tech draws for this wall at this moment
pub fn tech_bounds(w: &Wall) -> (f64, f64, f64, f64) {
    let (sz, _) = tech_box(w);
    let (sx, sy, tw, th) = w.slot;
    let r = sz * 1.3 + tw.max(th);
    (
        (sx - r).max(0.0),
        (sy - sz * 1.4).max(0.0),
        (sx + tw + r).min(w.ww),
        (sy + th + sz * 1.4).min(w.wh),
    )
}

/// drawWallTech(): the technician and the carried tile for the current step (walk in, move, place, lock, walk out),
/// clipped to the wall. `ox, oy` move the drawing (when drawn into a smaller picture)
#[allow(clippy::too_many_arguments)]
pub fn draw_tech(pm: &mut Pixmap, ox: f64, oy: f64, w: &Wall, ws: &WS, lk: &Look, crew: &[Mem], t: f64) {
    if ws.ph == Ph::Hoist || ws.ph == Ph::Wait || ws.ph == Ph::Done || ws.n == 0 {
        return;
    }
    let (sx0, sy0, tw, th) = w.slot;
    let (l0, r0, t0, b0) = (0.0, w.ww, 0.0, w.wh);
    let (sz, cs) = tech_box(w);
    let sx = l0 + sx0 + tw / 2.0;
    let cy = t0 + sy0 + th / 2.0;
    let sy = t0 + sy0 + th - w.th * 0.05;
    let p = (ws.pt / D[ws.ph as usize]).min(1.0);
    let ef = if w.corner.to_ascii_lowercase().contains("right") { -1.0 } else { 1.0 };
    let (lo, hi) = (l0 + 0.31 * sz, r0 - 0.31 * sz);
    let fits = |v: f64| v >= lo && v <= hi;
    let gap = 0.05 * sz;
    let pref = sx - ef * (tw / 2.0 + gap);
    let alt = sx + ef * (tw / 2.0 + gap);
    let xs = if fits(pref) {
        pref
    } else if fits(alt) {
        alt
    } else if lo > hi {
        (l0 + r0) / 2.0
    } else {
        lo.max(hi.min(pref))
    };
    let sf = if sx > xs + 1.0 {
        1.0
    } else if sx < xs - 1.0 {
        -1.0
    } else {
        ef
    };
    let low = l0 + if ef > 0.0 { 0.31 } else { 0.5 } * sz;
    let hiw = r0 - if ef > 0.0 { 0.5 } else { 0.31 } * sz;
    let st = if ef > 0.0 { low.min(hiw) } else { low.max(hiw) };
    let off = if ef > 0.0 { l0 - 0.6 * sz } else { r0 + 0.6 * sz };
    let def = Mem {
        name: String::new(),
        skin: "#e0ac69".into(),
        face: None,
        hair: "#2b1d14".into(),
    };
    let m = if !crew.is_empty() && ws.m >= 0 {
        &crew[ws.m as usize % crew.len()]
    } else {
        &def
    };
    let ss = |q: f64| q * q * (3.0 - 2.0 * q);
    let (wd, side) = (0.75, 0.3);
    let a = |f: f64, b: f64| if f > 0.0 { b } else { PI - b };
    let yy = (t0 + 0.99 * sz).max((b0 - 0.045 * sz).min(sy));
    let mut x = xs;
    let mut ang = a(ef, wd);
    let (mut mv, mut carry, mut u) = (0.0, false, 0.0);
    match ws.ph {
        Ph::Walkin => {
            x = off + (st - off) * p;
            mv = 1.0;
            carry = true;
        }
        Ph::Move => {
            x = st + (xs - st) * (1.0 - (1.0 - p) * (1.0 - p));
            mv = if (xs - st).abs() > 2.0 { 1.0 - p * p * p } else { 0.0 };
            carry = true;
        }
        Ph::Place => {
            let (a0, a1) = (a(ef, wd), a(sf, side));
            ang = a0 + (a1 - a0) * ss((p / 0.45).min(1.0));
            carry = true;
            u = p;
        }
        Ph::Lock => {
            ang = a(sf, side);
            u = 1.0;
        }
        Ph::Walkout => {
            let a0 = a(sf, side);
            let xf = -ef;
            if sf == xf {
                ang = a0 + (a(xf, wd) - a0) * ss((p / 0.4).min(1.0));
            } else {
                let bk = if sf > 0.0 { -PI / 2.0 } else { 1.5 * PI };
                let en = if sf > 0.0 { -PI - wd } else { 2.0 * PI + wd };
                ang = if p < 0.25 {
                    a0 + (bk - a0) * ss(p / 0.25)
                } else {
                    bk + (en - bk) * ss(((p - 0.25) / 0.3).min(1.0))
                };
            }
            let q = ((p - 0.2) / 0.8).max(0.0);
            x = xs + (off - xs) * q.powf(1.7);
            mv = (p / 0.3).min(1.0);
        }
        _ => {}
    }
    let (mut tx, mut ty, mut ts, mut show) = (0.0, 0.0, 1.0, false);
    if carry {
        let hw0 = tw * cs / 2.0;
        let hx = (l0 + hw0).max((r0 - hw0).min(x + if ang.cos() < 0.0 { -1.0 } else { 1.0 } * 0.27 * sz * ang.cos().abs()));
        let hy = yy - 0.5 * sz;
        let kk = if ws.ph == Ph::Place { ss(((p - 0.3) / 0.7).max(0.0)) } else { 0.0 };
        tx = hx + (sx - hx) * kk;
        ty = hy + (cy - hy) * kk;
        ts = cs + (1.0 - cs) * kk;
        show = true;
    } else if ws.ph == Ph::Lock {
        tx = sx;
        ty = cy;
        show = true;
    }
    let mut c = C2::new(pm);
    c.translate(ox, oy);
    c.save();
    c.begin();
    c.rect(l0, t0, r0 - l0, b0 - t0);
    c.clip();
    if show {
        cab(&mut c, tx, ty, tw, th, ts);
    }
    let hands = if show {
        let hw = tw * ts / 2.0;
        let top = ty - th * ts / 2.0;
        let ins = (0.045 * sz).min(hw * 0.45).min(th * ts * 0.45);
        let j = if ws.ph == Ph::Lock { (ws.pt * 40.0).sin() * 0.006 * sz } else { 0.0 };
        Some([(tx - hw + ins, top + ins + j), (tx + hw - ins, top + ins - j)])
    } else {
        None
    };
    let pose = Pose {
        th: ang,
        mv,
        g: (x + w.cx) / (sz * 0.2),
        u,
        carry,
        lock: ws.ph == Ph::Lock,
        shake: (ws.pt * 40.0).sin(),
        hands,
        m,
    };
    worker(&mut c, x, yy, sz, &pose, lk, t);
    c.restore();
}

/// drawRig(): the flying bar the top row hangs from and the motor chains running up out of the top of the wall; dy =
/// how far the built part hangs below its place
pub fn draw_rig(pm: &mut Pixmap, ww: f64, tw: f64, th: f64, dy: f64) {
    let (x0, x1, yb) = (0.0, ww, dy);
    if yb <= 1.0 {
        return;
    }
    let h = 4f64.max((th * 0.12).min(28.0));
    let bt = yb - h;
    let n = 2f64.max(6f64.min((ww / (tw * 2.5)).round() + 1.0)) as usize;
    let lw = 1.5f64.max(h * 0.22);
    let mut c = C2::new(pm);
    for i in 0..n {
        let x = x0 + (x1 - x0) * (i as f64 + 0.5) / n as f64;
        c.stroke_style(col("#9aa3ab"));
        c.line_width(lw);
        c.line_dash(&[lw * 1.6, lw * 0.9], -dy);
        c.begin();
        c.move_to(x, 0.0);
        c.line_to(x, bt - lw * 1.5);
        c.stroke();
        c.line_dash(&[], 0.0);
        c.fill_hex("#c9a227");
        c.begin();
        c.move_to(x - lw * 1.4, bt);
        c.line_to(x + lw * 1.4, bt);
        c.line_to(x, bt - lw * 2.2);
        c.close();
        c.fill();
    }
    c.fill_hex("#4b535c");
    c.fill_rect(x0, bt, x1 - x0, h);
    c.fill_hex("#8a949e");
    c.fill_rect(x0, bt, x1 - x0, (h * 0.2).max(1.0));
    c.fill_hex("#2c3238");
    c.fill_rect(x0, yb - (h * 0.2).max(1.0), x1 - x0, (h * 0.2).max(1.0));
}

/// the lock sparkle: a ring growing out of the tile centre (x, y) and fading, age a 0..1
pub fn sparkle(pm: &mut Pixmap, ox: f64, oy: f64, ww: f64, wh: f64, x: f64, y: f64, r: f64, a: f64) {
    let mut c = C2::new(pm);
    c.translate(ox, oy);
    c.begin();
    c.rect(0.0, 0.0, ww, wh);
    c.clip();
    c.stroke_style(tiny_skia::Color::from_rgba8(255, 255, 200, ((1.0 - a) * 255.0).round() as u8));
    c.line_width(6.0 * (1.0 - a) + 1.0);
    c.begin();
    c.circle(x, y, a * r * 0.9);
    c.stroke();
}
