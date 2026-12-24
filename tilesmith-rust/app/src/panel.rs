//! The left panel, described as a list of sections, sub-menus, settings, buttons and notes (build() and uiVis() in
//! today's app), and flattened into the rows the window shows. A setting carries its key; the window sends edits
//! back as (key, text) and button presses as (action, value), and lib.rs applies them.
use crate::{Act, Fld, Item};
use slint::{Image, ModelRc, SharedString, VecModel};
use std::collections::HashMap;
use std::rc::Rc;
use tilesmith_core::distro::{sup_volts, systems};
use tilesmith_core::power::{self, pd_on, pw_c, tpc_w, PFILL, PLOAD};
use tilesmith_core::wiring::{port_plan, proc_on, tpp, WFILL};
use tilesmith_core::{tables, Project};

/// modes the viewport can be in (clicks on tiles do something)
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Edit {
    #[default]
    None,
    Gone,
    Wire,
    PWire,
    Half,
    /// picking faulty tiles (Tile faults)
    Glk,
}

/// what the panel needs besides the project
#[derive(Default)]
pub struct Ui {
    /// open state of sections and sub-menus by id (missing = their default)
    pub open: HashMap<String, bool>,
    pub edit: Edit,
    pub msg: String,
    /// the receiving card file library on this computer
    pub rc: Vec<tilesmith_core::rc::RcFile>,
    /// your own tile models, the name being typed for one, and the Find a tile text
    pub ut: tilesmith_core::ut::Ut,
    pub ut_name: String,
    pub find: String,
    /// a line for the status bar after a setting changed
    pub note: Option<String>,
    /// draw the window with the graphics card (read at start, applies after a restart)
    pub gpu: bool,
    /// what the last click on a header closed, and when (a double-click opens them again)
    pub closed: Vec<String>,
    pub closed_at: Option<std::time::Instant>,
    /// the displays connected now, the canvas picked for each in the Output panel, and those taken over (display id,
    /// canvas)
    pub disp: Vec<crate::out::Disp>,
    pub disp_pick: HashMap<String, usize>,
    pub taken: Vec<(String, usize)>,
    /// NDI® and Spout / Syphon: the status line (text, is it a problem), and the graphics cards Spout can use
    pub ndi_msg: (String, bool),
    pub sh_msg: (String, bool),
    pub sh_gpus: Vec<String>,
    pub ndi_on: bool,
    pub sh_on: bool,
    /// the DVD screensaver's status line (corner hits, or the loop's numbers)
    pub dvd_msg: String,
    /// video export: its status line, and is one running
    pub vid_msg: String,
    pub vid_busy: bool,
}

enum N {
    Sec(&'static str, Vec<N>),
    /// id, title, wall-name marker, open by default, children
    Sub(String, String, String, bool, Vec<N>),
    Row(Vec<Fld>),
    Acts(Vec<Act>),
    List(Vec<Act>),
    Icons(Vec<Act>),
    Swatches(Vec<Act>),
    Note(String, i32),
    Info(String, String),
}

fn ss(s: &str) -> SharedString {
    s.into()
}

fn model<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(VecModel::from(v)))
}

/// 2073600 -> "2,073,600"
pub fn sep(n: i64) -> String {
    let s = n.abs().to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            o.push(',');
        }
        o.push(ch);
    }
    if n < 0 {
        format!("-{o}")
    } else {
        o
    }
}

/// a number as JavaScript prints it
pub fn js(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn fld(key: &str, label: &str, kind: i32) -> Fld {
    Fld {
        key: ss(key),
        label: ss(label),
        kind,
        ..Default::default()
    }
}

fn num(p: &Project, key: &str, label: &str) -> Fld {
    Fld {
        text: ss(&js(p.get_f(key))),
        ..fld(key, label, 0)
    }
}

fn num_v(key: &str, label: &str, v: f64) -> Fld {
    Fld {
        text: ss(&js(v)),
        ..fld(key, label, 0)
    }
}

fn wide(mut f: Fld) -> Fld {
    f.wide = true;
    f
}

/// a choice: (value, label) pairs
fn sel_v(key: &str, label: &str, cur: &str, opts: &[(String, String)]) -> Fld {
    let i = opts
        .iter()
        .position(|o| o.0 == cur)
        .map(|i| i as i32)
        .unwrap_or(-1);
    Fld {
        opts: model(opts.iter().map(|o| ss(&crate::lang::tr(&o.1))).collect()),
        vals: model(opts.iter().map(|o| ss(&o.0)).collect()),
        sel: i,
        text: ss(cur),
        ..fld(key, label, 1)
    }
}

fn sel(p: &Project, key: &str, label: &str, opts: &[&str]) -> Fld {
    let o: Vec<(String, String)> = opts
        .iter()
        .map(|s| (s.to_string(), s.to_string()))
        .collect();
    sel_v(key, label, &p.get_s(key), &o)
}

fn chk(p: &Project, key: &str, label: &str) -> Fld {
    Fld {
        on: p.get_b(key),
        ..wide(fld(key, label, 2))
    }
}

fn txt(p: &Project, key: &str, label: &str) -> Fld {
    Fld {
        text: ss(&p.get_s(key)),
        ..fld(key, label, 3)
    }
}

/// "#rrggbb" (or "#rgb") as a colour; grey when it is not one
pub fn hex(t: &str) -> slint::Color {
    let h = t.trim().trim_start_matches('#');
    let h: String = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect()
    } else {
        h.to_string()
    };
    match u32::from_str_radix(&h, 16) {
        Ok(v) if h.len() == 6 => {
            slint::Color::from_rgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8)
        }
        _ => slint::Color::from_rgb_u8(128, 128, 128),
    }
}

fn col(p: &Project, key: &str, label: &str) -> Fld {
    let t = p.get_s(key);
    Fld {
        col: hex(&t),
        text: ss(&t),
        ..fld(key, label, 4)
    }
}

fn rng(p: &Project, key: &str, label: &str, min: f64, max: f64, step: f64, show: String) -> Fld {
    Fld {
        num: p.get_f(key) as f32,
        min: min as f32,
        max: max as f32,
        step: step as f32,
        text: ss(&show),
        ..fld(key, label, 5)
    }
}

fn act(a: &str, label: &str, v: &str) -> Act {
    Act {
        a: ss(a),
        v: ss(v),
        label: ss(label),
        enabled: true,
        ..Default::default()
    }
}

fn act_on(a: &str, label: &str, v: &str, on: bool) -> Act {
    Act {
        on,
        ..act(a, label, v)
    }
}

fn off(mut a: Act, disabled: bool) -> Act {
    a.enabled = !disabled;
    a
}

fn note(t: impl Into<String>) -> N {
    N::Note(t.into(), 0)
}

fn sub(id: &str, title: &str, mark: &str, open: bool, kids: Vec<N>) -> N {
    N::Sub(id.into(), title.into(), mark.into(), open, kids)
}

use tilesmith_core::ut::PBR;

pub fn brand_of(k: &str) -> &'static str {
    PBR.iter()
        .find(|b| k.starts_with(&format!("{b} ")))
        .copied()
        .unwrap_or("Custom")
}

