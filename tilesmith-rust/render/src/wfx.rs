//! Wiring animation (Animation Options › Wiring animation): pixel-art effects that play over the data paths and power
//! runs on the canvas and every output. Data: Signal packets, Run the cable, Light pulse, Data snake, Binary stream.
//! Power: Electric arc, Power up, Firecon, Plasma, Spark shower, Overload. Drawn on a coarse pixel layer, about 20
//! pixels to a tile, scaled up blocky. Ported from wfx and wfxDraw() in index.html. Sparkle, lightning and fire follow
//! pixelfx (MIT licence, github.com/patch-gg/pixelfx), whose lightning and fire adapt Sprite Fusion's open-source pixel
//! effects (MIT licence, Hugo Duprez).
use crate::c2d::col as css;
use crate::overlay::{PC, PHC, POWC};
use crate::Plans;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use tilesmith_core::eng::Pieces;
use tilesmith_core::project::Canvas;
use tiny_skia::{BlendMode, Color, FilterQuality, Paint, Pixmap, PixmapPaint, Rect, Transform};

pub const WFXD: [&str; 6] = [
    "Off",
    "Signal packets",
    "Run the cable",
    "Light pulse",
    "Data snake",
    "Binary stream",
];
pub const WFXP: [&str; 7] = [
    "Off",
    "Electric arc",
    "Power up",
    "Firecon",
    "Plasma",
    "Spark shower",
    "Overload",
];
const FIRE: [&str; 9] = [
    "#ffffff", "#fff3a6", "#ffe26b", "#ffc23d", "#ff8a2a", "#f2561d", "#c9281f", "#8a1f17",
    "#4a1712",
];
const RUN: f64 = 0.32;
const HOLD: f64 = 4.5;

