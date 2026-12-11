//! Rigging for one wall (rigCalc / trussPick in today's app): ground bases, or bumpers flown from motors or a truss,
//! the extra parts listed for the tile model, the weights and the load per hoist. Planning figures only.
use crate::eng::{totals, W};
use crate::info::{fixed, js, Row, RowKind};
use crate::project::Project;
use crate::sets::{c_lens, rig_parts};
use serde_json::{Map, Value};

#[derive(Default, Debug)]
pub struct Rig {
    pub rows: Vec<Row>,
    /// pull sheet lines: item, count, counts toward spares (per-tile parts)
    pub pull: Vec<(String, i64, bool)>,
    pub kg: f64,
    pub hp: i64,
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

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn kg(v: f64) -> String {
    format!("{} kg", fixed(v, 1))
}

fn tiles(n: f64) -> String {
    format!("{} tile{}", js(n), if n > 1.0 { "s" } else { "" })
}

/// trussPick(): sections making at least `need` metres from the lengths owned, longest first (greedy); (length,
/// count) longest first
pub fn truss_pick(need: f64, t: &str) -> Vec<(f64, i64)> {
    let mut st = c_lens(t);
    st.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let mut o: Vec<(f64, i64)> = vec![];
    if st.is_empty() || need <= 0.0 {
        return o;
    }
    let (mut rest, mut n) = (need, 0);
    while rest > 1e-9 && n < 200 {
        n += 1;
        let f = st
            .iter()
            .copied()
            .find(|x| *x <= rest + 1e-9)
            .unwrap_or(*st.last().unwrap());
        match o.iter_mut().find(|q| q.0 == f) {
            Some(q) => q.1 += 1,
            None => o.push((f, 1)),
        }
        rest -= f;
    }
    o.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    o
}

/// rigCalc(w)
pub fn rig_calc(p: &Project, w: &Map<String, Value>) -> Rig {
    let wl = W::of(w);
    let st = totals(&wl);
    let (c, rows) = (nf(w, "cols"), nf(w, "rows"));
    let mut o = Rig::default();
    let pk = |o: &mut Rig, n: String, a: i64| {
        if a > 0 {
            o.pull.push((n, a, false));
        }
    };
    let bmode = w.get("bmode").and_then(|v| v.as_str()).unwrap_or("");
    if bmode == "Ground stack" {
        let (bw, bkg) = (nf(w, "rgbw"), nf(w, "rgkg"));
        let n = (c / bw).ceil();
        o.kg += n * bkg;
        o.rows.push(r("Hang method", "Ground stacked"));
        o.rows.push(r(
            "Ground bases",
            format!("{} × {} wide ({})", js(n), tiles(bw), kg(n * bkg)),
        ));
        pk(&mut o, format!("Ground base, {} wide", tiles(bw)), n as i64);
    } else {
        let (bw, pts, bkg1, wll) = (nf(w, "rbw"), nf(w, "rpts"), nf(w, "rbkg"), nf(w, "rwll"));
        let n = (c / bw).ceil();
        let pp = n * pts;
        let bk = n * bkg1;
        o.kg += bk;
        pk(&mut o, format!("Bumper, {} wide", tiles(bw)), n as i64);
        if bmode == "Flown from truss" {
            let need = st.mw + 2.0 * nf(w, "tex");
            let sec = truss_pick(need, w.get("tsec").and_then(|v| v.as_str()).unwrap_or(""));
            let tl: f64 = sec.iter().map(|(k, n)| k * *n as f64).sum();
            let tk = tl * nf(w, "tkgm");
            o.kg += tk;
            let thn = nf(w, "thn");
            o.hp = thn as i64;
            o.rows.push(r("Hang method", "Bumpers flown from a truss"));
            o.rows.push(r(
                "Bumpers",
                format!("{} × {} wide ({})", js(n), tiles(bw), kg(bk)),
            ));
            o.rows.push(r("Bumper pickups on the truss", js(pp)));
            if tl > 0.0 {
                o.rows.push(r(
                    "Truss",
                    format!(
                        "{} m ({}) for a {} m span",
                        js(fixed(tl, 2).parse().unwrap_or(tl)),
                        kg(tk),
                        fixed(need, 2)
                    ),
                ));
            } else {
                o.rows
                    .push(warn("Truss", "Add the truss section lengths you own"));
            }
            o.rows.push(r("Hoists on the truss", js(thn)));
            if pp > 0.0 {
                o.rows.push(r(
                    "Load per bumper pickup",
                    format!("{} if shared evenly", kg((st.kg + bk) / pp)),
                ));
            }
            for (k, n) in &sec {
                pk(&mut o, format!("Truss section {} m", js(*k)), *n);
            }
            pk(
                &mut o,
                "Round sling / spanset (bumper to truss)".into(),
                pp as i64,
            );
            pk(&mut o, "Shackle (bumper pickup)".into(), pp as i64);
            pk(
                &mut o,
                format!("Hoist / chain motor ({} kg)", js(wll)),
                thn as i64,
            );
        } else {
            o.hp = pp as i64;
            o.rows.push(r("Hang method", "Bumpers flown from motors"));
            o.rows.push(r(
                "Bumpers",
                format!("{} × {} wide ({})", js(n), tiles(bw), kg(bk)),
            ));
            o.rows.push(r("Hoist points", js(pp)));
            pk(
                &mut o,
                format!("Hoist / chain motor ({} kg)", js(wll)),
                pp as i64,
            );
        }
    }
    let mut skip = false;
    let model = w.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    for part in rig_parts(p, model) {
        let cnt = match part.per.as_str() {
            "tile" => st.n as f64,
            "column" => c,
            "row" => rows,
            "wall" => 1.0,
            _ => o.hp as f64,
        };
        if part.per == "hoist point" && o.hp == 0 {
            skip = true;
            continue;
        }
        let n = (part.q * cnt - 1e-9).ceil();
        if n == 0.0 || part.name.is_empty() {
            continue;
        }
        o.kg += n * part.kg;
        o.pull
            .push((part.name.clone(), n as i64, part.per == "tile"));
    }
    if skip {
        o.rows.push(r(
            "Parts per hoist point",
            "Not counted: this wall has no hoist points",
        ));
    }
    let tot = st.kg + o.kg;
    o.rows.push(r("Rigging weight", kg(o.kg)));
    o.rows.push(r(
        "Total weight with rigging",
        format!("{} / {} lbs", kg(tot), fixed(tot * 2.20462, 0)),
    ));
    if o.hp > 0 {
        let wll = nf(w, "rwll");
        let per = tot / o.hp as f64;
        o.rows.push(r(
            "Load per hoist",
            format!(
                "{} if shared evenly ({}% of {} kg)",
                kg(per),
                fixed(per / wll * 100.0, 0),
                js(wll)
            ),
        ));
        if per > wll {
            o.rows.push(warn(
                "Hoist over its rating",
                format!(
                    "Each hoist carries about {} kg, more than its {} kg rating.",
                    fixed(per, 0),
                    js(wll)
                ),
            ));
        }
    }
    o.rows.push(r("Rigging figures", "Planning figures only. A qualified rigger has to check every point, motor and bumper before anything is flown."));
    o
}

/// rigRows(w): the rigging block at the end of a wall's section
pub fn rig_rows(p: &Project, w: &Map<String, Value>) -> Vec<Row> {
    if !p.get_b("rigOn") {
        return vec![];
    }
    let mut v = vec![Row {
        k: "Rigging".into(),
        v: String::new(),
        kind: RowKind::Head,
    }];
    v.extend(rig_calc(p, w).rows);
    v
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn truss() {
        assert_eq!(truss_pick(7.0, "1, 2, 3"), vec![(3.0, 2), (1.0, 1)]);
        assert_eq!(truss_pick(0.5, "1, 2"), vec![(1.0, 1)]);
    }
}
