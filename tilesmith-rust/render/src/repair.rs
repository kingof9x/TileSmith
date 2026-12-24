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
use crate::cx::{add, ang_l, carry_at, cl, cr_f, lerp, lerp3, rp_hands, ss, v3, Hands, Po, V3, ZW};
fn seg(t: f64, a: f64, b: f64) -> f64 {
    cl((t - a) / (b - a), 0.0, 1.0)
}

/// one technician at one moment: where they stand, how much they walk, the pose for solve(), the carried tile
/// (centre, scale, facing) and whether they hold the rope
#[derive(Default)]
struct Act {
    x: f64,
    yy: f64,
    /// walking weight (walk.w)
    mv: f64,
    /// distance walked (walk.dist), in technician heights
    dist: f64,
    o: Po,
    tile: Option<(V3, f64, f64)>,
    rope: bool,
}

/// gait(): walking from x0 to x1 (progress e), in whole steps; sets the step length, walk phase and lift
fn gait(a: &mut Act, x0: f64, x1: f64, e: f64, sz: f64, stop: bool) {
    let dist = (x1 - x0).abs() / sz;
    let n = cl((dist / 0.31).round(), 2.0, 12.0);
    let ls = (dist / n).max(0.05);
    let x = x0 + (x1 - x0) * e;
    let d = (x - x0).abs() / sz;
    let rem = dist - d;
    a.x = x;
    a.dist = d;
    a.o.step = ls;
    if stop {
        a.o.phi = 0.6 * PI - PI * rem / ls;
        a.o.lift = (rem / (0.5 * ls)).min(1.0);
        a.mv = (rem / 0.22).min(1.0);
    } else {
        a.o.phi = 0.6 * PI + PI * d / ls;
        a.o.lift = (d / (0.3 * ls)).min(1.0);
        a.mv = ss(d / 0.22);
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

/// actA(): technician A, behind the wall, seen only through the empty slot: facing the audience, chest at the tile,
/// hands on the tile or on the rope
fn act_a(g: &G, t: f64, sz: f64) -> Option<Act> {
    let (pop, b3) = (pop_of(g.hand), b3_of(g.hand));
    if t < pop || t >= b3 {
        return None;
    }
    let yy = g.cy + 0.78 * sz;
    let ty = (yy - g.cy) / sz;
    let hw = (g.tw / 2.0 / sz - 0.02).min(0.16);
    let edge = |z: f64, dy: f64| -> Hands { [(v3(-hw, ty + dy, z), 1.0), (v3(hw, ty + dy, z), 1.0)] };
    let mut a = Act { x: g.sx, yy, ..Default::default() };
    let o = &mut a.o;
    let (mut rope, hands);
    rope = false;
    let lock_end = |lock: f64| {
        let p = seg(t, lock, b3);
        let mut h = edge(0.12, 0.06);
        h[0].0 = lerp3(h[0].0, v3(-hw * 0.3, ty + g.th / 2.0 / sz - 0.03, 0.1), ss(p / 0.4) * (1.0 - ss((p - 0.7) / 0.3)));
        h
    };
    if g.hand && t < HT.pull {
        // pushes the tile out, holds it while B takes it, lets go, then reaches for the new one
        let r = &HT;
        if t < r.out {
            let p = ss(seg(t, r.pop, r.out));
            hands = edge(0.12 + 0.22 * p, 0.06 - 0.1 * p);
            o.lean = 0.12 * p;
        } else if t < r.low {
            hands = edge(0.34, -0.04);
            o.lean = 0.12;
        } else if t < r.up - 0.5 {
            let p = ss(seg(t, r.low, r.low + 0.6));
            hands = edge(0.34 - 0.22 * p, -0.04 + 0.04 * p);
            o.head_pitch = -0.25 * p;
            o.lean = 0.12 * (1.0 - p);
        } else {
            let p = ss(seg(t, r.up - 0.5, r.pull));
            hands = edge(0.12 + 0.22 * p, -0.04 * p);
            o.head_pitch = -0.25 * (1.0 - p);
            o.lean = 0.12 * p;
        }
    } else {
        let r = if g.hand { (HT.pull, HT.lock, HT.lock) } else { (RT.pull, RT.lock, RT.lock) };
        let (pull, lock, _) = r;
        if !g.hand && t < RT.low {
            let p = ss(seg(t, RT.pop, RT.low));
            hands = edge(0.12 + 0.22 * p, 0.06 - 0.1 * p);
            o.lean = 0.12 * p;
        } else if !g.hand && ((t < RT.raise + 0.1 && t >= RT.set) || (t < RT.set && t >= RT.low)) {
            let p = seg(t, RT.low, RT.set);
            let mv = if p > 0.0 && p < 1.0 { (p * PI * 8.0).sin() } else { 0.0 };
            hands = [(v3(-0.03, ty - 0.12 + 0.06 * mv, 0.3), 1.0), (v3(0.03, ty - 0.12 - 0.06 * mv, 0.28), 1.0)];
            o.head_pitch = -0.3;
            rope = true;
        } else if !g.hand && t < RT.raise {
            hands = [(v3(-0.03, ty - 0.14, 0.3), 1.0), (v3(0.03, ty - 0.16, 0.28), 1.0)];
            o.head_pitch = -0.3;
            rope = true;
        } else if !g.hand && t < RT.pull {
            let p = seg(t, RT.raise, RT.pull);
            let mv = if p > 0.0 && p < 1.0 { (p * PI * 8.0).sin() } else { 0.0 };
            hands = [(v3(-0.03, ty - 0.12 - 0.06 * mv, 0.3), 1.0), (v3(0.03, ty - 0.12 + 0.06 * mv, 0.28), 1.0)];
            o.head_pitch = -0.3 * (1.0 - p);
            rope = true;
        } else if t < lock {
            let p = ss(seg(t, pull, lock));
            hands = edge(0.34 - 0.22 * p, -0.04 + 0.1 * p);
        } else {
            hands = lock_end(lock);
        }
    }
    // facing the audience the figure's first hand is on the screen's right: swap so the arms don't cross
    o.hands = Some([hands[1], hands[0]]);
    a.rope = rope;
    Some(a)
}

/// what a technician does with a tile: hold it at the slot (hold), carry it (carry), set it on the floor or pick it up
/// (floor_put), as in actB()/actBh()
struct Moves<'a> {
    g: &'a G,
    sz: f64,
}
impl Moves<'_> {
    fn floor_t(&self, xx: f64, xc: f64) -> V3 {
        v3((xx - xc) / self.sz, (self.g.floor - self.g.fy) / self.sz, ZW + 0.05)
    }
    fn psi_at(&self, xx: f64, xc: f64) -> f64 {
        ((xx - xc) / self.sz).atan2(ZW)
    }
    fn hw(&self) -> f64 {
        self.g.tw / 2.0 / self.sz
    }
    fn hh(&self) -> f64 {
        self.g.th / 2.0 / self.sz
    }
    /// crouched at a tile held at tc, k how far into the crouch, wt how strongly the hands hold
    fn hold(&self, a: &mut Act, tc: V3, psi: f64, sc: f64, k: f64, wt: f64) {
        let cr = cr_f(tc.y) * k;
        let o = &mut a.o;
        o.psi = psi;
        o.crouch = cr;
        o.lean = k * (0.1 + 1.15 * cr);
        o.spread = 0.035 * k;
        o.head_pitch = cl((tc.y - 0.93 + cr) * 0.9, -0.5, 0.4) * k;
        o.hands = Some(rp_hands(tc, PI, sc, cr, self.hw(), self.hh(), wt, wt));
    }
    fn carry(&self, a: &mut Act, psi: f64) {
        let tc = add(carry_at(psi), v3(0.0, -0.012 * (2.0 * a.o.phi).cos() * a.o.lift, 0.0));
        a.tile = Some((tc, self.g.cs, psi));
        a.o.hands = Some(rp_hands(tc, psi, self.g.cs, 0.0, self.hw(), self.hh(), 1.0, 1.0));
    }
    /// sets a tile down on the floor at xx (k 0 = carried, 1 = on the floor), turning from psi to face it over `turn`;
    /// with `pitch` the head looks at it
    #[allow(clippy::too_many_arguments)]
    fn put(&self, a: &mut Act, at: V3, psi: f64, kq: f64, pitch: bool) {
        let cs = self.g.cs;
        let tc = lerp3(carry_at(psi), at, kq);
        let sc = cs + (1.0 - cs) * kq;
        let yaw = ang_l(psi, PI, kq);
        let cr = cr_f(tc.y) * (kq * 1.6).min(1.0);
        let o = &mut a.o;
        o.psi = psi;
        o.crouch = cr;
        o.lean = kq * (0.1 + 1.15 * cr);
        o.spread = 0.035 * kq;
        if pitch {
            o.head_pitch = cl((tc.y - 0.93 + cr) * 0.9, -0.5, 0.4) * kq;
        }
        a.tile = Some((tc, sc, yaw));
        a.o.hands = Some(rp_hands(tc, yaw, sc, cr, self.hw(), self.hh(), 1.0, 1.0));
    }
    fn floor_put(&self, a: &mut Act, xx: f64, xc: f64, psi0: f64, k: f64) {
        let psi = ang_l(psi0, self.psi_at(xx, xc), ss((k * 2.5).min(1.0)));
        self.put(a, self.floor_t(xx, xc), psi, ss((k - 0.25) / 0.75), true);
    }
}

