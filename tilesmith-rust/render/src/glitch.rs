//! Tile faults (Animation Options › Tile faults): real LED tile failures shown on chosen or random tiles, drawn over
//! the wall's picture so they go to every output. Faulty tiles are kept per wall in `glk` as [tile key, own fault for
//! Random mix]. Ported from glList(), glChain() and glDraw() in index.html. Fix glitch (the repair) is in repair.rs;
//! the tiles it has fixed are kept here.
use crate::repair;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use tilesmith_core::eng::Pieces;
use tilesmith_core::project::Canvas;
use tiny_skia::{BlendMode, Color, Paint, PathBuilder, Pixmap, PixmapPaint, Rect, Transform};

pub const GLT: [&str; 12] = [
    "Dead tile",
    "Flicker",
    "Colour channel out",
    "Stuck pixels",
    "Data chain break",
    "Module out",
    "Scrambled tile",
    "Frozen tile",
    "Calibration mismatch",
    "Scan line fault",
    "Noise and sparkle",
    "Power circuit tripped",
];
pub const GLMIX: &str = "Random mix";
/// what each fault is (shown under the Fault choice)
pub const GLD: [&str; 12] = [
    "The tile's power supply or fuse failed: it goes black while the rest of the wall keeps running.",
    "A loose power or data connector: the tile cuts in and out at random.",
    "A colour driver chip or ribbon pin failed: the tile loses red, green or blue.",
    "Single LEDs failed on, off or stuck at one colour.",
    "A data cable or receiving card failed: this tile and every tile after it on the same port go black. Uses the data wiring when a processor is picked, otherwise the rest of the row.",
    "One of the tile's LED modules failed: a quarter of the tile goes dark.",
    "Wrong receiving card settings after a swap: the picture on the tile comes out in jumbled blocks.",
    "The receiving card hung: the tile holds its last frame while the rest of the wall moves (shows on moving patterns).",
    "A tile from a different batch, or one that lost its calibration: dimmer and slightly green.",
    "A row driver failed: bands of rows drop out or flicker.",
    "A bad ribbon cable or failing receiving card: coloured pixels fizz across the tile.",
    "The breaker tripped on one power circuit: every tile on it goes dark. Uses the power wiring when a distribution is set up, otherwise the tile's column.",
];

/// glH(): a repeatable random number 0..1 from two numbers
pub fn h(a: f64, b: f64) -> f64 {
    let v = (a * 127.1 + b * 311.7).sin() * 43758.5453;
    v - v.floor()
}

/// glSeed(): a small number from a tile key
pub fn seed(k: &str) -> i64 {
    let mut h: i64 = 7;
    for c in k.encode_utf16() {
        h = (h * 31 + c as i64) % 9973;
    }
    h
}

/// "c,r" (or "u,v") as a key of `Pieces::by`
pub fn key_of(k: &str) -> Option<(i64, i64)> {
    let (a, b) = k.split_once(',')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

/// glArr(): the picked tiles of a wall, [key, fault]
pub fn arr(m: &Map<String, Value>) -> Vec<(String, i64)> {
    m.get("glk")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|q| {
            let a = q.as_array()?;
            let k = a.first()?.as_str()?;
            // q[1]|0
            let t = a.get(1).and_then(|v| v.as_f64()).filter(|f| f.is_finite()).map(|f| f.trunc() as i64).unwrap_or(0);
            Some((k.to_string(), t))
        })
        .collect()
}

