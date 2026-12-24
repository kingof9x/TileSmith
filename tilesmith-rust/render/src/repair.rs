//! Fix glitch (Animation Options › Tile faults): two technicians swap each faulty tile for a working one, the way a
//! crew swaps a tile on a hung wall. Technician A, behind the wall, pops the faulty tile out; a tile technician B can
//! reach is handed down and the new one handed up, a higher one goes down and up on a rope. Ported from repGeo(),
//! actA(), actB(), actBh(), repScene() and repDraw() (Classic style) in index.html. Today's app steps each repair
//! every frame; here the repairs follow one clock, so the window and every output show the same moment.
use crate::c2d::{col, C2};
use crate::crew::{self, Mem, Pose};
use crate::glitch;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::{LazyLock, Mutex};
use tilesmith_core::eng::{pieces, Pieces, W};
use tilesmith_core::project::Canvas;
use tiny_skia::Pixmap;

/// the steps of a rope repair (seconds at speed 1)
struct Rt {
    pop: f64,
    low: f64,
    bin: f64,
    set: f64,
    hook: f64,
    swap: f64,
    pick: f64,
    raise: f64,
    bout: f64,
    pull: f64,
    lock: f64,
    b3: f64,
    end: f64,
}
const RT: Rt = Rt {
    pop: 1.0,
    low: 1.8,
    bin: 2.2,
    set: 4.0,
    hook: 4.8,
    swap: 5.3,
    pick: 5.8,
    raise: 6.0,
    bout: 6.6,
    pull: 8.0,
    lock: 8.7,
    b3: 9.3,
    end: 12.4,
};
/// the steps of a repair by hand (a tile B can reach from the floor)
struct Ht {
    bin: f64,
    set: f64,
    put: f64,
    pop: f64,
    out: f64,
    take: f64,
    low: f64,
    down: f64,
    back: f64,
    lift: f64,
    up: f64,
    pull: f64,
    lock: f64,
    b3: f64,
    pick: f64,
    bout: f64,
    end: f64,
}
const HT: Ht = Ht {
    bin: 0.0,
    set: 1.8,
    put: 2.6,
    pop: 2.6,
    out: 3.3,
    take: 3.5,
    low: 3.8,
    down: 5.0,
    back: 5.5,
    lift: 5.9,
    up: 7.0,
    pull: 7.2,
    lock: 7.9,
    b3: 8.5,
    pick: 8.6,
    bout: 9.6,
    end: 13.0,
};

fn pop_of(hand: bool) -> f64 {
    if hand { HT.pop } else { RT.pop }
}
fn b3_of(hand: bool) -> f64 {
    if hand { HT.b3 } else { RT.b3 }
}
fn end_of(hand: bool) -> f64 {
    if hand { HT.end } else { RT.end }
}

// ---------- the repair clock and the repairs under way
struct Job {
    /// the faulty tiles in the order they are fixed
    q: Vec<String>,
    /// crew number of technician A of the first tile (B is the next one)
    a: i64,
    /// repair time when it started
    u0: f64,
}

struct Rep {
    acc: f64,
    base: f64,
    speed: f64,
    jobs: HashMap<(usize, usize), Job>,
    next: i64,
}

static REP: LazyLock<Mutex<Rep>> =
    LazyLock::new(|| Mutex::new(Rep { acc: 0.0, base: 0.0, speed: 1.0, jobs: HashMap::new(), next: 0 }));

fn u_of(r: &Rep, t: f64) -> f64 {
    r.acc + (t - r.base).max(0.0) * r.speed
}

/// the build speed (repairs run at it too); call after every settings change
pub fn sync(t: f64, s: &Map<String, Value>) {
    let sp = s.get("speed").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.05, 50.0);
    let mut r = REP.lock().unwrap();
    if sp != r.speed {
        r.acc = u_of(&r, t);
        r.base = t;
        r.speed = sp;
    }
}

/// forgets every repair (glReset)
pub(crate) fn clear() {
    REP.lock().unwrap().jobs.clear();
}

/// is a repair under way anywhere (the Fix glitch button reads Fixing…)
pub fn any() -> bool {
    !REP.lock().unwrap().jobs.is_empty()
}