fn sv<'a>(s: &'a Map<String, Value>, k: &str) -> &'a str {
    s.get(k).and_then(|v| v.as_str()).unwrap_or("Off")
}
fn flag(s: &Map<String, Value>, k: &str) -> bool {
    s.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// the data animation shows (an LED processor picked and data paths shown)
pub fn data_on(s: &Map<String, Value>) -> bool {
    sv(s, "wfxD") != "Off" && flag(s, "showData") && tilesmith_core::wiring::proc_on(s)
}
/// the power animation shows (a power distribution set up and power runs shown)
pub fn power_on(s: &Map<String, Value>) -> bool {
    sv(s, "wfxP") != "Off" && flag(s, "showPow") && tilesmith_core::power::pd_on(s)
}
/// wfxOn(): is a wiring animation showing (the canvas keeps redrawing)
pub fn on(s: &Map<String, Value>) -> bool {
    data_on(s) || power_on(s)
}

/// Math.round
fn jr(v: f64) -> f64 {
    (v + 0.5).floor()
}
fn hsh(a: f64, b: f64) -> f64 {
    let x = (a * 127.1 + b * 311.7).sin() * 43758.5453;
    x - x.floor()
}
/// rnd(s): the seeded random numbers of today's app
struct Rnd(f64);
impl Rnd {
    fn new(s: f64) -> Rnd {
        Rnd(s)
    }
    fn next(&mut self) -> f64 {
        let v = (self.0 * 1664525.0 + 1013904223.0).trunc();
        self.0 = v.rem_euclid(4294967296.0);
        self.0 / 4294967296.0
    }
}
/// x|0
fn i32of(v: f64) -> f64 {
    (v.trunc() as i64 as i32) as f64
}

type Pt = (f64, f64);

/// the pixel layer: one layer pixel is split into dq x dq finer pixels
struct L {
    pm: Pixmap,
    dq: f64,
    alpha: f32,
}

impl L {
    fn sn(&self, v: f64) -> f64 {
        jr(v * self.dq) / self.dq
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Color) {
        let d = self.dq as f32;
        let Some(r) = Rect::from_xywh(x as f32 * d, y as f32 * d, w as f32 * d, h as f32 * d)
        else {
            return;
        };
        let mut p = Paint::default();
        let mut c = c;
        c.apply_opacity(self.alpha);
        p.set_color(c);
        p.anti_alias = true;
        self.pm.fill_rect(r, &p, Transform::identity(), None);
    }
    fn px(&mut self, x: f64, y: f64, c: Color) {
        let (a, b, s) = (self.sn(x), self.sn(y), 1.0 / self.dq);
        self.rect(a, b, s, s, c);
    }
    /// one whole layer pixel (drawn glyphs and icons keep their shape at any Detail)
    fn blk(&mut self, x: f64, y: f64, c: Color) {
        let (a, b) = (self.sn(x), self.sn(y));
        self.rect(a, b, 1.0, 1.0, c);
    }
    fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Color) {
        let n = (((x1 - x0).abs().max((y1 - y0).abs())) * self.dq).trunc() as i64;
        for i in 0..=n {
            let t = if n > 0 { i as f64 / n as f64 } else { 0.0 };
            self.px(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t, c);
        }
    }
    /// the alpha for a stamp drawn dq times as often, so overlapping see-through stamps keep the same strength
    fn aa(&self, a: f64, n: f64) -> f32 {
        (if n > 1.0 {
            1.0 - (1.0 - a.min(0.999)).powf(1.0 / n)
        } else {
            a
        }) as f32
    }
    /// a pixel packet: 3 x 3 block with a white core and a fading trail
    fn packet(&mut self, p: &[Pt], d: f64, c: Color) {
        for k in (1..=4).rev() {
            let (x, y, _) = along(p, (d - k as f64 * 2.2).max(0.0));
            self.alpha = 0.18 * (5 - k) as f32;
            let (a, b) = (self.sn(x), self.sn(y));
            self.rect(a - 1.0, b - 1.0, 2.0, 2.0, c);
        }
        self.alpha = 1.0;
        let (x, y, _) = along(p, d);
        let (sx, sy) = (self.sn(x), self.sn(y));
        if self.dq < 2.0 {
            self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, c);
            self.px(x, y, Color::WHITE);
            return;
        }
        let st = 1.0 / self.dq;
        let mut u = -1.5;
        while u < 1.5 {
            let mut v = -1.5;
            while v < 1.5 {
                let r = (u + 0.5 / self.dq).hypot(v + 0.5 / self.dq);
                if r <= 1.6 {
                    let k = if r >= 1.0 && r < 1.25 {
                        c
                    } else if r < 0.55 {
                        Color::WHITE
                    } else if r < 1.0 {
                        c
                    } else {
                        css("rgba(0,0,0,.35)")
                    };
                    self.rect(sx + u, sy + v, st, st, k);
                }
                v += st;
            }
            u += st;
        }
    }
    /// a four-point sparkle with a few flying bits, age a from 0 to 1
    fn sparkle(&mut self, x: f64, y: f64, a: f64, c: Color) {
        if a > 1.0 {
            return;
        }
        let r = jr(1.0 + 3.0 * (1.0 - a));
        let (x, y) = (self.sn(x), self.sn(y));
        let st = 1.0 / self.dq;
        self.alpha = (1.0 - a * 0.7) as f32;
        self.px(x, y, Color::WHITE);
        let mut i = st;
        while i <= r + 1e-6 {
            let k = if i > r - st / 2.0 { c } else { Color::WHITE };
            self.px(x + i, y, k);
            self.px(x - i, y, k);
            self.px(x, y + i, k);
            self.px(x, y - i, k);
            i += st;
        }
        if a < 0.5 {
            self.px(x + 1.0, y + 1.0, c);
            self.px(x - 1.0, y - 1.0, c);
            self.px(x + 1.0, y - 1.0, c);
            self.px(x - 1.0, y + 1.0, c);
        }
        let mut rr = Rnd::new(i32of(x * 31.0 + y * 17.0));
        let n = 5.0 * self.dq;
        let mut i = 0.0;
        while i < n {
            let g = rr.next() * 6.28;
            let d = 1.5 + a * 4.0 * (0.5 + rr.next());
            self.px(
                x + g.cos() * d,
                y + g.sin() * d + a * a * 4.0,
                if (i as i64) % 2 == 1 { c } else { Color::WHITE },
            );
            i += 1.0;
        }
        self.alpha = 1.0;
    }
    /// lightning: a dithered halo, a coloured body and a 1 px white core along jagged points
    fn bolt(&mut self, q: &[Pt], c: Color) {
        self.alpha = self.aa(0.28, self.dq.sqrt());
        for p in q.iter().step_by(2) {
            let (a, b) = (self.sn(p.0), self.sn(p.1));
            self.rect(a - 1.0, b - 1.0, 3.0, 3.0, c);
        }
        self.alpha = 1.0;
        let st = 1.0 / self.dq;
        let mut o = st;
        while o <= 1.0 + 1e-6 {
            for i in 1..q.len() {
                self.line(q[i - 1].0 + o, q[i - 1].1, q[i].0 + o, q[i].1, c);
            }
            o += st;
        }
        for i in 1..q.len() {
            self.line(q[i - 1].0, q[i - 1].1, q[i].0, q[i].1, Color::WHITE);
        }
    }
    fn jag(&self, r: &mut Rnd, p: &[Pt], d0: f64, d1: f64, amp: f64) -> Vec<Pt> {
        let mut o = vec![];
        let st = 5.0 / self.dq.sqrt();
        let mut d = d0;
        while d <= d1 {
            let (x, y, i) = along(p, d);
            let a = if i >= 1 { p[i - 1] } else { p[0] };
            let b = p[i.min(p.len() - 1)];
            let l = (b.0 - a.0).hypot(b.1 - a.1);
            let l = if l == 0.0 { 1.0 } else { l };
            let e = if d == d0 || d + st > d1 {
                0.0
            } else {
                (r.next() * 2.0 - 1.0) * amp
            };
            o.push((x + (-(b.1 - a.1) / l) * e, y + ((b.0 - a.0) / l) * e));
            d += st;
        }
        o
    }
    fn icon(&mut self, x: f64, y: f64, c: Color) {
        const BOLT: [&str; 5] = ["..##", ".##.", "####", ".##.", "##.."];
        for (j, r) in BOLT.iter().enumerate() {
            for (i, ch) in r.chars().enumerate() {
                if ch == '#' {
                    self.blk(x - 2.0 + i as f64, y - 2.0 + j as f64, c);
                }
            }
        }
    }

    /// one data port (points in layer pixels)
    fn data(&mut self, p: &[Pt], c: Color, t: f64, mode: &str, k: f64) {
        let len = plen(p);
        if len < 1.0 {
            return;
        }
        let st = 1.0 / self.dq;
        if mode == "Run the cable" {
            let r = run(p.len(), t, k * 0.9);
            if !r.done {
                let a = p[r.i];
                let b = p[(r.i + 1).min(p.len() - 1)];
                let (hx, hy) = (a.0 + (b.0 - a.0) * r.f, a.1 + (b.1 - a.1) * r.f);
                let l0 = plen(&p[..r.i + 1]);
                let end = l0 + (hx - a.0).hypot(hy - a.1);
                let mut d = 0.0;
                while d < end {
                    let (x, y, _) = along(p, d);
                    self.px(x, y, c);
                    d += st;
                }
                let (sx, sy) = (self.sn(hx), self.sn(hy));
                self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, Color::WHITE);
                self.px(hx, hy, c);
                self.sparkle(a.0, a.1, r.f * 1.4, c);
                return;
            }
        }
        match mode {
            "Light pulse" => {
                let (v, tl) = (55.0, 46.0);
                let h = (t * v + k * len * 0.5) % (len + tl);
                let mut j = tl;
                while j >= 0.0 {
                    let d = h - j;
                    if d >= 0.0 && d <= len {
                        let (x, y, _) = along(p, d);
                        self.alpha = self.aa(((1.0 - j / tl) * 1.3).min(1.0), self.dq);
                        let (sx, sy) = (self.sn(x), self.sn(y));
                        self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, c);
                        self.alpha = 1.0;
                        if j < 14.0 {
                            self.px(x, y, Color::WHITE);
                        }
                    }
                    j -= st;
                }
                self.alpha = 1.0;
                if h <= len {
                    let (x, y, _) = along(p, h);
                    let (sx, sy) = (self.sn(x), self.sn(y));
                    self.alpha = 0.4;
                    self.rect(sx - 3.0, sy - 3.0, 7.0, 7.0, c);
                    self.alpha = 1.0;
                    if self.dq > 1.0 {
                        self.rect(sx - 0.75, sy - 0.75, 1.5, 1.5, Color::WHITE);
                    } else {
                        self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, Color::WHITE);
                    }
                }
            }
            "Data snake" => {
                let sl = 16.0;
                let per = len + sl + 10.0;
                let h = (t * 22.0 + k * per * 0.5) % per;
                let mut l = 0.0;
                for i in 0..p.len() {
                    if i > 0 {
                        l += (p[i].0 - p[i - 1].0).hypot(p[i].1 - p[i - 1].1);
                    }
                    if l > h {
                        let cc = if ((t * 4.0 + i as f64).floor() as i64).rem_euclid(2) == 1 {
                            Color::WHITE
                        } else {
                            c
                        };
                        let (sx, sy) = (self.sn(p[i].0), self.sn(p[i].1));
                        self.rect(sx - 1.0, sy - 1.0, 2.0, 2.0, cc);
                    }
                }
                let mut j = sl;
                while j >= 0.0 {
                    let d = h - j;
                    if d >= 0.0 && d <= len {
                        let (x, y, _) = along(p, d);
                        let cc = if j == 0.0 || ((j / 2.0) as i64) % 2 == 0 {
                            Color::WHITE
                        } else {
                            c
                        };
                        let z = if j > 0.0 { 2.0 } else { 3.0 };
                        let (sx, sy) = (self.sn(x), self.sn(y));
                        self.rect(sx - 1.0, sy - 1.0, z, z, cc);
                    }
                    j -= 2.0;
                }
                if h <= len {
                    let (x, y, _) = along(p, h);
                    self.px(x + 1.0, y - 1.0, Color::BLACK);
                }
            }
            "Binary stream" => {
                const G0: [&str; 5] = ["###", "#.#", "#.#", "#.#", "###"];
                const G1: [&str; 5] = [".#.", "##.", ".#.", ".#.", "###"];
                let (sp, v) = (10.0, 12.0);
                let mut d = (t * v) % sp;
                while d < len {
                    let (x, y, _) = along(p, d);
                    let g = if hsh(jr((d - t * v) / sp) + 1000.0, k) > 0.5 {
                        G1
                    } else {
                        G0
                    };
                    for (j, r) in g.iter().enumerate() {
                        for (i, ch) in r.chars().enumerate() {
                            if ch == '#' {
                                self.blk(
                                    x - 1.0 + i as f64,
                                    y - 2.0 + j as f64,
                                    if j == 0 { Color::WHITE } else { c },
                                );
                            }
                        }
                    }
                    d += sp;
                }
            }
            _ => {
                let mut d = (t * 26.0 + k * 11.0) % 38.0;
                while d < len {
                    self.packet(p, d, c);
                    d += 38.0;
                }
            }
        }
    }

    /// one power circuit
    fn power(&mut self, p: &[Pt], c: Color, t: f64, mode: &str, k: f64) {
        let len = plen(p);
        if len < 1.0 {
            return;
        }
        let fq = (t * 12.0).floor();
        let st = 1.0 / self.dq;
        let fire = |i: usize| css(FIRE[i.min(8)]);
        match mode {
            "Electric arc" => {
                let seg = len * 0.22;
                let h = (t * 55.0 + k * len * 0.45) % (len + seg);
                let mut r = Rnd::new(fq * 97.0 + k * 13.0);
                let (d0, d1) = ((h - seg).max(0.0), len.min(h));
                if d1 - d0 > 6.0 {
                    let tr = self.jag(&mut r, p, d0, d1, 2.2);
                    self.bolt(&tr, c);
                    if r.next() < 0.6 && !tr.is_empty() {
                        let j = 1.0 + (r.next() * (tr.len() as f64 - 2.0)).floor();
                        let (x, y) = tr[(j.max(0.0) as usize).min(tr.len() - 1)];
                        let g = r.next() * 6.28;
                        let l = 3.0 + r.next() * 5.0;
                        let m = (
                            x + g.cos() * l * 0.5 + r.next() * 2.0 - 1.0,
                            y + g.sin() * l * 0.5,
                        );
                        self.bolt(&[(x, y), m, (x + g.cos() * l, y + g.sin() * l)], c);
                    }
                    if let Some(&e) = tr.last() {
                        self.sparkle(e.0, e.1, (t * 5.0) % 1.0 * 0.8, c);
                    }
                }
            }
            "Power up" => {
                let r = run(p.len(), t, k * 0.9);
                if !r.done && r.f < 0.7 {
                    let a = p[r.i];
                    let b = p[(r.i + 1).min(p.len() - 1)];
                    let l0 = plen(&p[..r.i + 1]);
                    let ls = (b.0 - a.0).hypot(b.1 - a.1);
                    if ls > 1.0 {
                        let mut rr = Rnd::new(fq * 31.0 + k);
                        let q = self.jag(&mut rr, p, l0, l0 + ls * (r.f * 1.5).min(1.0), 2.0);
                        self.bolt(&q, c);
                    }
                }
                for i in 0..=r.i {
                    let (x, y) = p[i];
                    let age = if r.done {
                        9.0
                    } else {
                        (r.u - i as f64 * RUN) / RUN
                    };
                    let pop = if age < 0.6 {
                        jr(2.0 * (1.0 - age / 0.6))
                    } else {
                        0.0
                    };
                    self.icon(x - 3.0, y - pop, if age < 0.3 { Color::WHITE } else { c });
                }
                if r.done {
                    let mut d = (t * 14.0) % 8.0;
                    while d < len {
                        let (x, y, _) = along(p, d);
                        let (sx, sy) = (self.sn(x), self.sn(y));
                        self.rect(sx, sy, 2.0, 1.0, c);
                        d += 8.0;
                    }
                }
            }
            "Firecon" => {
                let tail = 46.0;
                let h = (t * 42.0 + k * len * 0.45) % (len + tail + 30.0);
                let fh = ((fq as i64) >> 1) as f64;
                let mut d = 0.0;
                while d < len.min(h - tail) {
                    let (x, y, _) = along(p, d);
                    if hsh(d, fh) > 0.55 {
                        self.px(x, y, if hsh(d, fq) > 0.5 { fire(7) } else { fire(8) });
                    }
                    d += 3.0 / self.dq;
                }
                let mut d = (h - tail).max(0.0);
                while d <= len.min(h) {
                    let (x, y, _) = along(p, d);
                    let age = (h - d) / tail;
                    let n = hsh(jr(d * 4.0), fq);
                    let hh = jr((1.0 - age) * (1.0 - age) * 13.0 * (0.5 + 0.5 * n)
                        + if age < 0.08 { 3.0 } else { 1.0 });
                    let mut j = 0.0;
                    while j <= hh {
                        let f = if hh != 0.0 { j / hh } else { 0.0 };
                        let hw =
                            jr((1.0 - f) * if hh > 6.0 { 2.0 } else { 1.0 } * self.dq) / self.dq;
                        let sw = jr((hsh(d, fq + jr(j * self.dq)) * 2.0 - 1.0) * f * 1.6 * self.dq)
                            / self.dq;
                        let mut q = -hw;
                        while q <= hw + 1e-6 {
                            let ci = (f * 4.5 + age * 3.5 + q.abs() * 0.8 + 1.0)
                                .floor()
                                .clamp(0.0, 8.0) as usize;
                            self.px(x + q + sw, y - j, fire(ci));
                            q += st;
                        }
                        j += st;
                    }
                    d += 2.5 / self.dq;
                }
                let n = 14.0 * self.dq;
                let mut i = 0.0;
                while i < n {
                    let life = 1.2;
                    let ph = ((t + i * 0.37) % life) / life;
                    let d0 = h - tail * hsh(i, ((t + i * 0.37) / life).floor());
                    if d0 >= 0.0 && d0 <= len {
                        let (x, y, _) = along(p, d0);
                        self.px(
                            x + (ph * 6.0 + i).sin() * 2.0,
                            y - 3.0 - ph * 12.0,
                            fire(3 + (ph * 5.0).floor() as usize),
                        );
                    }
                    i += 1.0;
                }
                if h <= len {
                    let (x, y, _) = along(p, h);
                    let (sx, sy) = (self.sn(x), self.sn(y));
                    self.rect(sx - 1.0, sy - 1.0, 2.0, 2.0, fire(1));
                    self.sparkle(x, y - 1.0, (t * 7.0) % 1.0 * 0.7, fire(3));
                }
            }
            "Plasma" => {
                let mut d = 0.0;
                while d < len {
                    let (x, y, _) = along(p, d);
                    let w = (d * 0.35 - t * 9.0).sin() * 0.5 + 0.5;
                    let w2 = (d * 0.11 - t * 4.0 + k).sin() * 0.5 + 0.5;
                    let a = 0.25 + 0.75 * (w * w2).powf(1.5);
                    self.alpha = self.aa(0.2 + 0.5 * a, self.dq);
                    let (sx, sy) = (self.sn(x), self.sn(y));
                    self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, c);
                    self.alpha = 1.0;
                    if a > 0.85 {
                        if self.dq > 1.0 {
                            let r = 0.5 + 0.5 * (a - 0.85) / 0.15;
                            self.rect(sx - r, sy - r, 2.0 * r, 2.0 * r, Color::WHITE);
                        } else {
                            self.rect(sx - 1.0, sy - 1.0, 3.0, 3.0, Color::WHITE);
                        }
                    } else {
                        self.px(x, y, if a > 0.5 { Color::WHITE } else { c });
                    }
                    d += st;
                }
            }
            "Spark shower" => {
                for (i, &(x, y)) in p.iter().enumerate() {
                    let per = 1.4;
                    let off = hsh(i as f64 * 7.0, k) * per;
                    let ph = (t + off) % per;
                    if ph > 1.0 {
                        continue;
                    }
                    let mut r = Rnd::new(((t + off) / per).floor() * 131.0 + i as f64 * 17.0 + k);
                    if ph < 0.2 {
                        self.sparkle(x, y, ph * 5.0, fire(3));
                    }
                    let n = 10.0 * self.dq;
                    let sq = self.dq.sqrt();
                    let mut j = 0.0;
                    while j < n {
                        let ji = j as i64;
                        let vx = (r.next() * 2.0 - 1.0) * 18.0;
                        let vy = -8.0 - r.next() * 16.0;
                        let xx = x + vx * ph;
                        let mut yy = y + vy * ph + 40.0 * ph * ph;
                        let fl = y + 8.0;
                        if yy > fl {
                            yy = fl - (yy - fl) * 0.3;
                        }
                        self.alpha = (1.0 - ph).max(0.35) as f32;
                        let (sx, sy) = (self.sn(xx), self.sn(yy));
                        self.rect(
                            sx,
                            sy,
                            if ji % 4 != 0 { 1.0 } else { 2.0 } / sq,
                            1.0 / sq,
                            if ji % 3 != 0 { fire(2) } else { Color::WHITE },
                        );
                        self.px(xx - vx * 0.04, yy - (vy + 80.0 * ph) * 0.04, fire(4));
                        j += 1.0;
                    }
                    self.alpha = 1.0;
                }
            }
            "Overload" => {
                let u = (t + k * 1.3) % 7.0;
                let heat = if u < 4.0 {
                    u / 4.0
                } else if u < 5.0 {
                    1.0
                } else {
                    1.0 - (u - 5.0) / 2.0
                };
                let hr = [8, 7, 6, 5, 4, 3, 1].map(fire);
                let mut d = 0.0;
                while d < len {
                    let (x, y, _) = along(p, d);
                    let q = (heat * 1.4 - d / len * 0.6).clamp(0.0, 1.0);
                    if q >= 0.05 {
                        let j = (q * 6.0 + hsh((d * self.dq).floor(), (t * 10.0).floor()) * 0.8)
                            .floor() as i64;
                        self.px(x, y, hr[j.min(6) as usize]);
                        if q > 0.6 && hsh(d * 3.0 * self.dq, (t * 8.0).floor()) > 0.7 {
                            self.px(x, y - st, hr[(j - 1).clamp(0, 6) as usize]);
                        }
                    }
                    d += st;
                }
                for i in 0..10 {
                    let i = i as f64;
                    let life = 1.8;
                    let ph = ((t + i * 0.41) % life) / life;
                    let d0 = len * hsh(i * 3.0 + ((t + i * 0.41) / life).floor(), k);
                    let q = heat * 1.4 - d0 / len * 0.6;
                    if q < 0.6 {
                        continue;
                    }
                    let (x, y, _) = along(p, d0);
                    self.alpha = ((1.0 - ph) * 0.4) as f32;
                    let (sx, sy) = (
                        self.sn(x + (ph * 5.0 + i).sin() * 2.0),
                        self.sn(y - 3.0 - ph * 14.0),
                    );
                    self.rect(
                        sx - 1.0,
                        sy - 1.0,
                        2.0,
                        2.0,
                        css(if ph < 0.3 { "#7b6f72" } else { "#433d48" }),
                    );
                }
                self.alpha = 1.0;
            }
            _ => {}
        }
    }
}

