//! The LED build animation: each wall is built tile by tile in build order by one technician (walk in, move, place,
//! lock, walk out; a flown wall is raised a row at a time). Ported from mkSim(), stepSim(), pickCrew() and flyDy() in
//! index.html. Today's app steps a state machine every frame; here the state is worked out from the build clock, so
//! the window, the display windows, NDI®/Spout/Syphon and video export all show the same moment.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc as Rc;
use std::sync::Mutex;
use tilesmith_core::eng::{pieces, Pieces, W};
use tilesmith_core::project::Canvas;

/// the steps of a tile, and the wall's other states
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ph {
    Walkin = 0,
    Move = 1,
    Place = 2,
    Lock = 3,
    Walkout = 4,
    Hoist = 5,
    Wait = 6,
    Done = 7,
}

/// how long each step lasts at speed 1 (D in today's app), by Ph
pub const D: [f64; 8] = [0.8, 1.1, 0.8, 0.6, 1.5, 1.6, 1.0, 1.0];
const TILE: f64 = 0.8 + 1.1 + 0.8 + 0.6 + 1.5;
const RATES: [f64; 8] = [1.0, 0.88, 1.1, 0.94, 1.06, 0.84, 1.14, 0.97];
const STAG: f64 = 0.6;

/// one wall at one moment of the build
#[derive(Clone, Debug)]
pub struct WS {
    /// tiles installed (the first cnt in build order)
    pub cnt: usize,
    pub n: usize,
    pub ph: Ph,
    /// time into the step (seconds at speed 1, times the wall's rate)
    pub pt: f64,
    /// the tile being worked on (build order)
    pub i: usize,
    /// crew member (-1 none)
    pub m: i32,
    /// a flown wall: how far the built part hangs below its place (pixels)
    pub fdy: f64,
    /// the lock sparkle: tile (build order) and age 0..1
    pub spark: Option<(usize, f64)>,
}

impl WS {
    pub fn done(&self) -> bool {
        self.ph == Ph::Done
    }
}

// ---------- the build clock, shared by everything that draws
struct Clk {
    on: bool,
    play: bool,
    /// build time (seconds at speed 1) reached at `base`
    acc: f64,
    base: f64,
    speed: f64,
    lp: bool,
    hold: f64,
    /// when the slowest wall of any canvas is finished (seconds at speed 1)
    end: f64,
}

static CLK: Mutex<Clk> = Mutex::new(Clk {
    on: false,
    play: false,
    acc: 0.0,
    base: 0.0,
    speed: 1.0,
    lp: false,
    hold: 3.0,
    end: 0.0,
});

thread_local! {
    /// video export: the build time to draw (Some(None) = finished walls)
    static OVR: std::cell::Cell<Option<Option<f64>>> = const { std::cell::Cell::new(None) };
}

fn now_u(k: &Clk, t: f64) -> f64 {
    k.acc + if k.play { (t - k.base).max(0.0) * k.speed } else { 0.0 }
}

fn num(s: &serde_json::Map<String, serde_json::Value>, k: &str, d: f64) -> f64 {
    s.get(k).and_then(|v| v.as_f64()).unwrap_or(d)
}

/// the build settings (speed, loop, pause before restart) and when the build ends; call after every change
pub fn sync(t: f64, s: &serde_json::Map<String, serde_json::Value>, end: f64) {
    let mut k = CLK.lock().unwrap();
    let sp = num(s, "speed", 1.0).clamp(0.05, 50.0);
    if sp != k.speed {
        k.acc = now_u(&k, t);
        k.base = t;
        k.speed = sp;
    }
    k.lp = s.get("loop").and_then(|v| v.as_bool()).unwrap_or(false);
    k.hold = num(s, "loopHold", 3.0).max(0.0);
    k.end = end;
}

/// Start: every wall from the first tile, playing
pub fn start(t: f64) {
    let mut k = CLK.lock().unwrap();
    k.on = true;
    k.play = true;
    k.acc = 0.0;
    k.base = t;
}

/// Stop: the walls finished
pub fn stop() {
    let mut k = CLK.lock().unwrap();
    k.on = false;
    k.play = false;
}

/// Reset: empty walls, paused
pub fn reset() {
    let mut k = CLK.lock().unwrap();
    k.on = true;
    k.play = false;
    k.acc = 0.0;
}

/// Play / Pause
pub fn pause(t: f64) {
    let mut k = CLK.lock().unwrap();
    if !k.on {
        return;
    }
    k.acc = now_u(&k, t);
    k.base = t;
    k.play = !k.play;
}

/// the build is shown and paused
pub fn paused() -> bool {
    let k = CLK.lock().unwrap();
    k.on && !k.play
}

pub fn playing() -> bool {
    let k = CLK.lock().unwrap();
    k.on && k.play
}

/// is the LED build running (the toolbar button reads Stop LED Build): building, or between rounds of a looped build
pub fn active(t: f64) -> bool {
    let k = CLK.lock().unwrap();
    k.on && k.play && (k.lp || now_u(&k, t) < k.end)
}

