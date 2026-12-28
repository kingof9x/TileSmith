//! Power circuits: which tiles each circuit feeds, how circuits fill cables (Socapex, L14-30, L21-30, powerCON to
//! Edison) and which phases they land on. Ported from pwC(), tpcW(), mkLink(), powChains(), pcStart(), pcCap(),
//! shareApply(), powerPlan(), powerTotals() and the cable helpers (segK, cCab, cLegI, cabNo, cLabel, cPhases) in
//! index.html. The supplies themselves (S.dists) are sanitised by dsSan() when a project is opened.
use crate::catalog::tables;
use crate::eng::{lay_on, pieces, W};
use crate::wiring::{auto_chains, keep_tiles, lay_chains, man_chains, El, Pat, WFILL};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// power wiring preferences (PFILL), the same rules as WFILL
pub const PFILL: [&str; 5] = [
    "Fewest circuits",
    "Whole rows or columns",
    "One continuous path",
    "Horizontal",
    "Vertical",
];
pub const PLOAD: [&str; 3] = ["Max (spec)", "Typical (% of max)", "Measured (W per tile)"];
pub const PHN: [&str; 3] = ["A", "B", "C"];

/// a power distribution type: how circuits are bundled into cables (PDT)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pdt {
    /// circuits per cable
    pub n: i64,
    pub name: &'static str,
    /// one circuit per cable (powerCON to Edison)
    pub one: bool,
    pub legs: &'static [&'static str],
    pub leg: &'static str,
    pub src: &'static str,
    pub end: &'static str,
    /// the connector's rating per circuit (A)
    pub ra: f64,
    /// phases a cable's circuits land on in order
    pub ph: usize,
    /// circuit voltages the connector is made for
    pub v_ok: &'static [i64],
}

/// cable kinds: key, short name, PDT name (OUTK)
pub const OUTK: [(&str, &str, &str); 4] = [
    ("soca", "Socapex", "Socapex (6 circuits per cable)"),
    ("l2130", "L21-30", "L21-30 (3 circuits per cable)"),
    ("l1430", "L14-30", "L14-30 (2 circuits per cable)"),
    (
        "edison",
        "Edison",
        "powerCON to Edison (1 circuit per cable)",
    ),
];

pub fn pdt(name: &str) -> Pdt {
    match name {
        "L14-30 (2 circuits per cable)" => Pdt {
            n: 2,
            name: "L14-30",
            one: false,
            legs: &["X", "Y"],
            leg: "leg",
            src: "DISTRO END",
            end: "WALL END",
            ra: 30.0,
            ph: 2,
            v_ok: &[110, 120, 240],
        },
        "L21-30 (3 circuits per cable)" => Pdt {
            n: 3,
            name: "L21-30",
            one: false,
            legs: &["X", "Y", "Z"],
            leg: "leg",
            src: "DISTRO END",
            end: "WALL END",
            ra: 30.0,
            ph: 3,
            v_ok: &[110, 120, 208],
        },
        "powerCON to Edison (1 circuit per cable)" => Pdt {
            n: 1,
            name: "Edison",
            one: true,
            legs: &[""],
            leg: "circuit",
            src: "EDISON PLUG END",
            end: "POWERCON END",
            ra: 20.0,
            ph: 1,
            v_ok: &[100, 110, 120],
        },
        _ => Pdt {
            n: 6,
            name: "Socapex",
            one: false,
            legs: &["1", "2", "3", "4", "5", "6"],
            leg: "circuit",
            src: "DISTRO END",
            end: "FAN-OUT END",
            ra: 20.0,
            ph: 3,
            v_ok: &[100, 110, 120, 208, 220, 230, 240],
        },
    }
}

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// pdOn(): power is on once there is a supply
pub fn pd_on(s: &Map<String, Value>) -> bool {
    s.get("dists")
        .and_then(|v| v.as_array())
        .is_some_and(|a| !a.is_empty())
}

/// pwSup(): the supply a wall is fed from (its pfeed, else the first)
pub fn pw_sup<'a>(
    s: &'a Map<String, Value>,
    w: &Map<String, Value>,
) -> Option<&'a Map<String, Value>> {
    let l = s.get("dists")?.as_array()?;
    let f = w.get("pfeed").and_then(|v| v.as_str());
    l.iter()
        .filter_map(|d| d.as_object())
        .find(|d| d.get("id").and_then(|v| v.as_str()) == f)
        .or_else(|| l.first()?.as_object())
}

