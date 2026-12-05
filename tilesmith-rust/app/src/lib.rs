//! TileSmith's app: keeps the open project, draws the canvas and fills the window (ui/app.slint) with it.
slint::include_modules!();

use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;
use tilesmith_core::eng::{totals, W};
use tilesmith_core::{tables, Project};

mod accent;
mod files;

struct App {
    p: Project,
}

/// 2073600 -> "2,073,600"
fn sep(n: i64) -> String {
    let s = n.abs().to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(ch);
    }
    if n < 0 { format!("-{o}") } else { o }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs().max(1) } else { gcd(b, a % b) }
}

fn kv(k: &str, v: String) -> KV {
    KV { k: k.into(), v: v.into() }
}

/// the Engineering data panel (part of info() in today's app; the rest follows in milestone 1)
fn data(p: &Project) -> Vec<DataSection> {
    let c = p.canvas();
    let ws: Vec<_> = c.walls.iter().map(|w| totals(&W::of(w))).collect();
    let (n, px, a, kg, pk) = ws.iter().fold((0, 0, 0.0, 0.0, 0.0), |s, t| (s.0 + t.n, s.1 + t.px, s.2 + t.area, s.3 + t.kg, s.4 + t.pk));
    let g = gcd(c.cw, c.ch);
    let mut out = vec![DataSection {
        title: "Entire canvas".into(),
        rows: Rc::new(slint::VecModel::from(vec![
            kv("Canvas", format!("{} × {}", c.cw, c.ch)),
            kv("Aspect", format!("{}:{} ({:.2})", c.cw / g, c.ch / g, c.cw as f64 / c.ch as f64)),
            kv("Canvas pixels", format!("{} ({:.2} MP)", sep(c.cw * c.ch), (c.cw * c.ch) as f64 / 1e6)),
            kv("LED walls", c.walls.len().to_string()),
            kv("Tiles", n.to_string()),
            kv("LED pixels", format!("{} ({:.2} MP)", sep(px), px as f64 / 1e6)),
            kv("Area", format!("{a:.2} m² / {:.1} sq ft", a * 10.7639)),
            kv("Weight", format!("{kg:.1} kg / {:.0} lbs", kg * 2.20462)),
            kv("Peak power", format!("{pk:.2} kW")),
            kv("Typical (40%)", format!("{:.2} kW", pk * 0.4)),
        ]))
        .into(),
    }];
    let w = p.wall();
    let wl = W::of(w);
    let t = totals(&wl);
    let name = w.get("name").and_then(|v| v.as_str()).unwrap_or("LED Wall");
    out.push(DataSection {
        title: "LED Tiles".into(),
        rows: Rc::new(slint::VecModel::from(vec![
            kv("Tile model", wl.preset.to_string()),
            kv("Pixels", format!("{} × {}", wl.tw, wl.th)),
            kv("Size", format!("{} × {} mm, {} mm deep", wl.wmm, wl.hmm, w.get("dmm").and_then(|v| v.as_f64()).unwrap_or(0.0))),
            kv("Pixel pitch", format!("{} mm", w.get("pitch").and_then(|v| v.as_f64()).unwrap_or(0.0))),
            kv("Weight", format!("{} kg", wl.kg)),
            kv("Max power", format!("{} W", wl.wmax)),
        ]))
        .into(),
    });
    out.push(DataSection {
        title: name.into(),
        rows: Rc::new(slint::VecModel::from(vec![
            kv("Wall pixels", format!("{} × {} ({:.2} MP)", t.pw, t.ph, t.px as f64 / 1e6)),
            kv("Position", format!("{}, {}", w.get("ox").and_then(|v| v.as_i64()).unwrap_or(0), w.get("oy").and_then(|v| v.as_i64()).unwrap_or(0))),
            kv("Tiles", format!("{} ({} × {})", t.n, wl.cols, wl.rows)),
            kv("Wall size", format!("{:.2} × {:.2} m", t.mw, t.mh)),
            kv("Wall size", format!("{:.2} × {:.2} ft", t.mw * 3.28084, t.mh * 3.28084)),
            kv("Area", format!("{:.2} m² / {:.1} sq ft", t.area, t.area * 10.7639)),
        ]))
        .into(),
    });
    out
}

/// the test patterns this version can draw (the rest are being ported)
const PORTED: [&str; 24] = ["tileshade", "tileshade-clean", "tileshade-cycle", "SMPTEbars", "disguise test pattern 16:9", "disguise test pattern 4:3", "branded test pattern 16:9", "branded test pattern 4:3", "custom", "ramp", "sweep", "white", "red", "green", "blue", "black", "gray50", "pixel1", "circles", "gradH", "gradV", "rgbramp", "zone", "cycle"];