/// glFix(): each wall with faults gets two technicians, who swap its faulty tiles one after another (bottom of the
/// build order first). `cvs`: every canvas. Returns whether any repair started.
pub fn fix(t: f64, s: &Map<String, Value>, cvs: &[Canvas]) -> bool {
    if !glitch::on(s) {
        return false;
    }
    let mut any = false;
    for (cc, c) in cvs.iter().enumerate() {
        for (i, m) in c.walls.iter().enumerate() {
            if REP.lock().unwrap().jobs.contains_key(&(cc, i)) {
                continue;
            }
            let pc = pieces(&W::of(m));
            let mut l = glitch::list(s, c, cc, i, &pc, t);
            if l.is_empty() {
                continue;
            }
            l.sort_by_key(|f| pc.list[f.p].b);
            any = true;
            let mut r = REP.lock().unwrap();
            let u0 = u_of(&r, t);
            let a = r.next + i as i64 * 2;
            r.next += 2;
            r.jobs.insert((cc, i), Job { q: l.into_iter().map(|f| f.key).collect(), a, u0 });
        }
    }
    any
}

/// the repair of wall i at clock t: tiles done so far (count in the queue), and the tile being swapped (queue place,
/// time into its repair, rope or hand). None when there is no repair; Some((n, None)) when it is finished.
#[allow(clippy::type_complexity)]
fn at(c: &Canvas, cc: usize, i: usize, t: f64) -> Option<(Vec<String>, usize, Option<(usize, f64, bool, i64)>)> {
    if crate::build::exporting() {
        return None;
    }
    let (q, a, mut r) = {
        let g = REP.lock().unwrap();
        let j = g.jobs.get(&(cc, i))?;
        (j.q.clone(), j.a, u_of(&g, t) - j.u0)
    };
    let m = c.walls.get(i)?;
    let pc = pieces(&W::of(m));
    for (k, key) in q.iter().enumerate() {
        let Some(gm) = geo(c, i, &pc, key) else { continue };
        let e = end_of(gm.hand);
        if r < e {
            return Some((q, k, Some((k, r, gm.hand, a + 2 * k as i64))));
        }
        r -= e;
    }
    let n = q.len();
    Some((q, n, None))
}

/// is wall i's repair still going at clock t
pub fn busy(c: &Canvas, cc: usize, i: usize, t: f64) -> bool {
    at(c, cc, i, t).is_some_and(|x| x.2.is_some())
}

/// the tiles wall i's repair has fixed by clock t
pub(crate) fn fixed_now(_s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, t: f64) -> Vec<String> {
    let Some((q, n, cur)) = at(c, cc, i, t) else { return vec![] };
    let mut v: Vec<String> = q[..n].to_vec();
    if let Some((k, r, hand, _)) = cur {
        if r >= b3_of(hand) {
            v.push(q[k].clone());
        }
    }
    v
}

/// the slot left empty while technician A is in it (list index of the tile)
pub(crate) fn hole(_s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, t: f64) -> Option<usize> {
    let (q, _, cur) = at(c, cc, i, t)?;
    let (k, r, hand, _) = cur?;
    if r >= pop_of(hand) && r < b3_of(hand) {
        let m = c.walls.get(i)?;
        let pc = pieces(&W::of(m));
        return pc.by.get(&glitch::key_of(&q[k])?).copied();
    }
    None
}

/// called a few times a second: finished repairs keep their tiles fixed. Returns true when every repair is done and
/// no faulty tile is left anywhere (tile faults then switch off, like today's app).
pub fn tick(t: f64, s: &Map<String, Value>, cvs: &[Canvas]) -> bool {
    let keys: Vec<(usize, usize)> = REP.lock().unwrap().jobs.keys().copied().collect();
    if keys.is_empty() {
        return false;
    }
    let mut fin = false;
    for (cc, i) in keys {
        let Some(c) = cvs.get(cc) else {
            REP.lock().unwrap().jobs.remove(&(cc, i));
            continue;
        };
        match at(c, cc, i, t) {
            Some((q, _, None)) => {
                glitch::fixed_add(cc, i, q);
                REP.lock().unwrap().jobs.remove(&(cc, i));
                fin = true;
            }
            None => {
                REP.lock().unwrap().jobs.remove(&(cc, i));
            }
            _ => {}
        }
    }
    if !fin || any() {
        return false;
    }
    !cvs.iter().enumerate().any(|(cc, c)| glitch::count(s, c, cc, t) > 0)
}