fn strs(k: &str) -> Vec<String> {
    tables()
        .get(k)
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// the 16 signal-flow choices: Linear row then Snake row, each start corner x first direction (SIG16)
pub fn sig16() -> Vec<(&'static str, &'static str, &'static str)> {
    let wp = [
        ("Top-left", "Horizontal"),
        ("Top-right", "Horizontal"),
        ("Bottom-left", "Horizontal"),
        ("Bottom-right", "Horizontal"),
        ("Top-left", "Vertical"),
        ("Top-right", "Vertical"),
        ("Bottom-left", "Vertical"),
        ("Bottom-right", "Vertical"),
    ];
    ["Linear", "Snake"]
        .iter()
        .flat_map(|m| wp.iter().map(move |(c, d)| (*m, *c, *d)))
        .collect()
}

/// the line under the pattern picker: "Snake from the top-left tile: rows first, left to right, ..."
fn flow_text(mode: &str, corner: &str, dir: &str) -> String {
    let vt = dir == "Vertical";
    let rt = corner.to_lowercase().contains("right");
    let bt = corner.to_lowercase().starts_with("bottom");
    let lin = mode == "Linear";
    format!(
        "{} from the {} tile: {} first, {}{}.",
        if lin { "Linear" } else { "Snake" },
        corner.to_lowercase(),
        if vt { "columns" } else { "rows" },
        if vt {
            if bt {
                "bottom to top"
            } else {
                "top to bottom"
            }
        } else if rt {
            "right to left"
        } else {
            "left to right"
        },
        if lin {
            ", every line in the same direction"
        } else {
            ", turning back at the end of each line"
        }
    )
}

const WFILLN: [&str; 5] = [
    "Each port gets a rectangle of tiles, sized to use as few ports as possible, and the pattern repeats inside every rectangle.",
    "Each port takes complete rows (complete columns when vertical). If a port cannot drive a whole line, the line is split evenly between ports.",
    "One path runs through the whole wall and is cut wherever a port is full, so a port can start partway along a line.",
    "Each port takes a horizontal band: complete rows across the whole wall, as many as it can drive, whichever way the pattern runs. If a port cannot drive a whole row, each row is split evenly between ports.",
    "Each port takes a vertical band: complete columns down the whole wall, as many as it can drive, whichever way the pattern runs. If a port cannot drive a whole column, each column is split evenly between ports.",
];
const PFILLN: [&str; 5] = [
    "Each circuit gets a rectangle of tiles, sized to use as few circuits as possible, and the pattern repeats inside every rectangle.",
    "Each circuit takes complete rows (complete columns when vertical). If a circuit cannot power a whole line, the line is split evenly between circuits.",
    "One power path runs through the whole wall and is cut wherever a circuit is full, so a circuit can start partway along a line.",
    "Each circuit takes a horizontal band: complete rows across the whole wall, as many as it can power, whichever way the pattern runs. If a circuit cannot power a whole row, each row is split evenly between circuits.",
    "Each circuit takes a vertical band: complete columns down the whole wall, as many as it can power, whichever way the pattern runs. If a circuit cannot power a whole column, each column is split evenly between circuits.",
];

fn is_img_pat(p: &str) -> bool {
    p == "SMPTEbars"
        || p == "custom"
        || p.starts_with("disguise test pattern")
        || p.starts_with("branded test pattern")
}

/// the whole panel for the project as it is now
fn tree(p: &Project, ui: &Ui, icons: &Icons) -> Vec<N> {
    let c = p.canvas();
    let w = p.wall();
    let wn = w
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let pat = p.get_s("pat");
    let s = &p.s;
    let mut out = vec![];

    // ---------- Canvases
    let mut cv = vec![];
    cv.push(N::List(
        p.cvs
            .iter()
            .enumerate()
            .map(|(i, x)| Act {
                sub: ss(&format!(
                    "{}×{}{}",
                    x.cw,
                    x.ch,
                    if i == p.ac && p.cvs.len() > 1 {
                        " · selected"
                    } else {
                        ""
                    }
                )),
                ..act_on("cvsel", &x.name, &i.to_string(), i == p.ac)
            })
            .collect(),
    ));
    cv.push(N::Acts(vec![
        act("cvadd", "Add canvas", ""),
        off(act("cvdup", "Duplicate canvas", ""), false),
        off(act("cvdel", "Remove selected canvas", ""), p.cvs.len() < 2),
    ]));
    cv.push(N::Row(vec![wide(Fld {
        text: ss(&c.name),
        ..fld("cvName", "Canvas name", 3)
    })]));
    cv.push(note("Each canvas is its own output (its own NDI®, Spout / Syphon source, PNG, PDF raster page and video). Click a canvas in the viewport or its name here to select it."));
    cv.push(N::Row(vec![
        num(p, "cw", "Width px"),
        num(p, "ch", "Height px"),
    ]));
    let mut res: Vec<Act> = tilesmith_core::actions::RES
        .iter()
        .map(|r| act("res", r.0, r.0))
        .collect();
    res.push(act("match", "Fit canvas to walls", ""));
    cv.push(N::Acts(res));
    // LED walls
    let mut lw = vec![N::List(
        c.walls
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let pc = tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(x));
                let g = |k: &str| x.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
                let gs = |k: &str| x.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let extra: Vec<String> = [
                    if pc.nh > 0 {
                        format!("{} half", pc.nh)
                    } else {
                        String::new()
                    },
                    if pc.ng > 0 {
                        format!("{} removed", pc.ng)
                    } else {
                        String::new()
                    },
                ]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect();
                let size = if pc.lay || pc.ng > 0 {
                    format!("{}×{} grid, {} tiles", g("cols"), g("rows"), pc.list.len())
                } else {
                    format!("{}×{} tiles", g("cols"), g("rows"))
                };
                let t = format!(
                    "{}{}, {}×{} px at {}, {}. Pattern: {}. Starts {}, {}.",
                    size,
                    if extra.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", extra.join(", "))
                    },
                    pc.bw,
                    pc.bh,
                    g("ox"),
                    g("oy"),
                    gs("pat"),
                    gs("corner").to_lowercase(),
                    gs("dir").to_lowercase()
                );
                let name = gs("name");
                Act {
                    sub: ss(&t),
                    ..act_on(
                        "wsel",
                        if name.is_empty() { "Wall" } else { &name },
                        &i.to_string(),
                        i == c.cur,
                    )
                }
            })
            .collect(),
    )];
    lw.push(N::Acts(vec![
        act("wadd", "Add wall", ""),
        act("wdup", "Duplicate", ""),
        off(act("wdel", "Remove", ""), c.walls.len() < 2),
    ]));
    lw.push(N::Row(vec![wide(txt(p, "name", "Wall name"))]));
    lw.push(note("The build start corner, direction and mode are under Animation Options › LED build. Settings marked with the wall's name edit the selected wall. Click a wall here, or click or drag it in the viewport, to select it."));
    cv.push(sub("walls", "LED walls", "", true, lw));
    // Tile model
    let preset = p.get_s("preset");
    let br = brand_of(&preset);
    let brands: Vec<(String, String)> = PBR
        .iter()
        .chain(["Custom"].iter())
        .map(|b| (b.to_string(), b.to_string()))
        .collect();
    let models: Vec<(String, String)> = if br == "Custom" {
        let mut u: Vec<&String> = ui.ut.iter().map(|x| &x.0).collect();
        u.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
        std::iter::once("Custom".to_string())
            .chain(u.into_iter().cloned())
            .map(|k| (k.clone(), k))
            .collect()
    } else {
        tables()
            .model_names()
            .into_iter()
            .filter(|k| brand_of(k) == br)
            .map(|k| (k.to_string(), k.to_string()))
            .collect()
    };
    let mut tm = vec![N::Row(vec![wide(Fld {
        text: ss(&ui.find),
        ..fld("tFind", "Find a tile", 3)
    })])];
    if !ui.find.trim().is_empty() {
        let f = tilesmith_core::ut::find(&ui.ut, &ui.find, 8);
        if f.is_empty() {
            tm.push(note("No tile matches. Type part of a name, e.g. AR3.9"));
        } else {
            tm.push(N::List(
                f.into_iter()
                    .map(|(k, d)| Act {
                        sub: ss(&d),
                        ..act("tfpick", &k, &k)
                    })
                    .collect(),
            ));
        }
    }
    tm.push(N::Row(vec![wide(sel_v("brand", "Brand", br, &brands))]));
    tm.push(N::Row(vec![wide(sel_v(
        "preset", "Model", &preset, &models,
    ))]));
    if br == "Custom" {
        let mine = tilesmith_core::ut::get(&ui.ut, &preset).is_some();
        let nm = if !ui.ut_name.is_empty() {
            ui.ut_name.clone()
        } else if mine {
            preset.clone()
        } else {
            String::new()
        };
        tm.push(N::Row(vec![wide(Fld {
            text: ss(&nm),
            ..fld("utName", "Tile name", 3)
        })]));
        let mut a = vec![act("utsave", "Save name", "")];
        if mine {
            a.push(act("utdel", "Delete", ""));
        }
        tm.push(N::Acts(a));
        tm.push(note("Your own tiles. Open Tile details to change one; every change is saved to it. It stays in this app for future use and is stored inside any project you save."));
    }
    let pitch = p.get_f("pitch");
    let td = vec![
        N::Row(vec![num(p, "tw", "Tile px W"), num(p, "th", "Tile px H")]),
        N::Row(vec![num(p, "pitch", "Pitch mm"), Fld { text: ss(&format!("{} px/m²", sep((1e6 / (pitch * pitch)).round() as i64))), ..fld("", "Density", 6) }]),
        N::Row(vec![num(p, "wmm", "Width mm"), num(p, "hmm", "Height mm")]),
        N::Row(vec![num(p, "dmm", "Depth mm"), num(p, "kg", "Weight kg")]),
        N::Row(vec![num(p, "wmax", "Max watts"), Fld { text: ss(&format!("{} W", (p.get_f("wmax") * 0.4).round())), ..fld("", "Typical (40%)", 6) }]),
        note("Changing any detail saves the tile as your own model under Custom, kept in this app and in every project that uses it."),
    ];
    let mut td = td;
    td.extend(rc_rows(p, ui, &preset));
    tm.push(sub("tiledet", "Tile details", "", false, td));
    cv.push(sub("tile", "Tile model", &wn, false, tm));
    // Size
    let pc = tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(w));
    let mut sz = vec![
        N::Row(vec![num(p, "cols", "Columns"), num(p, "rows", "Rows")]),
        N::Acts(
            ["4x3", "6x4", "8x5", "10x6", "16x9"]
                .iter()
                .map(|k| act("arr", &k.replace('x', "×"), k))
                .collect(),
        ),
    ];
    sz.push(note(
        "Remove tiles to build a wall that is not a rectangle. Click Remove tiles, then click tiles in the viewport to take them out or put them back. Drag to do the same to every tile you cross.",
    ));
    sz.push(N::Acts(vec![
        act_on(
            "gedit",
            if ui.edit == Edit::Gone {
                "Stop removing"
            } else {
                "Remove tiles"
            },
            "",
            ui.edit == Edit::Gone,
        ),
        act("gclr", "Restore all tiles", ""),
    ]));
    sz.push(N::Note(
        if pc.lay {
            format!("{} tiles on the half-tile layout.", pc.list.len())
        } else if pc.ng > 0 {
            format!(
                "{} tile{} removed; {} left.",
                pc.ng,
                if pc.ng > 1 { "s" } else { "" },
                pc.list.len()
            )
        } else {
            "All tiles in place.".into()
        },
        3,
    ));
    if let Some(h) = tables().get("HALF").get(&preset).and_then(|v| v.as_array()) {
        let hn = h.first().and_then(|v| v.as_str()).unwrap_or("");
        let dims = tables()
            .model(hn)
            .map(|q| {
                format!(
                    ", {}×{} mm, {}×{} px",
                    js(q.wmm),
                    js(q.hmm),
                    js(q.pxw),
                    js(q.pxh)
                )
            })
            .unwrap_or_default();
        let roe = preset.starts_with("ROE ");
        sz.push(N::Info("Half tiles".into(), String::new()));
        sz.push(note(format!(
            "This model also comes as a half tile ({hn}{dims}). The two Convert buttons turn the whole bottom or top row of tiles into half tiles (press again to restore full tiles). For anything else click Mark half tiles, then click in the viewport: click a half of a full tile to keep just that half; click an empty half to put a half tile there; click the line between two half tiles to join them into a full tile{}; click a half tile to take it out. Drag to repeat the first click's action across tiles.",
            if roe { " (side by side joins it on its side, for ROE frames)" } else { "" }
        )));
        let mut ha = vec![];
        for (a, sd) in [("hrowb", "bottom"), ("hrowt", "top")] {
            if let Some(st) = p.half_row_state(sd) {
                ha.push(act(
                    a,
                    &if st {
                        format!("Restore {sd} row to full tiles")
                    } else {
                        format!("Convert {sd} row to half tiles")
                    },
                    "",
                ));
            }
        }
        ha.push(act_on(
            "hedit",
            if ui.edit == Edit::Half {
                "Stop marking"
            } else {
                "Mark half tiles"
            },
            "",
            ui.edit == Edit::Half,
        ));
        ha.push(act("hclr", "Clear half tiles", ""));
        sz.push(N::Acts(ha));
    }
    cv.push(sub("size", "Size of LED Wall", &wn, false, sz));
    // Position
    cv.push(sub(
        "pos",
        "Wall position",
        &wn,
        false,
        vec![
            N::Row(vec![num(p, "ox", "Offset X"), num(p, "oy", "Offset Y")]),
            N::Acts(vec![act("al", "Top-Left (0, 0)", "tl"), act("al", "Center Both", "c"), act("al", "Top-Center", "tc"), act("al", "Bottom-Left", "bl"), act("al", "Bottom-Center", "bc")]),
            note("Drag a wall in the viewport to place it. It snaps to the canvas edges and to other walls, keeping a 2 px gap between walls. Hold Alt while dragging to place it freely. Drag empty space to pan."),
        ],
    ));
    // Test pattern
    let pats: Vec<&str> = tables().patterns();
    let mut tp = vec![N::Row(vec![wide(sel(p, "pat", "Test pattern", &pats))])];
    if pat == "tileshade" || pat == "tileshade-clean" {
        tp.push(N::Row(vec![wide(col(p, "shadeC", "Tile-shade color"))]));
    }
    tp.push(N::Row(vec![chk(
        p,
        "tpos",
        "Tile position arrows (↑ rows counted from the bottom, → columns from the left)",
    )]));
    tp.push(N::Row(vec![sel(
        p,
        "pdir",
        "Scroll",
        &[
            "none",
            "diagonal ↘",
            "diagonal ↗",
            "horizontal →",
            "vertical ↓",
        ],
    )]));
    if is_img_pat(&pat) {
        tp.push(N::Row(vec![wide(sel(
            p,
            "pfit",
            "Image fit",
            &strs("PFIT").iter().map(|s| s.as_str()).collect::<Vec<_>>(),
        ))]));
    }
    tp.push(N::Row(vec![rng(
        p,
        "pspd",
        "Scroll speed",
        0.0,
        3.0,
        0.25,
        js(p.get_f("pspd")),
    )]));
    tp.push(N::Acts(vec![act(
        "pf",
        "Upload test pattern (PNG/JPG)…",
        "",
    )]));
    if pat.starts_with("branded test pattern") {
        tp.push(N::Row(vec![wide(sel(
            p,
            "boxMode",
            "Center box",
            &["Nothing", "Text", "Logo"],
        ))]));
        match p.get_s("boxMode").as_str() {
            "Text" => tp.push(N::Row(vec![
                txt(p, "boxText", "Box text"),
                col(p, "boxCol", "Text color"),
            ])),
            "Logo" => tp.push(N::Acts(vec![act("bxf", "Upload logo (PNG/JPG)…", "")])),
            _ => {}
        }
    }
    cv.push(sub("pat", "Test pattern", &wn, false, tp));
    // Borders
    cv.push(sub(
        "borders",
        "Tile borders & overlays",
        "",
        false,
        vec![
            N::Row(vec![
                col(p, "bc", "Border color"),
                rng(p, "bt", "Thickness", 1.0, 8.0, 1.0, js(p.get_f("bt"))),
            ]),
            N::Swatches(
                [
                    "#00e5ff", "#00e676", "#ffe600", "#ffffff", "#ff2bd6", "#ff7a00",
                ]
                .iter()
                .map(|c| Act {
                    col: hex(c),
                    ..act("sw", c, c)
                })
                .collect(),
            ),
            N::Row(vec![chk(p, "ids", "Tile IDs")]),
            N::Row(vec![chk(p, "addr", "Pixel address ranges")]),
            N::Row(vec![chk(p, "mm", "Millimeter marks")]),
        ],
    ));
    out.push(N::Sec("Canvases", cv));

    // ---------- Engineering
    let mut en = vec![];
    let on = proc_on(s);
    let pname = p.get_s("proc");
    let mut procs: Vec<(String, String)> = vec![];
    if let Some(o) = tables().get("PROC").as_object() {
        for (k, v) in o {
            let label = match v.get("brand").and_then(|b| b.as_str()) {
                Some(b) if !k.starts_with(b) => format!("{b} · {k}"),
                _ => k.clone(),
            };
            procs.push((k.clone(), label));
        }
    }
    let mut lp = vec![N::Row(vec![wide(sel_v(
        "proc",
        "Processor",
        &pname,
        &procs,
    ))])];
    let m = tables().get("PROC").get(&pname).cloned();
    if on {
        let fps: Vec<String> = [
            "24", "25", "30", "48", "50", "60", "100", "120", "144", "240",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        lp.push(N::Row(vec![
            sel(
                p,
                "fps",
                "Frame rate (Hz)",
                &fps.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            ),
            sel(p, "bpc", "Bit depth", &["8", "10", "12"]),
        ]));
        lp.push(N::Row(vec![
            num(p, "ppx", "Pixels per port"),
            num(p, "pports", "Ports per processor / card"),
        ]));
        if m.as_ref()
            .and_then(|m| m.get("sc"))
            .and_then(|v| v.as_str())
            == Some("brompton")
        {
            lp.push(N::Row(vec![chk(
                p,
                "ull",
                "Ultra Low Latency (halves port capacity)",
            )]));
        }
        lp.push(N::Acts(vec![act("pspec", "Reset to spec", "")]));
        // Redundancy
        lp.push(N::Info("Redundancy".into(), String::new()));
        lp.push(note("For the selected LED wall: where its backup lines (R#, from the last tile of each run) go. Full and Backup processor send them to a backup processor with the same port numbers; Full also gives them their own route (a second fibre trunk on fibre walls)."));
        let red: Vec<(String, String)> = [
            ("Full", "Full (backup processor, own route)"),
            ("Backup processor", "Backup processor (same port numbers)"),
            ("Loop", "Loop (spare ports, same processor)"),
            ("Spare processor", "Spare processor on the truck"),
            ("None", "None"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        lp.push(N::Row(vec![wide(sel_v(
            "wred",
            "Redundancy for this wall",
            &p.get_s("wred"),
            &red,
        ))]));
        lp.push(N::Row(vec![num(p, "wpri", "Priority (1 = covered first)")]));
        lp.push(N::Row(vec![chk(
            p,
            "rlink",
            "Backup processors need a link / sync cable",
        )]));
        lp.push(N::Row(vec![chk(
            p,
            "gOn",
            "Limit to the gear on hand (when gear fails or the order comes in short)",
        )]));
        if p.get_b("gOn") {
            lp.push(N::Row(vec![
                num(p, "gProc", "Processors on hand"),
                num(p, "gTr", "Fibre trunks on hand"),
            ]));
            lp.push(N::Row(vec![num(p, "gBox", "Breakout boxes on hand")]));
        }
        let plan = port_plan(s, &c.walls);
        if plan.iter().any(|a| !a.is_empty()) {
            lp.push(N::Row(vec![chk(
                p,
                "showData",
                "Show data paths (P# to R#)",
            )]));
        }
        if let Some(m) = &m {
            let g = |k: &str| m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let spec = m
                .as_object()
                .map(|o| {
                    tilesmith_core::edit::spec_px(o, p.get_f("bpc"), p.get_f("fps"), p.get_b("ull"))
                })
                .unwrap_or(0);
            let mut t = m
                .get("note")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if g("px") > 0.0 {
                t += &format!(
                    " Spec {} px per port at {} Hz {}-bit; current settings give {}.",
                    sep(g("px") as i64),
                    js(g("hz")),
                    js(g("bpc")),
                    sep(spec)
                );
            }
            if p.get_f("ppx") as i64 != spec {
                t += " Pixels per port has been edited.";
            }
            lp.push(note(t));
        }
        // processor config (experimental)
        let (bt, nt) = tilesmith_core::proccfg::cfg_text(p);
        lp.push(N::Note(
            "⚠ EXPERIMENTAL. Check every setting on the processor before the show.".into(),
            2,
        ));
        lp.push(note(nt));
        lp.push(N::Acts(vec![act("pcfg", bt, "")]));
        // Data wiring
        let wm = p.get_s("wmode");
        let mut dw = vec![N::Row(vec![wide(sel(
            p,
            "wmode",
            "Pattern",
            &["None", "Snake", "Linear", "Manual"],
        ))])];
        if wm == "Snake" || wm == "Linear" {
            dw.push(note("Data flow: pick the start corner and direction (the same 8 choices as NovaLCT). Green is the first tile, red the last."));
            dw.push(N::Icons(
                sig16()
                    .iter()
                    .enumerate()
                    .map(|(i, (mm, cc, dd))| Act {
                        img: icons.get(i),
                        ..act_on(
                            "wpat",
                            "",
                            &i.to_string(),
                            wm == *mm && p.get_s("wcorner") == *cc && p.get_s("wdir") == *dd,
                        )
                    })
                    .collect(),
            ));
            dw.push(N::Note(
                flow_text(&wm, &p.get_s("wcorner"), &p.get_s("wdir")),
                3,
            ));
            dw.push(N::Row(vec![wide(sel(
                p,
                "wfill",
                "Data wiring preference",
                &WFILL,
            ))]));
            dw.push(note(
                WFILLN[WFILL
                    .iter()
                    .position(|f| *f == p.get_s("wfill"))
                    .unwrap_or(0)],
            ));
        }
        if wm == "Manual" {
            dw.push(note("Click Wire tiles, then click tiles or drag across them in the viewport, in data order. Drag back over a tile to take it off. A port stops accepting tiles when it is full."));
            dw.push(N::Acts(vec![
                act_on(
                    "wedit",
                    if ui.edit == Edit::Wire {
                        "Stop wiring"
                    } else {
                        "Wire tiles"
                    },
                    "",
                    ui.edit == Edit::Wire,
                ),
                act("wnew", "New port", ""),
                act("wundo", "Undo", ""),
                act("wclr", "Clear", ""),
            ]));
        }
        // wstat
        let wl = tilesmith_core::eng::W::of(w);
        let t = tpp(s, &wl);
        let mine = plan.get(c.cur).cloned().unwrap_or_default();
        let wired: usize = mine.iter().map(|x| x.tiles.len()).sum();
        let mut st = if t < 1 {
            "One tile has more pixels than a port can drive at these settings. Check pixels per port.".to_string()
        } else {
            format!("Each port drives up to {t} tiles of this model.")
        };
        let mut bad = t < 1;
        if wm != "None" {
            st += "\n";
            st += &if mine.is_empty() {
                "No ports wired yet.".into()
            } else {
                mine.iter()
                    .map(|x| {
                        let r = if x.tiles.len() > 1 {
                            format!("P{}→R{}", x.p, x.p)
                        } else {
                            format!("P{}/R{}", x.p, x.p)
                        };
                        let f = if x.half {
                            format!(
                                "{}k/{}k px",
                                (x.px as f64 / 1000.0).round(),
                                (p.get_f("ppx") / 1000.0).round()
                            )
                        } else {
                            format!("{}/{}", x.tiles.len(), t)
                        };
                        format!("{r}: {f}{}", if x.over { " over capacity" } else { "" })
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if wired < pc.list.len() {
                st += &format!(" {} tiles not wired.", pc.list.len() - wired);
                bad = true;
            } else {
                st += " All tiles wired.";
            }
        }
        dw.push(N::Note(st, if bad { 2 } else { 3 }));
        if !ui.msg.is_empty() && ui.edit == Edit::Wire {
            dw.push(N::Note(ui.msg.clone(), 2));
        }
        lp.push(sub("wiring", "Data wiring", &wn, true, dw));
    } else {
        lp.push(note(
            "Pick a processor to see tiles per port and plan data wiring.",
        ));
    }
    en.push(sub("proc", "LED processor", "", true, lp));
    // Cabinet IDs
    let cid_n: usize = tilesmith_core::wiring::cab_ids(s, &c.walls)
        .iter()
        .map(|v| v.len())
        .sum();
    en.push(sub(
        "cid",
        "Cabinet IDs",
        "",
        false,
        vec![
            note("Every tile gets an ID from the data wiring: the processor, the port on it and the tile's place on that port's cable. Show them on the wall with the cabinet IDs test pattern, or save a sheet to print."),
            N::Row(vec![wide(sel(p, "cidFmt", "ID style", &strs("CIDFMT").iter().map(|s| s.as_str()).collect::<Vec<_>>()))]),
            N::Row(vec![chk(p, "cidStk", "Add a sticker for every tile (uses the label sheet from Label printing options)")]),
            N::Note(if cid_n > 0 { format!("{cid_n} tiles have a cabinet ID.") } else { "Wire the data first: the tiles get their IDs from the data wiring.".into() }, if cid_n > 0 { 0 } else { 1 }),
            N::Acts(vec![off(act("cidShow", "Show on this wall", ""), cid_n == 0), off(act("cidPdf", "Save cabinet ID sheet", ""), cid_n == 0)]),
        ],
    ));
    // Power
    let pon = pd_on(s);
    let mut pw = vec![];
    if !pon {
        pw.push(note("Add a distro or house power below to plan power: where it comes from, the circuits, and how each wall is wired."));
    }
    let mut sup = vec![note("Where the power comes from. Each distro or house power sets the voltage and breaker of the circuits it feeds.")];
    let dists = s
        .get("dists")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let dsx = tilesmith_core::ds::ds_state(p);
    for (i, d) in dists.iter().enumerate() {
        let Some(d) = d.as_object() else { continue };
        let k = |f: &str| format!("dist:{i}:{f}");
        let g = |f: &str| {
            d.get(f)
                .map(|v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    v => v.to_string(),
                })
                .unwrap_or_default()
        };
        let gf = |f: &str| d.get(f).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let house = g("type") == "house";
        let vs: Vec<(String, String)> = sup_volts(d)
            .iter()
            .map(|v| (v.to_string(), format!("{v} V")))
            .collect();
        let fed: Vec<String> = c
            .walls
            .iter()
            .filter(|w| power::pw_sup(s, w).and_then(|x| x.get("id")) == d.get("id"))
            .map(|w| {
                w.get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Wall")
                    .to_string()
            })
            .collect();
        let mut card = vec![N::Row(vec![wide(Fld {
            text: ss(&g("name")),
            ..fld(
                &k("name"),
                if house {
                    "House power name"
                } else {
                    "Distro name"
                },
                3,
            )
        })])];
        if house {
            card.push(N::Row(vec![
                sel_v(&k("cv"), "Circuit voltage", &g("cv"), &vs),
                num_v(&k("cb"), "Outlet rating (A)", gf("cb")),
            ]));
            card.push(N::Row(vec![
                num_v(&k("edison"), "Outlets you can use", gf("edison")),
                num_v(&k("hb"), "House circuit breaker (A)", gf("hb")),
            ]));
            card.push(N::Row(vec![wide(num_v(
                &k("outl"),
                "Outlets on one house circuit (0 = do not check)",
                gf("outl"),
            ))]));
        } else {
            let sy: Vec<(String, String)> = systems().into_iter().map(|x| (x.clone(), x)).collect();
            card.push(N::Row(vec![wide(sel_v(
                &k("sys"),
                "System",
                &g("sys"),
                &sy,
            ))]));
            card.push(N::Row(vec![
                num_v(&k("amps"), "Rating per leg (A)", gf("amps")),
                sel_v(&k("cv"), "Circuit voltage", &g("cv"), &vs),
            ]));
            card.push(N::Row(vec![
                num_v(&k("cb"), "Circuit breaker (A)", gf("cb")),
                Fld {
                    text: ss(&g("map")),
                    ..fld(&k("map"), "Socapex leg map", 3)
                },
            ]));
            card.push(N::Row(vec![
                num_v(&k("soca"), "Socapex outputs", gf("soca")),
                num_v(&k("l2130"), "L21-30 outputs", gf("l2130")),
            ]));
            card.push(N::Row(vec![
                num_v(&k("l1430"), "L14-30 outputs", gf("l1430")),
                num_v(&k("edison"), "Edison outputs", gf("edison")),
            ]));
        }
        card.push(note(if fed.is_empty() {
            "No wall on this canvas is fed from it yet (set Fed from in This wall).".to_string()
        } else {
            format!("Feeds {}", fed.join(", "))
        }));
        // the live load (the bars under each supply in today's app)
        if let Some(l) = dsx
            .as_ref()
            .and_then(|x| x.load.iter().find(|l| l.d.get("id") == d.get("id")))
        {
            let a1 = |a: f64| format!("{:.1} A", a);
            let mut t: Vec<String> = vec![];
            if house {
                if gf("outl") > 0.0 {
                    t.extend(l.groups.iter().map(|(g, a)| {
                        format!(
                            "H{g} {}{}",
                            a1(*a),
                            if *a > l.lim + 1e-6 { " (over)" } else { "" }
                        )
                    }));
                }
                t.push(format!(
                    "{} outlet{} used",
                    l.cab.len(),
                    if l.cab.len() == 1 { "" } else { "s" }
                ));
            } else {
                t.extend(l.legs.iter().enumerate().map(|(i, a)| {
                    format!(
                        "{} {}{}",
                        ["A", "B", "C"][i],
                        a1(*a),
                        if *a > l.lim + 1e-6 { " (over)" } else { "" }
                    )
                }));
                if l.ph > 1 {
                    t.push(format!("Imbalance {}%", (l.imb * 100.0).round()));
                }
                t.push(format!(
                    "{} cable{}",
                    l.cab.len(),
                    if l.cab.len() == 1 { "" } else { "s" }
                ));
            }
            card.push(N::Note(t.join(" · "), if l.over > 0 { 2 } else { 3 }));
        }
        if house {
            card.push(N::Acts(vec![act("drm", "Remove", &i.to_string())]));
        } else {
            card.push(N::Acts(vec![
                act("bal", "Balance", &g("id")),
                act("drm", "Remove distro", &i.to_string()),
            ]));
        }
        sup.push(sub(&format!("dist{i}"), &g("name"), "", true, card));
    }
    pw.push(sub("supply", "Supply", "", true, sup));
    pw.push(N::Acts(vec![
        act("dadd", "+ Add distro", ""),
        act("hadd", "+ Add house power", ""),
    ]));
    if pon {
        let pl = p.get_s("pload");
        let mut load = vec![
            note("How much the tiles draw."),
            N::Row(vec![wide(sel(p, "pload", "Design load", &PLOAD))]),
        ];
        if pl == PLOAD[1] {
            load.push(N::Row(vec![num(p, "ptyp", "Typical (% of max)")]));
        }
        if pl == PLOAD[2] {
            load.push(N::Row(vec![num(p, "pmeas", "Measured W per tile")]));
        }
        load.push(N::Row(vec![num(p, "pf", "Power factor (W ÷ VA)")]));
        load.push(N::Row(vec![chk(
            p,
            "derate",
            "Load circuits to 80% (continuous load)",
        )]));
        load.push(note(if pl == PLOAD[0] {
            "Distro and leg loads use each tile's max watts."
        } else {
            "Distro and leg loads use this design load. Circuits are still checked at max watts, so a full-white test cannot trip a breaker."
        }));
        pw.push(sub("load", "Load", "", false, load));
        // This wall
        let feeds: Vec<(String, String)> = dists
            .iter()
            .filter_map(|d| {
                Some((
                    d.get("id")?.as_str()?.to_string(),
                    d.get("name")?.as_str()?.to_string(),
                ))
            })
            .collect();
        let cur_feed = power::pw_sup(s, w)
            .and_then(|d| d.get("id"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let ks = power::sup_kinds(power::pw_sup(s, w));
        let cables: Vec<(String, String)> = power::OUTK
            .iter()
            .filter(|k| ks.is_empty() || ks.contains(&k.0))
            .map(|k| (k.2.to_string(), k.2.to_string()))
            .collect();
        let pc_ = pw_c(s, w);
        let mut tw_ = vec![N::Row(vec![
            sel_v("pfeed", "Fed from", &cur_feed, &feeds),
            sel_v(
                "pdt",
                "Cable",
                power::OUTK
                    .iter()
                    .find(|k| k.0 == pc_.kind)
                    .map(|k| k.2)
                    .unwrap_or(""),
                &cables,
            ),
        ])];
        let wl = tilesmith_core::eng::W::of(w);
        let t0 = (pc_.cw / wl.wmax.max(1.0)).floor() as i64;
        tw_.push(note(format!(
            "One {} V {} A circuit{} supplies {} W, enough for {} tile{} of {} at {} W max each.",
            js(pc_.v),
            js(pc_.a),
            if p.get_b("derate") {
                " loaded to 80%"
            } else {
                ""
            },
            sep(pc_.cw.round() as i64),
            t0,
            if t0 == 1 { "" } else { "s" },
            wl.preset,
            js(wl.wmax)
        )));
        let pm = p.get_s("pmode");
        tw_.push(N::Row(vec![
            sel(
                p,
                "pmode",
                "Pattern",
                &["None", "Snake", "Linear", "Manual"],
            ),
            num(p, "plink", "Power link limit (tiles per circuit, 0 = none)"),
        ]));
        tw_.push(N::Row(vec![chk(
            p,
            "pown",
            "Start this wall on its own cable (walls too far apart to share a power run)",
        )]));
        tw_.push(N::Row(vec![wide(num(
            p,
            "pcabs",
            "Cables run to this wall (0 = as many as it needs)",
        ))]));
        tw_.extend(pcab_cards(p, ui, dsx.as_ref()));
        if pm == "Snake" || pm == "Linear" {
            tw_.push(note("Power flow: pick the start corner and direction. Green is the first tile, red the last."));
            tw_.push(N::Icons(
                sig16()
                    .iter()
                    .enumerate()
                    .map(|(i, (mm, cc, dd))| Act {
                        img: icons.get(i),
                        ..act_on(
                            "ppat",
                            "",
                            &i.to_string(),
                            pm == *mm && p.get_s("pcorner") == *cc && p.get_s("pwdir") == *dd,
                        )
                    })
                    .collect(),
            ));
            tw_.push(N::Note(
                flow_text(&pm, &p.get_s("pcorner"), &p.get_s("pwdir")),
                3,
            ));
            tw_.push(N::Row(vec![wide(sel(
                p,
                "pfill",
                "Wiring preference",
                &PFILL,
            ))]));
            tw_.push(note(
                PFILLN[PFILL
                    .iter()
                    .position(|f| *f == p.get_s("pfill"))
                    .unwrap_or(0)],
            ));
        }
        if pm == "Manual" {
            tw_.push(note(
                "Click Wire tiles, then click tiles or drag across them in the viewport, in power-link order. Drag back over a tile to take it off. A circuit stops accepting tiles when it is full.",
            ));
            tw_.push(N::Acts(vec![
                act_on(
                    "pedit",
                    if ui.edit == Edit::PWire {
                        "Stop wiring"
                    } else {
                        "Wire tiles"
                    },
                    "",
                    ui.edit == Edit::PWire,
                ),
                act("pnew", "New circuit", ""),
                act("pundo", "Undo", ""),
                act("pclr", "Clear", ""),
            ]));
        }
        // pstat
        let t = tpc_w(s, w);
        let plan = power::power_plan(s, &c.walls, p.ac);
        let mine = plan.walls.get(c.cur).cloned().unwrap_or_default();
        let pwd: usize = mine.iter().map(|x| x.tiles.len()).sum();
        let mut st = if t < 1 {
            "One tile draws more than a circuit can supply. Check the breaker size and the tile model's max watts.".to_string()
        } else {
            format!("Each circuit powers up to {t} tiles of this model.")
        };
        let mut bad = t < 1;
        if pm != "None" {
            st += "\n";
            st += &if mine.is_empty() {
                "No circuits wired yet.".into()
            } else {
                mine.iter()
                    .map(|x| {
                        format!(
                            "{}: {}{}",
                            plan.c_label(x.k),
                            if x.half {
                                format!(
                                    "{}/{} W",
                                    sep(x.watts.round() as i64),
                                    sep(x.cw.round() as i64)
                                )
                            } else {
                                format!("{}/{}", x.tiles.len(), t)
                            },
                            if x.over { " over capacity" } else { "" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            if pwd < pc.list.len() {
                let n = pc.list.len() - pwd;
                st += &format!("\n{n} tile{} without power.", if n == 1 { "" } else { "s" });
                bad = true;
            } else {
                st += "\nAll tiles powered.";
            }
        }
        tw_.push(N::Note(st, if bad { 2 } else { 3 }));
        if !ui.msg.is_empty() && ui.edit == Edit::PWire {
            tw_.push(N::Note(ui.msg.clone(), 2));
        }
        pw.push(sub("pwall", "This wall", &wn, true, tw_));
        pw.push(N::Info("Show".into(), String::new()));
        pw.push(N::Row(vec![chk(
            p,
            "showPow",
            "Show power runs on the canvas",
        )]));
        pw.push(N::Row(vec![chk(
            p,
            "phaseView",
            "Colour power runs by phase on the canvas",
        )]));
        pw.push(N::Row(vec![chk(
            p,
            "autoBal",
            "Rebalance after every wiring change",
        )]));
    }
    en.push(sub("power", "Power", "", true, pw));
    en.push(sub("cab", "Cable lengths", "", false, cable_rows(p)));
    en.push(sub("rig", "Rigging", "", false, rig_rows(p)));
    en.push(sub("zones", "Locations", "", false, zone_rows(p)));
    en.push(sub(
        "binder",
        "Show binder",
        "",
        false,
        vec![
            note("Export binder makes one PDF for the show folder: a cover, contents, the canvas, a page for each LED wall with its data and power runs, a pull sheet of everything to take, the spec sheet and the cable labels."),
            N::Row(vec![wide(txt(p, "bShow", "Show name"))]),
            N::Row(vec![txt(p, "bVenue", "Venue"), txt(p, "bDate", "Load-in")]),
            N::Row(vec![num(p, "spT", "Spare tiles (%)"), num(p, "spC", "Spare cables per length")]),
            note("Spares are rounded up and listed in their own column on the pull sheet. Turn on Cable lengths to list cables by length."),
            N::Acts(vec![act("binder", "Export binder", "")]),
        ],
    ));
    out.push(N::Sec("Engineering", en));

    // ---------- Animation Options
    let fl = p.get_s("bmode").starts_with("Flown");
    let bm: Vec<(String, String)> = bmodes();
    let mut bs = vec![
        N::Acts(vec![act("rs", "Start", ""), act("bstop", "Stop", ""), act("brst", "Reset", ""), act("pp", if tilesmith_render::build::paused() { "Play" } else { "Pause" }, "")]),
        note("Start builds from the first tile. Stop ends the build and shows the finished walls. Reset clears the walls. Play / Pause freezes the build and carries on from the same spot."),
        N::Info(format!("Build setup ({wn})"), String::new()),
    ];
    bs.push(N::Row(vec![wide(sel_v(
        "bmode",
        "Build mode",
        &p.get_s("bmode"),
        &bm,
    ))]));
    let dirs: Vec<(String, String)> = vec![
        ("Horizontal".into(), "Row by row".into()),
        ("Vertical".into(), "Column by column".into()),
    ];
    if fl {
        bs.push(N::Row(vec![sel(
            p,
            "corner",
            "Start corner",
            &["Top-left", "Top-right", "Bottom-left", "Bottom-right"],
        )]));
    } else {
        bs.push(N::Row(vec![
            sel(
                p,
                "corner",
                "Start corner",
                &["Top-left", "Top-right", "Bottom-left", "Bottom-right"],
            ),
            sel_v("dir", "Build direction", &p.get_s("dir"), &dirs),
        ]));
    }
    bs.push(note(match p.get_s("bmode").as_str() {
        "Flown from truss" => "Hung from bumpers on a truss, top row first, a row at a time. Each row goes on at floor level, then the wall is raised one row. Only the left or right side of the start corner is used.",
        _ if fl => "Hung from a bar on chain motors, top row first, a row at a time. Each row goes on at floor level, then the motors raise the wall one row. Only the left or right side of the start corner is used.",
        _ => "Stacked up from the floor. Any start corner, row by row or column by column.",
    }));
    bs.push(N::Row(vec![chk(p, "loop", "Loop build continuously")]));
    bs.push(N::Row(vec![num(p, "loopHold", "Pause before restart (s)")]));
    bs.push(N::Row(vec![rng(
        p,
        "speed",
        "Speed 0.25–5×",
        0.25,
        5.0,
        0.25,
        format!("{}×", js(p.get_f("speed"))),
    )]));

    let gp = vec![
        N::Row(vec![Fld { on: ui.gpu, ..wide(fld("gpuDraw", "Draw with the graphics card (GPU)", 2)) }]),
        note("The canvas and its moving patterns are drawn by the graphics card and kept in its memory (Direct3D 12, Metal or Vulkan), so the CPU and system memory stay free. Turn it off if the window flickers or stays blank on this computer. Takes effect the next time TileSmith starts."),
        note(&format!("A log of how the canvas is drawn and how fast frames come is saved to {}", crate::files::log_path())),
    ];
    // DVD screensaver
    let mut dv = vec![N::Row(vec![chk(p, "dvdOn", "Bounce a logo around the screen")])];
    if p.get_b("dvdOn") {
        let src = p.get_s("dvdSrc");
        dv.push(N::Row(vec![wide(sel(p, "dvdSrc", "Logo", &["TileSmith logo", "Text", "Uploaded image"]))]));
        if src == "Text" {
            dv.push(N::Row(vec![wide(txt(p, "dvdText", "Logo text"))]));
        }
        if src == "Uploaded image" {
            dv.push(N::Acts(vec![act("dvdup", "Upload logo (PNG/SVG/JPG)", "")]));
            if p.keep.get("dvd").and_then(|v| v.as_str()).is_none() {
                dv.push(N::Note("Upload a logo to bounce.".into(), 1));
            }
        }
        dv.push(N::Row(vec![wide(sel(p, "dvdArea", "Bounce inside", &["Each LED wall", "Whole canvas"]))]));
        dv.push(N::Row(vec![rng(p, "dvdSize", "Logo size", 5.0, 60.0, 1.0, format!("{}%", js(p.get_f("dvdSize"))))]));
        dv.push(N::Row(vec![rng(p, "dvdSpeed", "Bounce speed", 0.25, 3.0, 0.25, format!("{}×", js(p.get_f("dvdSpeed"))))]));
        let lp = p.get_b("dvdLoop");
        if !lp {
            dv.push(N::Row(vec![rng(p, "dvdCorner", "Corner hit chance", 0.0, 100.0, 1.0, format!("{}%", js(p.get_f("dvdCorner"))))]));
        }
        dv.push(N::Row(vec![chk(p, "dvdTint", "Change color on each bounce")]));
        if !lp {
            dv.push(note("How often the logo lands exactly in a corner. At 100% about 45 of every 100 bounces are corners; at 0% the logo is steered so it never touches one."));
        }
        if !ui.dvd_msg.is_empty() {
            dv.push(N::Note(ui.dvd_msg.clone(), 3));
        }
        dv.push(N::Row(vec![chk(p, "dvdLoop", "Perfect loop (repeats exactly, for video)")]));
        if lp {
            dv.push(N::Row(vec![num(p, "dvdLoopLen", "Loop length (s)"), chk(p, "dvdLoopCorners", "Include corner hits")]));
            dv.push(note("The logo ends exactly where, and in the colour, it started. Speed is adjusted slightly so the loop closes. The loop video shows the walls fully built, holds moving patterns and Scroll still so it repeats seamlessly, and uses the Format chosen under Video export (60 fps)."));
            if !cfg!(target_os = "android") {
                dv.push(note("To save the loop as a video, tick DVD logo under Video export and press Export video."));
            }
        }
    }
    out.push(N::Sec(
        "Animation Options",
        vec![
            sub("dvd", "DVD screensaver", "", false, dv),
            sub("build", "LED build", "", true, bs),
            sub("gl", "Tile faults", "", false, gl_rows(p, ui)),
            sub("wfx", "Wiring animation", "", false, wfx_rows(p)),
            sub("tech", "Technicians", "", false, tech_rows(p)),
            sub("vid", "Video export", "", false, video_rows(p, ui)),
            sub("gpu", "Display", "", false, gp),
        ],
    ));
    // ---------- Output options (desktop): take over a display
    if !cfg!(target_os = "android") {
        out.push(N::Sec("Output options", output_rows(p, ui)));
    }
    // ---------- Label printing options: only when there are cables to label
    let (hd, hp) = tilesmith_core::labels::lbl_has(p);
    if hd || hp {
        out.push(N::Sec("Label printing options", label_rows(p, hd, hp)));
    }
    out
}

/// the crew list as stored in the project file ([name, skin, face photo, hair, extra]); the default crew when the
/// file has none, like today's app
pub fn crew_list(p: &Project) -> Vec<serde_json::Value> {
    match p.keep.get("crew").and_then(|v| v.as_array()).filter(|a| !a.is_empty()) {
        Some(a) => a.clone(),
        None => [
            ("Marcus", "#8d5524"),
            ("Elena", "#e0ac69"),
            ("David", "#f1c27d"),
            ("Chen", "#ffdbac"),
            ("Priya", "#c68642"),
            ("Malik", "#5c3a21"),
        ]
        .iter()
        .zip(["#2b1d14", "#4a3020", "#6b4a2b", "#14100c", "#0f0f0f", "#1c1410"])
        .map(|((n, s), h)| serde_json::json!([n, s, null, h, ""]))
        .collect(),
    }
}

/// Animation Options › Wiring animation: data and power cable effects, detail, size, depth
fn wfx_rows(p: &Project) -> Vec<N> {
    use tilesmith_render::wfx::{WFXD, WFXP};
    let det = p.get_f("wfxDet");
    let mut v = vec![
        N::Row(vec![wide(sel(p, "wfxD", "Data cables", &WFXD)), wide(sel(p, "wfxP", "Power cables", &WFXP))]),
        N::Row(vec![
            rng(p, "wfxDet", "Detail", 1.0, 6.0, 1.0, if det == 1.0 { "1 (classic)".into() } else { format!("{}×", js(det)) }),
            rng(p, "wfxSize", "Size", 40.0, 100.0, 5.0, format!("{}%", js(p.get_f("wfxSize")))),
        ]),
        N::Row(vec![chk(p, "wfxDepth", "Depth (shadow, glow and lit tile edges)")]),
    ];
    let mut a = vec![];
    if p.get_s("wfxD") != "Off" && !(p.get_b("showData") && tilesmith_core::wiring::proc_on(&p.s)) {
        a.push("Data: pick an LED processor and tick Show data paths under Engineering to see it.");
    }
    if p.get_s("wfxP") != "Off" && !(p.get_b("showPow") && tilesmith_core::power::pd_on(&p.s)) {
        a.push("Power: pick a power distribution and tick Show power runs on the canvas to see it.");
    }
    if !a.is_empty() {
        v.push(N::Note(a.join(" "), 3));
    }
    v.push(note("Pixel-art animations that play over the data paths and power runs, on the canvas and every output. Signal packets run each port's cable from P to R. Run the cable lays each cable tile by tile, then packets flow. Electric arc sends a crackling pulse along each circuit. Power up switches each circuit on tile by tile. Firecon burns along each circuit like a fuse. Run the cable and Power up repeat every few seconds."));
    v.push(note("Detail splits each animation pixel into finer pixels so the animations stay crisp on very large screens (1 = the classic chunky look). Size makes the effects smaller. Depth adds a drop shadow, a soft blocky glow and lit tile edges."));
    v.push(note("More styles: Light pulse sends a bright comet down each data cable. Data snake eats a data bit on every tile. Binary stream marches 0s and 1s along. Plasma makes each circuit glow like a plasma tube. Spark shower makes each tile's power connector spit sparks. Overload heats each circuit until it glows red hot and smokes."));
    v
}

/// Animation Options › Tile faults: the fault, which tiles, picking them, Start tile faults and Fix glitch
fn gl_rows(p: &Project, ui: &Ui) -> Vec<N> {
    use tilesmith_render::glitch::{self, GLD, GLMIX, GLT};
    let mut faults: Vec<&str> = GLT.to_vec();
    faults.push(GLMIX);
    let ty = p.get_s("glType");
    let pk = p.get_s("glPick") != "Random";
    let mut v = vec![N::Row(vec![wide(sel(p, "glType", "Fault", &faults)), wide(sel(p, "glPick", "Faulty tiles", &["Tiles I pick", "Random"]))])];
    v.push(note(if ty == GLMIX {
        "Each faulty tile gets its own fault, picked at random."
    } else {
        GLT.iter().position(|x| *x == ty).map(|i| GLD[i]).unwrap_or("")
    }));
    if pk {
        v.push(note("Click Pick tiles, then click tiles in the viewport to make them faulty or take the fault away. Drag to do the same to every tile you cross."));
        let picking = ui.edit == Edit::Glk;
        v.push(N::Acts(vec![act_on("gledit", if picking { "Stop picking" } else { "Pick tiles" }, "", picking), act("glclr", "Clear picked tiles", "")]));
    } else {
        v.push(N::Row(vec![num(p, "glN", "How many tiles")]));
        v.push(N::Acts(vec![act("glrnd", "New random tiles", "")]));
    }
    v.push(note("Technician style, hard hat, vest, logo and crew details are under Technicians, below."));
    // the status line (glStat)
    let t = crate::clock();
    let c = p.canvas();
    let on = p.get_b("glOn");
    let rp = tilesmith_render::repair::any();
    let n = glitch::count(&p.s, c, p.ac, t);
    let pl = |k: usize| if k > 1 { "s" } else { "" };
    let st = if !on {
        if pk {
            let k: usize = c.walls.iter().map(|w| glitch::arr(w).len()).sum();
            if k > 0 {
                format!("{k} tile{} picked. Press Start tile faults.", pl(k))
            } else {
                "No tiles picked yet. Click Pick tiles, then click tiles in the viewport.".into()
            }
        } else {
            let k = p.get_f("glN").max(1.0) as usize;
            format!("Start tile faults picks {k} random tile{}.", pl(k))
        }
    } else if rp {
        "Technicians are swapping the faulty tiles.".into()
    } else if n > 0 {
        let lists: Vec<Vec<glitch::Fault>> = c
            .walls
            .iter()
            .enumerate()
            .map(|(i, w)| glitch::list(&p.s, c, p.ac, i, &tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(w)), t))
            .collect();
        let mut m = format!("{n} faulty tile{} on this canvas", pl(n));
        if c.walls.len() > 1 {
            let name = p.get_s("name");
            m += &format!(" ({} on {})", lists.get(c.cur).map_or(0, |l| l.len()), if name.is_empty() { "this wall" } else { &name });
        }
        m.push('.');
        // Random mix: which faults are showing (glNames)
        if ty == GLMIX {
            let mut cnt: Vec<(usize, usize)> = vec![];
            for f in lists.iter().flatten() {
                match cnt.iter_mut().find(|x| x.0 == f.t) {
                    Some(x) => x.1 += 1,
                    None => cnt.push((f.t, 1)),
                }
            }
            let a: Vec<String> = cnt.iter().map(|&(k, v)| if v > 1 { format!("{} ×{v}", GLT[k]) } else { GLT[k].to_string() }).collect();
            if !a.is_empty() {
                m += &format!(
                    " Faults: {}{}.",
                    a[..a.len().min(4)].join(", "),
                    if a.len() > 4 { format!(" and {} more", a.len() - 4) } else { String::new() }
                );
            }
        }
        m
    } else if pk {
        "No faulty tiles yet. Click Pick tiles, then click tiles in the viewport.".into()
    } else {
        "No faulty tiles. Click New random tiles.".into()
    };
    v.push(N::Note(st, 3));
    v.push(N::Acts(vec![
        act_on("glgo", if on { "Stop tile faults" } else { "Start tile faults" }, "", on),
        off(act("glfix", if rp { "Fixing…" } else { "Fix glitch" }, ""), !(on && n > 0 && !rp)),
    ]));
    v.push(note("Choose the fault and the tiles, then press Start tile faults. Fix glitch sends two technicians: one, hidden behind the wall, appears in the gap when the faulty tile pops out. A tile the floor technician can reach is handed down and the new one handed up; a higher tile is lowered on a rope; the other swaps it for a working tile and carries the broken one away; the first pulls the new tile up and puts it in. When every tile is fixed the faults stop; press Start again to replay."));
    v
}

/// Animation Options › Technicians: character style, hard hat, vest and its logo, name tags, the crew list
fn tech_rows(p: &Project) -> Vec<N> {
    let st = p.get_s("tstyle");
    let mut v = vec![N::Row(vec![wide(sel(p, "tstyle", "Character style", &["Classic", "Hand-drawn", "Backlit", "Pixel"]))])];
    // crewNote(): what the chosen style is and whether it is ready
    match st.as_str() {
        "Hand-drawn" => v.push(note("Realistic workers from Microsoft Rocketbox (MIT licence), drawn with ink lines and flat colour.")),
        "Backlit" => v.push(note("A dark figure against the lit wall, with the reflective tape catching the light.")),
        "Pixel" => {
            v.push(note("Pixel-art workers with an ink outline, making the same moves as the other styles."));
            v.push(N::Row(vec![wide(sel(p, "pxShade", "Pixel shading", &["Flat", "Sculpted", "Splat-painted"]))]));
            v.push(N::Row(vec![rng(p, "pxDetail", "Pixel detail", 32.0, 240.0, 8.0, format!("{} px", js(p.get_f("pxDetail"))))]));
            v.push(note("Pixel detail is how many art pixels tall a tech is drawn (never more than their size on screen). Raise it for very large screens. Sculpted shades each tech as a 3D figure lit from the top left. Splat-painted adds small hand-painted dabs on top."));
        }
        _ => {}
    }
    let hats: Vec<(String, String)> = [("#ffcc00", "Yellow"), ("#ffffff", "White"), ("#2563ff", "Blue"), ("#ff7a00", "Orange")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let vests: Vec<(String, String)> = [("#b6ff00", "Lime green"), ("#ff6a00", "Orange"), ("#f5e800", "Yellow")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    v.push(N::Row(vec![sel_v("hat", "Hard hat", &p.get_s("hat"), &hats), sel_v("vest", "Vest", &p.get_s("vest"), &vests)]));
    v.push(N::Row(vec![wide(txt(p, "logo", "Vest logo text"))]));
    let mut la = vec![act("lf", "Upload logo (PNG/SVG/JPG)", "")];
    if p.keep.get("logo").and_then(|v| v.as_str()).is_some() {
        la.push(act("lfx", "Remove logo", ""));
    }
    v.push(N::Acts(la));
    v.push(N::Row(vec![chk(p, "cd", "Crew details & name tags")]));
    let crew = crew_list(p);
    for (i, c) in crew.iter().enumerate() {
        let g = |k: usize| c.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let name = g(0);
        v.push(N::Row(vec![
            Fld {
                text: ss(&name),
                ..fld(&format!("crew:{i}:0"), &format!("Crew {}", i + 1), 3)
            },
            Fld {
                col: hex(&g(1)),
                text: ss(&g(1)),
                ..fld(&format!("crew:{i}:1"), "Skin", 4)
            },
            Fld {
                col: hex(&g(3)),
                text: ss(&g(3)),
                ..fld(&format!("crew:{i}:3"), "Hair", 4)
            },
        ]));
        v.push(N::Swatches(
            ["#ffdbac", "#f1c27d", "#e0ac69", "#c68642", "#8d5524", "#5c3a21"]
                .iter()
                .map(|k| Act {
                    col: hex(k),
                    ..act("crsk", k, &format!("{i}|{k}"))
                })
                .collect(),
        ));
        let has_face = c.get(2).and_then(|x| x.as_str()).is_some();
        let mut a = vec![act("crface", if has_face { "Change face photo" } else { "Face photo" }, &i.to_string())];
        if has_face {
            a.push(act("crnoface", "Remove face", &i.to_string()));
        }
        a.push(act("crrm", "Remove", &i.to_string()));
        v.push(N::Acts(a));
    }
    v.push(N::Acts(vec![act("cradd", "Add crew member", ""), act("crrst", "Reset to defaults", "")]));
    let nw = p.canvas().walls.len();
    if crew.len() < nw {
        v.push(N::Note(format!("Add {} more crew so every wall has its own tech.", nw - crew.len()), 3));
    }
    v
}

/// pcabUI(): the power cables of the selected wall, one card per cable with a chip per circuit (tiles on it / the
/// limit) and its spare circuits; a chip starts drawing tiles onto that circuit. "+ Add cable" runs another cable to
/// the wall, × takes the last empty one off.
fn pcab_cards(p: &Project, ui: &Ui, dsx: Option<&tilesmith_core::ds::DsState>) -> Vec<N> {
    let s = &p.s;
    let c = p.canvas();
    let w = &c.walls[c.cur];
    let pl = power::power_plan(s, &c.walls, p.ac);
    let Some(&si) = pl.wall_seg.get(c.cur) else {
        return vec![];
    };
    let sg = &pl.segs[si];
    let (d, n) = (&sg.dt, sg.n.max(1));
    let k0 = pl.pck0.get(c.cur).copied().unwrap_or(sg.k0);
    let first = sg.c0 + (k0 - sg.k0).div_euclid(n) + 1;
    let mine = pl.walls.get(c.cur).cloned().unwrap_or_default();
    let used: Vec<i64> = mine.iter().map(|x| pl.c_cab(x.k)).collect();
    let pcabs = w.get("pcabs").and_then(|v| v.as_i64()).unwrap_or(0);
    let last = (first + pcabs.max(1) - 1).max(used.iter().copied().max().unwrap_or(0));
    let t = tpc_w(s, w);
    let man = w.get("pmode").and_then(|v| v.as_str()) == Some("Manual");
    let drawing = ui.edit == Edit::PWire;
    let sel = tilesmith_core::view::pc_idx(w);
    // the hand-drawn circuit (index into pman) of each circuit of the wall, in order
    let mi: Vec<usize> = w
        .get("pman")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .enumerate()
                .filter(|(_, c)| c.as_array().is_some_and(|c| !c.is_empty()))
                .map(|(i, _)| i)
                .collect()
        })
        .unwrap_or_default();
    let nm = if d.one { "Edison" } else { d.name };
    let dists = s
        .get("dists")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = vec![];
    for cab in first..=last {
        let key = format!("{}:{cab}", p.ac);
        let pk = dsx
            .and_then(|x| x.pcab.get(&key))
            .and_then(|v| v.as_object());
        let dd = pk
            .and_then(|pk| pk.get("d"))
            .and_then(|v| v.as_str())
            .filter(|v| !v.is_empty())
            .and_then(|id| {
                dists
                    .iter()
                    .filter_map(|d| d.as_object())
                    .find(|d| d.get("id").and_then(|v| v.as_str()) == Some(id))
            });
        let oo = dd.and_then(|dd| {
            let o = pk
                .and_then(|pk| pk.get("o"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            tilesmith_core::ds::ds_outs(dd)
                .into_iter()
                .find(|x| x.key == o)
        });
        let tail = match (dd, &oo) {
            (Some(dd), Some(o)) => format!(
                " → {} · {}",
                dd.get("name").and_then(|v| v.as_str()).unwrap_or(""),
                o.name
            ),
            _ if !used.contains(&cab) => " · no circuits yet".into(),
            _ if dsx.is_some() => " · not patched".into(),
            _ => String::new(),
        };
        out.push(N::Note(format!("{}{tail}", pl.cab_name(cab)), 3));
        let mut chips = vec![];
        for q in 1..=n {
            let k = sg.k0 + (cab - sg.c0 - 1) * n + q;
            match mine.iter().position(|x| x.k == k) {
                Some(i) => {
                    let e = &mine[i];
                    let ci = if man {
                        mi.get(i).copied().unwrap_or(i)
                    } else {
                        i
                    };
                    chips.push(act_on(
                        "pcc",
                        &format!(
                            "{} · {}/{}{}",
                            pl.c_label(k),
                            e.tiles.len(),
                            t,
                            if e.over { " (over)" } else { "" }
                        ),
                        &ci.to_string(),
                        man && drawing && Some(ci) == sel,
                    ));
                }
                None => {
                    let lbl = if d.one {
                        pl.cab_no(cab).to_string()
                    } else {
                        format!(
                            "{}-{}",
                            pl.cab_no(cab),
                            d.legs.get((q - 1) as usize).unwrap_or(&"")
                        )
                    };
                    chips.push(act("pcc", &format!("{lbl} spare"), "new"));
                }
            }
        }
        if cab > first && cab == last && !used.contains(&cab) {
            chips.push(act("pcx", "× Remove this cable", "rm"));
        }
        out.push(N::Acts(chips));
    }
    out.push(N::Acts(vec![
        act("pcx", &format!("+ Add {nm} cable"), "add"),
        act_on(
            "pcx",
            if drawing {
                "Stop drawing"
            } else {
                "Draw circuit"
            },
            "draw",
            drawing,
        ),
    ]));
    if mine.iter().any(|x| x.nocab) {
        out.push(N::Note("This wall needs more circuits than the cables run to it carry. Add a cable or use fewer tiles.".into(), 2));
    }
    out
}

/// Label printing options
/// NovaStar receiving card file for this wall (rcBox / rcUI)
fn rc_rows(p: &Project, ui: &Ui, preset: &str) -> Vec<N> {
    use tilesmith_core::rc::{label, note as rc_note};
    let cur = p.get_s("rcfg");
    let sel = ui.rc.iter().find(|r| r.id == cur);
    let mut o = vec![(String::new(), "None".to_string())];
    let linked = |r: &&tilesmith_core::rc::RcFile| r.models.iter().any(|m| m == preset);
    o.extend(
        ui.rc
            .iter()
            .filter(linked)
            .map(|r| (r.id.clone(), label(r))),
    );
    o.extend(ui.rc.iter().filter(|r| !linked(r)).map(|r| {
        (
            r.id.clone(),
            format!(
                "{} (from another tile model, links it to this one)",
                label(r)
            ),
        )
    }));
    let mut v = vec![
        N::Info(
            "NovaStar receiving card file (.rcfg / .rcfgx)".into(),
            String::new(),
        ),
        N::Row(vec![wide(sel_v(
            "rcfg",
            "File for this wall",
            if sel.is_some() { &cur } else { "" },
            &o,
        ))]),
    ];
    if let Some(r) = sel {
        v.push(N::Row(vec![
            Fld {
                text: ss(&r.vendor),
                ..fld("rcVend", "Vendor / source", 3)
            },
            Fld {
                text: ss(&r.revision),
                ..fld("rcRev", "Revision", 3)
            },
        ]));
    }
    let mut a = vec![act("rcadd", "Add file…", "")];
    if sel.is_some() {
        a.push(act("rcdel", "Delete from library", ""));
    }
    v.push(N::Acts(a));
    v.push(note(rc_note(&ui.rc, preset, sel)));
    v
}

fn label_rows(p: &Project, hd: bool, hp: bool) -> Vec<N> {
    use tilesmith_core::labels::{label_list, label_pages, lbl_geom, LBL, LBLFLG, LBLLAY, LBLWAL};
    let mut r = vec![note("Prints a label for both ends of every data cable (P and R ports) and power cable (circuits) that you have wired. The two labels of a cable are printed next to each other so you can fold or cut each pair.")];
    if hd && hp {
        r.push(N::Row(vec![wide(sel(
            p,
            "lblWhat",
            "Cables to label",
            &["Data and power", "Data only", "Power only"],
        ))]));
    }
    let all_one = p
        .canvas()
        .walls
        .iter()
        .all(|w| tilesmith_core::power::pw_c(&p.s, w).dt.one);
    if hp && p.get_s("lblWhat") != "Data only" && !all_one {
        r.push(N::Row(vec![wide(sel(
            p,
            "lblPow",
            "Power labels",
            &[
                "Cable and circuit labels",
                "Circuit labels only",
                "Cable labels only",
            ],
        ))]));
    }
    let sheets: Vec<&str> = LBL.iter().map(|g| g.name).collect();
    r.push(N::Row(vec![wide(sel(
        p,
        "lblSize",
        "Label sheet",
        &sheets,
    ))]));
    let g = lbl_geom(p);
    if LBL.iter().position(|x| x.name == p.get_s("lblSize")) == Some(LBL.len() - 1) {
        r.push(N::Row(vec![
            num(p, "lblW", "Label width (mm)"),
            num(p, "lblH", "Label height (mm)"),
        ]));
    }
    if g.roll {
        r.push(N::Row(vec![num(p, "lblCopies", "Copies of each end")]));
    } else {
        r.push(N::Row(vec![
            num(p, "lblCopies", "Copies of each end"),
            num(p, "lblSkip", "Start at label no."),
        ]));
    }
    r.push(N::Row(vec![wide(sel(
        p,
        "lblLayout",
        "Wrap layout",
        &LBLLAY,
    ))]));
    r.push(N::Row(vec![wide(sel(
        p,
        "lblFlag",
        "Colour flag style",
        &LBLFLG,
    ))]));
    r.push(N::Row(vec![wide(sel(p, "lblWall", "Wall mark", &LBLWAL))]));
    r.push(N::Row(vec![chk(
        p,
        "lblColor",
        "Colour the labels (data: all green primary / all red return; power: wall shade)",
    )]));
    r.push(N::Row(vec![chk(
        p,
        "lblJump",
        "Also label the tile-to-tile links",
    )]));
    if !g.roll {
        r.push(N::Row(vec![chk(
            p,
            "lblKeep",
            "Keep the two ends of a cable in one row",
        )]));
    }
    let l = label_list(p);
    let n = l.len() * 2 * (p.get_f("lblCopies") as usize).max(1);
    let pg = label_pages(p, &l).len();
    let pl = |n: usize| if n == 1 { "" } else { "s" };
    r.push(note(format!(
        "{} cable{}, {n} label{}, {pg} page{}.",
        l.len(),
        pl(l.len()),
        pl(n),
        pl(pg)
    )));
    r.push(N::Acts(vec![act("lbl", "Print labels", "")]));
    r.push(note("Print labels saves the label sheets as a PDF sized like the sheet. Print it at 100% (actual size)."));
    r
}

fn bmodes() -> Vec<(String, String)> {
    tables()
        .get("BMODES")
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| {
                    Some((
                        v.get(0)?.as_str()?.to_string(),
                        v.get(1)?.as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

fn opts(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Engineering › Cable lengths
fn cable_rows(p: &Project) -> Vec<N> {
    let mut r = vec![N::Row(vec![chk(
        p,
        "cabOn",
        "Work out cable lengths and a pack list",
    )])];
    if !p.get_b("cabOn") {
        return r;
    }
    let u = if p.get_s("cunit") == "ft" { "ft" } else { "m" };
    r.push(note("For the selected LED wall: how far the cables travel to the wall and where they arrive. Each run adds the climb along the wall to its first tile (no diagonals) and the slack, then is rounded up to a cable you own. Longer runs are joined from several cables."));
    r.push(N::Row(vec![
        num(p, "cdD", &format!("Processor to wall ({u})")),
        num(p, "cdP", &format!("Distro to wall ({u})")),
    ]));
    r.push(N::Row(vec![wide(sel(
        p,
        "cin",
        "Cables arrive at",
        &[
            "Bottom left",
            "Bottom centre",
            "Bottom right",
            "Top left",
            "Top centre",
            "Top right",
        ],
    ))]));
    r.push(N::Row(vec![
        sel_v(
            "cunit",
            "Units",
            u,
            &opts(&[("m", "Metres"), ("ft", "Feet")]),
        ),
        num(p, "cslack", "Slack per run (%)"),
    ]));
    r.push(N::Row(vec![wide(txt(
        p,
        "clenD",
        &format!("Data cable lengths you own ({u})"),
    ))]));
    r.push(N::Row(vec![wide(txt(
        p,
        "clenP",
        &format!("Power cable lengths you own ({u})"),
    ))]));
    r.push(N::Info("Fibre and breakout boxes".into(), String::new()));
    r.push(note("Copper Ethernet stops at 100 m. A wall whose longest data run is over the copper limit gets its data over fibre: a converter at the processor, a fibre trunk to a breakout box where the cables arrive, and short copper tails from the box to each port's first tile."));
    r.push(N::Row(vec![wide(sel_v(
        "wfib",
        "Data to this wall",
        &p.get_s("wfib"),
        &opts(&[
            ("Auto", "Auto (fibre over the copper limit)"),
            ("Fibre", "Fibre"),
            ("Copper", "Copper"),
        ]),
    ))]));
    r.push(N::Row(vec![
        num(p, "fibLim", &format!("Copper limit ({u})")),
        sel(p, "fibBox", "Ports per breakout box", &["4", "10", "16"]),
    ]));
    r.push(N::Row(vec![chk(
        p,
        "fibNat",
        "Processor has fibre outputs (no converter at the processor)",
    )]));
    r.push(N::Row(vec![wide(sel_v(
        "fibTr",
        "Fibre trunk",
        &p.get_s("fibTr"),
        &opts(&[
            ("opticalCON DUO", "opticalCON DUO (1 box per trunk)"),
            ("opticalCON QUAD", "opticalCON QUAD (2 boxes per trunk)"),
        ]),
    ))]));
    r.push(N::Row(vec![wide(txt(
        p,
        "fibLen",
        &format!("Fibre lengths you own ({u})"),
    ))]));
    r.push(N::Row(vec![wide(txt(
        p,
        "fibTail",
        &format!("Copper tail lengths you own ({u})"),
    ))]));
    if !proc_on(&p.s) && !pd_on(&p.s) {
        r.push(N::Note(
            "Pick a processor or a power distribution first; there are no runs to measure yet."
                .into(),
            1,
        ));
    }
    r
}

/// Engineering › Rigging
fn rig_rows(p: &Project) -> Vec<N> {
    let mut r = vec![N::Row(vec![chk(
        p,
        "rigOn",
        "Work out rigging and add it to the pull sheet",
    )])];
    if !p.get_b("rigOn") {
        return r;
    }
    let m = p.get_s("bmode");
    r.push(note("For the selected LED wall. The hang method is the same setting as Build mode in the LED build."));
    r.push(N::Row(vec![wide(sel_v(
        "bmode",
        "Hang method",
        &m,
        &bmodes(),
    ))]));
    if m != "Ground stack" {
        r.push(N::Row(vec![
            sel(p, "rbw", "Bumper width (tiles)", &["1", "2", "3", "4"]),
            num(p, "rbkg", "Bumper kg"),
        ]));
        r.push(N::Row(vec![
            sel(p, "rpts", "Pickups per bumper", &["1", "2"]),
            num(p, "rwll", "Hoist rating (kg)"),
        ]));
    }
    if m == "Flown from truss" {
        r.push(N::Row(vec![
            txt(p, "tsec", "Truss sections you own (m)"),
            num(p, "tkgm", "Truss kg per m"),
        ]));
        r.push(N::Row(vec![
            num(p, "thn", "Hoists on the truss"),
            num(p, "tex", "Extra truss each side (m)"),
        ]));
    }
    if m == "Ground stack" {
        r.push(N::Row(vec![
            sel(
                p,
                "rgbw",
                "Ground base width (tiles)",
                &["1", "2", "3", "4"],
            ),
            num(p, "rgkg", "Base kg"),
        ]));
    }
    let model = p.get_s("preset");
    r.push(N::Info(
        format!("Parts for this tile model: {model}"),
        String::new(),
    ));
    r.push(note("Clamps, braces, shackles, safeties: how many go per tile, column, row, wall or hoist point. Saved with the tile model."));
    let parts = tilesmith_core::sets::rig_parts(p, &model);
    if parts.is_empty() {
        r.push(note("No parts yet."));
    }
    let per: Vec<(String, String)> = tilesmith_core::sets::RPER
        .iter()
        .map(|x| (x.to_string(), format!("per {x}")))
        .collect();
    for (i, x) in parts.iter().enumerate() {
        r.push(N::Row(vec![wide(Fld {
            text: ss(&x.name),
            ..fld(&format!("rp:{i}:0"), "Part", 3)
        })]));
        r.push(N::Row(vec![
            num_v(&format!("rp:{i}:1"), "Qty", x.q),
            sel_v(&format!("rp:{i}:2"), "Per", &x.per, &per),
        ]));
        r.push(N::Row(vec![num_v(&format!("rp:{i}:3"), "kg each", x.kg)]));
        r.push(N::Acts(vec![act(
            "rpdel",
            &format!(
                "Remove {}",
                if x.name.is_empty() { "part" } else { &x.name }
            ),
            &i.to_string(),
        )]));
    }
    r.push(N::Acts(vec![act("rpadd", "Add part", "")]));
    r.push(N::Note("Planning figures only. They show what to pack and roughly what each point carries, not whether the rig is safe. A qualified rigger has to check the points, motors, bumpers and the maker's hanging limits before anything is flown.".into(), 1));
    r
}

/// Engineering › Locations
fn zone_rows(p: &Project) -> Vec<N> {
    use tilesmith_core::sets::{zone_of, zones};
    let mut r = vec![note("Locations are the places the show stages its gear, such as stage left, stage right, upstage or FOH video world. Put each LED wall, distro and the processor in a location. Engineering totals each location, the pull sheet gets a block for each location, and the binder puts the wall pages in location order after a location map. The strip above the viewport hides or shows a location's walls; hidden walls are still output and counted.")];
    let zs = zones(p);
    for (i, z) in zs.iter().enumerate() {
        r.push(N::Row(vec![
            Fld {
                col: hex(&z.c),
                text: ss(&z.c),
                ..fld(&format!("zc:{}", z.id), "Colour", 4)
            },
            Fld {
                text: ss(&z.name),
                ..fld(&format!("zn:{}", z.id), "Location name", 3)
            },
        ]));
        r.push(N::Acts(vec![
            off(act("zup", "↑ Move up", &z.id.to_string()), i == 0),
            act("zdel", "× Remove", &z.id.to_string()),
        ]));
    }
    r.push(N::Acts(vec![act("zadd", "Add location", "")]));
    if zs.is_empty() {
        return r;
    }
    let mut o: Vec<(String, String)> = vec![("0".into(), "No location".into())];
    o.extend(zs.iter().map(|z| (z.id.to_string(), z.name.clone())));
    r.push(N::Info("Who goes where".into(), String::new()));
    let many = p.cvs.len() > 1;
    for (ci, c) in p.cvs.iter().enumerate() {
        for (wi, w) in c.walls.iter().enumerate() {
            let name = w
                .get("name")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(String::from)
                .unwrap_or(format!("Wall {}", wi + 1));
            let label = if many {
                format!("{name} ({})", c.name)
            } else {
                name
            };
            r.push(N::Row(vec![wide(sel_v(
                &format!("zw:{ci}:{wi}"),
                &label,
                &zone_of(p, w).to_string(),
                &o,
            ))]));
        }
    }
    let ok = |v: i64| if zs.iter().any(|z| z.id == v) { v } else { 0 };
    if proc_on(&p.s) {
        r.push(N::Row(vec![wide(sel_v(
            "zg:proc",
            &format!("Processor: {}", p.get_s("proc")),
            &ok(p.get_f("zProc") as i64).to_string(),
            &o,
        ))]));
    }
    if pd_on(&p.s) {
        for (i, d) in
            p.s.get("dists")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
        {
            let n = d.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let z = d.get("zone").and_then(|v| v.as_i64()).unwrap_or(0);
            r.push(N::Row(vec![wide(sel_v(
                &format!("zg:{i}"),
                &format!("Distro: {n}"),
                &ok(z).to_string(),
                &o,
            ))]));
        }
    }
    r
}

/// the 16 signal-flow icons, drawn once (wpatSvg)
#[derive(Default)]
pub struct Icons(Vec<Image>);

impl Icons {
    pub fn new() -> Icons {
        Icons(
            sig16()
                .iter()
                .map(|(m, c, d)| crate::icons::flow_icon(c, d, *m == "Snake"))
                .collect(),
        )
    }
    fn get(&self, i: usize) -> Image {
        self.0.get(i).cloned().unwrap_or_default()
    }
}

/// which sections and sub-menus start open
/// like today's app, every section and sub-menu starts closed (its SUB() ignores the open flag), so the panel starts
/// uncluttered; opening a sub-menu closes the others beside it (toggle)
fn default_open(_id: &str, _dflt: bool) -> bool {
    false
}

pub fn is_open(ui: &Ui, id: &str, dflt: bool) -> bool {
    ui.open
        .get(id)
        .copied()
        .unwrap_or_else(|| default_open(id, dflt))
}

fn flat(nodes: Vec<N>, depth: i32, parent: &str, ui: &Ui, out: &mut Vec<Item>) {
    for n in nodes {
        match n {
            N::Sec(t, kids) => {
                let id = format!("sec:{t}");
                let open = is_open(ui, &id, false);
                out.push(Item {
                    kind: 0,
                    depth,
                    title: ss(t),
                    open,
                    id: ss(&id),
                    ..Default::default()
                });
                if open {
                    flat(kids, depth + 1, &id, ui, out);
                }
            }
            N::Sub(id, t, mark, dflt, kids) => {
                let id = format!("{parent}/{id}");
                let open = is_open(ui, &id, dflt);
                out.push(Item {
                    kind: 1,
                    depth,
                    title: ss(&t),
                    text: ss(&mark),
                    open,
                    id: ss(&id),
                    ..Default::default()
                });
                if open {
                    flat(kids, depth + 1, &id, ui, out);
                }
            }
            N::Row(f) => {
                let n = f.len() as i32;
                let mut it = f.into_iter();
                out.push(Item {
                    kind: 2,
                    depth,
                    nf: n,
                    fa: it.next().unwrap_or_default(),
                    fb: it.next().unwrap_or_default(),
                    ..Default::default()
                })
            }
            N::Acts(a) => out.push(Item {
                kind: 3,
                depth,
                acts: model(a),
                ..Default::default()
            }),
            N::Note(t, tone) => out.push(Item {
                kind: 4,
                depth,
                text: ss(&t),
                tone,
                ..Default::default()
            }),
            N::Info(k, v) => out.push(Item {
                kind: 5,
                depth,
                title: ss(&k),
                text: ss(&v),
                ..Default::default()
            }),
            N::List(a) => out.push(Item {
                kind: 6,
                depth,
                acts: model(a),
                ..Default::default()
            }),
            N::Icons(a) => out.push(Item {
                kind: 7,
                depth,
                acts: model(a),
                ..Default::default()
            }),
            N::Swatches(a) => out.push(Item {
                kind: 8,
                depth,
                acts: model(a),
                ..Default::default()
            }),
        }
    }
}

/// the panel rows for the window
pub fn items(p: &Project, ui: &Ui, icons: &Icons) -> Vec<Item> {
    let mut out = vec![];
    flat(tree(p, ui, icons), 0, "", ui, &mut out);
    out
}

/// opening a section or sub-menu closes the other open ones beside it (same parent), like today's app; top-level
/// sections close each other too
pub fn toggle(ui: &mut Ui, items: &[Item], id: &str) {
    let open = items
        .iter()
        .find(|i| i.id == id)
        .map(|i| i.open)
        .unwrap_or(false);
    let parent = |x: &str| x.rsplit_once('/').map(|p| p.0.to_string());
    ui.closed.clear();
    if !open {
        let me = parent(id);
        let kind = items
            .iter()
            .find(|i| i.id == id)
            .map(|i| i.kind)
            .unwrap_or(1);
        let sib: Vec<String> = items
            .iter()
            .filter(|i| i.kind == kind && i.open && i.id != id && parent(&i.id) == me)
            .map(|i| i.id.to_string())
            .collect();
        for s in &sib {
            ui.open.insert(s.clone(), false);
        }
        ui.closed = sib;
    }
    ui.closed_at = Some(std::time::Instant::now());
    ui.open.insert(id.to_string(), !open);
}

/// a double-click on a header: it stays open and the ones its first click closed open again
pub fn keep(ui: &mut Ui, id: &str) {
    if ui.closed_at.is_some_and(|t| t.elapsed().as_millis() < 600) {
        for s in std::mem::take(&mut ui.closed) {
            ui.open.insert(s, true);
        }
    }
    ui.open.insert(id.to_string(), true);
    ui.closed_at = None;
}

/// Output options: "Take over a display", a row per display besides the main one (dispUI)
fn output_rows(p: &Project, ui: &Ui) -> Vec<N> {
    let mut o = vec![N::Info("Take over a display".into(), String::new())];
    let ex = crate::out::extra(&ui.disp);
    for (i, d) in &ex {
        let on = ui.taken.iter().find(|t| t.0 == d.id);
        let n = i + 1;
        o.push(N::Acts(vec![if on.is_some() {
            act_on("dispoff", &format!("Release Display {n}"), &d.id, true)
        } else {
            act("dispon", &format!("Take over Display {n}"), &d.id)
        }]));
        o.push(N::Note(
            format!("{}×{}{}", d.px.0, d.px.1, if d.label.is_empty() { String::new() } else { format!(" · {}", d.label) }),
            0,
        ));
        if p.cvs.len() > 1 {
            let cur = crate::out::pick_for(&d.id, &ui.disp_pick, p);
            let opts: Vec<(String, String)> = p.cvs.iter().enumerate().map(|(i, c)| (i.to_string(), c.name.clone())).collect();
            o.push(N::Row(vec![wide(sel_v(&format!("dispcv:{}", d.id), "Canvas", &cur.to_string(), &opts))]));
        }
    }
    o.push(note(if ex.is_empty() {
        "Only one display is connected. Connect a 2nd, 3rd or 4th display (HDMI / DisplayPort) and it appears here."
    } else {
        "Each button sends a canvas full screen to that display, pixel for pixel from the top-left. Several displays can show the same canvas. Esc on the display releases it."
    }));
    // NDI® options
    let mut nd = vec![
        N::Row(vec![wide(txt(p, "ndiName", "NDI® source name"))]),
        N::Row(vec![wide(sel(p, "ndiFps", "Frame rate", &["60", "59.94", "50", "30", "29.97", "25"]))]),
        N::Row(vec![chk(p, "ndiIdle", "Save CPU while the picture is still")]),
        note("Lower frame rates use less CPU. With \"Save CPU\" on, a still picture is sent about 4 times a second instead of at the full rate; most receivers hold the last frame, but leave it off if one of yours flags a low frame rate."),
        N::Note("Start and stop NDI® with the Start NDI® button in the top bar or here. A new source name applies the next time NDI® starts; frame rate and Save CPU apply right away. With more than one canvas, each canvas is its own NDI® source.".into(), 0),
        N::Acts(vec![act_on("ndi", if ui.ndi_on { "Stop NDI®" } else { "Start NDI®" }, "", ui.ndi_on)]),
    ];
    if !ui.ndi_msg.0.is_empty() {
        nd.push(N::Note(ui.ndi_msg.0.clone(), if ui.ndi_msg.1 { 2 } else { 3 }));
    }
    nd.push(note("NDI® is a registered trademark of Vizrt NDI AB · ndi.video · NDI® Tools: ndi.video/tools"));
    o.push(sub("ndiopt", "NDI® options", "", false, nd));
    // Spout (Windows) / Syphon (Mac) options
    let shn = sh_name();
    if !shn.is_empty() {
        let spout = shn == "Spout";
        let mut sh = vec![
            N::Row(vec![wide(txt(p, "shName", if spout { "Spout sender name" } else { "Syphon server name" }))]),
            N::Row(vec![wide(sel(p, "shFps", "Frame rate when NDI® is off", &["60", "50", "30", "25"]))]),
        ];
        if spout {
            let mut g: Vec<&str> = vec!["Automatic"];
            g.extend(ui.sh_gpus.iter().map(|s| s.as_str()));
            sh.push(N::Row(vec![wide(sel(p, "shGpu", "Graphics card", &g))]));
        }
        sh.push(N::Row(vec![chk(p, "shIdle", "Save CPU while the picture is still")]));
        sh.push(note(if spout {
            "Spout shares the master canvas with other programs on this PC through the graphics card: no network, no compression and almost no delay. In Resolume, TouchDesigner, MadMapper or OBS (with the Spout2 plugin), pick the Spout sender by its name. The receiving program must use the same graphics card: Automatic picks the high-performance card. If the receiver shows black (common on laptops with two graphics chips), pick the card it runs on under Graphics card; the status line shows the card in use."
        } else {
            "Syphon shares the master canvas with other apps on this Mac through the graphics card: no network, no compression and almost no delay. In Resolume, MadMapper, VDMX, Millumin, TouchDesigner or OBS (Syphon Client source), pick the Syphon server by its name."
        }));
        sh.push(note(format!("Start and stop it with the Start {shn} button in the top bar or here. It runs alongside NDI® and video export. A new name applies the next time it starts; frame rate and Save CPU apply right away. While NDI® is running, {shn} follows the NDI® frame rate.")));
        sh.push(N::Acts(vec![act_on("share", &format!("{} {shn}", if ui.sh_on { "Stop" } else { "Start" }), "", ui.sh_on)]));
        if !ui.sh_msg.0.is_empty() {
            sh.push(N::Note(ui.sh_msg.0.clone(), if ui.sh_msg.1 { 2 } else { 3 }));
        }
        sh.push(note(if spout { "Spout by Lynn Jarvis · spout.zeal.co" } else { "Syphon by Tom Butterworth & Anton Marini · syphon.github.io" }));
        o.push(sub("shopt", &format!("{shn} options"), "", false, sh));
    }
    o
}

/// "Spout" on Windows, "Syphon" on a Mac, "" elsewhere
pub fn sh_name() -> &'static str {
    if cfg!(windows) {
        "Spout"
    } else if cfg!(target_os = "macos") {
        "Syphon"
    } else {
        ""
    }
}

/// Animation Options › Video export (desktop app: ffmpeg; phones: H.264 with Android's own encoder)
fn video_rows(p: &Project, ui: &Ui) -> Vec<N> {
    let names: Vec<&str> = crate::video::FORMATS.iter().map(|f| f.0).collect();
    let fmt = crate::video::format(&p.get_s("vCodec"));
    let mut v = vec![
        N::Row(vec![chk(p, "vLed", "LED build (blank intro, the build, final hold)")]),
        N::Row(vec![chk(p, "vDvd", "DVD logo (one perfect loop)")]),
    ];
    if p.get_b("vDvd") && !(p.get_b("dvdOn") && p.get_b("dvdLoop")) {
        v.push(N::Note("DVD logo needs \"Bounce a logo around the screen\" and \"Perfect loop\" turned on in DVD screensaver.".into(), 1));
    }
    v.push(N::Row(vec![num(p, "vIntro", "Blank intro (s)"), num(p, "vHold", "Final hold (s)")]));
    let phone = cfg!(target_os = "android");
    if !phone {
        v.push(N::Row(vec![wide(sel(p, "vCodec", "Format", &names))]));
        if fmt.1 == "hap" {
            v.push(N::Row(vec![wide(sel(p, "hapFmt", "HAP type", &["hap", "hap_alpha", "hap_q"]))]));
        }
        v.push(note(fmt.3));
    }
    // the estimated length: intro + build (the slowest wall at the chosen speed) + hold
    let b = (0..p.cvs.len())
        .map(|i| tilesmith_render::build::end_of(if i == p.ac { p.canvas() } else { &p.cvs[i] }, i))
        .fold(0.0, f64::max)
        / p.get_f("speed").max(0.05);
    let t = p.get_f("vIntro") + b + p.get_f("vHold");
    if phone {
        v.push(note("Saves an H.264 MP4 video (60 fps) to Downloads/TileSmith and opens the share sheet. Video = intro + live build + hold. Build time follows tile count and Speed (under LED build); with several walls the slowest wall sets the length. With both boxes ticked you get two files, the LED build first and then the DVD logo loop."));
    } else {
    v.push(note(format!(
        "Saves the video (60 fps) to your {} folder, in a TileSmith subfolder. Video = intro + live build + hold. Build time follows tile count and Speed (under LED build); with several walls the slowest wall sets the length. With both boxes ticked you get two files, the LED build first and then the DVD logo loop. With more than one canvas, each canvas gets its own files.",
        if cfg!(target_os = "macos") { "Movies" } else { "Videos" },
    )));
    }
    v.push(N::Info(
        "Estimated length".into(),
        format!("{}:{:02}  (build {} s)", (t / 60.0).floor(), (t % 60.0).round() as i64, b.round()),
    ));
    v.push(N::Acts(vec![act_on("rec", if ui.vid_busy { "Cancel export" } else { "Export video" }, "", ui.vid_busy)]));
    if !ui.vid_msg.is_empty() {
        v.push(N::Note(ui.vid_msg.clone(), 3));
    }
    v
}