pub fn on(s: &Map<String, Value>) -> bool {
    s.get("glOn").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// a fault showing: the tile (index in `Pieces::list`), its key, the fault number and the tile's seed
#[derive(Clone, Debug)]
pub struct Fault {
    pub p: usize,
    pub key: String,
    pub t: usize,
    pub s: i64,
}

// ---------- tiles fixed by Fix glitch, and the faults' run number (a new run forgets frozen pictures)
struct Fixed {
    run: u64,
    walls: HashMap<(usize, usize), HashSet<String>>,
}

static FIX: LazyLock<Mutex<Fixed>> = LazyLock::new(|| Mutex::new(Fixed { run: 0, walls: HashMap::new() }));

/// glReset(): forgets every fixed tile and frozen picture (and the repairs)
pub fn reset() {
    let mut f = FIX.lock().unwrap();
    f.walls.clear();
    f.run += 1;
    drop(f);
    repair::clear();
}

/// a new run (fault type changed): frozen tiles take a new picture
pub fn bump() {
    FIX.lock().unwrap().run += 1;
}

/// tiles of wall i on canvas cc that are fixed for good
pub(crate) fn fixed_add(cc: usize, i: usize, keys: impl IntoIterator<Item = String>) {
    FIX.lock().unwrap().walls.entry((cc, i)).or_default().extend(keys);
}

/// a tile picked or unpicked again: it is no longer fixed
pub fn unfix(cc: usize, i: usize, key: &str) {
    if let Some(s) = FIX.lock().unwrap().walls.get_mut(&(cc, i)) {
        s.remove(key);
    }
}

fn run() -> u64 {
    FIX.lock().unwrap().run
}

/// the picked faults of wall i that exist, fixed or not, in glk order
pub(crate) fn picked(s: &Map<String, Value>, m: &Map<String, Value>, pc: &Pieces) -> Vec<Fault> {
    let ty = s.get("glType").and_then(|v| v.as_str()).unwrap_or("");
    let mix = ty == GLMIX;
    let ft = GLT.iter().position(|x| *x == ty).unwrap_or(0);
    let n = GLT.len() as i64;
    arr(m)
        .into_iter()
        .filter_map(|(k, q)| {
            let p = *pc.by.get(&key_of(&k)?)?;
            Some(Fault {
                p,
                t: if mix { ((q % n + n) % n) as usize } else { ft },
                s: seed(&k),
                key: k,
            })
        })
        .collect()
}

/// glList(): the faults showing on wall i of canvas cc at clock t (none when tile faults are off; tiles fixed so far
/// are left out)
pub fn list(s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, pc: &Pieces, t: f64) -> Vec<Fault> {
    if !on(s) {
        return vec![];
    }
    let Some(m) = c.walls.get(i) else { return vec![] };
    let mut v = picked(s, m, pc);
    if v.is_empty() {
        return v;
    }
    let fx = FIX.lock().unwrap().walls.get(&(cc, i)).cloned().unwrap_or_default();
    let now = repair::fixed_now(s, c, cc, i, t);
    v.retain(|f| !fx.contains(&f.key) && !now.contains(&f.key));
    v
}

/// glCount(): faulty tiles on canvas cc
pub fn count(s: &Map<String, Value>, c: &Canvas, cc: usize, t: f64) -> usize {
    c.walls
        .iter()
        .enumerate()
        .map(|(i, m)| list(s, c, cc, i, &tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(m)), t).len())
        .sum()
}

/// does anything on wall i need the fault drawing (a fault, or the empty slot of a repair)
pub fn wall_on(s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, pc: &Pieces, t: f64) -> bool {
    on(s) && (!list(s, c, cc, i, pc, t).is_empty() || repair::hole(s, c, cc, i, t).is_some())
}

/// does wall i's fault picture change from frame to frame (flicker, scrambling, scan lines, noise, a frozen tile on a
/// moving pattern, or a repair under way)
pub fn wall_moves(s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, pc: &Pieces, t: f64) -> bool {
    if !on(s) {
        return false;
    }
    if repair::busy(c, cc, i, t) {
        return true;
    }
    let mv = c.walls.get(i).is_some_and(|m| crate::moves_in(m, s));
    list(s, c, cc, i, pc, t).iter().any(|f| matches!(f.t, 1 | 6 | 9 | 10) || (f.t == 7 && mv))
}

/// glChain(): tiles that go dark with a data or power fault: this tile and the ones after it on its data port (the
/// rest of its row in build order without a processor), or every tile on its circuit (its column without power
/// distribution)
fn chain(s: &Map<String, Value>, c: &Canvas, cc: usize, wi: usize, pc: &Pieces, p: usize, data: bool) -> HashSet<usize> {
    use tilesmith_core::{power, wiring};
    let mut out = HashSet::from([p]);
    let q = &pc.list[p];
    let me = (if pc.lay { q.u } else { q.c }, if pc.lay { q.v } else { q.r });
    let add = |out: &mut HashSet<usize>, e: &(i64, i64)| {
        if let Some(&j) = pc.by.get(e) {
            out.insert(j);
        }
    };
    if data {
        if wiring::proc_on(s) {
            let pl = wiring::port_plan(s, &c.walls);
            if let Some(port) = pl.get(wi).and_then(|v| v.iter().find(|x| x.tiles.contains(&me))) {
                let k = port.tiles.iter().position(|e| *e == me).unwrap_or(0);
                for e in &port.tiles[k..] {
                    add(&mut out, e);
                }
                return out;
            }
        }
        for &j in pc.seq.iter().skip(q.b + 1) {
            if pc.list[j].r != q.r {
                break;
            }
            out.insert(j);
        }
        return out;
    }
    if power::pd_on(s) {
        let pl = power::power_plan(s, &c.walls, cc);
        if let Some(ci) = pl.walls.get(wi).and_then(|v| v.iter().find(|x| x.tiles.contains(&me))) {
            for e in &ci.tiles {
                add(&mut out, e);
            }
            return out;
        }
    }
    for (j, x) in pc.list.iter().enumerate() {
        if x.c == q.c {
            out.insert(j);
        }
    }
    out
}