// ---------- the scene
fn cl(v: f64, a: f64, b: f64) -> f64 {
    a.max(b.min(v))
}
fn ss(q: f64) -> f64 {
    let q = cl(q, 0.0, 1.0);
    q * q * (3.0 - 2.0 * q)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
fn seg(t: f64, a: f64, b: f64) -> f64 {
    cl((t - a) / (b - a), 0.0, 1.0)
}
fn ang_l(a: f64, b: f64, t: f64) -> f64 {
    let tau = 2.0 * PI;
    let mut d = (b - a) % tau;
    if d > PI {
        d -= tau;
    }
    if d < -PI {
        d += tau;
    }
    a + d * t
}

#[derive(Clone, Copy, Debug, Default)]
struct V3 {
    x: f64,
    y: f64,
    z: f64,
}
fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}
fn add(a: V3, b: V3) -> V3 {
    v3(a.x + b.x, a.y + b.y, a.z + b.z)
}
fn mul(a: V3, k: f64) -> V3 {
    v3(a.x * k, a.y * k, a.z * k)
}
fn lerp3(a: V3, b: V3, t: f64) -> V3 {
    v3(lerp(a.x, b.x, t), lerp(a.y, b.y, t), lerp(a.z, b.z, t))
}
/// loc(): a point f forward, y up and s to the side of a figure facing psi
fn loc(f: f64, y: f64, s: f64, psi: f64) -> V3 {
    v3(f * psi.sin() - s * psi.cos(), y, f * psi.cos() + s * psi.sin())
}
fn carry_at(psi: f64) -> V3 {
    loc(0.215, 0.645, 0.0, psi)
}
const ZW: f64 = -0.23;
fn cr_f(y: f64) -> f64 {
    cl((0.56 - y) * 0.85, 0.0, 0.3)
}
type Hands = [(V3, f64); 2];
/// rpHands(): where the two hands grip a carried tile, and how strongly each holds
#[allow(clippy::too_many_arguments)]
fn rp_hands(tc: V3, yaw: f64, sc: f64, cr: f64, hw: f64, hh: f64, w0: f64, w1: f64) -> Hands {
    let g = (hw * sc - 0.012).min(0.165);
    let gy = cl(0.78 - cr - tc.y, -(hh * sc - 0.03), hh * sc - 0.03) * 0.8;
    let rt = loc(0.0, 0.0, 1.0, yaw);
    let pull = loc(0.02, 0.0, 0.0, yaw + PI);
    let up = add(v3(0.0, gy, 0.0), pull);
    [(add(add(tc, mul(rt, -g)), up), w0), (add(add(tc, mul(rt, g)), up), w1)]
}

/// one technician at one moment
#[derive(Default)]
struct Act {
    x: f64,
    yy: f64,
    psi: f64,
    /// walking weight (walk.w)
    mv: f64,
    phi: f64,
    lift: f64,
    hands: Option<Hands>,
    tile: Option<(V3, f64)>,
    rope: bool,
}

/// gait(): walking from x0 to x1 (progress e), in whole steps; sets the walk phase and lift
fn gait(o: &mut Act, x0: f64, x1: f64, e: f64, sz: f64, stop: bool) {
    let dist = (x1 - x0).abs() / sz;
    let n = cl((dist / 0.31).round(), 2.0, 12.0);
    let ls = (dist / n).max(0.05);
    let x = x0 + (x1 - x0) * e;
    let d = (x - x0).abs() / sz;
    let rem = dist - d;
    o.x = x;
    if stop {
        o.phi = 0.6 * PI - PI * rem / ls;
        o.lift = (rem / (0.5 * ls)).min(1.0);
        o.mv = (rem / 0.22).min(1.0);
    } else {
        o.phi = 0.6 * PI + PI * d / ls;
        o.lift = (d / (0.3 * ls)).min(1.0);
        o.mv = ss(d / 0.22);
    }
}

/// repGeo(): where the faulty tile is, where the technicians stand and which side the new tile comes from (canvas
/// pixels)
struct G {
    rc: usize,
    l0: f64,
    r0: f64,
    t0: f64,
    b0: f64,
    tw: f64,
    th: f64,
    base: f64,
    cs: f64,
    sx: f64,
    cy: f64,
    eb: f64,
    floor: f64,
    fy: f64,
    xn: f64,
    hand: bool,
    bot: bool,
    xd: f64,
    xb: f64,
    off_b: f64,
}

