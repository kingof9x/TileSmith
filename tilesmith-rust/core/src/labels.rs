//! Cable labels (labelList / lblGeom / labelPages in today's app): a label for both ends of every data cable (P and
//! R ports) and power cable or circuit, laid out on a label sheet.
use crate::ds::ds_outs;
use crate::eng::{pieces, W};
use crate::fmt::sep;
use crate::info::{has_r, red_plan};
use crate::power::{ds_run_phase, pd_on, power_plan, pw_c, PHN};
use crate::project::Project;
use crate::wiring::{port_plan, proc_on, El};
use serde_json::{Map, Value};

pub const LBLCOL: [&str; 10] = [
    "#e6194b", "#3cb44b", "#4363d8", "#f58231", "#911eb4", "#0aa5a5", "#c9a400", "#f032e6",
    "#808000", "#7a4a2a",
];
pub const LBLLAY: [&str; 3] = [
    "Two identical panels",
    "Flag fold-over (second panel upside down)",
    "Text in the middle, colour on the ends",
];
pub const LBLFLG: [&str; 3] = [
    "Big end blocks",
    "Top and bottom bars",
    "Big corner squares",
];
pub const LBLWAL: [&str; 3] = [
    "Wall-shade block + name (several walls only)",
    "Always show wall mark",
    "Wall tint + block (several walls only)",
];
pub const PHCL: [&str; 3] = ["#222222", "#f59e0b", "#2563c9"];

#[derive(Clone, Copy, Debug)]
/// label sheets: name, page w/h, label w/h, columns, rows, left/top margin, gaps (mm), one label per page
pub struct Sheet {
    pub name: &'static str,
    pub pw: f64,
    pub ph: f64,
    pub w: f64,
    pub h: f64,
    pub c: usize,
    pub r: usize,
    pub x: f64,
    pub y: f64,
    pub gx: f64,
    pub gy: f64,
    pub roll: bool,
}

pub const LBL: [Sheet; 6] = [
    Sheet {
        name: "Avery 5160 (30 per US Letter sheet)",
        pw: 215.9,
        ph: 279.4,
        w: 66.675,
        h: 25.4,
        c: 3,
        r: 10,
        x: 4.76,
        y: 12.7,
        gx: 3.175,
        gy: 0.0,
        roll: false,
    },
    Sheet {
        name: "Avery 5163 (10 per US Letter sheet)",
        pw: 215.9,
        ph: 279.4,
        w: 101.6,
        h: 50.8,
        c: 2,
        r: 5,
        x: 3.97,
        y: 12.7,
        gx: 4.76,
        gy: 0.0,
        roll: false,
    },
    Sheet {
        name: "Avery L7160 (21 per A4 sheet)",
        pw: 210.0,
        ph: 297.0,
        w: 63.5,
        h: 38.1,
        c: 3,
        r: 7,
        x: 7.21,
        y: 15.15,
        gx: 2.54,
        gy: 0.0,
        roll: false,
    },
    Sheet {
        name: "Label roll 62 x 29 mm (one per page)",
        pw: 62.0,
        ph: 29.0,
        w: 62.0,
        h: 29.0,
        c: 1,
        r: 1,
        x: 0.0,
        y: 0.0,
        gx: 0.0,
        gy: 0.0,
        roll: true,
    },
    Sheet {
        name: "Wrap-around strip 100 x 30 mm (one per page)",
        pw: 100.0,
        ph: 30.0,
        w: 100.0,
        h: 30.0,
        c: 1,
        r: 1,
        x: 0.0,
        y: 0.0,
        gx: 0.0,
        gy: 0.0,
        roll: true,
    },
    Sheet {
        name: "Custom label roll (one per page)",
        pw: 0.0,
        ph: 0.0,
        w: 0.0,
        h: 0.0,
        c: 1,
        r: 1,
        x: 0.0,
        y: 0.0,
        gx: 0.0,
        gy: 0.0,
        roll: true,
    },
];

/// lblGeom(): the chosen sheet (the custom roll takes the label size set)
pub fn lbl_geom(p: &Project) -> Sheet {
    let n = p.get_s("lblSize");
    let i = LBL.iter().position(|g| g.name == n).unwrap_or(0);
    let g = &LBL[i];
    if i == 5 {
        let (w, h) = (p.get_f("lblW"), p.get_f("lblH"));
        return Sheet {
            pw: w,
            ph: h,
            w,
            h,
            ..LBL[5]
        };
    }
    *g
}

#[derive(Clone, Debug, PartialEq)]
pub struct LWall {
    pub i: usize,
    pub name: String,
    pub col: String,
}

