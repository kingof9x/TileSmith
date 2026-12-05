//! Power distribution: every power cable of every canvas, which distro output it is patched to (S.pcab), and the load
//! that puts on each supply's legs (dsOuts / dsLL / dsPhase / legSum / dsCables / dsPatch / dsLoad / dsState /
//! dsBalance / dsRows in today's app). Currents on a 3-phase or split-phase supply are added as phasors.
use crate::info::{fixed, js, Row, RowKind};
use crate::power::{pd_on, power_plan, Plan, OUTK, PLOAD};
use crate::project::Project;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

const PHN: [&str; 3] = ["A", "B", "C"];

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn r(k: impl Into<String>, v: impl Into<String>) -> Row {
    Row {
        k: k.into(),
        v: v.into(),
        kind: RowKind::Plain,
    }
}

fn warn(k: impl Into<String>, v: impl Into<String>) -> Row {
    Row {
        k: k.into(),
        v: v.into(),
        kind: RowKind::Warn,
    }
}

fn jround(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn psys(name: &str) -> (usize, f64, f64) {
    let s = crate::catalog::tables().get("PSYS").get(name);
    let g = |k: &str| {
        s.and_then(|s| s.get(k))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
    };
    (g("ph").max(1.0) as usize, g("ln"), g("ll"))
}

/// one output of a supply
pub struct Out {
    pub key: String,
    pub kind: &'static str,
    pub j: i64,
    pub name: String,
}

/// dsOuts(d)
pub fn ds_outs(d: &Map<String, Value>) -> Vec<Out> {
    let mut o = vec![];
    for (k, short, _) in OUTK.iter() {
        for j in 1..=(nf(d, k) as i64) {
            o.push(Out {
                key: format!("{k}{j}"),
                kind: k,
                j,
                name: format!("{short} {j}"),
            });
        }
    }
    o
}

/// dsLL(d): circuits at the line-to-line voltage take two phases
fn ds_ll(d: &Map<String, Value>) -> bool {
    let (ph, _, ll) = psys(sn(d, "sys"));
    ph > 1 && ll > 0.0 && (nf(d, "cv") - ll).abs() / ll < 0.06
}

/// dsPhase(): the phase(s) of leg `leg` of a cable on output kind `kind`, turned by r
pub fn ds_phase(d: &Map<String, Value>, kind: &str, leg: usize, r: i64) -> Vec<usize> {
    let (n, _, _) = psys(sn(d, "sys"));
    if n == 1 {
        return vec![0];
    }
    let b = match kind {
        "soca" => sn(d, "map")
            .chars()
            .nth(leg % 6)
            .and_then(|c| PHN.iter().position(|p| p.starts_with(c)))
            .unwrap_or(0),
        "edison" => 0,
        _ => leg,
    };
    let p = (b + r.max(0) as usize) % n;
    if ds_ll(d) {
        vec![p, (p + 1) % n]
    } else {
        vec![p]
    }
}

/// Math.hypot as V8 works it out (scaled, with Kahan summation), so the amps round like today's app
fn js_hypot(a: f64, b: f64) -> f64 {
    let max = a.abs().max(b.abs());
    if max == 0.0 || max.is_infinite() {
        return max;
    }
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for v in [a, b] {
        let n = v.abs() / max;
        let summand = n * n - comp;
        let pre = sum + summand;
        comp = (pre - sum) - summand;
        sum = pre;
    }
    sum.sqrt() * max
}

/// legSum(): line amps of each phase and the neutral, from currents on one phase (line to neutral) or two (line to line)
pub fn leg_sum(items: &[(f64, Vec<usize>)], n: usize) -> (Vec<f64>, f64) {
    use std::f64::consts::PI;
    let ang: Vec<f64> = match n {
        3 => vec![0.0, -2.0 * PI / 3.0, 2.0 * PI / 3.0],
        2 => vec![0.0, PI],
        _ => vec![0.0],
    };
    let (mut lx, mut ly) = ([0.0f64; 3], [0.0f64; 3]);
    let (mut nx, mut ny) = (0.0, 0.0);
    for (i, ph) in items {
        if ph.len() == 1 {
            let a = ang[ph[0]];
            let (x, y) = (i * a.cos(), i * a.sin());
            lx[ph[0]] += x;
            ly[ph[0]] += y;
            nx += x;
            ny += y;
        } else {
            let (p, q) = (ph[0], ph[1]);
            let (vx, vy) = (ang[p].cos() - ang[q].cos(), ang[p].sin() - ang[q].sin());
            let m = match js_hypot(vx, vy) {
                m if m != 0.0 => m,
                _ => 1.0,
            };
            let (x, y) = (i * vx / m, i * vy / m);
            lx[p] += x;
            ly[p] += y;
            lx[q] -= x;
            ly[q] -= y;
        }
    }
    (
        (0..n).map(|i| js_hypot(lx[i], ly[i])).collect(),
        js_hypot(nx, ny),
    )
}

pub struct DsRun {
    pub k: i64,
    pub leg: usize,
    pub watts: f64,
    pub dw: f64,
    pub v: f64,
    pub wall: String,
    pub wi: usize,
}

pub struct DsCable {
    /// "canvas:cable"
    pub key: String,
    pub cv: usize,
    pub cab: i64,
    pub kind: &'static str,
    /// the supply its walls are fed from
    pub sid: String,
    pub wis: Vec<usize>,
    pub name: String,
    pub walls: String,
    pub runs: Vec<DsRun>,
}

fn wname(w: &Map<String, Value>, i: usize) -> String {
    match sn(w, "name") {
        "" => format!("Wall {}", i + 1),
        n => n.to_string(),
    }
}

fn seg_index(pl: &Plan, q: i64) -> Option<usize> {
    let s = pl.cab_seg(q);
    pl.segs.iter().position(|x| std::ptr::eq(x, s))
}

/// dsCables(): the cables of every canvas with their circuits
pub fn ds_cables(p: &Project) -> Vec<DsCable> {
    let s = &p.s;
    let mut out = vec![];
    for (c, cv) in p.cvs.iter().enumerate() {
        let walls = &cv.walls;
        let pl = power_plan(s, walls, c);
        let mut by: BTreeMap<i64, DsCable> = BTreeMap::new();
        let mut ew: BTreeMap<i64, String> = BTreeMap::new();
        for (wi, runs) in pl.walls.iter().enumerate() {
            for ci in runs {
                let cab = pl.c_cab(ci.k);
                let x = by.entry(cab).or_insert_with(|| DsCable {
                    key: format!("{c}:{cab}"),
                    cv: c,
                    cab,
                    kind: "",
                    sid: String::new(),
                    wis: vec![],
                    name: String::new(),
                    walls: String::new(),
                    runs: vec![],
                });
                x.runs.push(DsRun {
                    k: ci.k,
                    leg: pl.c_leg_i(ci.k),
                    watts: ci.watts,
                    dw: ci.dw,
                    v: ci.v,
                    wall: wname(&walls[wi], wi),
                    wi,
                });
            }
        }
        // pcEmpty(): cables run to a wall that carry no circuit yet
        let nc = pl.totals(s).cables;
        for q in 1..=nc {
            if by.contains_key(&q) {
                continue;
            }
            let wi = seg_index(&pl, q).and_then(|j| pl.wall_seg.iter().rposition(|&x| x == j));
            ew.insert(q, wi.map(|i| wname(&walls[i], i)).unwrap_or_default());
            by.insert(
                q,
                DsCable {
                    key: format!("{c}:{q}"),
                    cv: c,
                    cab: q,
                    kind: "",
                    sid: String::new(),
                    wis: vec![],
                    name: String::new(),
                    walls: String::new(),
                    runs: vec![],
                },
            );
        }
        for (cab, mut x) in by {
            let sg = pl.cab_seg(cab);
            x.kind = sg.kind;
            x.sid = sg.d.clone().unwrap_or_default();
            let j = seg_index(&pl, cab);
            x.wis = pl
                .wall_seg
                .iter()
                .enumerate()
                .filter(|(_, &g)| Some(g) == j)
                .map(|(i, _)| i)
                .collect();
            x.name = format!(
                "{}{}",
                if p.cvs.len() > 1 {
                    format!("{} · ", cv.name)
                } else {
                    String::new()
                },
                pl.cab_name(cab)
            );
            let mut names: Vec<String> = vec![];
            for q in &x.runs {
                if !names.contains(&q.wall) {
                    names.push(q.wall.clone());
                }
            }
            x.walls = if names.is_empty() {
                ew.get(&cab).cloned().unwrap_or_default()
            } else {
                names.join(", ")
            };
            out.push(x);
        }
    }
    out
}

fn dists(s: &Map<String, Value>) -> Vec<Map<String, Value>> {
    s.get("dists")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
        .unwrap_or_default()
}

fn by_id<'a>(ds: &'a [Map<String, Value>], id: &str) -> Option<&'a Map<String, Value>> {
    ds.iter().find(|d| sn(d, "id") == id)
}

