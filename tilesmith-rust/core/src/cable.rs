//! Cable lengths and the pack list (cU / cM / cToU / cFmt / cPick / cEntry / cClimb / cRunM / cTailM / cFib /
//! cabRuns / cabRows / cabWallRows in today's app). Each run goes from the processor or distro to the wall, climbs
//! along the frame to its first tile (no diagonals), gets the slack, and is rounded up to cables the user owns. A
//! wall whose longest data run is over the copper limit gets its data over fibre to a breakout box.
use crate::eng::{pieces, totals, W};
use crate::info::{has_r, js, RedPlan, Row, RowKind};
use crate::power::Plan;
use crate::sets::c_lens;
use crate::wiring::{proc_on, El, Port};
use serde_json::{Map, Value};

const FTM: f64 = 3.28084;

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

/// Math.round
fn jround(v: f64) -> f64 {
    (v + 0.5).floor()
}

pub fn cu(s: &Map<String, Value>) -> &'static str {
    if sn(s, "cunit") == "ft" {
        "ft"
    } else {
        "m"
    }
}
/// a length in the user's unit, in metres
fn c_m(s: &Map<String, Value>, v: f64) -> f64 {
    if cu(s) == "ft" {
        v / FTM
    } else {
        v
    }
}
/// metres in the user's unit
pub fn c_to_u(s: &Map<String, Value>, m: f64) -> f64 {
    if cu(s) == "ft" {
        m * FTM
    } else {
        m
    }
}
pub fn c_fmt(s: &Map<String, Value>, v: f64) -> String {
    format!("{} {}", js(jround(v * 10.0) / 10.0), cu(s))
}

/// cabOn(): cable lengths are on and there is something to measure
pub fn cab_on(s: &Map<String, Value>) -> bool {
    s.get("cabOn").and_then(|v| v.as_bool()).unwrap_or(false)
        && (proc_on(s) || crate::power::pd_on(s))
}

/// cPick(): the cables for a run of length l from the lengths owned: the shortest that reaches, or as many of the
/// longest as needed plus the shortest that covers the rest
pub fn c_pick(l: f64, st: &[f64]) -> Vec<f64> {
    if st.is_empty() || !(l >= 0.0) {
        return vec![];
    }
    let mx = *st.last().unwrap();
    let mut out = vec![];
    let mut rest = l;
    while rest > mx + 1e-9 && out.len() < 99 {
        out.push(mx);
        rest -= mx;
    }
    // st.find() can come back empty only through rounding; JS would then push undefined
    out.push(st.iter().copied().find(|x| *x >= rest - 1e-9).unwrap_or(mx));
    out
}

const CIN: [&str; 6] = [
    "Bottom left",
    "Bottom centre",
    "Bottom right",
    "Top left",
    "Top centre",
    "Top right",
];

/// cClimb(): from where the cables arrive to the centre of tile e, across plus up or down, in metres
fn c_climb(w: &Map<String, Value>, e: El) -> f64 {
    let wl = W::of(w);
    let pc = pieces(&wl);
    let Some(p) = pc.of(e) else { return 0.0 };
    let st = totals(&wl);
    let i = CIN.iter().position(|c| *c == sn(w, "cin")).unwrap_or(0);
    let ex = [0.0, 0.5, 1.0][i % 3] * st.mw;
    let ey = if i < 3 { st.mh } else { 0.0 };
    let x = (p.x as f64 + p.w as f64 / 2.0) / wl.tw as f64 * wl.wmm / 1000.0;
    let y = (p.y as f64 + p.h as f64 / 2.0) / wl.th as f64 * wl.hmm / 1000.0;
    (x - ex).abs() + (y - ey).abs()
}

fn slack(s: &Map<String, Value>) -> f64 {
    1.0 + nf(s, "cslack") / 100.0
}

/// cRunM(): the run to tile e in metres, slack included
pub fn c_run_m(s: &Map<String, Value>, w: &Map<String, Value>, e: El, pow: bool) -> f64 {
    (c_m(s, nf(w, if pow { "cdP" } else { "cdD" })) + c_climb(w, e)) * slack(s)
}

pub fn c_tail_m(s: &Map<String, Value>, w: &Map<String, Value>, e: El) -> f64 {
    c_climb(w, e) * slack(s)
}

pub struct Fib {
    pub far: f64,
    pub by: bool,
    pub fib: bool,
}

/// cFib(): the longest data run and whether the wall's data goes over fibre
pub fn c_fib(s: &Map<String, Value>, w: &Map<String, Value>, runs: &[Port]) -> Fib {
    let mut far: f64 = 0.0;
    for pt in runs {
        far = far.max(c_run_m(s, w, pt.tiles[0], false));
        if has_r(sn(w, "wred")) {
            far = far.max(c_run_m(s, w, *pt.tiles.last().unwrap(), false));
        }
    }
    let wf = sn(w, "wfib");
    let by = wf == "Fibre" || wf == "Copper";
    let fib = !runs.is_empty() && (wf == "Fibre" || (!by && c_to_u(s, far) > nf(s, "fibLim")));
    Fib { far, by, fib }
}