fn plen(p: &[Pt]) -> f64 {
    p.windows(2)
        .map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1))
        .sum()
}
/// the point at distance d along the path, and the index of the point after it
fn along(p: &[Pt], d: f64) -> (f64, f64, usize) {
    let mut l = 0.0;
    for i in 1..p.len() {
        let (a, b) = (p[i - 1], p[i]);
        let s = (b.0 - a.0).hypot(b.1 - a.1);
        if d <= l + s {
            let f = if s != 0.0 { (d - l) / s } else { 0.0 };
            return (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f, i);
        }
        l += s;
    }
    let e = p[p.len() - 1];
    (e.0, e.1, (p.len() - 1).max(1).min(p.len() - 1))
}

struct Run {
    u: f64,
    i: usize,
    f: f64,
    done: bool,
}
/// the run of a cable laid tile by tile: the tile reached, how far to the next, and whether it is done
fn run(n: usize, t: f64, ph: f64) -> Run {
    let cyc = n as f64 * RUN + HOLD;
    let u = ((t + ph) % cyc + cyc) % cyc;
    Run {
        u,
        i: ((u / RUN).floor() as usize).min(n - 1),
        f: ((u % RUN) / RUN).min(1.0),
        done: u >= n as f64 * RUN,
    }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color::from_rgba(r, g, b, a.clamp(0.0, 1.0)).unwrap_or(Color::TRANSPARENT)
}