/// actBh(): technician B when the tile is handed down and up (no rope)
fn act_bh(g: &G, t: f64, sz: f64) -> Option<Act> {
    let r = &HT;
    if t < r.bin || t >= r.end {
        return None;
    }
    let wy = g.eb * 1.36;
    let x0 = g.xb;
    let mv = Moves { g, sz };
    let cs = g.cs;
    // on the bottom row the faulty tile can't go down under its own slot, so B steps aside to put it down (x1) and back
    let x1 = if g.bot { cl((g.xn + g.xd) / 2.0, g.l0 + 0.3 * g.base, g.r0 - 0.3 * g.base) } else { x0 };
    let dw = if x1 > x0 { 1.36 } else if x1 < x0 { -1.36 } else { 0.0 };
    let slot_t = v3((g.sx - x0) / sz, (g.floor - g.cy - g.th * 0.06) / sz, ZW + 0.05);
    let psi_at = |xx: f64, xc: f64| mv.psi_at(xx, xc);
    let mut a = Act { x: x0, yy: g.floor, o: Po { psi: wy, ..Default::default() }, ..Default::default() };
    if t < r.set {
        let e = 1.0 - (1.0 - seg(t, r.bin, r.set)).powf(1.7);
        gait(&mut a, g.off_b, x0, e, sz, true);
        a.o.lean = -0.05;
        mv.carry(&mut a, wy);
    } else if t < r.put {
        mv.floor_put(&mut a, g.xn, x0, wy, seg(t, r.set, r.put));
    } else if t < r.take {
        let p = seg(t, r.put, r.take);
        mv.hold(&mut a, slot_t, ang_l(psi_at(g.xn, x0), psi_at(g.sx, x0), ss(p / 0.5)), 1.04, 1.0, ss((p - 0.3) / 0.7));
    } else if t < r.down {
        if !g.bot {
            let p = ss(seg(t, r.low, r.down));
            let tc = lerp3(slot_t, mv.floor_t(g.xd, x0), p);
            let sc = lerp(1.04, 1.0, p);
            mv.hold(&mut a, tc, psi_at(g.sx, x0), sc, 1.0, 1.0);
            a.tile = Some((tc, sc, PI));
        } else {
            let (m1, m2) = (r.low + 0.35, r.down - 0.45);
            if t < m1 {
                let p = ss(seg(t, r.low, m1));
                let psi = ang_l(psi_at(g.sx, x0), dw, p);
                let tc = lerp3(slot_t, carry_at(psi), p);
                let sc = lerp(1.04, cs, p);
                let yaw = ang_l(PI, psi, p);
                a.o.psi = psi;
                a.tile = Some((tc, sc, yaw));
                a.o.hands = Some(rp_hands(tc, yaw, sc, 0.0, mv.hw(), mv.hh(), 1.0, 1.0));
            } else if t < m2 {
                gait(&mut a, x0, x1, seg(t, m1, m2), sz, true);
                a.o.psi = dw;
                mv.carry(&mut a, dw);
            } else {
                a.x = x1;
                mv.floor_put(&mut a, g.xd, x1, dw, seg(t, m2, r.down));
            }
        }
    } else if t < r.back {
        if g.bot {
            gait(&mut a, x1, x0, seg(t, r.down, r.back), sz, true);
            a.o.psi = -dw;
        } else {
            let p = seg(t, r.down, r.back);
            a.o.psi = ang_l(psi_at(g.xd, x0), psi_at(g.xn, x0), ss(p));
        }
    } else if t < r.lift {
        let p = seg(t, r.back, r.lift);
        mv.hold(&mut a, mv.floor_t(g.xn, x0), psi_at(g.xn, x0), 1.0, ss(p / 0.6), ss((p - 0.4) / 0.6));
    } else if t < r.pull {
        let p = ss(seg(t, r.lift, r.up));
        let tc = lerp3(mv.floor_t(g.xn, x0), slot_t, p);
        let sc = lerp(1.0, 1.04, p);
        mv.hold(&mut a, tc, ang_l(psi_at(g.xn, x0), psi_at(g.sx, x0), p), sc, 1.0, 1.0);
        a.tile = Some((tc, sc, PI));
    } else if t < r.pick {
        let p = seg(t, r.pull, r.lock);
        if p < 1.0 {
            mv.hold(&mut a, slot_t, psi_at(g.sx, x0), 1.04, 1.0 - ss(p), 1.0 - ss(p / 0.5));
        } else {
            a.o.psi = psi_at(g.sx, x0);
            a.o.head_pitch = 0.2;
        }
    } else {
        let wk = if g.bot { 0.45 } else { 0.0 };
        let m = r.pick + wk;
        if t < m {
            gait(&mut a, x0, x1, seg(t, r.pick, m), sz, true);
            a.o.psi = dw;
        } else if t < r.bout + wk {
            a.x = x1;
            mv.floor_put(&mut a, g.xd, x1, -wy, 1.0 - seg(t, m, r.bout + wk));
        } else {
            let p = seg(t, r.bout + wk, r.end - 0.5);
            gait(&mut a, x1, g.off_b, p.powf(1.5), sz, false);
            a.o.psi = -wy;
            mv.carry(&mut a, -wy);
            if p >= 1.0 {
                return None;
            }
        }
    }
    Some(a)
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
    let x0 = g.xb;
    let mv = Moves { g, sz };
    let floor_t = |xx: f64| mv.floor_t(xx, x0);
    let psi_at = |xx: f64| mv.psi_at(xx, x0);
    let mut a = Act { x: x0, yy: g.floor, o: Po { psi: wy, ..Default::default() }, ..Default::default() };
    if t < r.set {
        let e = 1.0 - (1.0 - seg(t, r.bin, r.set)).powf(1.7);
        gait(&mut a, g.off_b, x0, e, sz, true);
        a.o.lean = -0.05;
        mv.carry(&mut a, wy);
    } else if t < r.hook {
        let p = seg(t, r.set, r.hook);
        let psi = ang_l(wy, psi_at(g.xn), ss(p / 0.4));
        mv.put(&mut a, floor_t(g.xn), psi, ss((p - 0.25) / 0.75), true);
    } else if t < r.pick {
        // moves the rope's hook from the broken tile to the new one
        let p = seg(t, r.hook, r.pick);
        let hh = mv.hh();
        let top = |v: V3| add(v, v3(0.0, hh, 0.04));
        let k = ss((p - 0.3) / 0.4);
        let fa = floor_t(g.sx);
        let mut h = lerp3(top(fa), top(floor_t(g.xn)), k);
        h.y += (PI * k).sin() * 0.08;
        let cr = cr_f(fa.y) * 0.9;
        let o = &mut a.o;
        o.psi = ang_l(psi_at(g.xn), psi_at((g.sx + g.xn) / 2.0), ss(p / 0.3));
        o.crouch = cr;
        o.lean = 0.1 + 1.15 * cr;
        o.spread = 0.035;
        o.head_pitch = -0.3;
        o.hands = Some([(h, 1.0), (add(h, v3(0.03, 0.02, 0.0)), 1.0)]);
    } else if t < r.bout {
        let p = seg(t, r.pick, r.bout);
        let psi = ang_l(psi_at(g.sx), -wy, ss((p - 0.5) / 0.5));
        mv.put(&mut a, floor_t(g.sx), psi, 1.0 - ss(p / 0.75), false);
    } else {
        let p = seg(t, r.bout, r.end - 0.5);
        gait(&mut a, x0, g.off_b, p.powf(1.5), sz, false);
        a.o.psi = -wy;
        mv.carry(&mut a, -wy);
        if p >= 1.0 {
            return None;
        }
    }
    Some(a)
}