/// one run: kind 'd' data, 'r' return, 'p' power
pub struct Run {
    pub kind: char,
    pub id: String,
    pub wi: usize,
    pub m: f64,
    pub fib: bool,
    pub cab: Vec<f64>,
    /// power: the cable type
    pub pk: Option<&'static str>,
}

pub struct FibWall {
    pub wi: usize,
    pub f: Fib,
    pub ports: i64,
    pub boxes: i64,
    pub trunks: i64,
    pub own: bool,
    pub m: f64,
    pub cab: Vec<f64>,
}

pub struct CabRuns {
    pub runs: Vec<Run>,
    pub fib: Vec<FibWall>,
    pub jd: i64,
    pub jp: i64,
    pub cables: usize,
}

/// cabRuns(): every run on this canvas
pub fn cab_runs(
    s: &Map<String, Value>,
    walls: &[Map<String, Value>],
    plan: &[Vec<Port>],
    pl: Option<&Plan>,
    rp: &RedPlan,
) -> CabRuns {
    let (st_d, st_p, st_t, st_f) = (
        c_lens(sn(s, "clenD")),
        c_lens(sn(s, "clenP")),
        c_lens(sn(s, "fibTail")),
        c_lens(sn(s, "fibLen")),
    );
    let mut o = CabRuns {
        runs: vec![],
        fib: vec![],
        jd: 0,
        jp: 0,
        cables: 0,
    };
    let fbox = nf(s, "fibBox").max(1.0) as i64;
    let duo = sn(s, "fibTr") == "opticalCON DUO";
    for (wi, runs) in plan.iter().enumerate() {
        let Some(w) = walls.get(wi) else { continue };
        let f = c_fib(s, w, runs);
        let g = rp.got.get(wi).map(|x| x.as_str()).unwrap_or("None");
        for pt in runs {
            let n = pt.tiles.len();
            o.jd += n as i64 - 1;
            let mut ends = vec![('d', 'P', pt.tiles[0])];
            if has_r(g) {
                ends.push(('r', 'R', pt.tiles[n - 1]));
            }
            for (k, l, e) in ends {
                let id = format!("{l}{}", pt.p);
                if f.fib {
                    let m = c_tail_m(s, w, e);
                    o.runs.push(Run {
                        kind: k,
                        id,
                        wi,
                        m,
                        fib: true,
                        cab: c_pick(c_to_u(s, m), &st_t),
                        pk: None,
                    });
                } else {
                    let m = c_run_m(s, w, e, false);
                    o.runs.push(Run {
                        kind: k,
                        id,
                        wi,
                        m,
                        fib: false,
                        cab: c_pick(c_to_u(s, m), &st_d),
                        pk: None,
                    });
                }
            }
        }
        if f.fib {
            let k = runs.len() as i64;
            let own = g == "Full";
            let ports = k * if has_r(g) { 2 } else { 1 };
            let bxx = (k + fbox - 1) / fbox;
            let per = if duo { 1 } else { 2 };
            let boxes = if own {
                2 * bxx
            } else {
                (ports + fbox - 1) / fbox
            };
            let trunks = if own {
                2 * ((bxx + per - 1) / per)
            } else {
                (boxes + per - 1) / per
            };
            let m = c_m(s, nf(w, "cdD")) * slack(s);
            o.fib.push(FibWall {
                wi,
                f,
                ports,
                boxes,
                trunks,
                own,
                m,
                cab: c_pick(c_to_u(s, m), &st_f),
            });
        }
    }
    if let Some(pl) = pl {
        let mut by: Vec<(i64, usize, f64)> = vec![];
        for (wi, runs) in pl.walls.iter().enumerate() {
            let Some(w) = walls.get(wi) else { continue };
            for ci in runs {
                o.jp += ci.tiles.len() as i64 - 1;
                let g = pl.c_cab(ci.k);
                let m = c_run_m(s, w, ci.tiles[0], true);
                match by.iter_mut().find(|b| b.0 == g) {
                    Some(b) if m > b.2 => {
                        b.1 = wi;
                        b.2 = m;
                    }
                    Some(_) => {}
                    None => by.push((g, wi, m)),
                }
            }
        }
        by.sort_by_key(|b| b.0);
        for (g, wi, m) in by {
            let sg = pl.cab_seg(g);
            let id = if sg.dt.one {
                format!("Circuit {}", pl.cab_no(g))
            } else {
                pl.cab_name(g)
            };
            if !sg.dt.one {
                o.cables += 1;
            }
            o.runs.push(Run {
                kind: 'p',
                id,
                wi,
                m,
                fib: false,
                cab: c_pick(c_to_u(s, m), &st_p),
                pk: Some(sg.kind),
            });
        }
    }
    o
}