/// a cable's patch: distro id, output key, the leg it starts on
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub d: String,
    pub o: String,
    pub r: i64,
}

pub fn patch_of(s: &Map<String, Value>, key: &str) -> Option<Patch> {
    let p = s.get("pcab")?.get(key)?.as_object()?;
    Some(Patch {
        d: sn(p, "d").to_string(),
        o: sn(p, "o").to_string(),
        r: nf(p, "r") as i64,
    })
}

fn pcab_mut(s: &mut Map<String, Value>) -> &mut Map<String, Value> {
    if !s.get("pcab").is_some_and(|v| v.is_object()) {
        s.insert("pcab".into(), json!({}));
    }
    s.get_mut("pcab").and_then(|v| v.as_object_mut()).unwrap()
}

fn set_patch(s: &mut Map<String, Value>, key: &str, p: &Patch) {
    pcab_mut(s).insert(key.into(), json!({"d": p.d, "o": p.o, "r": p.r}));
}

/// dsPatch(): every cable without a valid output goes to the first free output of its type on the supply its wall is
/// fed from; a patch to another supply is dropped
pub fn ds_patch(s: &mut Map<String, Value>, cables: &[DsCable], full: bool, cc: usize) {
    let ds = dists(s);
    let keys: Vec<&str> = cables.iter().map(|c| c.key.as_str()).collect();
    let mut used: Vec<String> = vec![];
    let old: Vec<(String, Value)> = pcab_mut(s)
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    for (k, v) in &old {
        if keys.contains(&k.as_str()) {
            continue;
        }
        if full || k.split(':').next().and_then(|c| c.parse::<usize>().ok()) == Some(cc) {
            pcab_mut(s).remove(k);
        } else if let Some(d) = v
            .get("d")
            .and_then(|v| v.as_str())
            .filter(|d| !d.is_empty())
        {
            used.push(format!(
                "{d}|{}",
                v.get("o").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
    }
    for c in cables {
        let Some(p) = patch_of(s, &c.key) else {
            continue;
        };
        if p.d.is_empty() {
            continue;
        }
        let o = by_id(&ds, &p.d).and_then(|d| ds_outs(d).into_iter().find(|x| x.key == p.o));
        let u = format!("{}|{}", p.d, p.o);
        if o.is_none_or(|o| o.kind != c.kind)
            || used.contains(&u)
            || (!c.sid.is_empty() && p.d != c.sid)
        {
            pcab_mut(s).remove(&c.key);
            continue;
        }
        used.push(u);
    }
    for c in cables {
        if s.get("pcab").and_then(|v| v.get(&c.key)).is_some() {
            continue;
        }
        let Some(d) = by_id(&ds, &c.sid) else {
            continue;
        };
        let id = sn(d, "id").to_string();
        if let Some(o) = ds_outs(d)
            .into_iter()
            .find(|x| x.kind == c.kind && !used.contains(&format!("{id}|{}", x.key)))
        {
            used.push(format!("{id}|{}", o.key));
            let (ph, _, _) = psys(sn(d, "sys"));
            let r = if c.kind == "edison" {
                (o.j - 1) % ph as i64
            } else {
                0
            };
            set_patch(s, &c.key, &Patch { d: id, o: o.key, r });
        }
    }
}

/// the load on one supply
pub struct Load {
    pub d: Map<String, Value>,
    pub ph: usize,
    /// cables patched to it (indices into the cable list)
    pub cab: Vec<usize>,
    /// house power: amps per house circuit (breaker group)
    pub groups: BTreeMap<i64, f64>,
    pub legs: Vec<f64>,
    pub neutral: f64,
    pub lim: f64,
    pub max: f64,
    pub imb: f64,
    pub over: usize,
}

fn pf_of(s: &Map<String, Value>) -> f64 {
    match nf(s, "pf") {
        v if v != 0.0 => v,
        _ => 1.0,
    }
}

/// dsLoad(): each supply's leg amps, neutral and imbalance, in the order of the supply list
pub fn ds_load(s: &Map<String, Value>, cables: &[DsCable]) -> Vec<Load> {
    let pf = pf_of(s);
    let derate = s.get("derate").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut out: Vec<(Load, Vec<(f64, Vec<usize>)>)> = dists(s)
        .into_iter()
        .map(|d| {
            let ph = psys(sn(&d, "sys")).0;
            (
                Load {
                    d,
                    ph,
                    cab: vec![],
                    groups: BTreeMap::new(),
                    legs: vec![],
                    neutral: 0.0,
                    lim: 0.0,
                    max: 0.0,
                    imb: 0.0,
                    over: 0,
                },
                vec![],
            )
        })
        .collect();
    for (ci, c) in cables.iter().enumerate() {
        let Some(p) = patch_of(s, &c.key) else {
            continue;
        };
        if p.d.is_empty() {
            continue;
        }
        let Some((l, it)) = out.iter_mut().find(|(l, _)| sn(&l.d, "id") == p.d) else {
            continue;
        };
        l.cab.push(ci);
        let o = ds_outs(&l.d).into_iter().find(|x| x.key == p.o);
        let outl = nf(&l.d, "outl") as i64;
        let g = match (&o, sn(&l.d, "type") == "house" && outl > 0) {
            (Some(o), true) => (o.j + outl - 1) / outl,
            _ => 0,
        };
        for q in &c.runs {
            let v = if q.v != 0.0 { q.v } else { nf(s, "pvolt") };
            let i = q.dw / (v * pf);
            it.push((i, ds_phase(&l.d, c.kind, q.leg, p.r)));
            if g > 0 {
                *l.groups.entry(g).or_insert(0.0) += i;
            }
        }
    }
    out.into_iter()
        .map(|(mut l, it)| {
            let (legs, neutral) = leg_sum(&it, l.ph);
            l.legs = legs;
            l.neutral = neutral;
            l.lim = nf(&l.d, "amps") * if derate { 0.8 } else { 1.0 };
            l.max = l.legs.iter().copied().fold(0.0, f64::max);
            let avg = l.legs.iter().sum::<f64>() / l.legs.len() as f64;
            l.imb = if avg > 1e-9 { (l.max - avg) / avg } else { 0.0 };
            l.over = l.legs.iter().filter(|a| **a > l.lim + 1e-6).count();
            if sn(&l.d, "type") == "house" {
                l.lim = nf(&l.d, "hb") * if derate { 0.8 } else { 1.0 };
                l.over = l.groups.values().filter(|a| **a > l.lim + 1e-6).count();
            }
            l
        })
        .collect()
}

pub struct DsState {
    pub cables: Vec<DsCable>,
    pub load: Vec<Load>,
    pub pcab: Map<String, Value>,
}

/// dsState() on a copy of the settings (the patching it does is kept by `ds_sync`)
pub fn ds_state(p: &Project) -> Option<DsState> {
    if !pd_on(&p.s) {
        return None;
    }
    let mut s = p.s.clone();
    let cables = ds_cables(p);
    ds_patch(&mut s, &cables, true, p.ac);
    let load = ds_load(&s, &cables);
    Some(DsState {
        cables,
        load,
        pcab: s
            .get("pcab")
            .and_then(|v| v.as_object())
            .cloned()
            .unwrap_or_default(),
    })
}

/// keeps the patching (and, with Rebalance after every wiring change, the balancing) in the project
pub fn ds_sync(p: &mut Project) -> bool {
    if !pd_on(&p.s) {
        return false;
    }
    let before = p.s.get("pcab").cloned();
    let cables = ds_cables(p);
    ds_patch(&mut p.s, &cables, true, p.ac);
    if p.get_b("autoBal") {
        for d in dists(&p.s) {
            ds_balance(&mut p.s, sn(&d, "id"), &cables);
        }
    }
    p.s.get("pcab").cloned() != before
}

/// dsBalance(): turns the leg each of the supply's cables starts on (heaviest first) to keep the highest leg lowest,
/// then the neutral; never makes it worse. Returns whether anything changed.
pub fn ds_balance(s: &mut Map<String, Value>, id: &str, cables: &[DsCable]) -> bool {
    let ds = dists(s);
    let Some(d) = by_id(&ds, id) else {
        return false;
    };
    if psys(sn(d, "sys")).0 < 2 {
        return false;
    }
    let mine: Vec<&DsCable> = cables
        .iter()
        .filter(|c| patch_of(s, &c.key).is_some_and(|p| p.d == id))
        .collect();
    if mine.is_empty() {
        return false;
    }
    let sc = |s: &Map<String, Value>| -> [f64; 3] {
        let l = ds_load(s, cables);
        let l = l.iter().find(|l| sn(&l.d, "id") == id).unwrap();
        [l.max, l.neutral, l.legs.iter().map(|b| b * b).sum()]
    };
    let lt = |a: [f64; 3], b: [f64; 3]| {
        for i in 0..3 {
            if a[i] < b[i] - 1e-6 {
                return true;
            }
            if a[i] > b[i] + 1e-6 {
                return false;
            }
        }
        false
    };
    let orig: Vec<Patch> = mine.iter().map(|c| patch_of(s, &c.key).unwrap()).collect();
    let s0 = sc(s);
    let wt = |c: &DsCable| c.runs.iter().map(|r| r.dw).sum::<f64>();
    let mut ord: Vec<&DsCable> = mine.clone();
    ord.sort_by(|a, b| wt(b).partial_cmp(&wt(a)).unwrap().then(a.key.cmp(&b.key)));
    for c in &ord {
        let mut p = patch_of(s, &c.key).unwrap();
        p.d = String::new();
        set_patch(s, &c.key, &p);
    }
    for c in &ord {
        let mut p = patch_of(s, &c.key).unwrap();
        p.d = id.to_string();
        let (mut best, mut br) = (None, 0);
        for r in 0..3 {
            p.r = r;
            set_patch(s, &c.key, &p);
            let x = sc(s);
            if best.is_none_or(|b| lt(x, b)) {
                best = Some(x);
                br = r;
            }
        }
        p.r = br;
        set_patch(s, &c.key, &p);
    }
    for _ in 0..6 {
        let mut ch = false;
        for c in &ord {
            let mut p = patch_of(s, &c.key).unwrap();
            let r0 = p.r;
            let (mut best, mut br) = (sc(s), r0);
            for r in 0..3 {
                if r == r0 {
                    continue;
                }
                p.r = r;
                set_patch(s, &c.key, &p);
                let x = sc(s);
                if lt(x, best) {
                    best = x;
                    br = r;
                }
            }
            p.r = br;
            set_patch(s, &c.key, &p);
            if br != r0 {
                ch = true;
            }
        }
        if !ch {
            break;
        }
    }
    if !lt(sc(s), s0) {
        for (c, p) in mine.iter().zip(orig) {
            set_patch(s, &c.key, &p);
        }
        return false;
    }
    true
}

/// dsRows(): the Power distribution section
pub fn ds_rows(s: &Map<String, Value>, x: &DsState) -> Vec<Row> {
    let mut v = vec![];
    let mut s = s.clone();
    s.insert("pcab".into(), Value::Object(x.pcab.clone()));
    let s = &s;
    let pload = sn(s, "pload");
    let pf = pf_of(s);
    let extra = if pload == PLOAD[1] {
        format!(": {}%", js(nf(s, "ptyp")))
    } else if pload == PLOAD[2] {
        if nf(s, "pmeas") > 0.0 {
            format!(": {} W per tile", js(nf(s, "pmeas")))
        } else {
            ": not set, using max".into()
        }
    } else {
        String::new()
    };
    v.push(r(
        "Design load",
        format!("{pload}{extra} · power factor {}", fixed(pf, 2)),
    ));
    let tot: f64 = x
        .cables
        .iter()
        .map(|c| c.runs.iter().map(|q| q.dw).sum::<f64>())
        .sum();
    let ta: f64 = x
        .cables
        .iter()
        .map(|c| {
            c.runs
                .iter()
                .map(|q| q.dw / ((if q.v != 0.0 { q.v } else { nf(s, "pvolt") }) * pf))
                .sum::<f64>()
        })
        .sum();
    v.push(r(
        "Design load power",
        format!("{} kW · {} A", fixed(tot / 1000.0, 2), fixed(ta, 1)),
    ));
    let un: Vec<&str> = x
        .cables
        .iter()
        .filter(|c| !patch_of(s, &c.key).is_some_and(|p| !p.d.is_empty()))
        .map(|c| c.name.as_str())
        .collect();
    if !un.is_empty() {
        v.push(warn("Cables not patched", un.join(", ")));
    }
    let derate = s.get("derate").and_then(|v| v.as_bool()).unwrap_or(false);
    let out_name = |d: &Map<String, Value>, c: &DsCable| {
        let o = patch_of(s, &c.key).map(|p| p.o).unwrap_or_default();
        ds_outs(d)
            .into_iter()
            .find(|x| x.key == o)
            .map(|x| x.name)
            .unwrap_or("undefined".into())
    };
    for l in &x.load {
        let d = &l.d;
        let g = |k: &str| js(nf(d, k));
        v.push(Row {
            k: sn(d, "name").to_string(),
            v: String::new(),
            kind: RowKind::Head,
        });
        if sn(d, "type") == "house" {
            v.push(r(
                "Supply",
                format!("House power · {} V · outlets rated {} A", g("cv"), g("cb")),
            ));
            let outl = nf(d, "outl") as i64;
            if outl > 0 {
                v.push(r(
                    "House circuits",
                    format!(
                        "{} ({} outlet{} each, {} A{} = {} A usable)",
                        l.groups.len(),
                        outl,
                        if outl == 1 { "" } else { "s" },
                        g("hb"),
                        if derate { " loaded to 80%" } else { "" },
                        js(fixed(l.lim, 1).parse().unwrap_or(0.0))
                    ),
                ));
                if !l.groups.is_empty() {
                    v.push(r(
                        "Load per house circuit",
                        l.groups
                            .iter()
                            .map(|(k, a)| {
                                format!(
                                    "house circuit {k} {} A{}",
                                    fixed(*a, 1),
                                    if *a > l.lim + 1e-6 { " (over)" } else { "" }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(" · "),
                    ));
                }
            }
            v.push(r(
                "Outlets used",
                format!("{} of {}", l.cab.len(), g("edison")),
            ));
            if !l.cab.is_empty() {
                v.push(r(
                    "Plugs",
                    l.cab
                        .iter()
                        .map(|&i| format!("{} → {}", x.cables[i].name, out_name(d, &x.cables[i])))
                        .collect::<Vec<_>>()
                        .join(" · "),
                ));
            }
            if l.over > 0 {
                v.push(warn(
                    "Over capacity",
                    format!(
                        "{} house circuit{} over {} A",
                        l.over,
                        if l.over > 1 { "s" } else { "" },
                        js(fixed(l.lim, 1).parse().unwrap_or(0.0))
                    ),
                ));
            }
            continue;
        }
        v.push(r(
            "System",
            format!(
                "{} · {} A per leg{}",
                sn(d, "sys"),
                g("amps"),
                if derate { " · loaded to 80%" } else { "" }
            ),
        ));
        v.push(r(
            "Circuits",
            format!("{} V · {} A breaker", g("cv"), g("cb")),
        ));
        let amps = nf(d, "amps");
        for (i, a) in l.legs.iter().enumerate() {
            v.push(r(
                format!("Leg {}", PHN[i]),
                format!(
                    "{} A · {}% of rating{}",
                    fixed(*a, 1),
                    js(jround(a / amps * 100.0)),
                    if *a > l.lim + 1e-6 { " (over)" } else { "" }
                ),
            ));
        }
        if l.ph > 1 && !ds_ll(d) {
            v.push(r("Neutral", format!("{} A", fixed(l.neutral, 1))));
        }
        if l.ph > 1 {
            v.push(r("Imbalance", format!("{}%", js(jround(l.imb * 100.0)))));
        }
        let mut used: BTreeMap<&str, i64> = BTreeMap::new();
        for &i in &l.cab {
            let o = patch_of(s, &x.cables[i].key)
                .map(|p| p.o)
                .unwrap_or_default();
            if let Some(o) = ds_outs(d).into_iter().find(|q| q.key == o) {
                *used.entry(o.kind).or_insert(0) += 1;
            }
        }
        let ou: Vec<String> = OUTK
            .iter()
            .filter(|k| nf(d, k.0) > 0.0 || used.contains_key(k.0))
            .map(|k| {
                format!(
                    "{} {} of {}",
                    k.1,
                    used.get(k.0).copied().unwrap_or(0),
                    g(k.0)
                )
            })
            .collect();
        v.push(r(
            "Outputs used",
            if ou.is_empty() {
                "None".into()
            } else {
                ou.join(" · ")
            },
        ));
        if !l.cab.is_empty() {
            v.push(r(
                "Cables",
                l.cab
                    .iter()
                    .map(|&i| format!("{} → {}", x.cables[i].name, out_name(d, &x.cables[i])))
                    .collect::<Vec<_>>()
                    .join(" · "),
            ));
        }
        if l.over > 0 {
            v.push(warn(
                "Over capacity",
                format!(
                    "{} leg{} over {} A",
                    l.over,
                    if l.over > 1 { "s" } else { "" },
                    js(jround(l.lim))
                ),
            ));
        }
    }
    v
}

/// trayPatch(key, slot): patches cable `key` to a distro output ("distro|output"), or unpatches it (None). Refuses an
/// output of another cable type and swaps with a cable already on that output. A cable moved to another supply takes its
/// walls with it (their Fed from). Ok(message) to show; Err(why not).
pub fn tray_patch(
    p: &mut Project,
    key: &str,
    slot: Option<&str>,
) -> Result<Option<String>, String> {
    let cables = ds_cables(p);
    // the patch as dsState() shows it, so a fresh cable has its automatic output
    {
        let ac = p.ac;
        ds_patch(&mut p.s, &cables, true, ac);
    }
    let old = patch_of(&p.s, key);
    let Some(slot) = slot.filter(|s| !s.is_empty()) else {
        set_patch(
            &mut p.s,
            key,
            &Patch {
                d: String::new(),
                o: String::new(),
                r: 0,
            },
        );
        return Ok(None);
    };
    let (d, o) = slot.split_once('|').unwrap_or((slot, ""));
    let ds = dists(&p.s);
    let Some(dd) = by_id(&ds, d) else {
        return Err("That supply is gone.".into());
    };
    let Some(c) = cables.iter().find(|c| c.key == key) else {
        return Err("That cable is gone.".into());
    };
    let Some(oo) = ds_outs(dd).into_iter().find(|x| x.key == o) else {
        return Err("That output is gone.".into());
    };
    let kn = |k: &str| -> String {
        OUTK.iter()
            .find(|x| x.0 == k)
            .map(|x| x.1)
            .unwrap_or(k)
            .to_string()
    };
    if oo.kind != c.kind {
        return Err(format!(
            "{} takes {} cables; this is {}.",
            oo.name,
            kn(oo.kind),
            kn(c.kind)
        ));
    }
    let mut msg = None;
    let mv = !c.sid.is_empty() && d != c.sid;
    if mv {
        let cv = nf(dd, "cv");
        let walls = &p.cvs[c.cv].walls;
        if c.wis.iter().any(|&i| {
            walls
                .get(i)
                .is_some_and(|w| !crate::power::v_ok_tile(sn(w, "preset"), cv))
        }) {
            return Err(format!(
                "{} gives {} V circuits, which the tiles on this cable do not take.",
                sn(dd, "name"),
                js(cv)
            ));
        }
        for &i in &c.wis {
            if let Some(w) = p.cvs[c.cv].walls.get_mut(i) {
                w.insert("pfeed".into(), json!(d));
            }
        }
        msg = Some(format!(
            "{} now fed from {}.",
            if c.walls.is_empty() {
                &c.name
            } else {
                &c.walls
            },
            sn(dd, "name")
        ));
    }
    let other = p.s.get("pcab").and_then(|v| v.as_object()).and_then(|m| {
        m.iter()
            .find(|(k, v)| {
                k.as_str() != key
                    && v.get("d").and_then(|x| x.as_str()) == Some(d)
                    && v.get("o").and_then(|x| x.as_str()) == Some(o)
            })
            .map(|(k, _)| k.clone())
    });
    if let Some(other) = other {
        if mv {
            pcab_mut(&mut p.s).remove(&other);
        } else {
            let np = match &old {
                Some(q) if !q.d.is_empty() => q.clone(),
                _ => Patch {
                    d: String::new(),
                    o: String::new(),
                    r: 0,
                },
            };
            set_patch(&mut p.s, &other, &np);
        }
    }
    let ph = psys(sn(dd, "sys")).0 as i64;
    let r = match &old {
        Some(q) if q.d == d => q.r,
        _ if oo.kind == "edison" => (oo.j - 1) % ph.max(1),
        _ => 0,
    };
    set_patch(
        &mut p.s,
        key,
        &Patch {
            d: d.into(),
            o: o.into(),
            r,
        },
    );
    Ok(msg)
}

/// the leg amps a cable would add on each output while it is picked or dragged (trayPreview)
pub fn tray_preview(
    s: &Map<String, Value>,
    c: &DsCable,
    d: &Map<String, Value>,
    o: &Out,
) -> String {
    if o.kind != c.kind {
        return format!(
            " · takes {}",
            OUTK.iter()
                .find(|x| x.0 == o.kind)
                .map(|x| x.1)
                .unwrap_or("")
        );
    }
    let pf = pf_of(s);
    let n = psys(sn(d, "sys")).0;
    let r = match patch_of(s, &c.key) {
        Some(p) if p.d == sn(d, "id") => p.r,
        _ if o.kind == "edison" => (o.j - 1) % n as i64,
        _ => 0,
    };
    let it: Vec<(f64, Vec<usize>)> = c
        .runs
        .iter()
        .map(|x| {
            (
                x.dw / ((if x.v != 0.0 { x.v } else { nf(s, "pvolt") }) * pf),
                ds_phase(d, c.kind, x.leg, r),
            )
        })
        .collect();
    let (legs, _) = leg_sum(&it, n);
    let t: Vec<String> = legs
        .iter()
        .enumerate()
        .filter(|(_, a)| **a > 0.05)
        .map(|(i, a)| format!("{} {}", PHN[i], fixed(*a, 1)))
        .collect();
    format!(" +{} A", t.join(" "))
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn patch_and_balance() {
        let mut p = Project::default();
        p.dist_add(false).unwrap();
        for (k, v) in [
            ("cols", "12"),
            ("rows", "6"),
            ("preset", "ROE Black Pearl BP2V2"),
            ("pmode", "Snake"),
        ] {
            p.set(k, v);
        }
        let id = p.s["dists"][0]["id"].as_str().unwrap().to_string();
        p.set("pfeed", &id);
        assert!(ds_sync(&mut p));
        let x = ds_state(&p).unwrap();
        assert!(x
            .cables
            .iter()
            .all(|c| patch_of(&p.s, &c.key).is_some_and(|q| q.d == id)));
        let imb0 = x.load[0].imb;
        let cables = ds_cables(&p);
        let ch = ds_balance(&mut p.s, &id, &cables);
        let imb1 = ds_state(&p).unwrap().load[0].imb;
        assert!(!ch || imb1 <= imb0 + 1e-9, "{imb0} -> {imb1}");
        // balancing again changes nothing
        assert!(!ds_balance(&mut p.s, &id, &cables));
    }
}