fn geo(c: &Canvas, i: usize, pc: &Pieces, key: &str) -> Option<G> {
    let m = c.walls.get(i)?;
    let rc = *pc.by.get(&glitch::key_of(key)?)?;
    let p = &pc.list[rc];
    let w = W::of(m);
    let num = |k: &str| m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (l0, t0) = (num("ox"), num("oy"));
    let (r0, b0) = (l0 + pc.bw as f64, t0 + pc.bh as f64);
    let (wtw, wth) = (w.tw.max(1) as f64, w.th.max(1) as f64);
    let tsz = 6f64.max((wth * 2.4).min(c.ch as f64 * 0.42).min((b0 - t0) / 1.05).min((r0 - l0) / 0.85));
    let (tw, th) = (p.w as f64, p.h as f64);
    let base = 6f64.max(tsz.min((b0 - t0) / 1.12));
    let cs = 1f64.min(base / (wth * 2.4)).min(0.45 * base / wtw);
    let sx = l0 + p.x as f64 + tw / 2.0;
    let cy = t0 + p.y as f64 + th / 2.0;
    let eb = if sx - l0 >= r0 - sx { 1.0 } else { -1.0 };
    let (lo, hi) = (l0 + 0.3 * base, r0 - 0.3 * base);
    let cf = |v: f64| if lo > hi { (l0 + r0) / 2.0 } else { cl(v, lo, hi) };
    let floor = b0 - 0.03 * base;
    let fy = b0 - th / 2.0;
    let xn = cl(sx - eb * tw * 1.08, l0 + tw / 2.0, r0 - tw / 2.0);
    let hand = floor - cy <= base;
    let bot = fy - cy < th * 0.5;
    let xd0 = xn - eb * tw * 1.08;
    let xd = if !bot {
        sx
    } else if xd0 >= l0 + tw / 2.0 && xd0 <= r0 - tw / 2.0 {
        xd0
    } else {
        cl(sx + eb * tw * 1.08, l0 + tw / 2.0, r0 - tw / 2.0)
    };
    Some(G {
        rc,
        l0,
        r0,
        t0,
        b0,
        tw,
        th,
        base,
        cs,
        sx,
        cy,
        eb,
        floor,
        fy,
        xn,
        hand,
        bot,
        xd,
        xb: cf((sx + xn) / 2.0 - eb * 0.08 * base),
        off_b: if eb > 0.0 { l0 - 0.55 * base } else { r0 + 0.55 * base },
    })
}

/// actA(): technician A, behind the wall, seen only through the empty slot
fn act_a(g: &G, t: f64, sz: f64) -> Option<Act> {
    let (pop, b3) = (pop_of(g.hand), b3_of(g.hand));
    if t < pop || t >= b3 {
        return None;
    }
    let yy = g.cy + 0.78 * sz;
    let ty = (yy - g.cy) / sz;
    let hw = (g.tw / 2.0 / sz - 0.02).min(0.16);
    let edge = |z: f64, dy: f64| -> Hands { [(v3(-hw, ty + dy, z), 1.0), (v3(hw, ty + dy, z), 1.0)] };
    let mut rope = false;
    let lock_end = |lock: f64| {
        let p = seg(t, lock, b3);
        let mut h = edge(0.12, 0.06);
        h[0].0 = lerp3(h[0].0, v3(-hw * 0.3, ty + g.th / 2.0 / sz - 0.03, 0.1), ss(p / 0.4) * (1.0 - ss((p - 0.7) / 0.3)));
        h
    };
    let hands = if g.hand {
        let r = &HT;
        if t < r.pull {
            if t < r.out {
                let p = ss(seg(t, r.pop, r.out));
                edge(0.12 + 0.22 * p, 0.06 - 0.1 * p)
            } else if t < r.low {
                edge(0.34, -0.04)
            } else if t < r.up - 0.5 {
                let p = ss(seg(t, r.low, r.low + 0.6));
                edge(0.34 - 0.22 * p, -0.04 + 0.04 * p)
            } else {
                let p = ss(seg(t, r.up - 0.5, r.pull));
                edge(0.12 + 0.22 * p, -0.04 * p)
            }
        } else if t < r.lock {
            let p = ss(seg(t, r.pull, r.lock));
            edge(0.34 - 0.22 * p, -0.04 + 0.1 * p)
        } else {
            lock_end(r.lock)
        }
    } else {
        let r = &RT;
        if t < r.low {
            let p = ss(seg(t, r.pop, r.low));
            edge(0.12 + 0.22 * p, 0.06 - 0.1 * p)
        } else if t < r.raise + 0.1 {
            let p = seg(t, r.low, r.set);
            let mv = if p > 0.0 && p < 1.0 { (p * PI * 8.0).sin() } else { 0.0 };
            rope = true;
            [(v3(-0.03, ty - 0.12 + 0.06 * mv, 0.3), 1.0), (v3(0.03, ty - 0.12 - 0.06 * mv, 0.28), 1.0)]
        } else if t < r.pull {
            let p = seg(t, r.raise, r.pull);
            let mv = if p > 0.0 && p < 1.0 { (p * PI * 8.0).sin() } else { 0.0 };
            rope = true;
            [(v3(-0.03, ty - 0.12 - 0.06 * mv, 0.3), 1.0), (v3(0.03, ty - 0.12 + 0.06 * mv, 0.28), 1.0)]
        } else if t < r.lock {
            let p = ss(seg(t, r.pull, r.lock));
            edge(0.34 - 0.22 * p, -0.04 + 0.1 * p)
        } else {
            lock_end(r.lock)
        }
    };
    // facing the audience the figure's first hand is on the screen's right: swap so the arms don't cross
    Some(Act { x: g.sx, yy, psi: 0.0, hands: Some([hands[1], hands[0]]), rope, ..Default::default() })
}