/// supKinds(): the cable kinds a supply has outputs for
pub fn sup_kinds(d: Option<&Map<String, Value>>) -> Vec<&'static str> {
    let Some(d) = d else { return vec![] };
    OUTK.iter()
        .filter(|k| nf(d, k.0) as i64 > 0)
        .map(|k| k.0)
        .collect()
}

/// a wall's circuit: supply, cable kind, PDT, volts, breaker amps and usable watts of one circuit (pwC)
#[derive(Clone, Debug)]
pub struct Circ {
    pub d: Option<String>,
    pub kind: &'static str,
    pub dt: Pdt,
    pub v: f64,
    pub a: f64,
    pub cw: f64,
}

pub fn pw_c(s: &Map<String, Value>, w: &Map<String, Value>) -> Circ {
    let d = pw_sup(s, w);
    let ks = sup_kinds(d);
    let pdt_name = sn(w, "pdt");
    let mut kind = OUTK
        .iter()
        .find(|k| k.2 == pdt_name)
        .map(|k| k.0)
        .unwrap_or("soca");
    if !ks.is_empty() && !ks.contains(&kind) {
        kind = ks[0];
    }
    let dt = pdt(OUTK.iter().find(|k| k.0 == kind).unwrap().2);
    let pos = |v: f64, df: f64| if v != 0.0 && v.is_finite() { v } else { df };
    let v = d.map(|d| pos(nf(d, "cv"), 120.0)).unwrap_or(120.0);
    let a = d.map(|d| pos(nf(d, "cb"), 20.0).min(dt.ra)).unwrap_or(20.0);
    let derate = s.get("derate").and_then(|v| v.as_bool()).unwrap_or(false);
    let pf = pos(nf(s, "pf"), 1.0);
    Circ {
        d: d.and_then(|d| d.get("id"))
            .and_then(|v| v.as_str())
            .map(String::from),
        kind,
        dt,
        v,
        a,
        cw: v * a * if derate { 0.8 } else { 1.0 } * pf,
    }
}

/// the maker's power figures for a model (PWR): [min V, max V, panels per link at 110 V, at 230 V, loop-through A,
/// average W, source]
pub fn pwr_of(preset: &str) -> Option<Vec<f64>> {
    Some(
        tables()
            .get("PWR")
            .get(preset)?
            .as_array()?
            .iter()
            .map(|v| v.as_f64().unwrap_or(-1.0))
            .collect(),
    )
}

/// mkLink(): the most tiles the maker allows on one power link at voltage v (0 = nothing published)
pub fn mk_link(w: &W, v: f64) -> i64 {
    let Some(p) = pwr_of(w.preset) else { return 0 };
    let g = |i: usize| p.get(i).copied().unwrap_or(0.0).max(0.0);
    let l = if v < 150.0 { g(2) } else { g(3) };
    if l > 0.0 {
        l as i64
    } else if g(4) > 0.0 {
        (g(4) * v / w.wmax.max(1.0)).floor() as i64
    } else {
        0
    }
}

/// vOkTile(): the tile takes this circuit voltage
pub fn v_ok_tile(preset: &str, v: f64) -> bool {
    match pwr_of(preset) {
        Some(p) if p.first().copied().unwrap_or(0.0) > 0.0 => {
            v >= p[0] - 0.5 && v <= p.get(1).copied().unwrap_or(0.0) + 0.5
        }
        _ => true,
    }
}

/// tpcW(): whole tiles one circuit can feed: by watts, the maker's link limit and the wall's own limit
pub fn tpc_w(s: &Map<String, Value>, m: &Map<String, Value>) -> i64 {
    let w = W::of(m);
    let c = pw_c(s, m);
    let t = (c.cw / w.wmax.max(1.0)).floor() as i64;
    let mk = mk_link(&w, c.v);
    let u = if mk > 0 { t.min(mk) } else { t };
    let pl = nf(m, "plink") as i64;
    if pl > 0 {
        u.min(pl)
    } else {
        u
    }
}