fn cab_txt(s: &Map<String, Value>, c: &[f64]) -> String {
    if c.is_empty() {
        "no cable".into()
    } else {
        format!(
            "{} {}",
            c.iter().map(|x| js(*x)).collect::<Vec<_>>().join("+"),
            cu(s)
        )
    }
}

fn wname(walls: &[Map<String, Value>], i: usize) -> String {
    match walls.get(i).map(|w| sn(w, "name")).unwrap_or("") {
        "" => format!("Wall {}", i + 1),
        n => n.to_string(),
    }
}

/// counts of each cable length ("3 × 10 m · 1 × 25 m"), sorted by length
fn count(s: &Map<String, Value>, items: impl Iterator<Item = (f64, i64)>) -> String {
    let mut o: Vec<(f64, i64)> = vec![];
    for (c, n) in items {
        match o.iter_mut().find(|q| q.0 == c) {
            Some(q) => q.1 += n,
            None => o.push((c, n)),
        }
    }
    o.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    o.iter()
        .map(|(c, n)| format!("{n} × {} {}", js(*c), cu(s)))
        .collect::<Vec<_>>()
        .join(" · ")
}

fn or_dash(t: String) -> String {
    if t.is_empty() {
        "-".into()
    } else {
        t
    }
}

/// cabRows(): the Cable pack list section
pub fn cab_rows(s: &Map<String, Value>, walls: &[Map<String, Value>], cr: &CabRuns) -> Vec<Row> {
    let mut v = vec![];
    let rs = &cr.runs;
    let cnt = |k: &str, f: bool| {
        count(
            s,
            rs.iter()
                .filter(|x| k.contains(x.kind) && x.fib == f)
                .flat_map(|x| x.cab.iter().map(|c| (*c, 1))),
        )
    };
    let sum = |k: &str| -> f64 {
        rs.iter()
            .filter(|x| k.contains(x.kind))
            .map(|x| x.cab.iter().sum::<f64>())
            .sum()
    };
    let nd = rs.iter().filter(|x| x.kind != 'p').count();
    let np = rs.iter().filter(|x| x.kind == 'p').count();
    if nd > 0 {
        if rs.iter().any(|x| x.kind != 'p' && !x.fib) {
            v.push(r("Data cables", or_dash(cnt("dr", false))));
            if c_lens(sn(s, "clenD")).is_empty() {
                v.push(warn("Data cables", "Add the data cable lengths you own"));
            }
        }
        if !cr.fib.is_empty() {
            let bx: i64 = cr.fib.iter().map(|x| x.boxes).sum();
            let fbox = js(nf(s, "fibBox"));
            v.push(r(
                "Fibre walls",
                cr.fib
                    .iter()
                    .map(|x| wname(walls, x.wi))
                    .collect::<Vec<_>>()
                    .join(", "),
            ));
            v.push(r("Fibre breakout boxes", format!("{bx} × {fbox}-port")));
            if !s.get("fibNat").and_then(|v| v.as_bool()).unwrap_or(false) {
                v.push(r(
                    "Fibre converters at the processor",
                    format!("{bx} × {fbox}-port"),
                ));
            }
            let mut tr: Vec<(f64, i64)> = vec![];
            for x in &cr.fib {
                for c in &x.cab {
                    match tr.iter_mut().find(|q| q.0 == *c) {
                        Some(q) => q.1 += x.trunks,
                        None => tr.push((*c, x.trunks)),
                    }
                }
            }
            tr.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            v.push(r(
                "Fibre trunks",
                or_dash(
                    tr.iter()
                        .map(|(c, n)| format!("{n} × {} {} {}", sn(s, "fibTr"), js(*c), cu(s)))
                        .collect::<Vec<_>>()
                        .join(" · "),
                ),
            ));
            if c_lens(sn(s, "fibLen")).is_empty() {
                v.push(warn("Fibre trunks", "Add the fibre lengths you own"));
            }
            v.push(r("Copper tails (box to tile)", or_dash(cnt("dr", true))));
            if c_lens(sn(s, "fibTail")).is_empty() {
                v.push(warn("Copper tails", "Add the copper tail lengths you own"));
            }
        }
        v.push(r("Data jumpers (tile to tile)", cr.jd.to_string()));
    }
    if np > 0 {
        v.push(r("Power cables", or_dash(cnt("p", false))));
        if c_lens(sn(s, "clenP")).is_empty() {
            v.push(warn("Power cables", "Add the power cable lengths you own"));
        }
        if cr.cables > 0 {
            v.push(r("Power breakouts", cr.cables.to_string()));
        }
        v.push(r("Power jumpers (tile to tile)", cr.jp.to_string()));
    }
    let fl: f64 = cr
        .fib
        .iter()
        .map(|x| x.trunks as f64 * x.cab.iter().sum::<f64>())
        .sum();
    if nd > 0 || np > 0 {
        let parts: Vec<String> = [
            if nd > 0 {
                format!("data {}", c_fmt(s, sum("dr")))
            } else {
                String::new()
            },
            if fl > 0.0 {
                format!("fibre {}", c_fmt(s, fl))
            } else {
                String::new()
            },
            if np > 0 {
                format!("power {}", c_fmt(s, sum("p")))
            } else {
                String::new()
            },
        ]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
        v.push(r("Cable on the truck", parts.join(" · ")));
    }
    let j: Vec<String> = rs
        .iter()
        .filter(|x| x.cab.len() > 1)
        .map(|x| format!("{} ({})", x.id, cab_txt(s, &x.cab)))
        .collect();
    if !j.is_empty() {
        v.push(r("Runs made of joined cables", j.join(" · ")));
    }
    let far: Vec<&Run> = rs
        .iter()
        .filter(|x| x.kind != 'p' && !x.fib && x.m > 100.0)
        .collect();
    if !far.is_empty() {
        let mut names: Vec<String> = vec![];
        for x in &far {
            let n = wname(walls, x.wi);
            if !names.contains(&n) {
                names.push(n);
            }
        }
        v.push(warn(
            "Over 100 m",
            format!("Copper Ethernet stops at 100 m. Set Data to this wall to Fibre or Auto for {} ({}).", names.join(", "), far.iter().map(|x| x.id.clone()).collect::<Vec<_>>().join(", ")),
        ));
    }
    if nd == 0 && np == 0 {
        v.push(r("Cables", "Wire the walls for data or power first"));
    }
    v
}

