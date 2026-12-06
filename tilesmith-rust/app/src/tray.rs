//! The power tray under the viewport (trayUI() in today's app): every distro with its outputs, the cable on each output
//! with its circuits, phases and amps, and the cables not patched yet. Drag a cable onto an output, or click it and then
//! an output; × or a drop on Not patched unpatches it. Balance evens out the legs; Show / Hide folds it.
use crate::{TCard, TChip, TCirc, TSlot};
use serde_json::{Map, Value};
use std::rc::Rc;
use tilesmith_core::ds::{ds_outs, ds_phase, ds_state, patch_of, tray_preview, DsCable, DsState};
use tilesmith_core::power::{pd_on, power_plan, Plan, OUTK};
use tilesmith_core::Project;

const PHN: [&str; 3] = ["A", "B", "C"];
const PHC: [&str; 3] = ["#ffffff", "#f59e0b", "#3b82f6"];

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}
fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}
fn js(v: f64) -> String {
    tilesmith_core::info::js(v)
}

/// what the tray shows
pub struct Tray {
    pub on: bool,
    pub open: bool,
    pub flag: String,
    /// 0 every cable patched, 1 some not, 2 no cables
    pub flag_kind: i32,
    pub hint: String,
    pub cards: Vec<TCard>,
    pub un: Vec<TChip>,
}

fn model<T: Clone + 'static>(v: Vec<T>) -> slint::ModelRc<T> {
    Rc::new(slint::VecModel::from(v)).into()
}

fn chip(s: &Map<String, Value>, x: &DsState, plans: &[Plan], c: &DsCable) -> TChip {
    let pf = match nf(s, "pf") {
        v if v != 0.0 => v,
        _ => 1.0,
    };
    let amp = |r: &tilesmith_core::ds::DsRun| {
        r.dw / ((if r.v != 0.0 { r.v } else { nf(s, "pvolt") }) * pf)
    };
    let p = patch_of(s, &c.key);
    let ds: Vec<Map<String, Value>> = s
        .get("dists")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|d| d.as_object().cloned()).collect())
        .unwrap_or_default();
    let d = p
        .as_ref()
        .filter(|p| !p.d.is_empty())
        .and_then(|p| ds.iter().find(|d| sn(d, "id") == p.d));
    let amps: f64 = c.runs.iter().map(amp).sum::<f64>() + 0.0;
    let mut seen = vec![];
    let mut circs = vec![];
    for r in &c.runs {
        if seen.contains(&r.k) {
            continue;
        }
        seen.push(r.k);
        let ph = d.map(|d| ds_phase(d, c.kind, r.leg, p.as_ref().map(|p| p.r).unwrap_or(0)));
        let i: f64 = c.runs.iter().filter(|q| q.k == r.k).map(amp).sum::<f64>() + 0.0;
        let lbl = plans
            .get(c.cv)
            .map(|pl| pl.c_label(r.k))
            .unwrap_or_default();
        let pht = ph
            .as_ref()
            .map(|ph| format!(" {}", ph.iter().map(|&i| PHN[i]).collect::<String>()))
            .unwrap_or_default();
        circs.push(TCirc {
            label: format!("{lbl}{pht} {:.1}", i).into(),
            col: ph
                .as_ref()
                .map(|ph| crate::panel::hex(PHC[ph[0]]))
                .unwrap_or_default(),
            has_col: ph.is_some(),
        });
    }
    let _ = x;
    let rest = if circs.len() > 3 {
        circs.split_off(3)
    } else {
        vec![]
    };
    TChip {
        key: c.key.clone().into(),
        name: c.name.clone().into(),
        sub: format!("→ {} · {:.1} A", c.walls, amps).into(),
        circs: model(circs),
        circs2: model(rest),
    }
}