/// dlF(): design load factor: Max = the tile's max watts, Typical = a % of it, Measured = watts per tile
pub fn dl_f(s: &Map<String, Value>, w: &W) -> f64 {
    let pl = sn(s, "pload");
    if pl == PLOAD[1] {
        nf(s, "ptyp") / 100.0
    } else if pl == PLOAD[2] && nf(s, "pmeas") > 0.0 {
        1f64.min(nf(s, "pmeas") / w.wmax.max(1.0))
    } else {
        1.0
    }
}

/// powChains(): the wall's power circuits: none without a supply, hand-drawn in Manual, else the automatic pattern
pub fn pow_chains(s: &Map<String, Value>, m: &Map<String, Value>) -> Vec<Vec<El>> {
    let mode = sn(m, "pmode");
    if !pd_on(s) || mode == "None" {
        return vec![];
    }
    let w = W::of(m);
    let pc = pieces(&w);
    if mode == "Manual" {
        return man_chains(m, &pc, "pman");
    }
    let t = tpc_w(s, m);
    if t < 1 {
        return vec![];
    }
    if lay_on(&w) {
        let cw = pw_c(s, m).cw;
        let pl = nf(m, "plink") as usize;
        let fits = |ch: &[usize]| {
            ch.iter().map(|&i| pc.list[i].watts).sum::<f64>() <= cw + 1e-6
                && !(pl > 0 && ch.len() > pl)
        };
        return lay_chains(&pc, mode, sn(m, "pcorner"), sn(m, "pwdir"), &fits);
    }
    let fi = PFILL.iter().position(|f| *f == sn(m, "pfill")).unwrap_or(0);
    auto_chains(
        Pat {
            cols: w.cols,
            rows: w.rows,
            mode,
            corner: sn(m, "pcorner"),
            dir: sn(m, "pwdir"),
            fill: WFILL[fi],
            pw: true,
        },
        t,
    )
}

/// a run of cables of one type: the wall's circuits k0+1, k0+2... fill cables c0+1, c0+2... n circuits each (SEG)
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub k0: i64,
    pub c0: i64,
    pub n: i64,
    pub kind: &'static str,
    pub dt: Pdt,
    pub d: Option<String>,
    pub v: f64,
}

/// one power circuit
#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    /// circuit number across the canvas
    pub k: i64,
    pub tiles: Vec<El>,
    pub watts: f64,
    /// design load (watts x the load factor)
    pub dw: f64,
    pub half: bool,
    pub v: f64,
    pub cw: f64,
    pub wi: usize,
    pub over: bool,
    /// beyond the cables run to the wall
    pub nocab: bool,
    /// shared circuit (2fer / 3fer): runs in the group, this run's place, the group's watts
    pub share: usize,
    pub sidx: usize,
    pub share_w: f64,
}

/// the power plan of one canvas: circuits per wall and the cable runs they fill
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub walls: Vec<Vec<Circuit>>,
    /// unique cable runs in order, and the run of each wall
    pub segs: Vec<Seg>,
    pub wall_seg: Vec<usize>,
    /// first circuit number of each wall (PCK0)
    pub pck0: Vec<i64>,
    /// pcabs of each wall
    pcabs: Vec<i64>,
    default: Option<Seg>,
}