/// actBh(): technician B when the tile is handed down and up (no rope)
fn act_bh(g: &G, t: f64, sz: f64) -> Option<Act> {
    let r = &HT;
    if t < r.bin || t >= r.end {
        return None;
    }
    let wy = g.eb * 1.36;
    let (x0, cs, hw, hh) = (g.xb, g.cs, g.tw / 2.0 / sz, g.th / 2.0 / sz);
    let x1 = if g.bot { cl((g.xn + g.xd) / 2.0, g.l0 + 0.3 * g.base, g.r0 - 0.3 * g.base) } else { x0 };
    let dw = if x1 > x0 { 1.36 } else if x1 < x0 { -1.36 } else { 0.0 };
    let floor_t = |xx: f64, xc: f64| v3((xx - xc) / sz, (g.floor - g.fy) / sz, ZW + 0.05);
    let slot_t = v3((g.sx - x0) / sz, (g.floor - g.cy - g.th * 0.06) / sz, ZW + 0.05);
    let psi_at = |xx: f64, xc: f64| ((xx - xc) / sz).atan2(ZW);
    let mut o = Act { x: x0, yy: g.floor, psi: wy, ..Default::default() };
    let hold = |o: &mut Act, tc: V3, psi: f64, sc: f64, k: f64, wt: f64| {
        let cr = cr_f(tc.y) * k;
        o.psi = psi;
        o.hands = Some(rp_hands(tc, PI, sc, cr, hw, hh, wt, wt));
    };
    let carry = |o: &mut Act, psi: f64| {
        let tc = add(carry_at(psi), v3(0.0, -0.012 * (2.0 * o.phi).cos() * o.lift, 0.0));
        o.tile = Some((tc, cs));
        o.hands = Some(rp_hands(tc, psi, cs, 0.0, hw, hh, 1.0, 1.0));
    };
    let floor_put = |o: &mut Act, xx: f64, xc: f64, psi0: f64, k: f64| {
        let psi = ang_l(psi0, psi_at(xx, xc), ss((k * 2.5).min(1.0)));
        let kq = ss((k - 0.25) / 0.75);
        let tc = lerp3(carry_at(psi), floor_t(xx, xc), kq);
        let sc = cs + (1.0 - cs) * kq;
        let yaw = ang_l(psi, PI, kq);
        let cr = cr_f(tc.y) * (kq * 1.6).min(1.0);
        o.psi = psi;
        o.tile = Some((tc, sc));
        o.hands = Some(rp_hands(tc, yaw, sc, cr, hw, hh, 1.0, 1.0));
    };
    if t < r.set {
        let e = 1.0 - (1.0 - seg(t, r.bin, r.set)).powf(1.7);
        gait(&mut o, g.off_b, x0, e, sz, true);
        carry(&mut o, wy);
    } else if t < r.put {
        floor_put(&mut o, g.xn, x0, wy, seg(t, r.set, r.put));
    } else if t < r.take {
        let p = seg(t, r.put, r.take);
        hold(&mut o, slot_t, ang_l(psi_at(g.xn, x0), psi_at(g.sx, x0), ss(p / 0.5)), 1.04, 1.0, ss((p - 0.3) / 0.7));
    } else if t < r.down {
        if !g.bot {
            let p = ss(seg(t, r.low, r.down));
            let tc = lerp3(slot_t, floor_t(g.xd, x0), p);
            let sc = lerp(1.04, 1.0, p);
            hold(&mut o, tc, psi_at(g.sx, x0), sc, 1.0, 1.0);
            o.tile = Some((tc, sc));
        } else {
            let (m1, m2) = (r.low + 0.35, r.down - 0.45);
            if t < m1 {
                let p = ss(seg(t, r.low, m1));
                let psi = ang_l(psi_at(g.sx, x0), dw, p);
                let tc = lerp3(slot_t, carry_at(psi), p);
                let sc = lerp(1.04, cs, p);
                let yaw = ang_l(PI, psi, p);
                o.psi = psi;
                o.tile = Some((tc, sc));
                o.hands = Some(rp_hands(tc, yaw, sc, 0.0, hw, hh, 1.0, 1.0));
            } else if t < m2 {
                gait(&mut o, x0, x1, seg(t, m1, m2), sz, true);
                o.psi = dw;
                carry(&mut o, dw);
            } else {
                o.x = x1;
                floor_put(&mut o, g.xd, x1, dw, seg(t, m2, r.down));
            }
        }
    } else if t < r.back {
        if g.bot {
            gait(&mut o, x1, x0, seg(t, r.down, r.back), sz, true);
            o.psi = -dw;
        } else {
            let p = seg(t, r.down, r.back);
            o.psi = ang_l(psi_at(g.xd, x0), psi_at(g.xn, x0), ss(p));
        }
    } else if t < r.lift {
        let p = seg(t, r.back, r.lift);
        hold(&mut o, floor_t(g.xn, x0), psi_at(g.xn, x0), 1.0, ss(p / 0.6), ss((p - 0.4) / 0.6));
    } else if t < r.pull {
        let p = ss(seg(t, r.lift, r.up));
        let tc = lerp3(floor_t(g.xn, x0), slot_t, p);
        let sc = lerp(1.0, 1.04, p);
        hold(&mut o, tc, ang_l(psi_at(g.xn, x0), psi_at(g.sx, x0), p), sc, 1.0, 1.0);
        o.tile = Some((tc, sc));
    } else if t < r.pick {
        let p = seg(t, r.pull, r.lock);
        if p < 1.0 {
            hold(&mut o, slot_t, psi_at(g.sx, x0), 1.04, 1.0 - ss(p), 1.0 - ss(p / 0.5));
        } else {
            o.psi = psi_at(g.sx, x0);
        }
    } else {
        let wk = if g.bot { 0.45 } else { 0.0 };
        let m = r.pick + wk;
        if t < m {
            gait(&mut o, x0, x1, seg(t, r.pick, m), sz, true);
            o.psi = dw;
        } else if t < r.bout + wk {
            o.x = x1;
            floor_put(&mut o, g.xd, x1, -wy, 1.0 - seg(t, m, r.bout + wk));
        } else {
            let p = seg(t, r.bout + wk, r.end - 0.5);
            gait(&mut o, x1, g.off_b, p.powf(1.5), sz, false);
            o.psi = -wy;
            carry(&mut o, -wy);
            if p >= 1.0 {
                return None;
            }
        }
    }
    Some(o)
}