/// wfxDraw() for wall i: into `pm`, a picture of the wall's rectangle; `cnt` tiles installed, the wall hanging `fdy`
/// below its place
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw(
    pm: &mut Pixmap,
    s: &Map<String, Value>,
    c: &Canvas,
    cc: usize,
    i: usize,
    pc: &Pieces,
    cnt: usize,
    fdy: f64,
    t: f64,
    ps: &Plans,
) {
    let (d_on, p_on) = (data_on(s), power_on(s));
    if !d_on && !p_on {
        return;
    }
    let Some(m) = c.walls.get(i) else { return };
    let ports: &[tilesmith_core::wiring::Port] =
        ps.plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]);
    let circs: &[tilesmith_core::power::Circuit] = ps
        .ppl
        .as_ref()
        .and_then(|p| p.walls.get(i))
        .map(|v| v.as_slice())
        .unwrap_or(&[]);
    let both = !ports.is_empty() && !circs.is_empty();
    let dd: &[tilesmith_core::wiring::Port] = if d_on { ports } else { &[] };
    let qq: &[tilesmith_core::power::Circuit] = if p_on { circs } else { &[] };
    if dd.is_empty() && qq.is_empty() {
        return;
    }
    let num = |k: &str, d: f64| m.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
    let numg = |k: &str, d: f64| s.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
    let (tw, th) = (num("tw", 1.0), num("th", 1.0));
    let (w2, h2) = (pc.bw as f64, pc.bh as f64);
    let (ox, oy) = (0.0, fdy);
    let sz = numg("wfxSize", 100.0);
    let g0 = jr(tw.min(th) / 20.0).max(2.0) * if sz == 0.0 { 100.0 } else { sz } / 100.0;
    let det = numg("wfxDet", 1.0);
    let dq = jr(if det == 0.0 { 1.0 } else { det })
        .min(g0.floor())
        .max(1.0);
    let g = jr(g0 / dq).max(1.0) * dq;
    let (lw, lh) = ((w2 / g).ceil() + 2.0, (h2 / g).ceil() + 2.0);
    let (bw, bh) = ((lw * dq) as u32, (lh * dq) as u32);
    let Some(lp) = Pixmap::new(bw.max(1), bh.max(1)) else {
        return;
    };
    let mut l = L {
        pm: lp,
        dq,
        alpha: 1.0,
    };
    let inst = |j: usize| pc.list[j].b < cnt;
    // a cable's tiles in layer pixels, in cable order, only the installed ones
    let pts = |tl: &[(i64, i64)], dx: f64, dy: f64| -> Vec<(Pt, usize)> {
        let mut o = vec![];
        for e in tl {
            let Some(&j) = pc.by.get(e) else { break };
            if !inst(j) {
                break;
            }
            let p = &pc.list[j];
            o.push((
                (
                    (p.x as f64 + p.w as f64 / 2.0 + dx * p.w as f64) / g,
                    (p.y as f64 + p.h as f64 / 2.0 + dy * p.h as f64) / g,
                ),
                j,
            ));
        }
        o
    };
    let mut dark: BTreeMap<usize, ()> = BTreeMap::new();
    let mut flash: Vec<(usize, f64)> = vec![];
    let mut lay = |p: &[(Pt, usize)], k: f64| {
        let r = run(p.len(), t, k * 0.9);
        if r.done {
            return;
        }
        for q in &p[r.i + 1..] {
            dark.insert(q.1, ());
        }
        if r.f < 0.35 {
            flash.push((p[r.i].1, 1.0 - r.f / 0.35));
        }
    };
    let (dmode, pmode) = (sv(s, "wfxD"), sv(s, "wfxP"));
    let dpts: Vec<Vec<(Pt, usize)>> = dd
        .iter()
        .map(|pt| pts(&pt.tiles, if both { -0.2 } else { 0.0 }, 0.0))
        .collect();
    let ppts: Vec<Vec<(Pt, usize)>> = qq
        .iter()
        .map(|ci| {
            pts(
                &ci.tiles,
                if both { 0.2 } else { 0.0 },
                if both { 0.2 } else { 0.0 },
            )
        })
        .collect();
    for (k, p) in dpts.iter().enumerate() {
        if !p.is_empty() && dmode == "Run the cable" {
            lay(p, k as f64);
        }
    }
    for (k, p) in ppts.iter().enumerate() {
        if !p.is_empty() && pmode == "Power up" {
            lay(p, k as f64);
        }
    }
    let fill = |pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Color| {
        if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
            let mut p = Paint::default();
            p.set_color(c);
            p.anti_alias = true;
            pm.fill_rect(r, &p, Transform::identity(), None);
        }
    };
    let depth = flag(s, "wfxDepth");
    // Depth: installed tiles get a lit top-left edge and a shaded bottom-right edge
    if depth {
        let e = jr(g / 2.0).max(1.0);
        for (j, p) in pc.list.iter().enumerate() {
            if !inst(j) {
                continue;
            }
            let (x, y, w, h) = (ox + p.x as f64, oy + p.y as f64, p.w as f64, p.h as f64);
            let lt = rgba(1.0, 1.0, 1.0, 0.10);
            fill(pm, x, y, w, e, lt);
            fill(pm, x, y, e, h, lt);
            let dk = rgba(0.0, 0.0, 0.0, 0.28);
            fill(pm, x, y + h - e, w, e, dk);
            fill(pm, x + w - e, y, e, h, dk);
        }
    }
    // tiles not reached yet stay dark; a tile flashes as its cable plugs in
    for &j in dark.keys() {
        let p = &pc.list[j];
        fill(
            pm,
            ox + p.x as f64,
            oy + p.y as f64,
            p.w as f64,
            p.h as f64,
            rgba(0.0, 0.0, 0.0, 0.78),
        );
    }
    for &(j, a) in &flash {
        let p = &pc.list[j];
        let a = ((0.45 * a) * 1000.0).round() / 1000.0;
        fill(
            pm,
            ox + p.x as f64,
            oy + p.y as f64,
            p.w as f64,
            p.h as f64,
            rgba(1.0, 1.0, 1.0, a as f32),
        );
    }
    for (k, (pt, p)) in dd.iter().zip(&dpts).enumerate() {
        if p.is_empty() {
            continue;
        }
        let pp: Vec<Pt> = p.iter().map(|q| q.0).collect();
        let col = css(if pt.over {
            "#ff3b3b"
        } else {
            PC[(pt.p.max(1) - 1) % PC.len()]
        });
        l.data(&pp, col, t, dmode, k as f64);
    }
    let phase = flag(s, "phaseView");
    for (k, (ci, p)) in qq.iter().zip(&ppts).enumerate() {
        if p.is_empty() {
            continue;
        }
        let pp: Vec<Pt> = p.iter().map(|q| q.0).collect();
        let ph = if phase {
            ps.ppl
                .as_ref()
                .and_then(|pl| tilesmith_core::power::ds_run_phase(s, pl, cc, ci.k))
        } else {
            None
        };
        let col = css(if ci.over {
            "#ff3b3b"
        } else if let Some(h) = &ph {
            PHC[h[0]]
        } else if both {
            "#ffffff"
        } else {
            POWC[((ci.k - 1).rem_euclid(6)) as usize]
        });
        l.power(&pp, col, t, pmode, k as f64);
    }
    let up = |pm: &mut Pixmap, src: &Pixmap, x: f64, y: f64, sc: f64, op: f32, bm: BlendMode| {
        let pp = PixmapPaint {
            opacity: op,
            blend_mode: bm,
            quality: FilterQuality::Nearest,
        };
        pm.draw_pixmap(
            0,
            0,
            src.as_ref(),
            &pp,
            Transform::from_row(sc as f32, 0.0, 0.0, sc as f32, x as f32, y as f32),
            None,
        );
    };
    let k = g / dq;
    if depth {
        // a drop shadow one layer pixel down and right, so the effects sit above the tiles
        let mut sh = l.pm.clone();
        for px in sh.pixels_mut() {
            let a = (px.alpha() as f32 * 0.55).round() as u8;
            *px = tiny_skia::PremultipliedColorU8::from_rgba(0, 0, 0, a).unwrap();
        }
        up(pm, &sh, ox + g, oy + g, k, 1.0, BlendMode::SourceOver);
        // a soft light pool, blurred at low resolution and scaled up blocky so it stays pixel art
        let (gw, gh) = ((lw / 2.0).ceil() as u32, (lh / 2.0).ceil() as u32);
        if let Some(glow) = half_blur(&l.pm, gw, gh) {
            // added at 35% strength
            let mut glow = glow;
            for b in glow.data_mut() {
                *b = (*b as f32 * 0.35).round() as u8;
            }
            up(pm, &glow, ox, oy, 2.0 * g, 1.0, BlendMode::Plus);
        }
    }
    up(pm, &l.pm, ox, oy, k, 1.0, BlendMode::SourceOver);
}