/// cabWallRows(): a wall's own runs, at the end of its section
pub fn cab_wall_rows(
    s: &Map<String, Value>,
    w: &Map<String, Value>,
    wi: usize,
    cr: &CabRuns,
) -> Vec<Row> {
    let m: Vec<&Run> = cr.runs.iter().filter(|x| x.wi == wi).collect();
    if m.is_empty() {
        return vec![];
    }
    let mut v = vec![r(
        "Cables arrive at",
        format!(
            "{}, {} from the processor, {} from the distro",
            sn(w, "cin"),
            c_fmt(s, nf(w, "cdD")),
            c_fmt(s, nf(w, "cdP"))
        ),
    )];
    let ln = |k: &str| {
        m.iter()
            .filter(|x| k.contains(x.kind))
            .map(|x| {
                format!(
                    "{} {} → {}",
                    x.id,
                    c_fmt(s, c_to_u(s, x.m)),
                    cab_txt(s, &x.cab)
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let fb = cr.fib.iter().find(|x| x.wi == wi);
    let d = m.iter().any(|x| x.kind != 'p');
    if let (true, Some(fb)) = (d, fb) {
        let fm = jround(c_to_u(s, fb.f.far) * 10.0) / 10.0;
        v.push(r(
            "Data to this wall",
            if fb.f.by {
                "Fibre (set by hand)".to_string()
            } else {
                format!(
                    "Fibre (longest copper run {} {} > {})",
                    js(fm),
                    cu(s),
                    c_fmt(s, nf(s, "fibLim"))
                )
            },
        ));
        v.push(r(
            "Breakout boxes",
            format!(
                "{} × {}-port at the wall ({} port{})",
                fb.boxes,
                js(nf(s, "fibBox")),
                fb.ports,
                if fb.ports == 1 { "" } else { "s" }
            ),
        ));
        v.push(r(
            "Fibre trunk",
            format!(
                "{} × {} {} → {}{}",
                fb.trunks,
                sn(s, "fibTr"),
                c_fmt(s, c_to_u(s, fb.m)),
                cab_txt(s, &fb.cab),
                if fb.own {
                    " (half on their own route for R#)"
                } else {
                    ""
                }
            ),
        ));
        v.push(r("Copper tails from the box", ln("dr")));
    } else if d {
        let c = m
            .iter()
            .filter(|x| x.kind != 'p')
            .fold(0.0f64, |a, x| a.max(x.m));
        v.push(r(
            "Data to this wall",
            format!(
                "Copper (longest run {}){}",
                c_fmt(s, c_to_u(s, c)),
                if sn(w, "wfib") == "Copper" {
                    ", set by hand"
                } else {
                    ""
                }
            ),
        ));
        v.push(r("Data home runs", ln("dr")));
    }
    if m.iter().any(|x| x.kind == 'p') {
        v.push(r("Power home runs", ln("p")));
    }
    v
}