/// builds the tray; `pick` is the cable picked (or dragged), whose effect on each output is previewed
pub fn tray(p: &Project, pick: &str) -> Tray {
    let s0 = &p.s;
    if !pd_on(s0) {
        return Tray {
            on: false,
            open: false,
            flag: String::new(),
            flag_kind: 2,
            hint: String::new(),
            cards: vec![],
            un: vec![],
        };
    }
    let Some(x) = ds_state(p) else {
        return Tray {
            on: false,
            open: false,
            flag: String::new(),
            flag_kind: 2,
            hint: String::new(),
            cards: vec![],
            un: vec![],
        };
    };
    // the settings with the patch dsState() works out
    let mut s = s0.clone();
    s.insert("pcab".into(), Value::Object(x.pcab.clone()));
    let plans: Vec<Plan> = p
        .cvs
        .iter()
        .enumerate()
        .map(|(i, c)| power_plan(&s, &c.walls, i))
        .collect();
    let open = p.get_b("trayOpen");
    let patched = |c: &DsCable| patch_of(&s, &c.key).is_some_and(|q| !q.d.is_empty());
    let un: Vec<&DsCable> = x.cables.iter().filter(|c| !patched(c)).collect();
    let kinds: Vec<&str> = x.cables.iter().map(|c| c.kind).collect();
    let picked = x.cables.iter().find(|c| c.key == pick);
    let mut cards = vec![];
    for l in &x.load {
        let d = &l.d;
        let house = sn(d, "type") == "house";
        let mut sub = if house {
            format!("House power · {} V", js(nf(d, "cv")))
        } else {
            format!("{} A · {}", js(nf(d, "amps")), sn(d, "sys"))
        };
        if house {
            for (g, a) in &l.groups {
                sub += &format!(" · house circuit {g} {:.1} A", a);
            }
        } else {
            for (i, a) in l.legs.iter().enumerate() {
                sub += &format!(" · {} {:.1} A", PHN[i], a);
            }
        }
        let id = sn(d, "id");
        let slots: Vec<TSlot> = ds_outs(d)
            .into_iter()
            .filter(|o| kinds.contains(&o.kind))
            .map(|o| {
                let on = x
                    .cables
                    .iter()
                    .find(|c| patch_of(&s, &c.key).is_some_and(|q| q.d == id && q.o == o.key));
                TSlot {
                    id: format!("{id}|{}", o.key).into(),
                    name: o.name.clone().into(),
                    prev: picked
                        .map(|c| tray_preview(&s, c, d, &o))
                        .unwrap_or_default()
                        .into(),
                    has: on.is_some(),
                    chip: on.map(|c| chip(&s, &x, &plans, c)).unwrap_or_default(),
                }
            })
            .collect();
        let oth: Vec<String> = OUTK
            .iter()
            .filter(|k| !kinds.contains(&k.0) && nf(d, k.0) > 0.0)
            .map(|k| format!("{} × {}", js(nf(d, k.0)), k.1))
            .collect();
        let note = if !slots.is_empty() {
            String::new()
        } else if x.cables.is_empty() {
            "No cables yet: wire a wall in Engineering › Power › This wall.".into()
        } else {
            "No outputs for these cables: set them in Engineering › Power › Supply.".into()
        };
        cards.push(TCard {
            title: sn(d, "name").into(),
            sub: sub.into(),
            slots: model(slots),
            note: note.into(),
            other: if oth.is_empty() {
                "".into()
            } else {
                format!("Also {} (for other cable types)", oth.join(", ")).into()
            },
        });
    }
    let n = un.len();
    let (flag, flag_kind) = if n > 0 {
        (
            format!("{n} cable{} not patched", if n > 1 { "s" } else { "" }),
            1,
        )
    } else if !x.cables.is_empty() {
        ("✓ every cable patched".into(), 0)
    } else {
        ("No cables yet".into(), 2)
    };
    let hint = match picked {
        Some(c) => format!("Now click an output for {}", c.name),
        None => "Drag a cable onto an output (or click the cable, then the output).".into(),
    };
    Tray {
        on: true,
        open,
        flag,
        flag_kind,
        hint,
        cards,
        un: un.into_iter().map(|c| chip(&s, &x, &plans, c)).collect(),
    }
}

/// the tiles of the picked cable on the selected canvas, as a path in canvas pixels (trayHi)
pub fn hi_path(p: &Project, key: &str) -> String {
    let mut o = String::new();
    let Some((cv, cab)) = key
        .split_once(':')
        .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<i64>().ok()?)))
    else {
        return o;
    };
    if cv != p.ac || !pd_on(&p.s) {
        return o;
    }
    let c = p.canvas();
    let pl = power_plan(&p.s, &c.walls, p.ac);
    for (wi, runs) in pl.walls.iter().enumerate() {
        let w = &c.walls[wi];
        let wl = tilesmith_core::eng::W::of(w);
        let pc = tilesmith_core::eng::pieces(&wl);
        let (ox, oy) = (nf(w, "ox"), nf(w, "oy"));
        for ci in runs {
            if pl.c_cab(ci.k) != cab {
                continue;
            }
            for e in &ci.tiles {
                if let Some(q) = pc.of(*e) {
                    let (x, y, ww, hh) = (ox + q.x as f64, oy + q.y as f64, q.w as f64, q.h as f64);
                    o += &format!(
                        "M {x} {y} L {} {y} L {} {} L {x} {} Z ",
                        x + ww,
                        x + ww,
                        y + hh,
                        y + hh
                    );
                }
            }
        }
    }
    o
}

/// puts the tray into the window
pub fn show(ui: &crate::AppWindow, p: &Project, pick: &str) {
    use slint::ComponentHandle;
    let t = tray(p, pick);
    let g = ui.global::<crate::T>();
    g.set_on(t.on);
    g.set_open(t.open);
    g.set_flag(t.flag.into());
    g.set_flag_kind(t.flag_kind);
    g.set_hint(t.hint.into());
    g.set_pick(pick.into());
    g.set_cards(model(t.cards));
    g.set_un(model(t.un));
}