/// video export: draw this build time on this thread (None = the normal clock)
pub fn set_time(u: Option<Option<f64>>) {
    OVR.with(|o| o.set(u));
}

/// this thread's set_time() (for drawing threads started from it)
pub(crate) fn get_time() -> Option<Option<f64>> {
    OVR.with(|o| o.get())
}

/// is this thread drawing a video export (set_time)
pub fn exporting() -> bool {
    OVR.with(|o| o.get().is_some())
}

/// the build time at clock t (seconds at speed 1), None when the walls are simply finished
pub fn u_at(t: f64) -> Option<f64> {
    if let Some(o) = OVR.with(|o| o.get()) {
        return o;
    }
    let k = CLK.lock().unwrap();
    if !k.on {
        return None;
    }
    let mut u = now_u(&k, t);
    if k.lp && k.end > 0.0 && k.play {
        u %= k.end + k.hold * k.speed;
    }
    Some(u)
}

// ---------- each wall's timetable
pub struct WPlan {
    pub pc: Rc<Pieces>,
    n: usize,
    rate: f64,
    delay: f64,
    /// build time (times rate) each tile's walk in starts
    start: Vec<f64>,
    /// a hoist follows the tile
    hoist: Vec<bool>,
    end: f64,
    crew: Vec<i32>,
    fly: bool,
    /// bottom edge of each row (flown walls), and the wall's height
    bot: HashMap<i64, f64>,
    h: f64,
}

pub struct CPlan {
    pub walls: Vec<WPlan>,
    /// when the slowest wall is finished (seconds at speed 1)
    pub end: f64,
}

thread_local! {
    static PLANS: RefCell<HashMap<usize, (u64, Rc<CPlan>)>> = RefCell::new(HashMap::new());
}

fn row_of(pc: &Pieces, k: usize) -> i64 {
    pc.seq
        .get(k.min(pc.seq.len().saturating_sub(1)))
        .map(|&j| pc.list[j].r)
        .unwrap_or(0)
}

fn make(c: &Canvas, nc: usize) -> CPlan {
    let mut walls = vec![];
    for (i, m) in c.walls.iter().enumerate() {
        let w = W::of(m);
        let pc = Rc::new(pieces(&w));
        let n = pc.list.len();
        let fly = w.bmode.starts_with("Flown");
        let rate = RATES[i % RATES.len()];
        let delay = i as f64 * STAG;
        let mut start = Vec::with_capacity(n);
        let mut hoist = Vec::with_capacity(n);
        let mut at = delay;
        for k in 0..n {
            start.push(at);
            let h = fly && k + 1 < n && row_of(&pc, k + 1) != row_of(&pc, k);
            hoist.push(h);
            at += TILE + if h { D[Ph::Hoist as usize] } else { 0.0 };
        }
        let mut bot = HashMap::new();
        for p in &pc.list {
            let e = bot.entry(p.r).or_insert(0.0f64);
            *e = e.max((p.y + p.h) as f64);
        }
        walls.push(WPlan {
            h: pc.bh as f64,
            pc,
            n,
            rate,
            delay,
            start,
            hoist,
            end: at,
            crew: vec![-1; n],
            fly,
            bot,
        });
    }
    // pickCrew(): the crew rotate through a shared pool; a tech already working on another wall is skipped
    if nc > 0 {
        // (time, wall, tile or usize::MAX = leaves)
        let mut ev: Vec<(f64, usize, usize)> = vec![];
        for (j, w) in walls.iter().enumerate() {
            for k in 0..w.n {
                ev.push((w.start[k] / w.rate, j, k));
                if w.hoist[k] {
                    ev.push(((w.start[k] + TILE) / w.rate, j, usize::MAX));
                }
            }
            if w.n > 0 {
                ev.push((w.end / w.rate, j, usize::MAX));
            }
        }
        ev.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut cur: Vec<Option<usize>> = vec![None; walls.len()];
        let mut next = 0usize;
        for (_, j, k) in ev {
            if k == usize::MAX {
                cur[j] = None;
                continue;
            }
            let used: Vec<usize> = cur
                .iter()
                .enumerate()
                .filter(|(o, _)| *o != j)
                .filter_map(|(_, c)| c.map(|c| c % nc))
                .collect();
            let mut pick = None;
            for q in 0..nc {
                let c = (next + q) % nc;
                if !used.contains(&c) {
                    pick = Some(c);
                    break;
                }
            }
            let c = pick.unwrap_or(next % nc);
            next = c + 1;
            cur[j] = Some(c);
            walls[j].crew[k] = c as i32;
        }
    }
    let end = walls.iter().map(|w| if w.n > 0 { w.end / w.rate } else { 0.0 }).fold(0.0, f64::max);
    CPlan { walls, end }
}