/// powerPlan(): the power circuits of every wall of canvas `cc`, numbered across the walls
pub fn power_plan(s: &Map<String, Value>, walls: &[Map<String, Value>], cc: usize) -> Plan {
    let mut pl = Plan::default();
    let mut k: i64 = 0;
    for (i, m) in walls.iter().enumerate() {
        let w = W::of(m);
        let t = tpc_w(s, m);
        let pc = pieces(&w);
        let q = pc.lay || pc.nh > 0;
        let f = dl_f(s, &w);
        let c = pw_c(s, m);
        // pcStart(): each wall starts its own cables unless it shares the previous wall's (pown off, same supply,
        // cable type and voltage); cables run to the previous wall (pcabs) keep their circuits
        let mk = |k: i64, c0: i64| Seg {
            k0: k,
            c0,
            n: c.dt.n,
            kind: c.kind,
            dt: c.dt,
            d: c.d.clone(),
            v: c.v,
        };
        if i > 0 {
            let ps = pl.segs[pl.wall_seg[i - 1]].clone();
            let r = pl.pcabs[i - 1] * ps.n;
            if r > 0 {
                k = k.max(pl.pck0[i - 1] + r);
            }
            if m.get("pown") == Some(&Value::Bool(false))
                && ps.kind == c.kind
                && ps.d == c.d
                && ps.v == c.v
            {
                let j = pl.wall_seg[i - 1];
                pl.wall_seg.push(j);
            } else {
                let c0 = ps.c0 + (k - ps.k0 + ps.n - 1).div_euclid(ps.n);
                pl.segs.push(mk(k, c0));
                pl.wall_seg.push(pl.segs.len() - 1);
            }
        } else {
            pl.segs.push(mk(k, 0));
            pl.wall_seg.push(0);
        }
        pl.pck0.push(k);
        let pcabs = nf(m, "pcabs") as i64;
        pl.pcabs.push(pcabs);
        let k0 = k;
        let plink = nf(m, "plink") as usize;
        let mut cs: Vec<Circuit> = keep_tiles(
            &w,
            pow_chains(s, m),
            t,
            sn(m, "pmode") == "Manual",
            sn(m, "pfill") == PFILL[2],
        )
        .into_iter()
        .filter(|ch| !ch.is_empty())
        .map(|ch| {
            let watts: f64 = ch
                .iter()
                .map(|&e| pc.of(e).map(|x| x.watts).unwrap_or(0.0))
                .sum();
            k += 1;
            let over = if q {
                watts > c.cw + 1e-6 || (plink > 0 && ch.len() > plink)
            } else {
                ch.len() as i64 > t
            };
            Circuit {
                k,
                tiles: ch,
                watts,
                dw: watts * f,
                half: q,
                v: c.v,
                cw: c.cw,
                wi: i,
                over,
                nocab: false,
                share: 0,
                sidx: 0,
                share_w: 0.0,
            }
        })
        .collect();
        // pcCap(): circuits beyond the cables run to the wall are over
        let cap = pcabs * c.dt.n;
        if cap > 0 {
            for x in &mut cs {
                if x.k - k0 > cap {
                    x.over = true;
                    x.nocab = true;
                }
            }
        }
        pl.walls.push(cs);
    }
    if walls.is_empty() {
        let d = pw_c(s, &Map::new());
        pl.default = Some(Seg {
            k0: 0,
            c0: 0,
            n: d.dt.n,
            kind: d.kind,
            dt: d.dt,
            d: d.d,
            v: d.v,
        });
    }
    share_apply(s, &mut pl, cc);
    pl
}

/// shareApply(): runs fed through a 2fer / 3fer share one circuit: they take the group's first circuit number and the
/// numbers after it close up. Over when the runs together draw more than the circuit can supply.
fn share_apply(s: &Map<String, Value>, pl: &mut Plan, cc: usize) {
    if !pd_on(s) {
        return;
    }
    let Some(gs) = s.get("pshare").and_then(|v| v.as_array()) else {
        return;
    };
    // a group: [canvas, [wall, run], [wall, run](, [wall, run])]
    let mut lead: HashMap<(usize, usize), Vec<(usize, usize)>> = HashMap::new();
    for g in gs.iter().filter_map(|g| g.as_array()) {
        if g.first().and_then(|v| v.as_u64()) != Some(cc as u64) {
            continue;
        }
        let mem: Vec<(usize, usize)> = g[1..]
            .iter()
            .filter_map(|m| {
                let a = m.as_array()?;
                let (wi, ri) = (a.first()?.as_u64()? as usize, a.get(1)?.as_u64()? as usize);
                pl.walls.get(wi)?.get(ri)?;
                Some((wi, ri))
            })
            .collect();
        if mem.len() < 2 || mem.len() != g.len() - 1 || mem.iter().any(|x| lead.contains_key(x)) {
            continue;
        }
        let mut mem = mem;
        mem.sort_by_key(|&(a, b)| pl.walls[a][b].k);
        for x in &mem {
            lead.insert(*x, mem.clone());
        }
    }
    if lead.is_empty() {
        return;
    }
    let mut all: Vec<(usize, usize)> = pl
        .walls
        .iter()
        .enumerate()
        .flat_map(|(a, l)| (0..l.len()).map(move |b| (a, b)))
        .collect();
    all.sort_by_key(|&(a, b)| pl.walls[a][b].k);
    let mut nk: HashMap<(usize, usize), i64> = HashMap::new();
    let mut n = 0;
    for x in &all {
        if lead.get(x).is_none_or(|g| g[0] == *x) {
            n += 1;
            nk.insert(*x, n);
        }
    }
    for x in &all {
        match lead.get(x) {
            None => pl.walls[x.0][x.1].k = nk[x],
            Some(g) => {
                let k = nk[&g[0]];
                let sw: f64 = g.iter().map(|y| pl.walls[y.0][y.1].watts).sum();
                let mn = g
                    .iter()
                    .map(|y| pl.walls[y.0][y.1].cw)
                    .fold(f64::INFINITY, f64::min);
                let c = &mut pl.walls[x.0][x.1];
                c.k = k;
                c.share = g.len();
                c.sidx = g.iter().position(|y| y == x).unwrap_or(0);
                c.share_w = sw;
                if sw > mn + 1e-6 {
                    c.over = true;
                }
            }
        }
    }
}

