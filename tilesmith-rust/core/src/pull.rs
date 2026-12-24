//! The pull sheet of the show binder (pullItems in today's app): everything to take, over every canvas, by
//! department, with the spares (S.spT % of tiles and jumpers, S.spC per cable length, breakouts and home runs).
use crate::cable::{cab_on, cab_runs, cu};
use crate::eng::{pieces, W};
use crate::info::{has_r, js, red_plan};
use crate::power::{pd_on, pdt, power_plan, OUTK};
use crate::project::Project;
use crate::sets::{zone_of, zones};
use crate::wiring::{port_plan, proc_on, Port};
use serde_json::{Map, Value};

/// item, need, spare
pub type Item = (String, i64, i64);

/// counts by cable length, kept as the length's text like today's app's object keys
#[derive(Default)]
struct Lens(Vec<(String, f64, i64)>);

impl Lens {
    fn add(&mut self, c: f64, n: i64) {
        let k = js(c);
        match self.0.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.2 += n,
            None => self.0.push((k, c, n)),
        }
    }
    fn items(&self, nm: &str, unit: &str, sc: i64) -> Vec<Item> {
        let mut v: Vec<_> = self.0.iter().collect();
        v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
        v.into_iter()
            .map(|(k, _, n)| (format!("{nm} {k} {unit}"), *n, sc))
            .collect()
    }
}