fn patterns() -> Vec<&'static str> {
    tables().patterns().into_iter().filter(|p| PORTED.contains(p)).collect()
}

/// puts the project into the window: settings, canvas picture and figures
fn show(ui: &AppWindow, a: &App) {
    let s = ui.global::<S>();
    let w = a.p.wall();
    let models = tables().model_names();
    let preset = w.get("preset").and_then(|v| v.as_str()).unwrap_or("");
    s.set_model(models.iter().position(|m| *m == preset).map(|i| i as i32).unwrap_or(-1));
    let pats = patterns();
    let pat = w.get("pat").and_then(|v| v.as_str()).unwrap_or("");
    s.set_pattern(pats.iter().position(|m| *m == pat).map(|i| i as i32).unwrap_or(-1));
    s.set_cols(w.get("cols").and_then(|v| v.as_f64()).unwrap_or(1.0) as i32);
    s.set_rows(w.get("rows").and_then(|v| v.as_f64()).unwrap_or(1.0) as i32);
    let c = a.p.canvas();
    s.set_cw(c.cw as i32);
    s.set_ch(c.ch as i32);
    s.set_canvas_name(c.name.clone().into());
    s.set_wall_name(w.get("name").and_then(|v| v.as_str()).unwrap_or("").into());
    let pm = tilesmith_render::render(c);
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height());
    s.set_canvas(slint::Image::from_rgba8_premultiplied(buf));
    s.set_data(Rc::new(slint::VecModel::from(data(&a.p))).into());
}

/// takes the panel's values into the selected wall
fn take(ui: &AppWindow, a: &mut App) {
    let s = ui.global::<S>();
    let models = tables().model_names();
    let pats = patterns();
    let w = a.p.wall_mut();
    if let Some(m) = models.get(s.get_model().max(0) as usize) {
        if w.get("preset").and_then(|v| v.as_str()) != Some(m) {
            w.insert("preset".into(), json!(m));
            // a built-in model brings its own figures (applyPreset)
            if let Some(q) = tables().model(m) {
                for (k, v) in [("wmm", q.wmm), ("hmm", q.hmm), ("tw", q.pxw), ("th", q.pxh), ("pitch", q.pitch), ("kg", q.kg), ("wmax", q.wmax), ("dmm", q.dmm)] {
                    w.insert(k.into(), tilesmith_core::project::num(v));
                }
            }
        }
    }
    if let Some(p) = pats.get(s.get_pattern().max(0) as usize) {
        w.insert("pat".into(), json!(p));
    }
    w.insert("cols".into(), json!(s.get_cols().clamp(1, 64)));
    w.insert("rows".into(), json!(s.get_rows().clamp(1, 64)));
}

pub fn run() -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let a = Rc::new(RefCell::new(App { p: Project::default() }));
    let s = ui.global::<S>();
    s.set_version(format!("Rust {}", env!("CARGO_PKG_VERSION")).into());
    s.set_models(Rc::new(slint::VecModel::from(tables().model_names().into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
    s.set_patterns(Rc::new(slint::VecModel::from(patterns().into_iter().map(slint::SharedString::from).collect::<Vec<_>>())).into());
    if let Some(p) = files::autoload() {
        a.borrow_mut().p = p;
    }
    show(&ui, &a.borrow());
    let wk = ui.as_weak();
    let ab = a.clone();
    s.on_changed(move || {
        let ui = wk.unwrap();
        take(&ui, &mut ab.borrow_mut());
        show(&ui, &ab.borrow());
        files::autosave(&ab.borrow().p);
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_next_pattern(move || {
        let ui = wk.unwrap();
        let s = ui.global::<S>();
        s.set_pattern((s.get_pattern() + 1) % patterns().len() as i32);
        take(&ui, &mut ab.borrow_mut());
        show(&ui, &ab.borrow());
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_new_project(move || {
        let ui = wk.unwrap();
        ab.borrow_mut().p = Project::default();
        show(&ui, &ab.borrow());
        ui.global::<S>().set_status("New project".into());
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_open_project(move || {
        let ui = wk.unwrap();
        match files::open() {
            Some(Ok((p, name))) => {
                ab.borrow_mut().p = p;
                show(&ui, &ab.borrow());
                ui.global::<S>().set_status(format!("Opened {name}").into());
            }
            Some(Err(e)) => ui.global::<S>().set_status(e.into()),
            None => {}
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_save_project(move || {
        let ui = wk.unwrap();
        if let Some(r) = files::save(&ab.borrow().p) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_export_png(move || {
        let ui = wk.unwrap();
        if let Some(r) = files::export_png(&ab.borrow().p) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    accent::follow(&ui);
    ui.run()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).unwrap();
    run().unwrap();
}