/// totals for one canvas (powerTotals)
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub n: usize,
    pub cables: i64,
    /// cables of each kind
    pub kinds: BTreeMap<&'static str, i64>,
    pub spare: i64,
    /// amps per cable, per cable and phase, per phase
    pub cab: BTreeMap<i64, f64>,
    pub cph: BTreeMap<i64, BTreeMap<&'static str, f64>>,
    pub ph: BTreeMap<&'static str, f64>,
    pub watts: f64,
    pub over: usize,
}

impl Plan {
    fn seg_order(&self) -> impl DoubleEndedIterator<Item = &Seg> {
        self.wall_seg.iter().map(|&i| &self.segs[i])
    }
    fn first(&self) -> &Seg {
        self.segs
            .first()
            .or(self.default.as_ref())
            .expect("a power plan has a cable run")
    }
    /// segK(): the cable run circuit k is on
    pub fn seg_k(&self, k: i64) -> &Seg {
        self.seg_order()
            .rev()
            .find(|s| s.k0 < k)
            .unwrap_or_else(|| self.first())
    }
    /// cabSeg(): the cable run cable q is in
    pub fn cab_seg(&self, q: i64) -> &Seg {
        self.seg_order()
            .rev()
            .find(|s| s.c0 < q)
            .unwrap_or_else(|| self.first())
    }
    /// cCab(): the cable circuit k is on
    pub fn c_cab(&self, k: i64) -> i64 {
        let s = self.seg_k(k);
        s.c0 + (k - s.k0 + s.n - 1).div_euclid(s.n)
    }
    /// cLegI(): circuit k's place on its cable (0 = first)
    pub fn c_leg_i(&self, k: i64) -> usize {
        let s = self.seg_k(k);
        (k - s.k0 - 1).rem_euclid(s.n) as usize
    }
    pub fn c_leg(&self, k: i64) -> &'static str {
        self.seg_k(k).dt.legs[self.c_leg_i(k)]
    }
    /// cabNo(): the number shown for cable q, counted within its type
    pub fn cab_no(&self, q: i64) -> i64 {
        let s = self.cab_seg(q);
        let mut n = 0;
        for (i, x) in self.segs.iter().enumerate() {
            if x.kind != s.kind {
                continue;
            }
            if std::ptr::eq(x, s) {
                n += q - x.c0;
            } else if x.c0 < s.c0 {
                n += self.segs.get(i + 1).map(|y| y.c0).unwrap_or(x.c0) - x.c0;
            }
        }
        n
    }
    pub fn cab_name(&self, q: i64) -> String {
        let s = self.cab_seg(q);
        if s.dt.one {
            format!("Edison plug {}", self.cab_no(q))
        } else {
            format!("{} {}", s.dt.name, self.cab_no(q))
        }
    }
    /// cLabel(): circuit k as printed: cable-leg ("2-4"), or the cable number for Edison
    pub fn c_label(&self, k: i64) -> String {
        let s = self.seg_k(k);
        let q = self.c_cab(k);
        if s.dt.one {
            self.cab_no(q).to_string()
        } else {
            format!("{}-{}", self.cab_no(q), self.c_leg(k))
        }
    }
    /// cPhases(): the phase(s) circuit k lands on; line-to-line circuits use two
    pub fn c_phases(&self, k: i64) -> Vec<&'static str> {
        let s = self.seg_k(k);
        let d = s.dt;
        if d.one || d.ph == 0 {
            return vec![];
        }
        let i = self.c_leg_i(k);
        if c_ll(&d, s.v) {
            return if d.ph == 2 {
                vec!["A", "B"]
            } else {
                vec![PHN[i % 3], PHN[(i + 1) % 3]]
            };
        }
        vec![PHN[i % d.ph]]
    }
    /// powerTotals(): circuits, cables (and of each type), spare circuits, amps per cable and phase, watts
    pub fn totals(&self, s: &Map<String, Value>) -> Totals {
        let all: Vec<&Circuit> = self.walls.iter().flatten().collect();
        let ks: HashSet<i64> = all.iter().map(|x| x.k).collect();
        let pf = match nf(s, "pf") {
            v if v != 0.0 => v,
            _ => 1.0,
        };
        let mut t = Totals {
            n: ks.len(),
            ..Default::default()
        };
        for x in &all {
            let c = self.c_cab(x.k);
            let v = if x.v != 0.0 { x.v } else { nf(s, "pvolt") };
            let a = x.watts / (v * pf);
            *t.cab.entry(c).or_default() += a;
            for p in self.c_phases(x.k) {
                *t.cph.entry(c).or_default().entry(p).or_default() += a;
                *t.ph.entry(p).or_default() += a;
            }
        }
        let rs = match (self.wall_seg.last(), self.pck0.last(), self.pcabs.last()) {
            (Some(&si), Some(&k0), Some(&pc)) => k0 + pc * self.segs[si].n,
            _ => 0,
        };
        t.cables = ks
            .iter()
            .map(|&k| self.c_cab(k))
            .chain(if rs > 0 { Some(self.c_cab(rs)) } else { None })
            .max()
            .unwrap_or(0)
            .max(0);
        let mut slots = 0;
        for q in 1..=t.cables {
            let x = self.cab_seg(q);
            slots += x.n;
            *t.kinds.entry(x.kind).or_default() += 1;
        }
        t.spare = if t.n > 0 {
            (slots - t.n as i64).max(0)
        } else {
            0
        };
        t.watts = all.iter().map(|x| x.watts).sum();
        t.over = all
            .iter()
            .filter(|x| x.over)
            .map(|x| x.k)
            .collect::<HashSet<_>>()
            .len();
        t
    }
}