/// one end of a cable
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub big: String,
    pub tag: String,
    pub lines: Vec<String>,
    /// 'd' data, 'p' power
    pub kind: char,
    pub col: String,
    /// the whole label is coloured (data)
    pub fill: bool,
    /// the colour flag's text and short mark
    pub ft: String,
    pub fs: String,
    pub tint: bool,
    pub wall_on: bool,
    pub wall: LWall,
}

fn ph_txt(ph: &[usize]) -> String {
    ph.iter().map(|&i| PHN[i]).collect()
}

/// lblHas(): (data cables, power cables) to label on the selected canvas
pub fn lbl_has(p: &Project) -> (bool, bool) {
    let (s, c) = (&p.s, p.canvas());
    let d = proc_on(s) && port_plan(s, &c.walls).iter().any(|x| !x.is_empty());
    let pw = pd_on(s)
        && power_plan(s, &c.walls, p.ac)
            .walls
            .iter()
            .any(|x| !x.is_empty());
    (d, pw)
}

fn nm(w: &Map<String, Value>, i: usize) -> String {
    match w.get("name").and_then(|v| v.as_str()) {
        Some(s) if !s.is_empty() => s.to_string(),
        _ => format!("Wall {}", i + 1),
    }
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// labelList(): one pair per cable on the selected canvas: [processor / distro end, tile end]
pub fn label_list(p: &Project) -> Vec<[Label; 2]> {
    let (s, c, cc) = (&p.s, p.canvas(), p.ac);
    let walls = &c.walls;
    let (hd, hp) = lbl_has(p);
    let what = p.get_s("lblWhat");
    let d_on = hd && what != "Power only";
    let p_on = hp && what != "Data only";
    let pcs: Vec<_> = walls.iter().map(|w| pieces(&W::of(w))).collect();
    let tt = |wi: usize, e: El| {
        pcs[wi]
            .of(e)
            .map(|r| format!("T{:02}", r.id))
            .unwrap_or_else(|| "?".into())
    };
    let at = |wi: usize, e: El| {
        pcs[wi]
            .of(e)
            .map(|r| format!("col {}, row {}", r.c + 1, r.r + 1))
            .unwrap_or_default()
    };
    let proc = p.get_s("proc");
    let jump = p.get_b("lblJump");
    let blank = |wi: usize| LWall {
        i: wi,
        name: String::new(),
        col: String::new(),
    };
    let mk = |big: &str,
              tag: &str,
              col: &str,
              lines: Vec<String>,
              kind: char,
              wi: usize,
              ph: Option<Vec<usize>>| {
        (
            Label {
                big: big.into(),
                tag: tag.into(),
                lines,
                kind,
                col: col.into(),
                fill: false,
                ft: String::new(),
                fs: String::new(),
                tint: false,
                wall_on: false,
                wall: blank(wi),
            },
            ph,
        )
    };
    let mut out: Vec<[(Label, Option<Vec<usize>>); 2]> = vec![];
    if d_on {
        let pl = port_plan(s, walls);
        let rpl = red_plan(s, walls, &pl);
        for (wi, w) in walls.iter().enumerate() {
            let w2 = nm(w, wi);
            for pt in pl.get(wi).into_iter().flatten() {
                let ch = &pt.tiles;
                let n = ch.len();
                let (a, z) = (ch[0], ch[n - 1]);
                let col = LBLCOL[(pt.p - 1) % LBLCOL.len()];
                let info = format!("{n} tile{}, {} px", plural(n), sep(pt.px));
                let pp = format!("P{}", pt.p);
                out.push([
                    mk(
                        &pp,
                        "1/2 PROCESSOR END",
                        col,
                        vec![
                            format!("{proc} port {}", pt.p),
                            format!("to {w2} {} ({})", tt(wi, a), at(wi, a)),
                            info.clone(),
                        ],
                        'd',
                        wi,
                        None,
                    ),
                    mk(
                        &pp,
                        "2/2 TILE END",
                        col,
                        vec![
                            format!("{w2} {} DATA IN", tt(wi, a)),
                            format!("from {proc} port {}", pt.p),
                            info.clone(),
                        ],
                        'd',
                        wi,
                        None,
                    ),
                ]);
                let rg = rpl.got.get(wi).map(|x| x.as_str()).unwrap_or("");
                let rp = if rg == "Loop" {
                    format!("{proc} return {}", pt.p)
                } else {
                    format!("Backup {proc} port {}", pt.p)
                };
                if has_r(rg) {
                    let rr = format!("R{}", pt.p);
                    out.push([
                        mk(
                            &rr,
                            "1/2 PROCESSOR END",
                            col,
                            vec![
                                rp.clone(),
                                format!("from {w2} {} ({})", tt(wi, z), at(wi, z)),
                                info.clone(),
                            ],
                            'd',
                            wi,
                            None,
                        ),
                        mk(
                            &rr,
                            "2/2 TILE END",
                            col,
                            vec![
                                format!("{w2} {} DATA OUT (return)", tt(wi, z)),
                                format!("to {rp}"),
                                info.clone(),
                            ],
                            'd',
                            wi,
                            None,
                        ),
                    ]);
                }
                if jump {
                    for i in 0..n - 1 {
                        let (x, y) = (ch[i], ch[i + 1]);
                        let id = format!("P{}-{}", pt.p, i + 1);
                        let l3 = format!("{w2}, link {} of {}", i + 1, n - 1);
                        out.push([
                            mk(
                                &id,
                                "1/2 OUT END",
                                col,
                                vec![
                                    format!("{} DATA OUT", tt(wi, x)),
                                    format!("to {} DATA IN", tt(wi, y)),
                                    l3.clone(),
                                ],
                                'd',
                                wi,
                                None,
                            ),
                            mk(
                                &id,
                                "2/2 IN END",
                                col,
                                vec![
                                    format!("{} DATA IN", tt(wi, y)),
                                    format!("from {} DATA OUT", tt(wi, x)),
                                    l3,
                                ],
                                'd',
                                wi,
                                None,
                            ),
                        ]);
                    }
                }
            }
        }
    }
    if p_on {
        let plan = power_plan(s, walls, cc);
        let mut flat: Vec<(usize, &crate::power::Circuit)> = vec![];
        for (wi, runs) in plan.walls.iter().enumerate() {
            for ci in runs {
                flat.push((wi, ci));
            }
        }
        flat.sort_by_key(|f| f.1.k);
        let mut n_of: Vec<(&str, i64)> = vec![];
        let mut qs: Vec<i64> = vec![];
        for f in &flat {
            let q = plan.c_cab(f.1.k);
            if !qs.contains(&q) {
                qs.push(q);
            }
        }
        for q in qs {
            let k = plan.cab_seg(q).kind;
            let no = plan.cab_no(q);
            match n_of.iter_mut().find(|x| x.0 == k) {
                Some(x) => x.1 = x.1.max(no),
                None => n_of.push((k, no)),
            }
        }
        let pw = p.get_s("lblPow");
        let (want_cab, want_leg) = (pw != "Circuit labels only", pw != "Cable labels only");
        let mut seen: Vec<i64> = vec![];
        let dists: Vec<&Map<String, Value>> = s
            .get("dists")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|d| d.as_object())
            .collect();
        for &(wi, ci) in &flat {
            let w = &walls[wi];
            let seg = plan.seg_k(ci.k);
            let d = seg.dt;
            let pc = pw_c(s, w);
            let v = format!(
                "{} V, {} A breaker",
                crate::info::js(pc.v),
                crate::info::js(pc.a)
            );
            let n_cab = n_of
                .iter()
                .find(|x| x.0 == seg.kind)
                .map(|x| x.1)
                .unwrap_or(0);
            let ch = &ci.tiles;
            let n = ch.len();
            let a = ch[0];
            let lab = format!(
                "{}{}",
                plan.c_label(ci.k),
                if ci.share > 0 {
                    ["a", "b", "c"][ci.sidx.min(2)]
                } else {
                    ""
                }
            );
            let cab = plan.c_cab(ci.k);
            let cno = plan.cab_no(cab);
            let leg = plan.c_leg(ci.k);
            let w2 = nm(w, wi);
            let ph = ds_run_phase(s, &plan, cc, ci.k);
            let pk = s
                .get("pcab")
                .and_then(|x| x.get(format!("{cc}:{cab}")))
                .and_then(|x| x.as_object());
            let pd = pk
                .and_then(|pk| pk.get("d"))
                .and_then(|x| x.as_str())
                .and_then(|id| {
                    dists
                        .iter()
                        .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(id))
                        .copied()
                });
            let pdn = if ph.is_some() {
                pd.and_then(|d| d.get("name"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            } else {
                String::new()
            };
            let pht = ph.as_ref().map(|x| ph_txt(x)).unwrap_or_default();
            let info = format!(
                "{n} tile{}, {} W{}",
                plural(n),
                ci.watts.round(),
                if ci.share > 0 {
                    format!(
                        ", {} on {}",
                        if ci.share == 2 { "2fer" } else { "3fer" },
                        plan.c_label(ci.k)
                    )
                } else {
                    String::new()
                }
            );
            let cab_txt = format!("{} cable {cno} of {n_cab}", d.name);
            let leg_txt = format!(
                "{}{}",
                if d.leg == "circuit" {
                    format!("circuit {leg} of {}", d.n)
                } else {
                    format!("leg {leg}")
                },
                if ph.is_some() {
                    format!(", {pdn} phase {pht}")
                } else {
                    String::new()
                }
            );
            if want_cab && !d.one && !seen.contains(&cab) {
                seen.push(cab);
                let mem: Vec<_> = flat.iter().filter(|f| plan.c_cab(f.1.k) == cab).collect();
                let mut used: Vec<&str> = vec![];
                let mut wn: Vec<String> = vec![];
                for f in &mem {
                    let l = plan.c_leg(f.1.k);
                    if !used.contains(&l) {
                        used.push(l);
                    }
                    let x = nm(&walls[f.0], f.0);
                    if !wn.contains(&x) {
                        wn.push(x);
                    }
                }
                let kw = mem.iter().map(|f| f.1.watts).sum::<f64>().round() as i64;
                // today's app prefixes D.pre, which only Socapex sets (the others printed "NaN"): no prefix
                let id = cno.to_string();
                let ul = format!(
                    "{} {} ({} of {} used)",
                    if d.leg == "circuit" {
                        "circuits"
                    } else {
                        "legs"
                    },
                    used.join(", "),
                    used.len(),
                    d.n
                );
                let l3 = format!("{}, {} W", wn.join(", "), sep(kw));
                out.push([
                    mk(
                        &id,
                        &format!("1/2 {}", d.src),
                        "",
                        vec![cab_txt.clone(), ul.clone(), l3.clone()],
                        'p',
                        wi,
                        None,
                    ),
                    mk(
                        &id,
                        &format!("2/2 {}", d.end),
                        "",
                        vec![cab_txt.clone(), ul, l3],
                        'p',
                        wi,
                        None,
                    ),
                ]);
            }
            let tw = |e: El| tt(wi, e);
            if d.one {
                let g = pd
                    .filter(|pd| {
                        pd.get("type").and_then(|v| v.as_str()) == Some("house")
                            && pd.get("outl").and_then(|v| v.as_f64()).unwrap_or(0.0) > 0.0
                    })
                    .and_then(|pd| {
                        let o = pk
                            .and_then(|pk| pk.get("o"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("");
                        ds_outs(pd).into_iter().find(|x| x.key == o).map(|x| {
                            (x.j as f64 / pd.get("outl").and_then(|v| v.as_f64()).unwrap_or(1.0))
                                .ceil() as i64
                        })
                    })
                    .unwrap_or(0);
                out.push([
                    mk(
                        &lab,
                        &format!("1/2 {}", d.src),
                        "",
                        vec![
                            format!(
                                "Edison plug {lab}{}{}",
                                if g > 0 {
                                    format!(", house circuit {g}")
                                } else {
                                    String::new()
                                },
                                if ph.is_some() {
                                    format!(", {pdn} phase {pht}")
                                } else {
                                    String::new()
                                }
                            ),
                            format!("to {w2} {} ({})", tw(a), at(wi, a)),
                            format!("{info}, {v}"),
                        ],
                        'p',
                        wi,
                        ph.clone(),
                    ),
                    mk(
                        &lab,
                        &format!("2/2 {}", d.end),
                        "",
                        vec![
                            format!("{w2} {} POWER IN", tw(a)),
                            format!(
                                "from Edison plug {lab}{}",
                                if g > 0 {
                                    format!(" (house circuit {g})")
                                } else {
                                    String::new()
                                }
                            ),
                            info.clone(),
                        ],
                        'p',
                        wi,
                        ph.clone(),
                    ),
                ]);
            } else if want_leg {
                out.push([
                    mk(
                        &lab,
                        "1/2 SOURCE END",
                        "",
                        vec![
                            format!("{cab_txt}, {leg_txt}"),
                            format!("to {w2} {} ({})", tw(a), at(wi, a)),
                            format!("{info}, {v}"),
                        ],
                        'p',
                        wi,
                        ph.clone(),
                    ),
                    mk(
                        &lab,
                        "2/2 TILE END",
                        "",
                        vec![
                            format!("{w2} {} POWER IN", tw(a)),
                            format!("from {lab} ({cab_txt}, {leg_txt})"),
                            info.clone(),
                        ],
                        'p',
                        wi,
                        ph.clone(),
                    ),
                ]);
            }
            if jump {
                for i in 0..n.saturating_sub(1) {
                    let (x, y) = (ch[i], ch[i + 1]);
                    let id = format!("{lab}-{}", i + 1);
                    let l3 = format!("{w2}, {} {lab}", d.leg);
                    out.push([
                        mk(
                            &id,
                            "1/2 OUT END",
                            "",
                            vec![
                                format!("{} POWER OUT", tw(x)),
                                format!("to {} POWER IN", tw(y)),
                                l3.clone(),
                            ],
                            'p',
                            wi,
                            None,
                        ),
                        mk(
                            &id,
                            "2/2 IN END",
                            "",
                            vec![
                                format!("{} POWER IN", tw(y)),
                                format!("from {} POWER OUT", tw(x)),
                                l3,
                            ],
                            'p',
                            wi,
                            None,
                        ),
                    ]);
                }
            }
        }
    }
    let wi2 = LBLWAL.iter().position(|x| *x == p.get_s("lblWall"));
    let wall_on = wi2 == Some(1) || walls.len() > 1;
    out.into_iter()
        .map(|pr| {
            pr.map(|(mut x, ph)| {
                let wi = x.wall.i;
                let w = &walls[wi];
                let col = w
                    .get("shadeC")
                    .and_then(|v| v.as_str())
                    .filter(|c| !c.is_empty())
                    .unwrap_or("#3f8080");
                x.wall = LWall {
                    i: wi,
                    name: nm(w, wi),
                    col: col.into(),
                };
                x.wall_on = wall_on;
                x.tint = wi2 == Some(2) && wall_on;
                if x.kind == 'p' {
                    // power: the colour is the wall's tile shade, or the phase when the cable is patched
                    x.col = x.wall.col.clone();
                    x.ft = x.wall.name.clone();
                    x.fs = format!("W{}", wi + 1);
                    x.wall_on = false;
                    if let Some(ph) = ph.filter(|v| !v.is_empty()) {
                        x.col = PHCL[ph[0]].into();
                        x.ft = format!("PHASE {} · {}", ph_txt(&ph), x.wall.name);
                        x.fs = ph_txt(&ph);
                    }
                } else {
                    // data: the whole label is green (primary) or red (return)
                    let r = x.big.starts_with('R');
                    x.fill = true;
                    x.col = if r { "#e11d48" } else { "#22c55e" }.into();
                    x.ft = if r { "RETURN" } else { "PRIMARY" }.into();
                    x.fs = if r { "R" } else { "P" }.into();
                    x.tint = false;
                }
                x
            })
        })
        .collect()
}

/// labelList() over every canvas
pub fn label_list_all(p: &Project) -> Vec<[Label; 2]> {
    let mut q = p.clone();
    let mut o = vec![];
    for ci in 0..p.cvs.len() {
        q.ac = ci;
        o.extend(label_list(&q));
    }
    o
}

/// labelPages(): the cells of each page, with None for a blank (skipped) cell
pub fn label_pages(p: &Project, l: &[[Label; 2]]) -> Vec<Vec<Option<Label>>> {
    let g = lbl_geom(p);
    let per = (g.c * g.r).max(1);
    let mut cells: Vec<Option<Label>> = vec![];
    if !g.roll {
        for _ in 1..(p.get_f("lblSkip") as i64).max(1) {
            cells.push(None);
        }
    }
    let copies = (p.get_f("lblCopies") as usize).max(1);
    let keep = p.get_b("lblKeep");
    for pair in l {
        let grp: Vec<&Label> = pair
            .iter()
            .flat_map(|x| std::iter::repeat_n(x, copies))
            .collect();
        if !g.roll && keep && grp.len() <= g.c {
            let left = g.c - cells.len() % g.c;
            if left < grp.len() && left < g.c {
                cells.extend(std::iter::repeat_n(None, left));
            }
        }
        cells.extend(grp.into_iter().map(|x| Some(x.clone())));
    }
    cells.chunks(per).map(|c| c.to_vec()).collect()
}

pub fn lbl_rgb(c: &str) -> [u8; 3] {
    let h: String = c
        .trim_start_matches('#')
        .chars()
        .chain("000000".chars())
        .take(6)
        .collect();
    let n = u32::from_str_radix(&h, 16).unwrap_or(0);
    [(n >> 16) as u8, (n >> 8) as u8, n as u8]
}

/// lblInk(): black or white text on colour c
pub fn lbl_ink(c: &str) -> &'static str {
    let [r, g, b] = lbl_rgb(c);
    if 0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64 > 150.0 {
        "#000"
    } else {
        "#fff"
    }
}

/// lblTint(): a pale tint of c (as #rrggbb)
pub fn lbl_tint(c: &str) -> String {
    let v = lbl_rgb(c).map(|v| (v as f64 * 0.18 + 255.0 * 0.82).round() as u8);
    format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2])
}