/// the layer shrunk to gw x gh (smoothly) and blurred by about 1.2 pixels
fn half_blur(src: &Pixmap, gw: u32, gh: u32) -> Option<Pixmap> {
    // shrink by averaging the area each new pixel covers (as a browser does when it scales a picture down)
    let mut sm = Pixmap::new(gw.max(1), gh.max(1))?;
    let (sw, shh) = (src.width() as usize, src.height() as usize);
    let (fx, fy) = (sw as f64 / gw as f64, shh as f64 / gh as f64);
    let sd = src.data();
    let span = |i: usize, f: f64, n: usize| -> Vec<(usize, f64)> {
        let (a, b) = (i as f64 * f, (i + 1) as f64 * f);
        let mut o = vec![];
        let mut k = a.floor() as usize;
        while (k as f64) < b && k < n {
            let w = (b.min(k as f64 + 1.0) - a.max(k as f64)).max(0.0);
            if w > 0.0 {
                o.push((k, w));
            }
            k += 1;
        }
        o
    };
    {
        let dd = sm.data_mut();
        for y in 0..gh as usize {
            let ys = span(y, fy, shh);
            for x in 0..gw as usize {
                let xs = span(x, fx, sw);
                let mut acc = [0f64; 4];
                let mut wt = 0.0;
                for &(yy, wy) in &ys {
                    for &(xx, wx) in &xs {
                        let w = wx * wy;
                        let o = (yy * sw + xx) * 4;
                        for c in 0..4 {
                            acc[c] += sd[o + c] as f64 * w;
                        }
                        wt += w;
                    }
                }
                let o = (y * gw as usize + x) * 4;
                for c in 0..4 {
                    dd[o + c] = if wt > 0.0 {
                        (acc[c] / (fx * fy)).round().clamp(0.0, 255.0) as u8
                    } else {
                        0
                    };
                }
            }
        }
    }
    // a small Gaussian (sigma 1.2) in both directions
    let k: Vec<f32> = (-3..=3)
        .map(|i: i32| (-(i * i) as f32 / (2.0 * 1.44)).exp())
        .collect();
    let ks: f32 = k.iter().sum();
    let (w, h) = (sm.width() as i32, sm.height() as i32);
    let get = |d: &[u8], x: i32, y: i32, c: usize| -> f32 {
        if x < 0 || y < 0 || x >= w || y >= h {
            0.0
        } else {
            d[((y * w + x) * 4) as usize + c] as f32
        }
    };
    let a = sm.data().to_vec();
    let mut b = vec![0u8; a.len()];
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let v: f32 = (-3..=3)
                    .map(|i| get(&a, x + i, y, c) * k[(i + 3) as usize])
                    .sum::<f32>()
                    / ks;
                b[((y * w + x) * 4) as usize + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let d = sm.data_mut();
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let v: f32 = (-3..=3)
                    .map(|i| get(&b, x, y + i, c) * k[(i + 3) as usize])
                    .sum::<f32>()
                    / ks;
                d[((y * w + x) * 4) as usize + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    // keep premultiplied colour within alpha
    for px in d.chunks_mut(4) {
        let a = px[3];
        for c in px.iter_mut().take(3) {
            *c = (*c).min(a);
        }
    }
    Some(sm)
}
