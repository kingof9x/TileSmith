//! The Engineering data column: the selected wall's fit check and the sections of figures for the canvas, redundancy,
//! tile models and every wall. Ported from info(), canvasRows(), procRowsCanvas(), powRowsCanvas(), redPlan(),
//! redRows(), tileRows(), infoRows(), pwrRows(), hangRows(), powWarn() and wallRows() in index.html.
//! Not yet here (later milestones): the signal path drawing, power distribution, locations, cable lengths and rigging.
use crate::catalog::tables;
use crate::eng::{totals, W};
use crate::fmt::sep;
use crate::power::{
    mk_link, pd_on, power_plan, pw_c, pw_sup, pwr_of, tpc_w, v_ok_tile, Plan, OUTK, PFILL,
};
use crate::project::Project;
use crate::wiring::{port_plan, proc_on, tpp, Port, WFILL};
use serde_json::{Map, Value};

/// one row: label, value and kind
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub k: String,
    pub v: String,
    pub kind: RowKind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowKind {
    Plain,
    Warn,
    Head,
}

#[derive(Clone, Debug)]
pub struct Section {
    /// stable key (which sections the user closed is remembered by it)
    pub key: String,
    pub title: String,
    pub rows: Vec<Row>,
}

fn row(k: impl Into<String>, v: impl Into<String>) -> Row {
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

/// Number.prototype.toFixed(d): exact decimal value, ties rounded up
pub fn fixed(v: f64, d: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() {
            "NaN".into()
        } else if v > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    let neg = v < 0.0;
    let s = format!("{:.40}", v.abs());
    let (ip, fp) = s.split_once('.').unwrap_or((&s, ""));
    let mut digits: Vec<u8> = ip
        .bytes()
        .chain(fp.bytes().take(d))
        .map(|b| b - b'0')
        .collect();
    let up = fp.as_bytes().get(d).is_some_and(|&b| b >= b'5');
    if up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    let n = digits.len() - d;
    let mut o: String = digits[..n].iter().map(|x| (b'0' + x) as char).collect();
    if d > 0 {
        o.push('.');
        o.extend(digits[n..].iter().map(|x| (b'0' + x) as char));
    }
    // like JS, a negative number keeps its sign even when it rounds to zero ("-0.00")
    if neg {
        format!("-{o}")
    } else {
        o
    }
}

/// a number as JavaScript prints it in a template string
pub fn js(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e21 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn kw(v: f64) -> String {
    format!("{} kW", fixed(v, 2))
}

fn pf_of(s: &Map<String, Value>) -> f64 {
    match s.get("pf").and_then(|v| v.as_f64()) {
        Some(v) if v != 0.0 => v,
        _ => 1.0,
    }
}

fn amp(s: &Map<String, Value>, kw: f64, v: f64) -> String {
    format!("{} A", fixed(kw * 1000.0 / v / pf_of(s), 1))
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn nm(w: &Map<String, Value>, i: usize) -> String {
    match sn(w, "name") {
        "" => format!("Wall {}", i + 1),
        n => n.to_string(),
    }
}

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// fillTxt(): a wiring preference as shown here
fn fill_txt(f: &str, l: &[&str]) -> String {
    let f = if l.contains(&f) { f } else { l[0] };
    if f == "Horizontal" || f == "Vertical" {
        format!("{} bands", f.to_lowercase())
    } else {
        f.to_lowercase()
    }
}

/// RED and RTXT: the redundancy methods, strongest first
pub const RED: [&str; 5] = [
    "Full",
    "Backup processor",
    "Loop",
    "Spare processor",
    "None",
];

fn rtxt(g: &str) -> &'static str {
    match g {
        "Full" => "Full (backup processor, own route)",
        "Backup processor" => "Backup processor",
        "Loop" => "Loop (same processor)",
        "Spare processor" => "Spare processor on the truck",
        _ => "None",
    }
}

pub fn has_r(g: &str) -> bool {
    matches!(g, "Full" | "Backup processor" | "Loop")
}

/// where port P# sits: (processor, port) of the primary, and of its R# line ("loop" or "back")
#[derive(Clone, Debug)]
pub struct PortPos {
    pub p: (usize, usize),
    pub r: Option<(&'static str, usize, usize)>,
}

/// redPlan(): which redundancy each wall gets given the ports (and the gear on hand when limits are on)
#[derive(Clone, Debug, Default)]
pub struct RedPlan {
    pub pp: usize,
    pub p: usize,
    pub main: usize,
    pub back: usize,
    pub bu: Vec<usize>,
    pub spare: usize,
    pub short_p: usize,
    pub left: i64,
    pub got: Vec<String>,
    pub why: Vec<String>,
    /// P# -> where it and its return sit, in plan order
    pub ports: Vec<(usize, PortPos)>,
    pub lim: bool,
    pub fib_short: bool,
    /// fibre walls
    pub fib: Vec<bool>,
    pub loops: usize,
    pub backs: usize,
}

/// redPlan(). A fibre wall (cable lengths on, see cable.rs) uses up trunks and breakout boxes.
pub fn red_plan(
    s: &Map<String, Value>,
    walls: &[Map<String, Value>],
    plan: &[Vec<Port>],
) -> RedPlan {
    let pp = (nf(s, "pports") as i64).max(1) as usize;
    let lim = s.get("gOn").and_then(|v| v.as_bool()).unwrap_or(false);
    let m = tables()
        .get("PROC")
        .get(sn(s, "proc"))
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    const INF: i64 = 1_000_000_000;
    let mut procs = if lim { nf(s, "gProc") as i64 } else { INF };
    let mut trunks = if lim { nf(s, "gTr") as i64 } else { INF };
    let mut boxes = if lim { nf(s, "gBox") as i64 } else { INF };
    let n = walls.len();
    let mut got = vec!["None".to_string(); n];
    let mut why = vec![String::new(); n];
    let pn: usize = plan.iter().map(|r| r.len()).sum();
    let px: i64 = walls.iter().map(|w| totals(&W::of(w)).px).sum();
    let mmax = nf(&m, "max");
    let need = if pn > 0 {
        (pn.div_ceil(pp)).max(if mmax > 0.0 {
            (px as f64 / mmax).ceil() as usize
        } else {
            1
        })
    } else {
        0
    };
    let mut main = (need as i64).min(procs) as usize;
    procs -= main as i64;
    let short_p = pn.saturating_sub(main * pp);
    let unit = |p: usize| (p - 1) / pp;
    let per = if sn(s, "fibTr") == "opticalCON DUO" {
        1
    } else {
        2
    };
    let cab = crate::cable::cab_on(s);
    let fib: Vec<bool> = walls
        .iter()
        .enumerate()
        .map(|(i, w)| {
            cab && crate::cable::c_fib(s, w, plan.get(i).map(|v| v.as_slice()).unwrap_or(&[])).fib
        })
        .collect();
    let fbox = (nf(s, "fibBox") as i64).max(1);
    let bx = |k: i64| (k + fbox - 1) / fbox;
    let tr = |b: i64| (b + per - 1) / per;
    for (i, _) in walls.iter().enumerate() {
        if fib[i] {
            let k = plan.get(i).map(|r| r.len()).unwrap_or(0) as i64;
            boxes -= bx(k);
            trunks -= tr(bx(k));
        }
    }
    let fib_short = lim && (boxes < 0 || trunks < 0);
    let mut free_main = (main * pp) as i64 - pn as i64;
    free_main = free_main.max(0);
    let mut mir: Vec<usize> = vec![];
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        nf(&walls[a], "wpri")
            .partial_cmp(&nf(&walls[b], "wpri"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    for i in order {
        let w = &walls[i];
        let wred = sn(w, "wred");
        let r: &[Port] = plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]);
        if r.is_empty() {
            got[i] = wred.to_string();
            continue;
        }
        let mut j = RED.iter().position(|x| *x == wred).unwrap_or(0);
        while j < RED.len() {
            let g = RED[j];
            let k = r.len() as i64;
            // take(i, g): whether this wall can have method g with what is left; the reason when not
            let res: String = (|| {
                if g == "None" || g == "Spare processor" {
                    return String::new();
                }
                let sh = fib[i] && g != "Full";
                let xb = if sh { bx(2 * k) - bx(k) } else { 0 };
                let xt = if sh { tr(bx(2 * k)) - tr(bx(k)) } else { 0 };
                let fb = if g == "Full" && fib[i] { bx(k) } else { 0 };
                let ft = if fb > 0 { tr(fb) } else { 0 };
                if g == "Loop" {
                    let (mut fm, mut pr, mut mn) = (free_main, procs, main);
                    while fm < k && pr > 0 {
                        pr -= 1;
                        mn += 1;
                        fm += pp as i64;
                    }
                    if fm < k {
                        return "no spare processor ports left".into();
                    }
                    if xb > boxes || xt > trunks {
                        return "no breakout box ports left for its R# lines".into();
                    }
                    free_main = fm - k;
                    procs = pr;
                    main = mn;
                    boxes -= xb;
                    trunks -= xt;
                    return String::new();
                }
                if short_p > 0 && r.iter().any(|x| x.p > main * pp) {
                    return "its primary lines are not patched".into();
                }
                let mut u: Vec<usize> = vec![];
                for x in r {
                    let q = unit(x.p);
                    if !u.contains(&q) && !mir.contains(&q) {
                        u.push(q);
                    }
                }
                if u.len() as i64 > procs {
                    return "no processor left for a backup".into();
                }
                if xb > boxes || xt > trunks {
                    return "no breakout box ports left for its R# lines".into();
                }
                if fb > boxes || ft > trunks {
                    return "no fibre trunk or breakout box left for its own route".into();
                }
                procs -= u.len() as i64;
                mir.extend(u);
                boxes -= xb + fb;
                trunks -= xt + ft;
                String::new()
            })();
            if res.is_empty() {
                break;
            }
            if why[i].is_empty() {
                why[i] = res;
            }
            j += 1;
        }
        got[i] = RED[j.min(RED.len() - 1)].to_string();
        if got[i] == wred {
            why[i].clear();
        }
    }
    let mut spare = 0;
    if got.iter().any(|g| g == "Spare processor") {
        if procs > 0 {
            spare = 1;
            procs -= 1;
        } else {
            for (i, g) in got.iter_mut().enumerate() {
                if g == "Spare processor" {
                    *g = "None".into();
                    if why[i].is_empty() {
                        why[i] = "no processor left for a spare".into();
                    }
                }
            }
        }
    }
    let mut ports: Vec<(usize, PortPos)> = vec![];
    let mut q = pn;
    for (i, r) in plan.iter().enumerate() {
        for x in r {
            let mut o = PortPos {
                p: (unit(x.p), (x.p - 1) % pp + 1),
                r: None,
            };
            if got[i] == "Loop" {
                q += 1;
                o.r = Some(("loop", unit(q), (q - 1) % pp + 1));
            } else if has_r(&got[i]) {
                o.r = Some(("back", unit(x.p), (x.p - 1) % pp + 1));
            }
            if let Some(e) = ports.iter_mut().find(|e| e.0 == x.p) {
                e.1 = o;
            } else {
                ports.push((x.p, o));
            }
        }
    }
    mir.sort();
    let backs = ports
        .iter()
        .filter(|(_, o)| o.r.is_some_and(|r| r.0 == "back"))
        .count();
    RedPlan {
        pp,
        p: pn,
        main,
        back: mir.len(),
        bu: mir,
        spare,
        short_p,
        left: if lim { procs } else { 0 },
        got,
        why,
        ports,
        lim,
        fib_short,
        fib,
        loops: q - pn,
        backs,
    }
}

fn red_rows(s: &Map<String, Value>, walls: &[Map<String, Value>], rp: &RedPlan) -> Vec<Row> {
    let card = tables()
        .get("PROC")
        .get(sn(s, "proc"))
        .and_then(|m| m.get("unit"))
        .and_then(|v| v.as_str())
        == Some("card");
    let u = if card { "card" } else { "processor" };
    let mut r = vec![];
    let mut t = format!(
        "{} main{}{}",
        rp.main,
        if rp.back > 0 {
            format!(" + {} backup", rp.back)
        } else {
            String::new()
        },
        if rp.spare > 0 { " + 1 spare" } else { "" }
    );
    if rp.lim {
        t += &format!(
            " ({} on hand{})",
            js(nf(s, "gProc")),
            if rp.left != 0 {
                format!(", {} unused", rp.left)
            } else {
                String::new()
            }
        );
    }
    r.push(row("Processors", t));
    if rp.short_p > 0 {
        r.push(warn(
            "Not enough processors",
            format!(
                "{} primary port{} nowhere to go. Every wall needs its P# lines before any backup.",
                rp.short_p,
                if rp.short_p > 1 { "s have" } else { " has" }
            ),
        ));
    }
    if rp.fib_short {
        r.push(warn(
            "Fibre short",
            "Not enough fibre trunks or breakout boxes on hand for the fibre walls' main lines.",
        ));
    }
    for (i, w) in walls.iter().enumerate() {
        let g = &rp.got[i];
        let wred = sn(w, "wred");
        if g == wred {
            r.push(row(nm(w, i), rtxt(g)));
        } else {
            r.push(warn(
                nm(w, i),
                format!("{} (should get {}: {})", rtxt(g), rtxt(wred), rp.why[i]),
            ));
        }
    }
    let lost: Vec<&str> = walls
        .iter()
        .enumerate()
        .filter(|(i, w)| rp.got[*i] != sn(w, "wred"))
        .map(|(_, w)| sn(w, "name"))
        .collect();
    if !lost.is_empty() {
        r.push(warn(
            "Stepped down",
            format!("{}. Add gear on hand to restore them.", lost.join(", ")),
        ));
    }
    r.push(Row {
        k: "Port map".into(),
        v: String::new(),
        kind: RowKind::Head,
    });
    let map = |main: bool, uu: usize, lab: String| {
        let mut out = vec![];
        for p in 1..=rp.pp {
            let mut a: Vec<String> = vec![];
            for (n, o) in &rp.ports {
                if main && o.p.0 == uu && o.p.1 == p {
                    a.push(format!("P{n}"));
                }
                if let Some(r) = o.r {
                    if r.1 == uu && r.2 == p && (if main { r.0 == "loop" } else { r.0 == "back" }) {
                        a.push(format!("R{n}"));
                    }
                }
            }
            out.push(format!(
                "{p}: {}",
                if a.is_empty() {
                    "free".to_string()
                } else {
                    a.join("/")
                }
            ));
        }
        row(lab, out.join(" · "))
    };
    for x in 0..rp.main {
        r.push(map(true, x, format!("Main {u} {}", x + 1)));
    }
    for &x in &rp.bu {
        r.push(map(false, x, format!("Backup {u} {}", x + 1)));
    }
    if rp.spare > 0 {
        r.push(row(format!("Spare {u}"), "On the truck, not patched"));
    }
    r
}

/// powWarn(): settings that do not go together for this wall's circuit
pub fn pow_warn(s: &Map<String, Value>, w: &Map<String, Value>) -> Vec<String> {
    let c = pw_c(s, w);
    let Some(d) = pw_sup(s, w) else { return vec![] };
    let mut o = vec![];
    let dn = sn(d, "name");
    if !c.dt.v_ok.contains(&(c.v as i64)) {
        o.push(format!(
            "{} is not made for {} V circuits (it is used at {} V).",
            c.dt.name,
            js(c.v),
            c.dt.v_ok
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let preset = sn(w, "preset");
    if !v_ok_tile(preset, c.v) {
        let p = pwr_of(preset).unwrap_or_default();
        o.push(format!("{preset} takes {}–{} V, but {dn} gives {} V circuits. Feed this wall from another supply or change the supply's circuit voltage.", js(p[0]), js(p[1]), js(c.v)));
    }
    if sn(d, "type") == "house" && nf(d, "outl") > 0.0 && nf(d, "hb") > 20.0 {
        o.push(format!(
            "A {} A house circuit is above the 20 A an Edison outlet is rated for.",
            js(nf(d, "hb"))
        ));
    }
    o
}

fn canvas_rows(p: &Project) -> Vec<Row> {
    let c = p.canvas();
    let s = &p.s;
    let q = gcd(c.cw, c.ch).max(1);
    let ts: Vec<_> = c.walls.iter().map(|w| totals(&W::of(w))).collect();
    let (n, nh, ng, px) = ts.iter().fold((0, 0, 0, 0), |a, t| {
        (a.0 + t.n, a.1 + t.nh, a.2 + t.ng, a.3 + t.px)
    });
    let (ar, kg, pk) = ts.iter().fold((0.0, 0.0, 0.0), |a, t| {
        (a.0 + t.area, a.1 + t.kg, a.2 + t.pk)
    });
    let tiles = if nh > 0 || ng > 0 {
        let parts: Vec<String> = [
            if nh > 0 {
                format!("{} full + {nh} half", n - nh)
            } else {
                String::new()
            },
            if ng > 0 {
                format!("{ng} removed")
            } else {
                String::new()
            },
        ]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect();
        format!("{n} ({})", parts.join(", "))
    } else {
        n.to_string()
    };
    let mut r = vec![
        row("Canvas", format!("{} × {}", c.cw, c.ch)),
        row(
            "Aspect",
            format!(
                "{}:{} ({})",
                c.cw / q,
                c.ch / q,
                fixed(c.cw as f64 / c.ch as f64, 2)
            ),
        ),
        row(
            "Canvas pixels",
            format!(
                "{} ({} MP)",
                sep(c.cw * c.ch),
                fixed((c.cw * c.ch) as f64 / 1e6, 2)
            ),
        ),
        row("LED walls", c.walls.len().to_string()),
        row("Tiles", tiles),
        row(
            "LED pixels",
            format!("{} ({} MP)", sep(px), fixed(px as f64 / 1e6, 2)),
        ),
        row(
            "Area",
            format!("{} m² / {} sq ft", fixed(ar, 2), fixed(ar * 10.7639, 1)),
        ),
        row(
            "Weight",
            format!("{} kg / {} lbs", fixed(kg, 1), fixed(kg * 2.20462, 0)),
        ),
        row("Peak power", kw(pk)),
        row("Typical (40%)", kw(pk * 0.4)),
    ];
    if pd_on(s) {
        let mut vs: Vec<f64> = vec![];
        for w in &c.walls {
            let v = pw_c(s, w).v;
            if !vs.contains(&v) {
                vs.push(v);
            }
        }
        for v in vs {
            r.push(row(format!("Current peak @{} V", js(v)), amp(s, pk, v)));
        }
    }
    r
}

fn proc_rows_canvas(p: &Project, plan: &[Vec<Port>], rp: &RedPlan) -> Vec<Row> {
    let s = &p.s;
    let m = tables()
        .get("PROC")
        .get(sn(s, "proc"))
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default();
    let prim: usize = plan.iter().map(|r| r.len()).sum();
    let over: usize = plan.iter().flatten().filter(|x| x.over).count();
    let ex = rp.loops + rp.backs;
    let card = sn(&m, "unit") == "card";
    let ull = sn(&m, "sc") == "brompton" && s.get("ull").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut r = vec![
        row("Processor", sn(s, "proc")),
        row(
            "Pixels per port",
            format!(
                "{} ({} Hz, {}-bit{})",
                sep(nf(s, "ppx") as i64),
                js(nf(s, "fps")),
                js(nf(s, "bpc")),
                if ull { ", ULL" } else { "" }
            ),
        ),
        row(
            "Data ports used",
            if prim > 0 {
                format!(
                    "{prim} primary{}{}{}",
                    if rp.loops > 0 {
                        format!(" + {} loop", rp.loops)
                    } else {
                        String::new()
                    },
                    if rp.backs > 0 {
                        format!(" + {} on backup", rp.backs)
                    } else {
                        String::new()
                    },
                    if ex > 0 {
                        format!(" = {}", prim + ex)
                    } else {
                        String::new()
                    }
                )
            } else {
                "Not wired".into()
            },
        ),
        row(
            if card {
                "Ports per card"
            } else {
                "Ports per processor"
            },
            js(nf(s, "pports")),
        ),
        row(
            if card {
                "Sending cards needed"
            } else {
                "Processors needed"
            },
            if prim > 0 {
                format!(
                    "{}{}{}",
                    rp.main,
                    if rp.back > 0 {
                        format!(" + {} backup", rp.back)
                    } else {
                        String::new()
                    },
                    if rp.spare > 0 { " + 1 spare" } else { "" }
                )
            } else {
                "-".into()
            },
        ),
    ];
    if over > 0 {
        r.push(row(
            "Over capacity",
            format!("{over} port{}", if over > 1 { "s" } else { "" }),
        ));
    }
    if rp.short_p > 0 {
        r.push(warn(
            "Not enough processors",
            format!(
                "{} primary port{} not patched",
                rp.short_p,
                if rp.short_p > 1 { "s" } else { "" }
            ),
        ));
    }
    r
}

fn pow_rows_canvas(p: &Project, pl: &Plan) -> Vec<Row> {
    let s = &p.s;
    let c = p.canvas();
    let t = pl.totals(s);
    let mut need = 0.0f64;
    for w in &c.walls {
        let tp = tpc_w(s, w);
        need += if tp > 0 {
            (totals(&W::of(w)).pk * 1000.0 / nf(w, "wmax") / tp as f64 - 1e-9).ceil()
        } else {
            f64::INFINITY
        };
    }
    let pf = pf_of(s);
    let derate = s.get("derate").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut r = vec![];
    let mut seen: Vec<String> = vec![];
    for w in &c.walls {
        let cc = pw_c(s, w);
        let Some(d) = pw_sup(s, w) else { continue };
        let key = format!("{}|{}", cc.d.clone().unwrap_or_default(), cc.kind);
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        r.push(row(
            format!("Circuit: {}, {}", sn(d, "name"), cc.dt.name),
            format!(
                "{} V · {} A{}{} = {} W usable",
                js(cc.v),
                js(cc.a),
                if derate { " · loaded to 80%" } else { "" },
                if pf < 1.0 {
                    format!(" · power factor {}", fixed(pf, 2))
                } else {
                    String::new()
                },
                sep(cc.cw.round() as i64)
            ),
        ));
    }
    r.push(row(
        "Circuits used",
        if t.n > 0 {
            t.n.to_string()
        } else {
            "Not wired".into()
        },
    ));
    r.push(row(
        "Min. circuits if every circuit is full",
        if need.is_finite() {
            js(need)
        } else {
            "A tile exceeds one circuit".into()
        },
    ));
    for k in OUTK {
        if let Some(&n) = t.kinds.get(k.0) {
            if n > 0 {
                let d = crate::power::pdt(k.2);
                r.push(row(
                    if d.one {
                        "Edison plugs".to_string()
                    } else {
                        format!("{} cables", d.name)
                    },
                    n.to_string(),
                ));
            }
        }
    }
    if t.n > 0 && t.spare > 0 {
        r.push(row("Spare circuits", t.spare.to_string()));
    }
    if t.n > 0 && t.kinds.get("edison").is_some_and(|&n| n > 0) {
        let v: Vec<String> = t
            .cab
            .iter()
            .filter(|(q, _)| pl.cab_seg(**q).dt.one)
            .map(|(q, a)| format!("plug {} {} A", pl.cab_no(*q), fixed(*a, 1)))
            .collect();
        r.push(row("Peak load per plug", v.join(" · ")));
    }
    if t.over > 0 {
        r.push(row(
            "Over capacity",
            format!("{} circuit{}", t.over, if t.over > 1 { "s" } else { "" }),
        ));
    }
    let mut wn: Vec<String> = vec![];
    for w in &c.walls {
        for x in pow_warn(s, w) {
            if !wn.contains(&x) {
                wn.push(x);
            }
        }
    }
    for x in wn {
        r.push(warn("Check power settings", x));
    }
    r
}

fn pest(preset: &str) -> Option<String> {
    let a = tables().get("PEST").get(preset)?.as_array()?;
    Some(
        a.iter()
            .filter_map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// infoRows(): the spec-sheet facts of a tile model
fn info_rows(preset: &str) -> Vec<Row> {
    let Some(q) = tables()
        .get("PINFO")
        .get(preset)
        .and_then(|v| v.as_object())
    else {
        return vec![];
    };
    let mut r = vec![];
    let g = |k: &str| {
        q.get(k).and_then(|v| match v {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) if n.as_f64() != Some(0.0) => Some(js(n.as_f64().unwrap_or(0.0))),
            _ => None,
        })
    };
    for (k, l) in [
        ("card", "Receiving card"),
        ("bright", "Brightness"),
        ("refresh", "Refresh rate"),
        ("view", "Viewing angle (H/V)"),
        ("ip", "IP rating"),
        ("power", "Power (sheet)"),
        ("service", "Serviceability"),
        ("curve", "Curving"),
    ] {
        if let Some(v) = g(k) {
            r.push(row(l, v));
        }
    }
    if let Some(h) = g("hang") {
        r.push(row(
            "Max hanging height",
            g("hangNote").unwrap_or(format!("{h} m")),
        ));
    }
    for (k, l) in [("frame", "Frame weight"), ("src", "Source")] {
        if let Some(v) = g(k) {
            r.push(row(l, v));
        }
    }
    r
}

/// pwrRows(): what the maker publishes about a model's power
fn pwr_rows(w: &W) -> Vec<Row> {
    let Some(p) = pwr_of(w.preset) else {
        return vec![];
    };
    let g = |i: usize| p.get(i).copied().unwrap_or(-1.0);
    let mut r = vec![];
    if g(0) > 0.0 {
        r.push(row(
            "Power input",
            format!("{}–{} V AC", js(g(0)), js(g(1))),
        ));
    }
    if g(5) > 0.0 {
        r.push(row("Average power (sheet)", format!("{} W", js(g(5)))));
    }
    let (lo, hi) = (mk_link(w, 110.0), mk_link(w, 230.0));
    if lo > 0 || hi > 0 {
        let a = if lo > 0 {
            format!("{lo} at 110 V")
        } else {
            String::new()
        };
        let b = if hi > 0 {
            format!("{hi} at 230 V")
        } else {
            String::new()
        };
        r.push(row(
            "Panels per power link",
            format!("{a}{}{b}", if lo > 0 && hi > 0 { " · " } else { "" }),
        ));
    }
    if g(4) > 0.0 {
        r.push(row("Power loop-through", format!("{} A", js(g(4)))));
    }
    if g(6) >= 0.0 {
        if let Some(t) = tables()
            .get("PWRSRC")
            .get(g(6) as usize)
            .and_then(|v| v.as_str())
            .filter(|t| !t.is_empty())
        {
            r.push(row("Power source", t));
        }
    }
    r
}

/// tileRows(): every tile model used on any wall of any canvas
fn tile_rows(p: &Project) -> Vec<Row> {
    let mut groups: Vec<(String, Map<String, Value>, usize, usize)> = vec![];
    for (ci, c) in p.cvs.iter().enumerate() {
        let _ = ci;
        for w in &c.walls {
            let key = format!(
                "{}|{}",
                sn(w, "preset"),
                ["tw", "th", "wmm", "hmm", "dmm", "pitch", "kg", "wmax"]
                    .iter()
                    .map(|k| js(nf(w, k)))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let n = totals(&W::of(w)).n;
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => {
                    g.2 += n;
                    g.3 += 1;
                }
                None => groups.push((key, w.clone(), n, 1)),
            }
        }
    }
    let mut r = vec![];
    for (_, w, n, wl) in groups {
        let preset = sn(&w, "preset");
        r.push(Row {
            k: preset.into(),
            v: String::new(),
            kind: RowKind::Head,
        });
        if let Some(e) = pest(preset) {
            r.push(warn("MISSING DATA", format!("Not published by the manufacturer, so ESTIMATED from similar panels: {e}. Check with the manufacturer.")));
        }
        let pitch = nf(&w, "pitch");
        r.push(row(
            "Pixels",
            format!("{} × {}", js(nf(&w, "tw")), js(nf(&w, "th"))),
        ));
        r.push(row(
            "Size",
            format!(
                "{} × {} mm, {} mm deep",
                js(nf(&w, "wmm")),
                js(nf(&w, "hmm")),
                js(nf(&w, "dmm"))
            ),
        ));
        r.push(row("Pixel pitch", format!("{} mm", js(pitch))));
        r.push(row(
            "Density",
            format!("{} px/m²", sep((1e6 / (pitch * pitch)).round() as i64)),
        ));
        r.push(row("Weight", format!("{} kg", js(nf(&w, "kg")))));
        r.push(row(
            "Max power",
            format!(
                "{} W (typical {} W)",
                js(nf(&w, "wmax")),
                js((nf(&w, "wmax") * 0.4).round())
            ),
        ));
        r.push(row(
            "Used",
            format!("{} on {}", plural(n, "tile"), plural(wl, "wall")),
        ));
        r.extend(info_rows(preset));
        r.extend(pwr_rows(&W::of(&w)));
    }
    r
}

/// wallRows(): one wall's figures, power circuits and data ports
fn wall_rows(
    p: &Project,
    wi: usize,
    mine: &[Port],
    pl: Option<&Plan>,
    rp: Option<&RedPlan>,
) -> Vec<Row> {
    let s = &p.s;
    let w = &p.canvas().walls[wi];
    let wl = W::of(w);
    let t = totals(&wl);
    let preset = sn(w, "preset");
    let mut r = vec![row("Tile model", preset)];
    if let Some(e) = pest(preset) {
        r.push(warn("MISSING DATA", format!("Not published by the manufacturer, so ESTIMATED from similar panels: {e}. Check with the manufacturer before relying on weight, power or circuit counts.")));
    }
    let rcid = sn(w, "rcfg");
    if let Some(f) = p
        .keep
        .get("rc")
        .and_then(|o| o.get(rcid))
        .and_then(|x| crate::rc::RcFile::from_json(rcid, x))
    {
        r.push(row("Receiving card file", crate::rc::label(&f)));
    }
    // hangRows()
    if let Some(q) = tables()
        .get("PINFO")
        .get(preset)
        .and_then(|v| v.as_object())
    {
        let hang = nf(q, "hang");
        if hang > 0.0 && t.mh > hang + 1e-9 {
            let note = q
                .get("hangNote")
                .and_then(|v| v.as_str())
                .map(String::from)
                .unwrap_or(format!("{} m", js(hang)));
            r.push(warn("OVER HANGING LIMIT", format!("This wall is {} m tall; the sheet allows {note}. Ground-stack it or split the hang.", fixed(t.mh, 2))));
        }
    }
    let parts: Vec<String> = [
        if t.nh > 0 {
            format!("{} full + {} half", t.n - t.nh, t.nh)
        } else {
            String::new()
        },
        if t.ng > 0 {
            format!("{} removed", t.ng)
        } else {
            String::new()
        },
        format!("{} × {}", wl.cols, wl.rows),
    ]
    .into_iter()
    .filter(|x| !x.is_empty())
    .collect();
    r.extend([
        row(
            "Wall pixels",
            format!("{} × {} ({} MP)", t.pw, t.ph, fixed(t.px as f64 / 1e6, 2)),
        ),
        row(
            "Position",
            format!("{}, {}", js(nf(w, "ox")), js(nf(w, "oy"))),
        ),
        row("Tiles", format!("{} ({})", t.n, parts.join(", "))),
        row(
            "Wall size",
            format!("{} × {} m", fixed(t.mw, 2), fixed(t.mh, 2)),
        ),
        row(
            "Wall size",
            format!(
                "{} × {} ft",
                fixed(t.mw * 3.28084, 2),
                fixed(t.mh * 3.28084, 2)
            ),
        ),
        row(
            "Area",
            format!(
                "{} m² / {} sq ft",
                fixed(t.area, 2),
                fixed(t.area * 10.7639, 1)
            ),
        ),
        row(
            "Weight",
            format!("{} kg / {} lbs", fixed(t.kg, 1), fixed(t.kg * 2.20462, 0)),
        ),
        row("Peak power", kw(t.pk)),
        row("Typical (40%)", kw(t.pk * 0.4)),
    ]);
    if let Some(pl) = pl {
        let pmine = pl.walls.get(wi).cloned().unwrap_or_default();
        let tp = tpc_w(s, w);
        let pw: usize = pmine.iter().map(|c| c.tiles.len()).sum();
        let po = pmine.iter().filter(|x| x.over).count();
        let pc = pw_c(s, w);
        let fed = match pw_sup(s, w) {
            Some(d) => format!(
                "{} · {} · {} V {} A",
                sn(d, "name"),
                if pc.dt.one {
                    "powerCON to Edison"
                } else {
                    pc.dt.name
                },
                js(pc.v),
                js(pc.a)
            ),
            None => "-".into(),
        };
        let calc = (pc.cw / wl.wmax.max(1.0)).floor() as i64;
        let plink = nf(w, "plink") as i64;
        let pmode = sn(w, "pmode");
        r.push(row("Fed from", fed));
        r.push(row(
            format!("Current peak @{} V", js(pc.v)),
            amp(s, t.pk, pc.v),
        ));
        r.push(row(
            "Tiles per circuit",
            if tp > 0 {
                format!(
                    "{tp}{}",
                    if plink > 0 && plink < calc {
                        " (power link limit)"
                    } else {
                        ""
                    }
                )
            } else {
                "One tile exceeds a circuit".into()
            },
        ));
        r.push(row(
            "Min. circuits if every circuit is full",
            if tp > 0 {
                js((t.pk * 1000.0 / wl.wmax / tp as f64 - 1e-9).ceil())
            } else {
                "-".into()
            },
        ));
        r.push(row(
            "Power wiring",
            match pmode {
                "None" => "None".into(),
                "Manual" => "Manual".into(),
                m => format!(
                    "{m}, {} start, {}, {}",
                    sn(w, "pcorner").to_lowercase(),
                    sn(w, "pwdir").to_lowercase(),
                    fill_txt(sn(w, "pfill"), &PFILL)
                ),
            },
        ));
        if let (Some(a), Some(b)) = (pmine.first(), pmine.last()) {
            r.push(row(
                "Circuits",
                if pmine.len() > 1 {
                    format!(
                        "{} … {} ({})",
                        pl.c_label(a.k),
                        pl.c_label(b.k),
                        pmine.len()
                    )
                } else {
                    pl.c_label(a.k)
                },
            ));
        }
        if pmode != "None" && pw < t.n {
            r.push(row("Tiles without power", (t.n - pw).to_string()));
        }
        if po > 0 {
            r.push(row(
                "Over capacity",
                format!("{po} circuit{}", if po > 1 { "s" } else { "" }),
            ));
        }
    }
    if let Some(rp) = rp {
        let tp = tpp(s, &wl);
        let wired: usize = mine.iter().map(|c| c.tiles.len()).sum();
        let ov = mine.iter().filter(|x| x.over).count();
        let wmode = sn(w, "wmode");
        r.push(row(
            "Tiles per port",
            if tp > 0 {
                tp.to_string()
            } else {
                "Tile exceeds port".into()
            },
        ));
        r.push(row(
            "Min. ports if every port is full",
            if tp > 0 {
                js((t.px as f64 / (wl.tw * wl.th) as f64 / tp as f64 - 1e-9).ceil())
            } else {
                "-".into()
            },
        ));
        r.push(row(
            "Data wiring",
            match wmode {
                "None" => "None".into(),
                "Manual" => "Manual".into(),
                m => format!(
                    "{m}, {} start, {}, {}",
                    sn(w, "wcorner").to_lowercase(),
                    sn(w, "wdir").to_lowercase(),
                    fill_txt(sn(w, "wfill"), &WFILL)
                ),
            },
        ));
        if let (Some(a), Some(b)) = (mine.first(), mine.last()) {
            r.push(row(
                "Data paths",
                if mine.len() > 1 {
                    format!("P{} to R{} … P{} to R{}", a.p, a.p, b.p, b.p)
                } else {
                    format!("P{} to R{}", a.p, a.p)
                },
            ));
            let g = &rp.got[wi];
            r.push(row(
                "Ports used",
                format!(
                    "{}{}",
                    mine.len(),
                    if has_r(g) {
                        format!(
                            " + {} {}",
                            mine.len(),
                            if g == "Loop" { "loop" } else { "backup" }
                        )
                    } else {
                        String::new()
                    }
                ),
            ));
        }
        if wmode != "None" && wired < t.n {
            r.push(row("Unwired tiles", (t.n - wired).to_string()));
        }
        if ov > 0 {
            r.push(row(
                "Over capacity",
                format!("{ov} port{}", if ov > 1 { "s" } else { "" }),
            ));
        }
    }
    let zs = crate::sets::zones(p);
    if !zs.is_empty() {
        let id = nf(w, "zone") as i64;
        r.push(row(
            "Location",
            zs.iter()
                .find(|z| z.id == id)
                .map(|z| z.name.clone())
                .unwrap_or("No location".into()),
        ));
    }
    r.push(row("Test pattern", sn(w, "pat")));
    let corner = sn(w, "corner");
    let bmode = sn(w, "bmode");
    r.push(row(
        "Build start",
        if bmode.starts_with("Flown") {
            format!(
                "{bmode}, top {}, row by row",
                if corner.to_lowercase().contains("right") {
                    "right"
                } else {
                    "left"
                }
            )
        } else {
            format!(
                "Ground stack, {corner}, {}",
                if sn(w, "dir") == "Vertical" {
                    "column by column"
                } else {
                    "row by row"
                }
            )
        },
    ));
    r
}

/// the #cov line: does the selected wall fit inside the canvas, and which walls does it overlap. (text, fine)
pub fn fit_check(p: &Project) -> Vec<(String, bool)> {
    let c = p.canvas();
    let w = &c.walls[c.cur];
    let t = totals(&W::of(w));
    let (ox, oy) = (nf(w, "ox") as i64, nf(w, "oy") as i64);
    let mut o = vec![];
    if ox >= 0 && oy >= 0 && ox + t.pw <= c.cw && oy + t.ph <= c.ch {
        o.push(("✔ Wall fits inside canvas".to_string(), true));
    } else {
        let mut why = vec![];
        if ox < 0 {
            why.push("left".to_string());
        }
        if oy < 0 {
            why.push("top".into());
        }
        if ox + t.pw > c.cw {
            why.push(format!("right by {}px", ox + t.pw - c.cw));
        }
        if oy + t.ph > c.ch {
            why.push(format!("bottom by {}px", oy + t.ph - c.ch));
        }
        o.push((
            format!("✖ Wall extends beyond raster: {}", why.join(", ")),
            false,
        ));
    }
    let ov: Vec<&str> = c
        .walls
        .iter()
        .enumerate()
        .filter(|(i, x)| {
            let tx = totals(&W::of(x));
            let (xx, xy) = (nf(x, "ox") as i64, nf(x, "oy") as i64);
            *i != c.cur && xx < ox + t.pw && ox < xx + tx.pw && xy < oy + t.ph && oy < xy + tx.ph
        })
        .map(|(_, x)| sn(x, "name"))
        .collect();
    if !ov.is_empty() {
        o.push((format!("✖ Overlaps {}", ov.join(", ")), false));
    }
    o
}

/// info(): every section of the Engineering column for the selected canvas
pub fn sections(p: &Project) -> Vec<Section> {
    let s = &p.s;
    let c = p.canvas();
    let on = proc_on(s);
    let plan: Vec<Vec<Port>> = if on {
        port_plan(s, &c.walls)
    } else {
        c.walls.iter().map(|_| vec![]).collect()
    };
    let pl = pd_on(s).then(|| power_plan(s, &c.walls, p.ac));
    let rp = red_plan(s, &c.walls, &plan);
    let mut canvas = canvas_rows(p);
    if on {
        canvas.extend(proc_rows_canvas(p, &plan, &rp));
    }
    if let Some(pl) = &pl {
        canvas.extend(pow_rows_canvas(p, pl));
    }
    let mut out = vec![Section {
        key: "canvas".into(),
        title: if p.cvs.len() > 1 {
            format!("Entire canvas: {}", c.name)
        } else {
            "Entire canvas".into()
        },
        rows: canvas,
    }];
    if on && plan.iter().any(|r| !r.is_empty()) {
        out.push(Section {
            key: "red".into(),
            title: "Redundancy".into(),
            rows: red_rows(s, &c.walls, &rp),
        });
    }
    if let Some(x) = crate::ds::ds_state(p) {
        out.push(Section {
            key: "dist".into(),
            title: "Power distribution".into(),
            rows: crate::ds::ds_rows(s, &x),
        });
    }
    if !crate::sets::zones(p).is_empty() {
        out.push(Section {
            key: "zones".into(),
            title: "Locations".into(),
            rows: zone_rows(p),
        });
    }
    let cr = crate::cable::cab_on(s)
        .then(|| crate::cable::cab_runs(s, &c.walls, &plan, pl.as_ref(), &rp));
    if let Some(cr) = &cr {
        out.push(Section {
            key: "cab".into(),
            title: "Cable pack list".into(),
            rows: crate::cable::cab_rows(s, &c.walls, cr),
        });
    }
    out.push(Section {
        key: "tiles".into(),
        title: "LED Tiles".into(),
        rows: tile_rows(p),
    });
    for (i, w) in c.walls.iter().enumerate() {
        let mut rows = wall_rows(
            p,
            i,
            plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            pl.as_ref(),
            on.then_some(&rp),
        );
        if let Some(cr) = &cr {
            rows.extend(crate::cable::cab_wall_rows(s, w, i, cr));
        }
        rows.extend(crate::rig::rig_rows(p, w));
        out.push(Section {
            key: format!("w{i}"),
            title: nm(w, i),
            rows,
        });
    }
    out
}

/// zoneRows(): one block per location over every canvas: walls, tiles, weight, power, ports, circuits and the gear
/// staged there
fn zone_rows(p: &Project) -> Vec<Row> {
    use crate::sets::{hidden, zone_of, zones};
    let s = &p.s;
    let zs = zones(p);
    let hid = hidden(p);
    let mut list: Vec<(i64, String)> = zs.iter().map(|z| (z.id, z.name.clone())).collect();
    list.push((0, "No location".into()));
    #[derive(Default)]
    struct T {
        walls: usize,
        n: usize,
        kg: f64,
        pk: f64,
        dp: usize,
        pc: usize,
        names: Vec<String>,
    }
    let mut t: Vec<T> = list.iter().map(|_| T::default()).collect();
    let (on, pon) = (proc_on(s), pd_on(s));
    for (ci, c) in p.cvs.iter().enumerate() {
        let plan: Vec<Vec<Port>> = if on {
            port_plan(s, &c.walls)
        } else {
            c.walls.iter().map(|_| vec![]).collect()
        };
        let pl = pon.then(|| power_plan(s, &c.walls, ci));
        let rp = plan
            .iter()
            .any(|x| !x.is_empty())
            .then(|| red_plan(s, &c.walls, &plan));
        for (i, w) in c.walls.iter().enumerate() {
            let z = zone_of(p, w);
            let Some(k) = list.iter().position(|q| q.0 == z) else {
                continue;
            };
            let st = totals(&W::of(w));
            let x = &mut t[k];
            x.walls += 1;
            x.n += st.n;
            x.kg += st.kg;
            x.pk += st.pk;
            x.dp += plan.get(i).map(|v| v.len()).unwrap_or(0)
                * if rp
                    .as_ref()
                    .is_some_and(|r| r.got.get(i).is_some_and(|g| has_r(g)))
                {
                    2
                } else {
                    1
                };
            x.pc += pl
                .as_ref()
                .and_then(|pl| pl.walls.get(i))
                .map(|v| v.len())
                .unwrap_or(0);
            x.names.push(nm(w, i));
        }
    }
    let ok = |v: i64| if zs.iter().any(|z| z.id == v) { v } else { 0 };
    let mut r = vec![];
    for (k, (id, name)) in list.iter().enumerate() {
        let mut gear: Vec<String> = vec![];
        if on && ok(nf(s, "zProc") as i64) == *id {
            gear.push(sn(s, "proc").to_string());
        }
        if pon {
            for d in s
                .get("dists")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                if ok(d.get("zone").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64) == *id {
                    gear.push(
                        d.get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                    );
                }
            }
        }
        let x = &t[k];
        if x.walls == 0 && gear.is_empty() {
            continue;
        }
        r.push(Row {
            k: format!(
                "{name}{}",
                if hid.contains(id) {
                    " (hidden in the viewport)"
                } else {
                    ""
                }
            ),
            v: String::new(),
            kind: RowKind::Head,
        });
        if x.walls > 0 {
            r.push(row(
                "LED walls",
                format!("{} ({})", x.walls, x.names.join(", ")),
            ));
            r.push(row("Tiles", x.n.to_string()));
            r.push(row(
                "Weight",
                format!("{} kg / {} lbs", fixed(x.kg, 1), fixed(x.kg * 2.20462, 0)),
            ));
            r.push(row("Peak power", kw(x.pk)));
            if on {
                r.push(row("Data ports", x.dp.to_string()));
            }
            if pon {
                r.push(row("Power circuits", x.pc.to_string()));
            }
        }
        if !gear.is_empty() {
            r.push(row("Gear staged here", gear.join(", ")));
        }
    }
    r
}

/// sections as plain text (tools/info.js compares it with today's app)
pub fn sections_text(p: &Project) -> String {
    let mut o = String::new();
    for x in sections(p) {
        o += &format!("## {}\n", x.title);
        for r in x.rows {
            o += &match r.kind {
                RowKind::Head => format!("# {}\n", r.k),
                RowKind::Warn => format!("! {} | {}\n", r.k, r.v),
                RowKind::Plain => format!("{} | {}\n", r.k, r.v),
            };
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_fixed() {
        assert_eq!(fixed(1.005, 2), "1.00"); // 1.005 is just below in binary, like JS
        assert_eq!(fixed(0.125, 2), "0.13"); // an exact tie rounds up, like JS
        assert_eq!(fixed(2.5, 0), "3");
        assert_eq!(fixed(9.999, 2), "10.00");
        assert_eq!(fixed(-0.001, 2), "-0.00");
        assert_eq!(fixed(151.2, 1), "151.2");
    }

    #[test]
    fn default_project() {
        let p = Project::default();
        let t = sections_text(&p);
        assert!(t.contains("Canvas | 1920 × 1080"));
        assert!(t.contains("Typical (40%) | 1.15 kW"));
        assert_eq!(fit_check(&p)[0].1, true);
    }
}