/// the timetable of canvas cc (kept while its walls stay the same)
pub fn plan(c: &Canvas, cc: usize) -> Rc<CPlan> {
    use std::hash::{Hash, Hasher};
    let nc = crate::crew::crew().len();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    nc.hash(&mut h);
    for w in &c.walls {
        serde_json::to_string(w).unwrap_or_default().hash(&mut h);
    }
    let key = h.finish();
    PLANS.with(|p| {
        let mut p = p.borrow_mut();
        if let Some((k, pl)) = p.get(&cc) {
            if *k == key {
                return pl.clone();
            }
        }
        let pl = Rc::new(make(c, nc));
        p.insert(cc, (key, pl.clone()));
        pl
    })
}

/// buildSecs(): how long the build of canvas c takes (seconds at speed 1)
pub fn end_of(c: &Canvas, cc: usize) -> f64 {
    plan(c, cc).end
}

fn fly_dy(w: &WPlan, ph: Ph, i: usize, pt: f64) -> f64 {
    if !w.fly || w.n == 0 || ph == Ph::Done {
        return 0.0;
    }
    let i = i.min(w.n - 1);
    let bot = |k: usize| w.bot.get(&row_of(&w.pc, k)).copied().unwrap_or(0.0);
    let d = w.h - bot(i);
    if ph == Ph::Hoist {
        let d0 = w.h - bot(i.saturating_sub(1));
        let q = (pt / D[Ph::Hoist as usize]).min(1.0);
        return d0 + (d - d0) * q * q * (3.0 - 2.0 * q);
    }
    d
}

fn wall_at(w: &WPlan, u: f64) -> WS {
    let tau = u * w.rate;
    let done = WS {
        cnt: w.n,
        n: w.n,
        ph: Ph::Done,
        pt: 0.0,
        i: w.n,
        m: -1,
        fdy: 0.0,
        spark: None,
    };
    if w.n == 0 || tau >= w.end {
        return done;
    }
    if tau < w.delay {
        return WS {
            cnt: 0,
            n: w.n,
            ph: Ph::Wait,
            pt: tau,
            i: 0,
            m: -1,
            fdy: fly_dy(w, Ph::Wait, 0, 0.0),
            spark: None,
        };
    }
    let k = w.start.partition_point(|&s| s <= tau).saturating_sub(1);
    let lt = tau - w.start[k];
    let mut acc = 0.0;
    let mut ph = Ph::Hoist;
    let mut pt = lt - TILE;
    for p in [Ph::Walkin, Ph::Move, Ph::Place, Ph::Lock, Ph::Walkout] {
        if lt < acc + D[p as usize] {
            ph = p;
            pt = lt - acc;
            break;
        }
        acc += D[p as usize];
    }
    let lock_end = 0.8 + 1.1 + 0.8 + 0.6;
    let cnt = k + (lt >= lock_end) as usize;
    let i = if ph == Ph::Hoist { k + 1 } else { k };
    let ts = w.start[k] + 0.8 + 1.1 + 0.8 + D[Ph::Lock as usize] * 0.4;
    let age = (tau - ts) * 1.8 / w.rate;
    WS {
        cnt,
        n: w.n,
        ph,
        pt,
        i,
        m: if ph == Ph::Hoist { -1 } else { w.crew[k] },
        fdy: fly_dy(w, ph, i, pt),
        spark: if (0.0..=1.0).contains(&age) { Some((k, age)) } else { None },
    }
}

/// every wall of canvas cc at clock t; None when no wall is being built (they are all simply finished)
pub fn state(c: &Canvas, cc: usize, t: f64) -> Option<(Rc<CPlan>, Vec<WS>)> {
    let u = u_at(t)?;
    if c.walls.is_empty() {
        return None;
    }
    let pl = plan(c, cc);
    let v: Vec<WS> = pl.walls.iter().map(|w| wall_at(w, u)).collect();
    if v.iter().all(|w| w.done()) {
        return None;
    }
    Some((pl, v))
}

/// which walls are being built and whether the build plays, as one number: the picture needs setting up again when
/// it changes
pub fn sig(c: &Canvas, cc: usize, t: f64) -> u64 {
    match state(c, cc, t) {
        None => 0,
        Some((_, v)) => {
            let mut k = if playing() { 3u64 } else { 5u64 };
            for (i, w) in v.iter().enumerate() {
                if !w.done() {
                    k = k.wrapping_mul(31).wrapping_add(i as u64 + 1);
                }
            }
            k
        }
    }
}

/// is canvas cc moving because of the build (playing, walls not finished)
pub fn moving(c: &Canvas, cc: usize, t: f64) -> bool {
    playing() && state(c, cc, t).is_some()
}

/// the tile being worked on, where it is right now (slotAt(): a flown wall hangs lower while it is built)
pub fn slot(w: &WPlan, ws: &WS) -> Option<(f64, f64, f64, f64)> {
    let k = ws.i.min(w.n.checked_sub(1)?);
    let p = &w.pc.list[*w.pc.seq.get(k)?];
    Some((p.x as f64, p.y as f64 + ws.fdy, p.w as f64, p.h as f64))
}