/// repScene() and repDraw() for the Classic style: the two technicians of wall i's repair, the loose tiles, the rope
/// and the sparkle of the tile just fixed, into `pm` whose (0, 0) is canvas point (ox, oy). Clipped to the wall.
#[allow(clippy::too_many_arguments)]
pub fn draw(pm: &mut Pixmap, ox: f64, oy: f64, s: &Map<String, Value>, c: &Canvas, cc: usize, i: usize, t: f64) {
    crate::hd::set_time(t);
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
    let st = s.get("tstyle").and_then(|v| v.as_str()).unwrap_or("Classic");
    let cx3 = crate::cx::style_on(st);
    let det = crate::cx::px_of(s);
    let ncrew = crew.len() as i64;
    let ixo = |j: i64| if ncrew > 0 { j.rem_euclid(ncrew) } else { 0 };
    // each technician's height (Backlit and Pixel bodies differ) and pose
    let mk = |j: i64, f: fn(&G, f64, f64) -> Option<Act>| -> Option<(Act, f64)> {
        let bd = crate::cx::bd_of(ixo(j));
        let sz = g.base * if cx3 { crate::cx::height_of(st, ixo(j)) } else { 1.0 };
        let mut a = f(&g, rt, sz)?;
        a.o.bd = bd;
        Some((a, sz))
    };
    let fa = mk(a, act_a);
    let fb = mk(a + 1, act_b);
    let sw = |a: f64| (rt * 3.2).sin() * 0.18 * (PI * cl(a, 0.0, 1.0)).sin();
    // loose tiles (x, y, scale, facing) and the rope's hook
    let mut tiles: Vec<(f64, f64, f64, f64)> = vec![];
    let mut hook: Option<(f64, f64)> = None;
    let bhook;
    if g.hand {
        let r = &HT;
        if rt >= r.pop && rt < r.take {
            let p = ss(seg(rt, r.pop, r.out));
            tiles.push((g.sx, g.cy + g.th * 0.06 * p, 1.0 + 0.04 * p, PI));
        }
        if rt >= r.down && rt < r.pick + if g.bot { 0.45 } else { 0.0 } {
            tiles.push((g.xd, g.fy, 1.0, PI));
        }
        if rt >= r.put && rt < r.lift {
            tiles.push((g.xn, g.fy, 1.0, PI));
        }
        if rt >= r.pull && rt < r.b3 {
            let p = ss(seg(rt, r.pull, r.lock));
            tiles.push((g.sx, g.cy + g.th * 0.06 * (1.0 - p), 1.0 + 0.04 * (1.0 - p), PI));
        }
        bhook = false;
    } else {
        let r = &RT;
        if rt >= r.pop && rt < r.pick {
            let (p, qq) = (seg(rt, r.pop, r.low), seg(rt, r.low, r.set));
            let e = ss(qq);
            let y = lerp(g.cy + g.th * 0.06 * ss(p), g.fy, e);
            tiles.push((g.sx, y, 1.0 + 0.04 * ss(p) * (1.0 - e), PI + sw(qq)));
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
            tiles.push((x, y, if rt < r.pull { 1.0 + 0.04 * e } else { 1.0 + 0.04 * (1.0 - ss(p)) }, PI + sw(qq)));
            if rt >= r.swap && rt < r.pull {
                hook = Some((x, y - g.th / 2.0));
            }
        }
        if fb.as_ref().is_some_and(|b| b.0.o.hands.is_some()) && rt >= r.hook && rt < r.pick {
            hook = None;
        }
        bhook = rt >= r.hook && rt < r.pick;
    }
    let pp = |a: &Act, sz: f64, v: V3| (a.x + v.x * sz, a.yy - v.y * sz);
    let mut cx = C2::new(pm);
    cx.translate(-ox, -oy);
    cx.save();
    cx.begin();
    cx.rect(g.l0, g.t0, g.r0 - g.l0, g.b0 - g.t0);
    cx.clip();
    let tile2 = |cx: &mut C2, x: f64, y: f64, yaw: f64, s: f64| {
        if cx3 {
            crate::cx::draw_tile2(cx, x, y, g.tw * s, g.th * s, yaw, st == "Backlit");
        } else {
            crew::cab(cx, x, y, g.tw, g.th, s);
        }
    };
    // one technician; in the Backlit and Pixel styles returns where the hands are
    let fig = |cx: &mut C2, a: &Act, sz: f64, j: i64| -> Option<[(f64, f64); 2]> {
        if cx3 {
            let tl = a.tile.map(|(c, s, yaw)| crate::cx::Tl { c, yaw, s, tw: g.tw, th: g.th });
            let wk = (a.mv > 0.0).then_some((a.mv, a.dist));
            let jj = crate::cx::draw_actor(cx, st, det, &a.o, ixo(j), wk, a.x, a.yy, sz, mem(j), &lk, tl);
            return Some([pp(a, sz, jj.hd[0]), pp(a, sz, jj.hd[1])]);
        }
        let hands = a.o.hands.filter(|h| h.iter().any(|q| q.1 > 0.4)).map(|h| [pp(a, sz, h[0].0), pp(a, sz, h[1].0)]);
        if let Some((tc, s, yaw)) = a.tile {
            let (x, y) = pp(a, sz, tc);
            tile2(cx, x, y, yaw, s);
        }
        let ps = a.o.psi;
        let pose = Pose { th: ps.cos().atan2(ps.sin()), mv: a.mv, g: a.x / (sz * 0.2), u: 0.0, carry: false, lock: false, shake: 0.0, hands, m: mem(j) };
        crew::worker(cx, a.x, a.yy, sz, &pose, &lk, t);
        None
    };
    // A behind the wall, seen through the empty slot, in the shadow of the wall
    let mut rope_top = None;
    let p = &pc.list[g.rc];
    let (hx, hy) = (g.l0 + p.x as f64, g.t0 + p.y as f64);
    if let Some((fa, sa)) = &fa {
        cx.save();
        cx.begin();
        cx.rect(hx, hy, g.tw, g.th);
        cx.clip();
        cx.fill_hex("#07090c");
        cx.fill_rect(hx, hy, g.tw, g.th);
        cx.fill_hex("#1d232b");
        cx.fill_rect(hx, hy + g.th * 0.08, g.tw, g.th * 0.05);
        cx.fill_rect(hx, hy + g.th * 0.87, g.tw, g.th * 0.05);
        let hd = fig(&mut cx, fa, *sa, a);
        cx.fill_style(col("rgba(0,0,0,.28)"));
        cx.fill_rect(hx, hy, g.tw, g.th);
        cx.restore();
        if fa.rope {
            if let Some(h) = hd.or_else(|| fa.o.hands.map(|h| [pp(fa, *sa, h[0].0), pp(fa, *sa, h[1].0)])) {
                rope_top = Some(((h[0].0 + h[1].0) / 2.0, (h[0].1 + h[1].1) / 2.0));
            }
        }
    }
    for (x, y, s, yaw) in &tiles {
        tile2(&mut cx, *x, *y, *yaw, *s);
    }
    let mut hb = None;
    if let Some((fb, sb)) = &fb {
        hb = fig(&mut cx, fb, *sb, a + 1);
    }
    let mut end = hook;
    if bhook {
        if let Some((b, sb)) = &fb {
            if b.o.hands.is_some() {
                end = Some(hb.map(|h| h[0]).unwrap_or_else(|| pp(b, *sb, b.o.hands.unwrap()[0].0)));
            }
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