/// actB(): technician B with the rope: brings the new tile, moves the hook over and takes the broken tile away
fn act_b(g: &G, t: f64, sz: f64) -> Option<Act> {
    if g.hand {
        return act_bh(g, t, sz);
    }
    let r = &RT;
    if t < r.bin || t >= r.end {
        return None;
    }
    let wy = g.eb * 1.36;
    let (x0, cs, hw, hh) = (g.xb, g.cs, g.tw / 2.0 / sz, g.th / 2.0 / sz);
    let floor_t = |xx: f64| v3((xx - x0) / sz, (g.floor - g.fy) / sz, ZW + 0.05);
    let psi_at = |xx: f64| ((xx - x0) / sz).atan2(ZW);
    let mut o = Act { x: x0, yy: g.floor, psi: wy, ..Default::default() };
    let put = |o: &mut Act, psi: f64, kq: f64, at: f64| {
        let tc = lerp3(carry_at(psi), floor_t(at), kq);
        let sc = cs + (1.0 - cs) * kq;
        let yaw = ang_l(psi, PI, kq);
        let cr = cr_f(tc.y) * (kq * 1.6).min(1.0);
        o.psi = psi;
        o.tile = Some((tc, sc));
        o.hands = Some(rp_hands(tc, yaw, sc, cr, hw, hh, 1.0, 1.0));
    };
    if t < r.set {
        let e = 1.0 - (1.0 - seg(t, r.bin, r.set)).powf(1.7);
        gait(&mut o, g.off_b, x0, e, sz, true);
        let tc = add(carry_at(wy), v3(0.0, -0.012 * (2.0 * o.phi).cos() * o.lift, 0.0));
        o.tile = Some((tc, cs));
        o.hands = Some(rp_hands(tc, wy, cs, 0.0, hw, hh, 1.0, 1.0));
    } else if t < r.hook {
        let p = seg(t, r.set, r.hook);
        let psi = ang_l(wy, psi_at(g.xn), ss(p / 0.4));
        put(&mut o, psi, ss((p - 0.25) / 0.75), g.xn);
    } else if t < r.pick {
        // moves the rope's hook from the broken tile to the new one
        let p = seg(t, r.hook, r.pick);
        let top = |v: V3| add(v, v3(0.0, hh, 0.04));
        let k = ss((p - 0.3) / 0.4);
        let mut h = lerp3(top(floor_t(g.sx)), top(floor_t(g.xn)), k);
        h.y += (PI * k).sin() * 0.08;
        o.psi = ang_l(psi_at(g.xn), psi_at((g.sx + g.xn) / 2.0), ss(p / 0.3));
        o.hands = Some([(h, 1.0), (add(h, v3(0.03, 0.02, 0.0)), 1.0)]);
    } else if t < r.bout {
        let p = seg(t, r.pick, r.bout);
        let psi = ang_l(psi_at(g.sx), -wy, ss((p - 0.5) / 0.5));
        put(&mut o, psi, 1.0 - ss(p / 0.75), g.sx);
    } else {
        let p = seg(t, r.bout, r.end - 0.5);
        gait(&mut o, x0, g.off_b, p.powf(1.5), sz, false);
        o.psi = -wy;
        let tc = add(carry_at(-wy), v3(0.0, -0.012 * (2.0 * o.phi).cos() * o.lift, 0.0));
        o.tile = Some((tc, cs));
        o.hands = Some(rp_hands(tc, -wy, cs, 0.0, hw, hh, 1.0, 1.0));
        if p >= 1.0 {
            return None;
        }
    }
    Some(o)
}