fn fill(pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Color, bm: BlendMode) {
    let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) else { return };
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p.blend_mode = bm;
    pm.fill_rect(r, &p, Transform::identity(), None);
}

fn blk(pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64) {
    fill(pm, x, y, w, h, Color::BLACK, BlendMode::SourceOver);
}

fn rgb(h: &str) -> Color {
    crate::rgb(h)
}

thread_local! {
    /// Frozen tile: the picture each frozen tile holds, by (run, canvas, wall, tile key, size)
    static FRZ: RefCell<HashMap<(u64, usize, usize, String, i64, i64), Pixmap>> = RefCell::new(HashMap::new());
}

/// glDraw(): the faults of wall i over its picture in `pm`, the wall placed at ox, oy; only the first `cnt` tiles in
/// build order are installed (usize::MAX = all). Draws the empty slot of a repair too.
#[allow(clippy::too_many_arguments)]
pub fn draw(pm: &mut Pixmap, s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, pc: &Pieces, cnt: usize, ox: f64, oy: f64, t: f64) {
    if !on(s) {
        return;
    }
    let l = list(s, c, cc, i, pc, t);
    let hole = repair::hole(s, c, cc, i, t);
    if l.is_empty() && hole.is_none() {
        return;
    }
    let inst = |j: usize| pc.list[j].b < cnt;
    let mut dark = HashSet::new();
    for f in &l {
        if f.t == 4 || f.t == 11 {
            dark.extend(chain(s, c, cc, i, pc, f.p, f.t == 4));
        }
    }
    for &j in &dark {
        if inst(j) {
            let p = &pc.list[j];
            blk(pm, ox + p.x as f64, oy + p.y as f64, p.w as f64, p.h as f64);
        }
    }
    let run = run();
    for f in &l {
        if !inst(f.p) || dark.contains(&f.p) {
            continue;
        }
        let p = &pc.list[f.p];
        let (x, y, w2, h2) = (ox + p.x as f64, oy + p.y as f64, p.w as f64, p.h as f64);
        let s_ = f.s as f64;
        let q = (w2.min(h2) / 64.0).round().max(1.0);
        match f.t {
            0 => blk(pm, x, y, w2, h2),
            1 => {
                let off = h((t * 9.0).floor(), s_) > 0.55
                    || ((t * 1.3 + s_).floor() as i64).rem_euclid(3) == 0 && h((t * 3.0).floor() + 5.0, s_) > 0.3;
                if off {
                    blk(pm, x, y, w2, h2);
                } else {
                    // rgba(0,0,0,a) with a to 3 decimals
                    let a = ((0.3 * h((t * 30.0).floor(), s_)) * 1000.0).round() / 1000.0;
                    fill(pm, x, y, w2, h2, Color::from_rgba(0.0, 0.0, 0.0, a as f32).unwrap_or(Color::TRANSPARENT), BlendMode::SourceOver);
                }
            }
            2 => fill(pm, x, y, w2, h2, rgb(["#00ffff", "#ff00ff", "#ffff00"][f.s.rem_euclid(3) as usize]), BlendMode::Multiply),
            3 => {
                let n = (w2 * h2 / (q * q) / 160.0).round().max(8.0) as i64;
                for k in 0..n {
                    let k = k as f64;
                    let (v, u) = (h(k, s_), h(k + 0.5, s_ + 1.0));
                    let cl = if v < 0.5 {
                        "#000"
                    } else if v < 0.68 {
                        "#ff2020"
                    } else if v < 0.84 {
                        "#20ff40"
                    } else {
                        "#fff"
                    };
                    fill(
                        pm,
                        x + (u * w2 / q).floor() * q,
                        y + (h(k + 0.25, s_ + 2.0) * h2 / q).floor() * q,
                        q,
                        q,
                        rgb(cl),
                        BlendMode::SourceOver,
                    );
                }
            }
            5 => {
                let k = f.s.rem_euclid(4);
                let (hx, hy) = ((w2 / 2.0).floor(), (h2 / 2.0).floor());
                blk(
                    pm,
                    x + if k % 2 == 1 { hx } else { 0.0 },
                    y + if k > 1 { hy } else { 0.0 },
                    if k % 2 == 1 { w2 - hx } else { hx },
                    if k > 1 { h2 - hy } else { hy },
                );
            }
            6 => {
                // the tile's picture cut into 4 x 4 blocks and shuffled, three blocks colour-inverted
                let Some(g) = crate::crop(pm, x as i32, y as i32, w2 as u32, h2 as u32) else { continue };
                let n = 4usize;
                let e = (t / 1.6).floor();
                let mut a: Vec<usize> = (0..n * n).collect();
                for k in (1..a.len()).rev() {
                    let j = (h(k as f64 + e * 17.0, s_) * (k + 1) as f64).floor() as usize;
                    a.swap(k, j.min(k));
                }
                let bx = |k: usize| (k as f64 * w2 / n as f64).round();
                let by = |k: usize| (k as f64 * h2 / n as f64).round();
                for (k, &v) in a.iter().enumerate() {
                    let (sx, sy, dx, dy) = (v % n, v / n, k % n, k / n);
                    let (w, hh) = ((bx(sx + 1) - bx(sx)) as u32, (by(sy + 1) - by(sy)) as u32);
                    let Some(b) = crate::crop(&g, bx(sx) as i32, by(sy) as i32, w, hh) else { continue };
                    pm.draw_pixmap(
                        (x + bx(dx)) as i32,
                        (y + by(dy)) as i32,
                        b.as_ref(),
                        &PixmapPaint { blend_mode: BlendMode::Source, ..Default::default() },
                        Transform::identity(),
                        None,
                    );
                }
                for k in 0..3 {
                    let v = (h(k as f64 + e, s_ + 3.0) * (n * n) as f64).floor() as usize;
                    let (dx, dy) = (v % n, v / n);
                    fill(pm, x + bx(dx), y + by(dy), w2 / n as f64, h2 / n as f64, rgb("#ff00ff"), BlendMode::Difference);
                }
            }
            7 => {
                let id = (run, cc, i, f.key.clone(), p.w, p.h);
                let pic = FRZ.with(|z| {
                    let mut z = z.borrow_mut();
                    z.retain(|k, _| k.0 == run);
                    if let Some(f) = z.get(&id) {
                        return Some(f.clone());
                    }
                    let f = crate::crop(pm, x as i32, y as i32, w2 as u32, h2 as u32)?;
                    z.insert(id, f.clone());
                    Some(f)
                });
                if let Some(f) = pic {
                    pm.draw_pixmap(x as i32, y as i32, f.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                }
            }
            8 => fill(pm, x, y, w2, h2, rgb("#adcc9e"), BlendMode::Multiply),
            9 => {
                let b = (h2 / 32.0).round().max(1.0);
                let e = (t * 6.0).floor();
                let mut k = 1.0;
                while k * b < h2 {
                    if h(k + e * 7.0, s_) > 0.25 {
                        blk(pm, x, y + k * b, w2, b);
                    }
                    k += 2.0;
                }
                if h((t * 4.0).floor(), s_ + 9.0) > 0.5 {
                    fill(pm, x, y + h2 * 0.75, w2, h2 * 0.25, Color::from_rgba(0.0, 0.0, 0.0, 0.8).unwrap(), BlendMode::SourceOver);
                }
            }
            10 => {
                let n = (w2 * h2 / (q * q) * 0.05).round() as i64;
                let e = (t * 20.0).floor();
                for k in 0..n {
                    let k = k as f64;
                    let v = h(k + e * 331.0, s_);
                    let cl = if v < 0.33 {
                        "#ff3030"
                    } else if v < 0.66 {
                        "#30ff50"
                    } else {
                        "#4060ff"
                    };
                    fill(
                        pm,
                        x + (h(k + 0.3 + e, s_ + 4.0) * w2 / q).floor() * q,
                        y + (h(k + 0.7 + e, s_ + 5.0) * h2 / q).floor() * q,
                        q,
                        q,
                        rgb(cl),
                        BlendMode::SourceOver,
                    );
                }
            }
            _ => {}
        }
    }
    // during a repair the slot is empty: no tile, just the frame of the wall behind it
    if let Some(j) = hole {
        let p = &pc.list[j];
        let (x, y) = (ox + p.x as f64, oy + p.y as f64);
        blk(pm, x, y, p.w as f64, p.h as f64);
        if let Some(r) = Rect::from_xywh(x as f32 + 0.5, y as f32 + 0.5, p.w as f32 - 1.0, p.h as f32 - 1.0) {
            let mut pb = PathBuilder::new();
            pb.push_rect(r);
            crate::overlay::stroke(pm, pb, 1.0, rgb("#2a3340"), &[8.0, 8.0], false);
        }
    }
}

// ---------- random faulty tiles
static RNG: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LAST: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(-1);

/// Math.random()
fn rand() -> f64 {
    use std::sync::atomic::Ordering::Relaxed;
    let mut x = RNG.load(Relaxed);
    if x == 0 {
        x = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            | 1;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    RNG.store(x, Relaxed);
    (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
}

/// glRT(): a random fault number, never the same as the last one picked, so two faults in a row look different
pub fn rt() -> i64 {
    use std::sync::atomic::Ordering::Relaxed;
    let n = GLT.len() as i64;
    let l = LAST.load(Relaxed);
    let mut t = (rand() * if l < 0 { n } else { n - 1 } as f64).floor() as i64;
    if l >= 0 && t >= l {
        t += 1;
    }
    LAST.store(t, Relaxed);
    t
}

/// glDeck(k): k fault numbers dealt from shuffled decks of all 12, never the same twice in a row
fn deck(k: usize) -> Vec<i64> {
    use std::sync::atomic::Ordering::Relaxed;
    let n = GLT.len();
    let mut out: Vec<i64> = vec![];
    while out.len() < k {
        let mut d: Vec<i64> = (0..n as i64).collect();
        for i in (1..n).rev() {
            let j = (rand() * (i + 1) as f64).floor() as usize;
            d.swap(i, j.min(i));
        }
        let l = out.last().copied().unwrap_or(LAST.load(Relaxed));
        if d[0] == l {
            d.swap(0, n - 1);
        }
        out.extend(d);
    }
    out.truncate(k);
    if let Some(&l) = out.last() {
        LAST.store(l, Relaxed);
    }
    out
}

/// glRoll(): How many tiles random faulty tiles, spread over the walls of each canvas (replaces every wall's glk)
pub fn roll(cvs: &mut [Canvas], n: usize) {
    for c in cvs.iter_mut() {
        let mut all: Vec<(usize, String)> = vec![];
        for (wi, m) in c.walls.iter_mut().enumerate() {
            m.insert("glk".into(), Value::Array(vec![]));
            let pc = tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(m));
            all.extend(pc.list.iter().map(|p| (wi, p.key.clone())));
        }
        for i in (1..all.len()).rev() {
            let j = (rand() * (i + 1) as f64).floor() as usize;
            all.swap(i, j.min(i));
        }
        all.truncate(n.max(1));
        let ty = deck(all.len());
        for ((wi, k), t) in all.into_iter().zip(ty) {
            if let Some(Value::Array(a)) = c.walls[wi].get_mut("glk") {
                a.push(serde_json::json!([k, t]));
            }
        }
    }
    reset();
}

/// glDrag(): a click or drag over wall i of canvas cc while picking faulty tiles: the first tile decides whether the
/// drag adds faults or takes them away (`brush`); returns whether anything changed
pub fn pick(m: &mut Map<String, Value>, cc: usize, i: usize, key: &str, brush: &mut Option<bool>) -> bool {
    let mut l: Vec<Value> = m.get("glk").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let has = l.iter().any(|q| q.get(0).and_then(|v| v.as_str()) == Some(key));
    let b = *brush.get_or_insert(!has);
    l.retain(|q| q.get(0).and_then(|v| v.as_str()) != Some(key));
    if b {
        l.push(serde_json::json!([key, rt()]));
    }
    m.insert("glk".into(), Value::Array(l));
    unfix(cc, i, key);
    true
}