/// cLLv(): a line-to-line circuit (208 V on a 3-phase cable, 240 V on a split-phase one)
pub fn c_ll(d: &Pdt, v: f64) -> bool {
    !d.one && ((v == 208.0 && d.ph == 3) || (v == 240.0 && d.ph == 2))
}

/// dsRunPhase(): the phase(s) circuit k is on at its distro, from the patch (S.pcab "canvas:cable" -> {d, o, r}), as
/// indexes into PHN; None when the cable is not patched or the distro is single phase
pub fn ds_run_phase(s: &Map<String, Value>, plan: &Plan, cc: usize, k: i64) -> Option<Vec<usize>> {
    if !pd_on(s) {
        return None;
    }
    let p = s
        .get("pcab")?
        .get(format!("{cc}:{}", plan.c_cab(k)))?
        .as_object()?;
    let id = p.get("d")?.as_str().filter(|d| !d.is_empty())?;
    let d = s
        .get("dists")?
        .as_array()?
        .iter()
        .filter_map(|d| d.as_object())
        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(id))?;
    let sys = tables().get("PSYS").get(sn(d, "sys"))?.as_object()?;
    let n = nf(sys, "ph") as usize;
    if n <= 1 {
        return None;
    }
    let leg = plan.c_leg_i(k);
    let kind = plan.seg_k(k).kind;
    let map = match sn(d, "map") {
        "" => "ABCABC",
        m => m,
    };
    let b = match kind {
        "soca" => map
            .chars()
            .nth(leg % 6)
            .and_then(|c| PHN.iter().position(|p| p.starts_with(c)))
            .unwrap_or(0),
        "edison" => 0,
        _ => leg,
    };
    let r = nf(p, "r") as usize;
    let ph = (b + r) % n;
    let ll = nf(sys, "ll");
    let line_to_line = ll > 0.0 && (nf(d, "cv") - ll).abs() / ll < 0.06;
    Some(if line_to_line {
        vec![ph, (ph + 1) % n]
    } else {
        vec![ph]
    })
}