/// repScene() and repDraw() for the Classic style: the two technicians of wall i's repair, the loose tiles, the rope
/// and the sparkle of the tile just fixed, into `pm` whose (0, 0) is canvas point (ox, oy). Clipped to the wall.
#[allow(clippy::too_many_arguments)]
pub fn draw(pm: &mut Pixmap, ox: f64, oy: f64, s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, t: f64) {
    let Some((q, _, Some((k, rt, _, a)))) = at(c, cc, i, t) else { return };
    let Some(m) = c.walls.get(i) else { return };
    let pc = pieces(&W::of(m));
    let Some(g) = geo(c, i, &pc, &q[k]) else { return };
    let crew = crew::crew();
    let lk = crew::Look::of(s);
    let def = Mem { name: String::new(), skin: "#e0ac69".into(), face: None, hair: "#2b1d14".into() };
    let mem = |j: i64| -> &Mem {
        if crew.is_empty() {
            &def
        } else {
            &crew[j.rem_euclid(crew.len() as i64) as usize]
        }
    };
    let sz = g.base;
    let fa = act_a(&g, rt, sz);
    let fb = act_b(&g, rt, sz);
    // loose tiles (x, y, scale) and the rope's hook
    let mut tiles: Vec<(f64, f64, f64)> = vec![];
    let mut hook: Option<(f64, f64)> = None;
    let bhook;
    if g.hand {
        let r = &HT;
        if rt >= r.pop && rt < r.take {
            let p = ss(seg(rt, r.pop, r.out));
            tiles.push((g.sx, g.cy + g.th * 0.06 * p, 1.0 + 0.04 * p));
        }
        if rt >= r.down && rt < r.pick + if g.bot { 0.45 } else { 0.0 } {
            tiles.push((g.xd, g.fy, 1.0));
        }
        if rt >= r.put && rt < r.lift {
            tiles.push((g.xn, g.fy, 1.0));
        }
        if rt >= r.pull && rt < r.b3 {
            let p = ss(seg(rt, r.pull, r.lock));
            tiles.push((g.sx, g.cy + g.th * 0.06 * (1.0 - p), 1.0 + 0.04 * (1.0 - p)));
        }
        bhook = false;
    } else {
        let r = &RT;
        if rt >= r.pop && rt < r.pick {
            let (p, qq) = (seg(rt, r.pop, r.low), seg(rt, r.low, r.set));
            let e = ss(qq);
            let y = lerp(g.cy + g.th * 0.06 * ss(p), g.fy, e);
            tiles.push((g.sx, y, 1.0 + 0.04 * ss(p) * (1.0 - e)));
            if rt < r.swap {
                hook = Some((g.sx, y - g.th / 2.0));
            }
        }
        if rt >= r.hook && rt < r.b3 {
            let qq = seg(rt, r.raise, r.pull);
            let e = ss(qq);
            let p = seg(rt, r.pull, r.lock);
            let x = lerp(g.xn, g.sx, ss(qq / 0.35));
            let y = if rt < r.pull { lerp(g.fy, g.cy + g.th * 0.06, e) } else { lerp(g.cy + g.th * 0.06, g.cy, ss(p)) };
            tiles.push((x, y, if rt < r.pull { 1.0 + 0.04 * e } else { 1.0 + 0.04 * (1.0 - ss(p)) }));
            if rt >= r.swap && rt < r.pull {
                hook = Some((x, y - g.th / 2.0));
            }
        }
        if fb.as_ref().is_some_and(|b| b.hands.is_some()) && rt >= r.hook && rt < r.pick {
            hook = None;
        }
        bhook = rt >= r.hook && rt < r.pick;
    }
    let pp = |a: &Act, v: V3| (a.x + v.x * sz, a.yy - v.y * sz);
    let mut cx = C2::new(pm);
    cx.translate(-ox, -oy);
    cx.save();
    cx.begin();
    cx.rect(g.l0, g.t0, g.r0 - g.l0, g.b0 - g.t0);
    cx.clip();
    let fig = |cx: &mut C2, a: &Act, j: i64| {
        let hands = a
            .hands
            .filter(|h| h.iter().any(|q| q.1 > 0.4))
            .map(|h| [pp(a, h[0].0), pp(a, h[1].0)]);
        if let Some((tc, s)) = a.tile {
            let (x, y) = pp(a, tc);
            crew::cab(cx, x, y, g.tw, g.th, s);
        }
        let pose = Pose {
            th: a.psi.cos().atan2(a.psi.sin()),
            mv: a.mv,
            g: a.x / (sz * 0.2),
            u: 0.0,
            carry: false,
            lock: false,
            shake: 0.0,
            hands,
            m: mem(j),
        };
        crew::worker(cx, a.x, a.yy, sz, &pose, &lk, t);
    };
    // A behind the wall, seen through the empty slot, in the shadow of the wall
    let mut rope_top = None;
    let p = &pc.list[g.rc];
    let (hx, hy) = (g.l0 + p.x as f64, g.t0 + p.y as f64);
    if let Some(fa) = &fa {
        cx.save();
        cx.begin();
        cx.rect(hx, hy, g.tw, g.th);
        cx.clip();
        cx.fill_hex("#07090c");
        cx.fill_rect(hx, hy, g.tw, g.th);
        cx.fill_hex("#1d232b");
        cx.fill_rect(hx, hy + g.th * 0.08, g.tw, g.th * 0.05);
        cx.fill_rect(hx, hy + g.th * 0.87, g.tw, g.th * 0.05);
        fig(&mut cx, fa, a);
        cx.fill_style(col("rgba(0,0,0,.28)"));
        cx.fill_rect(hx, hy, g.tw, g.th);
        cx.restore();
        if fa.rope {
            if let Some(h) = fa.hands {
                let (a0, a1) = (pp(fa, h[0].0), pp(fa, h[1].0));
                rope_top = Some(((a0.0 + a1.0) / 2.0, (a0.1 + a1.1) / 2.0));
            }
        }
    }
    for (x, y, s) in &tiles {
        crew::cab(&mut cx, *x, *y, g.tw, g.th, *s);
    }
    if let Some(fb) = &fb {
        fig(&mut cx, fb, a + 1);
    }
    let mut end = hook;
    if bhook {
        if let Some(h) = fb.as_ref().and_then(|b| b.hands.map(|h| pp(b, h[0].0))) {
            end = Some(h);
        }
    }
    if let (Some(rt0), Some(e)) = (rope_top, end) {
        cx.stroke_style(col("#c9a96a"));
        cx.line_width((g.base * 0.007).max(1.2));
        cx.round_caps(true);
        cx.begin();
        cx.move_to(rt0.0, rt0.1);
        // a little slack in the rope while B moves the hook
        if bhook {
            cx.quad_to((rt0.0 + e.0) / 2.0, (rt0.1 + e.1) / 2.0 + g.th * 0.4, e.0, e.1);
        } else {
            cx.line_to(e.0, e.1);
        }
        cx.stroke();
        cx.fill_hex("#c9a96a");
        cx.begin();
        cx.circle(e.0, e.1, (g.base * 0.008).max(1.5));
        cx.fill();
    }
    cx.restore();
    drop(cx);
    // the tile just fixed sparkles, like a tile locked in the LED build
    let b3 = b3_of(g.hand);
    let age = (rt - b3) * 1.8;
    if (0.0..1.0).contains(&age) {
        let w = W::of(m);
        crew::sparkle(
            pm,
            g.l0 - ox,
            g.t0 - oy,
            g.r0 - g.l0,
            g.b0 - g.t0,
            p.x as f64 + p.w as f64 / 2.0,
            p.y as f64 + p.h as f64 / 2.0,
            w.tw.max(w.th) as f64,
            age,
        );
    }
}

/// for tools/faults.js: a repair of wall i on canvas cc with these tiles, `rt` seconds in at clock t
pub fn test_job(cc: usize, i: usize, q: Vec<String>, a: i64, rt: f64, t: f64) {
    let mut r = REP.lock().unwrap();
    r.acc = 0.0;
    r.base = 0.0;
    r.speed = 1.0;
    r.jobs.insert((cc, i), Job { q, a, u0: t - rt });
}