fn inc(v: &mut Vec<(&'static str, i64)>, k: &'static str, n: i64) {
    match v.iter_mut().find(|x| x.0 == k) {
        Some(x) => x.1 += n,
        None => v.push((k, n)),
    }
}

fn get(v: &[(&'static str, i64)], k: &str) -> i64 {
    v.iter().find(|x| x.0 == k).map(|x| x.1).unwrap_or(0)
}

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

/// pullItems(zid): [department, items]; zid limits it to the walls and gear in that location (0 = none)
pub fn pull_items(p: &Project, zid: Option<i64>) -> Vec<(String, Vec<Item>)> {
    let s = &p.s;
    let zs = zones(p);
    let in_z = |w: &Map<String, Value>| zid.is_none_or(|z| zone_of(p, w) == z);
    let g_here =
        |id: i64| zid.is_none_or(|z| (if zs.iter().any(|x| x.id == id) { id } else { 0 }) == z);
    let (st, sc) = (p.get_f("spT"), p.get_f("spC") as i64);
    let sp = |n: i64| {
        if n > 0 {
            (n as f64 * st / 100.0 - 1e-9).ceil() as i64
        } else {
            0
        }
    };
    let mut v: Vec<(String, i64)> = vec![];
    let add = |v: &mut Vec<(String, i64)>, k: String, n: i64| match v.iter_mut().find(|x| x.0 == k)
    {
        Some(x) => x.1 += n,
        None => v.push((k, n)),
    };
    let (mut cd, mut ct) = (Lens::default(), Lens::default());
    let mut cp: Vec<(&'static str, Lens)> = vec![];
    let (mut fbox, mut fconv) = (0i64, 0i64);
    let mut ftr = Lens::default();
    let (mut proc, mut bproc, mut sproc, mut lnk, mut jd, mut jp, mut dhome, mut lbl) =
        (0i64, 0i64, 0i64, 0i64, 0i64, 0i64, 0i64, 0usize);
    let mut by_len = false;
    let mut rg: Vec<(String, i64, bool)> = vec![];
    let mut brk: Vec<(&'static str, i64)> = vec![];
    let mut phome: Vec<(&'static str, i64)> = vec![];
    let (pon, don) = (proc_on(s), pd_on(s));
    let zproc = p.get_f("zProc") as i64;
    let mut q = p.clone();
    for (ci, c) in p.cvs.iter().enumerate() {
        q.ac = ci;
        let walls = &c.walls;
        for w in walls.iter().filter(|w| in_z(w)) {
            let pc = pieces(&W::of(w));
            let h = pc.list.iter().filter(|x| x.half).count() as i64;
            let f = pc.list.len() as i64 - h;
            let pre = sn(w, "preset");
            if f > 0 {
                add(&mut v, pre.to_string(), f);
            }
            if h > 0 {
                add(&mut v, format!("{pre} (half tile)"), h);
            }
        }
        let plan: Vec<Vec<Port>> = if pon {
            port_plan(s, walls)
        } else {
            walls.iter().map(|_| vec![]).collect()
        };
        let pl = don.then(|| power_plan(s, walls, ci));
        let pplan: Vec<Vec<crate::power::Circuit>> = match &pl {
            Some(pl) => pl.walls.clone(),
            None => walls.iter().map(|_| vec![]).collect(),
        };
        let zin: Vec<bool> = walls.iter().map(|w| in_z(w)).collect();
        let all: Vec<&Port> = plan
            .iter()
            .enumerate()
            .filter(|(i, _)| zin[*i])
            .flat_map(|(_, x)| x)
            .collect();
        let pp: Vec<&crate::power::Circuit> = pplan
            .iter()
            .enumerate()
            .filter(|(i, _)| zin.get(*i).copied().unwrap_or(false))
            .flat_map(|(_, x)| x)
            .collect();
        let full = plan.iter().any(|x| !x.is_empty());
        let rp = red_plan(s, walls, &plan);
        if full && g_here(zproc) {
            proc += rp.main as i64;
            bproc += rp.back as i64;
            sproc += rp.spare as i64;
            if p.get_b("rlink") {
                lnk += rp.back as i64;
            }
        }
        let jsum_d = all.iter().map(|x| x.tiles.len() as i64 - 1).sum::<i64>();
        let jsum_p = pp.iter().map(|x| x.tiles.len() as i64 - 1).sum::<i64>();
        if cab_on(s) {
            by_len = true;
            let r0 = cab_runs(s, walls, &plan, pl.as_ref(), &rp);
            for x in r0.runs.iter().filter(|x| zin[x.wi]) {
                for &c in &x.cab {
                    if x.kind == 'p' {
                        let k = x.pk.unwrap_or("soca");
                        if !cp.iter().any(|y| y.0 == k) {
                            cp.push((k, Lens::default()));
                        }
                        cp.iter_mut().find(|y| y.0 == k).unwrap().1.add(c, 1);
                    } else if x.fib {
                        ct.add(c, 1);
                    } else {
                        cd.add(c, 1);
                    }
                }
                if x.kind == 'p' {
                    let k = x.pk.unwrap_or("soca");
                    if !pdt(OUTK.iter().find(|o| o.0 == k).map(|o| o.2).unwrap_or("")).one {
                        inc(&mut brk, k, 1);
                    }
                }
            }
            for x in r0.fib.iter().filter(|x| zin[x.wi]) {
                fbox += x.boxes;
                if !p.get_b("fibNat") {
                    fconv += x.boxes;
                }
                for &c in &x.cab {
                    ftr.add(c, x.trunks);
                }
            }
            if zid.is_none() {
                jd += r0.jd;
                jp += r0.jp;
            } else {
                jd += jsum_d;
                jp += jsum_p;
            }
        } else {
            let r = if full {
                if zid.is_none() {
                    (rp.loops + rp.backs) as i64
                } else {
                    plan.iter()
                        .enumerate()
                        .filter(|(i, x)| {
                            zin[*i]
                                && !x.is_empty()
                                && has_r(rp.got.get(*i).map(|g| g.as_str()).unwrap_or(""))
                        })
                        .map(|(_, x)| x.len() as i64)
                        .sum()
                }
            } else {
                0
            };
            dhome += all.len() as i64 + r;
            jd += jsum_d;
            jp += jsum_p;
            if !pp.is_empty() {
                let pl = pl.as_ref().unwrap();
                let mut add2 = |k: &'static str| {
                    inc(&mut phome, k, 1);
                    if !pdt(OUTK.iter().find(|o| o.0 == k).map(|o| o.2).unwrap_or("")).one {
                        inc(&mut brk, k, 1);
                    }
                };
                if zid.is_none() {
                    for (k, n) in pl.totals(s).kinds {
                        for _ in 0..n {
                            add2(k);
                        }
                    }
                } else {
                    let mut own: Vec<(i64, usize)> = vec![];
                    for (wi, runs) in pplan.iter().enumerate() {
                        for ci in runs {
                            let g = pl.c_cab(ci.k);
                            if !own.iter().any(|x| x.0 == g) {
                                own.push((g, wi));
                            }
                        }
                    }
                    for (g, wi) in own {
                        if zin[wi] {
                            add2(pl.cab_seg(g).kind);
                        }
                    }
                }
            }
        }
        let (hd, hp) = crate::labels::lbl_has(&q);
        if (hd || hp) && g_here(zproc) {
            lbl += crate::labels::label_pages(&q, &crate::labels::label_list(&q)).len();
        }
        if p.get_b("rigOn") {
            for w in walls.iter().filter(|w| in_z(w)) {
                for (n, qn, t) in crate::rig::rig_calc(p, w).pull {
                    match rg.iter_mut().find(|x| x.0 == n) {
                        Some(x) => {
                            x.1 += qn;
                            x.2 = x.2 || t;
                        }
                        None => rg.push((n, qn, t)),
                    }
                }
            }
        }
    }
    let pname = p.get_s("proc");
    let mut vid: Vec<Item> = v
        .into_iter()
        .map(|(k, n)| (format!("{k} tile"), n, sp(n)))
        .collect();
    if proc > 0 {
        vid.push((pname.clone(), proc, 0));
    }
    if bproc > 0 {
        vid.push((format!("Backup {pname}"), bproc, 0));
    }
    if sproc > 0 {
        vid.push((format!("Spare {pname} (not patched)"), sproc, 0));
    }
    if lnk > 0 {
        vid.push(("Processor link / sync cable".into(), lnk, 0));
    }
    let unit = cu(s);
    let mut data: Vec<Item> = vec![];
    if by_len {
        data.extend(cd.items("Data cable (etherCON)", unit, sc));
    } else if dhome > 0 {
        data.push((
            "Data home-run cable (etherCON), length not set".into(),
            dhome,
            sc,
        ));
    }
    let fb_n = js(p.get_f("fibBox"));
    if fbox > 0 {
        data.push((format!("Fibre breakout box, {fb_n} ports"), fbox, 0));
    }
    if fconv > 0 {
        data.push((
            format!("Fibre converter at the processor, {fb_n} ports"),
            fconv,
            0,
        ));
    }
    data.extend(ftr.items(&format!("{} fibre", p.get_s("fibTr")), unit, sc));
    data.extend(ct.items("etherCON tail", unit, sc));
    if jd > 0 {
        data.push(("Data jumper, tile to tile".into(), jd, sc.max(sp(jd))));
    }
    let mut pow: Vec<Item> = vec![];
    for (k, short, _) in OUTK.iter() {
        let pn = if *k == "edison" {
            "powerCON to Edison"
        } else {
            short
        };
        if by_len {
            if let Some((_, l)) = cp.iter().find(|y| y.0 == *k) {
                pow.extend(l.items(&format!("{pn} cable"), unit, sc));
            }
        } else if get(&phome, k) > 0 {
            pow.push((format!("{pn} cable, length not set"), get(&phome, k), sc));
        }
        if get(&brk, k) > 0 {
            pow.push((format!("{pn} breakout"), get(&brk, k), sc));
        }
    }
    if jp > 0 {
        pow.push(("Power jumper, tile to tile".into(), jp, sc.max(sp(jp))));
    }
    for d in s
        .get("dists")
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|d| d.as_object())
    {
        if sn(d, "type") != "house"
            && g_here(d.get("zone").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64)
        {
            let n = sn(d, "name");
            pow.push((
                format!(
                    "Distro: {} ({})",
                    if n.is_empty() { "Distro" } else { n },
                    sn(d, "sys")
                ),
                1,
                0,
            ));
        }
    }
    let rig: Vec<Item> = rg
        .into_iter()
        .map(|(n, q, t)| (n, q, if t { sp(q) } else { 0 }))
        .collect();
    let lbls: Vec<Item> = if lbl > 0 {
        vec![(
            format!("Cable label sheets, {}", p.get_s("lblSize")),
            lbl as i64,
            0,
        )]
    } else {
        vec![]
    };
    [
        ("Video", vid),
        ("Rigging", rig),
        ("Data", data),
        ("Power", pow),
        ("Labels", lbls),
    ]
    .into_iter()
    .filter(|d| !d.1.is_empty())
    .map(|(a, b)| (a.to_string(), b))
    .collect()
}

/// pullWalls(id): LED walls in a location, over every canvas
pub fn pull_walls(p: &Project, id: i64) -> usize {
    p.cvs
        .iter()
        .flat_map(|c| &c.walls)
        .filter(|w| zone_of(p, w) == id)
        .count()
}

/// bSub(): the line under the binder's page titles: venue, load-in, walls and tiles
pub fn b_sub(p: &Project) -> String {
    let (mut w, mut t) = (0, 0);
    for c in &p.cvs {
        w += c.walls.len();
        for x in &c.walls {
            t += pieces(&W::of(x)).list.len();
        }
    }
    let (v, d) = (p.get_s("bVenue"), p.get_s("bDate"));
    let mut o: Vec<String> = vec![];
    if !v.is_empty() {
        o.push(v);
    }
    if !d.is_empty() {
        o.push(format!("load-in {d}"));
    }
    o.push(format!("{w} LED wall{}", if w == 1 { "" } else { "s" }));
    o.push(format!("{t} tiles"));
    o.join(" · ")
}
