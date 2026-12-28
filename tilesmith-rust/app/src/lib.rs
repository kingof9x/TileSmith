//! TileSmith's app: keeps the open project, draws the canvas and fills the window (ui/app.slint) with it.
slint::include_modules!();

use panel::Edit;
use serde_json::json;
use slint::Model;
use std::cell::RefCell;
use std::rc::Rc;
use tilesmith_core::info::RowKind;
use tilesmith_core::undo::Undo;
use tilesmith_core::view::{Guides, TileDrag};
use tilesmith_core::{tables, Project};

mod accent;
#[cfg(target_os = "android")]
mod android;
mod bug;
#[cfg(windows)]
mod crash;
#[cfg(not(target_os = "android"))]
mod feed;
mod files;
#[cfg(not(target_os = "android"))]
mod gpu;
mod icons;
mod info;
mod lang;
mod out;
mod panel;
mod tray;
mod video;

struct App {
    p: Project,
    ui: panel::Ui,
    icons: panel::Icons,
    items: Rc<slint::VecModel<Item>>,
    /// the viewport's zoom (screen px per canvas px), a drag in progress and the snap guides it shows
    z: f64,
    drag: Option<Drag>,
    guides: Guides,
    un: Undo,
    /// Engineering data sections the user closed
    closed: std::collections::HashSet<String>,
    /// the canvas being animated (what does not move, drawn once)
    anim: RefCell<Option<tilesmith_render::Anim>>,
    /// the power tray: the cable picked by a click (or being dragged), whose tiles light up on the canvas
    tray_pick: String,
}

/// what a press in the viewport started
enum Drag {
    /// moving the selected wall from sx, sy; the press was at canvas cx, cy
    Wall {
        sx: i64,
        sy: i64,
        cx: f64,
        cy: f64,
    },
    Gone(TileDrag),
    /// Mark half tiles
    Half(TileDrag),
    /// hand wiring (true = power)
    Wire(TileDrag, bool),
    /// picking faulty tiles: last point, last tile, adding (true) or taking away
    Glk(Option<(f64, f64)>, Option<String>, Option<bool>),
}

fn n2(v: f64) -> String {
    format!("{}", (v * 100.0).round() / 100.0)
}

/// a dashed line as path commands (on and off lengths in canvas pixels)
fn dash(o: &mut String, (x0, y0): (f64, f64), (x1, y1): (f64, f64), on: f64, off: f64) {
    let len = (x1 - x0).hypot(y1 - y0);
    if len <= 0.0 {
        return;
    }
    let (ux, uy) = ((x1 - x0) / len, (y1 - y0) / len);
    let mut t = 0.0;
    while t < len {
        let e = (t + on).min(len);
        o.push_str(&format!(
            "M {} {} L {} {} ",
            n2(x0 + ux * t),
            n2(y0 + uy * t),
            n2(x0 + ux * e),
            n2(y0 + uy * e)
        ));
        t = e + off;
    }
}

fn rect_path(o: &mut String, x: f64, y: f64, w: f64, h: f64, d: Option<(f64, f64)>) {
    let c = [(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)];
    for k in 0..4 {
        match d {
            Some((on, off)) => dash(o, c[k], c[k + 1], on, off),
            None => o.push_str(&format!(
                "M {} {} L {} {} ",
                n2(c[k].0),
                n2(c[k].1),
                n2(c[k + 1].0),
                n2(c[k + 1].1)
            )),
        }
    }
}

/// the viewport's marks over the canvas (vpDraw): wall outlines (the selected one solid when there are several),
/// removed tiles while removing tiles, and the snap guides of a wall being dragged
/// and the picked faulty tiles while picking them: fill, dashed outline
fn overlay_all(a: &App) -> ([String; 4], [String; 2]) {
    let z = a.z.max(0.001);
    let c = a.p.canvas();
    let (mut sel, mut other, mut gone, mut guide) =
        (String::new(), String::new(), String::new(), String::new());
    for (i, w) in c.walls.iter().enumerate() {
        let (ww, wh) = tilesmith_core::actions::wall_size(w);
        let g = |k: &str| w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        if i == c.cur && c.walls.len() > 1 {
            rect_path(&mut sel, g("ox"), g("oy"), ww as f64, wh as f64, None);
        } else {
            rect_path(
                &mut other,
                g("ox"),
                g("oy"),
                ww as f64,
                wh as f64,
                Some((6.0 / z, 4.0 / z)),
            );
        }
        if a.ui.edit == Edit::Gone && i == c.cur {
            let (tw, th, cols) = (g("tw"), g("th"), g("cols") as i64);
            let d = Some((5.0 / z, 4.0 / z));
            for q in w
                .get("gone")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                let (Some(cc), Some(r)) = (
                    q.get(0).and_then(|v| v.as_f64()),
                    q.get(1).and_then(|v| v.as_f64()),
                ) else {
                    continue;
                };
                if cc as i64 >= cols {
                    continue;
                }
                let (x, y) = (g("ox") + cc * tw, g("oy") + r * th);
                let m = tw.min(th) * 0.18;
                rect_path(
                    &mut gone,
                    x + 2.0 / z,
                    y + 2.0 / z,
                    tw - 4.0 / z,
                    th - 4.0 / z,
                    d,
                );
                let (mx, my) = (x + tw / 2.0, y + th / 2.0);
                dash(
                    &mut gone,
                    (mx - m, my - m),
                    (mx + m, my + m),
                    5.0 / z,
                    4.0 / z,
                );
                dash(
                    &mut gone,
                    (mx + m, my - m),
                    (mx - m, my + m),
                    5.0 / z,
                    4.0 / z,
                );
            }
        }
    }
    if matches!(a.drag, Some(Drag::Wall { .. })) {
        let (cw, ch, e) = (c.cw as f64, c.ch as f64, 30.0 / z);
        if let Some(v) = a.guides.v {
            dash(&mut guide, (v, -e), (v, ch + e), 6.0 / z, 4.0 / z);
        }
        if let Some(h) = a.guides.h {
            dash(&mut guide, (-e, h), (cw + e, h), 6.0 / z, 4.0 / z);
        }
    }
    let (mut gf, mut gs) = (String::new(), String::new());
    if a.ui.edit == Edit::Glk {
        if let Some(w) = c.walls.get(c.cur) {
            let g = |k: &str| w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
            let pc = tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(w));
            for (k, _) in tilesmith_render::glitch::arr(w) {
                let Some(&j) = tilesmith_render::glitch::key_of(&k).and_then(|e| pc.by.get(&e))
                else {
                    continue;
                };
                let p = &pc.list[j];
                let (x, y, pw, ph) = (
                    g("ox") + p.x as f64,
                    g("oy") + p.y as f64,
                    p.w as f64,
                    p.h as f64,
                );
                rect_path(&mut gf, x, y, pw, ph, None);
                rect_path(
                    &mut gs,
                    x + 2.0 / z,
                    y + 2.0 / z,
                    pw - 4.0 / z,
                    ph - 4.0 / z,
                    Some((7.0 / z, 5.0 / z)),
                );
            }
        }
    }
    let e = |s: String| if s.is_empty() { "M 0 0".to_string() } else { s };
    ([sel, other, gone, guide].map(e), [gf, gs].map(e))
}

/// the animation clock in seconds (T in today's app)
pub fn clock() -> f64 {
    use std::sync::OnceLock;
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

/// draws the canvas and the viewport marks
fn show_canvas(ui: &AppWindow, a: &App) {
    draw_canvas(ui, a);
    show_marks(ui, a);
}

thread_local! {
    /// the moving canvas is kept as it is through this redraw (see the LED build button)
    static KEEP_PIC: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// only the canvas picture (each frame of a moving pattern)

fn draw_canvas(ui: &AppWindow, a: &App) {
    if KEEP_PIC.with(|x| x.get()) {
        return;
    }
    land(a);
    let s = ui.global::<S>();
    let c = a.p.canvas();
    s.set_cw(c.cw as i32);
    s.set_ch(c.ch as i32);
    let t = clock();
    // on the graphics card when it is ready: the still parts go to the card once and it draws the moving patterns
    #[cfg(not(target_os = "android"))]
    {
        let pic = GPU.with(|g| {
            let mut g = g.borrow_mut();
            let g = g.as_mut()?;
            if !g.fits(c) {
                if g.on_card() {
                    files::log(&format!("canvas {}x{} too big for the graphics card: drawn on the CPU", c.cw, c.ch));
                }
                g.unload();
                return None;
            }
            let t0 = std::time::Instant::now();
            let sc = tilesmith_render::scene::Scene::new(c, &a.p.s, a.p.ac, t);
            let t1 = t0.elapsed();
            let kinds: Vec<String> = sc.walls.iter().map(|w| format!("{:?}", w.kind)).collect();
            g.load(sc);
            let img = g.draw(c, &a.p.s, t);
            files::log(&format!(
                "canvas {}x{} on the graphics card: still parts {:.1} ms, sent {:.1} ms, moving walls {:?}",
                c.cw,
                c.ch,
                t1.as_secs_f64() * 1000.0,
                (t0.elapsed() - t1).as_secs_f64() * 1000.0,
                kinds
            ));
            img
        });
        if let Some(img) = pic {
            *a.anim.borrow_mut() = None;
            set_pic(ui, a.p.ac, img);
            return;
        }
    }
    // a canvas with moving patterns keeps what does not move, so each frame only redraws the moving walls
    let mut an = tilesmith_render::Anim::new(c, &a.p.s, a.p.ac, t);
    match &mut an {
        Some(x) => put_anim(ui, a.p.ac, x),
        None => put_canvas(
            ui,
            a.p.ac,
            &tilesmith_render::render_at(c, &a.p.s, a.p.ac, t),
        ),
    }
    *a.anim.borrow_mut() = an;
}

#[cfg(not(target_os = "android"))]
thread_local! {
    /// the canvas drawing on the graphics card, once the window has set up wgpu
    static GPU: RefCell<Option<gpu::Gpu>> = const { RefCell::new(None) };
}

/// " · GPU" when the canvas is drawn on the graphics card, " · CPU" otherwise (next to the fps)
fn where_drawn() -> &'static str {
    #[cfg(not(target_os = "android"))]
    if GPU.with(|g| g.borrow().as_ref().is_some_and(|g| g.on_card())) {
        return " · GPU";
    }
    " · CPU"
}

/// frame timing for the log: gaps between screen refreshes and time spent drawing, written once a second
#[derive(Default)]
struct Stats {
    last: Option<std::time::Instant>,
    gaps: Vec<f64>,
    draws: Vec<f64>,
    since: Option<std::time::Instant>,
}

impl Stats {
    fn tick(&mut self) {
        let now = std::time::Instant::now();
        if let Some(l) = self.last {
            self.gaps.push((now - l).as_secs_f64() * 1000.0);
        }
        self.last = Some(now);
    }
    fn drawn(&mut self, ms: f64) {
        self.draws.push(ms);
    }
    fn report(&mut self, fps: f64, at: &str) {
        let since = *self.since.get_or_insert_with(std::time::Instant::now);
        if self.gaps.is_empty() {
            self.last = None;
            return;
        }
        if since.elapsed().as_secs_f64() < 1.0 {
            return;
        }
        let f = |v: &[f64]| {
            if v.is_empty() {
                return "-".to_string();
            }
            let mx = v.iter().cloned().fold(0.0, f64::max);
            let mn = v.iter().cloned().fold(f64::MAX, f64::min);
            format!(
                "{:.1}/{:.1}/{:.1}",
                mn,
                v.iter().sum::<f64>() / v.len() as f64,
                mx
            )
        };
        let late = self.gaps.iter().filter(|g| **g > 20.0).count();
        files::log(&format!(
            "{fps:.0} fps{at}: refresh gap min/avg/max {} ms ({} refreshes, {late} over 20 ms), canvas draw min/avg/max {} ms ({} drawn)",
            f(&self.gaps),
            self.gaps.len(),
            f(&self.draws),
            self.draws.len()
        ));
        self.gaps.clear();
        self.draws.clear();
        self.since = Some(std::time::Instant::now());
    }
}

thread_local! {
    static STATS: RefCell<Stats> = RefCell::new(Stats::default());
}

thread_local! {
    /// window frames drawn while a pattern moves, since the frame rate was last read (the fps next to the zoom)
    static FRAMES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn put_canvas(ui: &AppWindow, cv: usize, pm: &tilesmith_render::tiny_skia::Pixmap) {
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
        pm.data(),
        pm.width(),
        pm.height(),
    );
    set_pic(ui, cv, slint::Image::from_rgba8_premultiplied(buf));
}

thread_local! {
    /// the moving canvas's frames handed to the window: three pictures used in turn, each redrawn in place where walls
    /// move (one is on screen, the one just taken off may still be held by the window); the Anim and canvas they
    /// belong to, and which one is on screen
    static FB: RefCell<(u64, usize, usize, [Option<slint::SharedPixelBuffer<slint::Rgba8Pixel>>; tilesmith_render::PICS])> = const { RefCell::new((0, 0, 0, [None, None, None])) };
}

/// a new moving canvas to the window: its first frame becomes all three pictures, and the Anim keeps no copy of its own
fn put_anim(ui: &AppWindow, cv: usize, an: &mut tilesmith_render::Anim) {
    let pm = an.take_frame();
    let (w, h) = (pm.width(), pm.height());
    let b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(pm.data(), w, h);
    let more =
        || Some(slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(pm.data(), w, h));
    FB.with(|fb| *fb.borrow_mut() = (an.id, 0, cv, [Some(b.clone()), more(), more()]));
    set_pic(ui, cv, slint::Image::from_rgba8_premultiplied(b));
}

/// a frame being drawn on the drawing thread while the window shows the last one: the Anim, the picture it draws
/// into (which one of the two) and the canvas
struct Job {
    an: tilesmith_render::Anim,
    buf: slint::SharedPixelBuffer<slint::Rgba8Pixel>,
    k: usize,
    cv: usize,
    snap: std::sync::Arc<(
        tilesmith_core::project::Canvas,
        serde_json::Map<String, serde_json::Value>,
    )>,
    t: f64,
}

thread_local! {
    /// the drawing thread (kept, so what it keeps between frames stays), the frame on it, and the canvas and
    /// settings it draws (copied once for each set-up of the moving canvas)
    static WORKER: RefCell<Option<(std::sync::mpsc::Sender<Job>, std::sync::mpsc::Receiver<Job>)>> = const { RefCell::new(None) };
    static FLY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static SNAP: RefCell<Option<(u64, std::sync::Arc<(tilesmith_core::project::Canvas, serde_json::Map<String, serde_json::Value>)>)>> = const { RefCell::new(None) };
}

fn worker() -> bool {
    WORKER.with(|w| {
        let mut w = w.borrow_mut();
        if w.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            let (tx2, rx2) = std::sync::mpsc::channel::<Job>();
            let ok = std::thread::Builder::new()
                .name("canvas frames".into())
                .spawn(move || {
                    while let Ok(mut j) = rx.recv() {
                        let (w, h) = (j.buf.width(), j.buf.height());
                        // copied first if something still holds this picture (a display showing it)
                        j.an.step_into(&j.snap.0, &j.snap.1, j.t, j.buf.make_mut_bytes(), w, h);
                        if tx2.send(j).is_err() {
                            break;
                        }
                    }
                });
            if ok.is_err() {
                return false;
            }
            *w = Some((tx, rx2));
        }
        true
    })
}

/// the frame on the drawing thread, back: the Anim back in its place and the picture back in FB; Some(picture) when
/// it is this canvas's next frame
fn land(a: &App) -> Option<(usize, usize)> {
    if !FLY.with(|f| f.replace(false)) {
        return None;
    }
    let j = WORKER.with(|w| w.borrow().as_ref().and_then(|(_, rx)| rx.recv().ok()))?;
    let (k, cv, id) = (j.k, j.cv, j.an.id);
    let ok = FB.with(|fb| {
        let mut fb = fb.borrow_mut();
        if fb.0 == id && fb.2 == cv && fb.3[k].is_none() {
            fb.3[k] = Some(j.buf);
            true
        } else {
            false
        }
    });
    let dead = j.an.dead();
    if let Ok(mut x) = a.anim.try_borrow_mut() {
        if x.is_none() {
            *x = Some(j.an);
        }
    }
    (ok && !dead).then_some((k, cv))
}

/// the next frame of a moving canvas: the one drawn while the window showed the last goes on screen, and the one
/// after it is drawn on the drawing thread (into the picture not on screen) while the window shows it. False when
/// the pictures are not this Anim's or nothing moves any more (set it up again)
fn step_anim(ui: &AppWindow, a: &App) -> bool {
    let cv = a.p.ac;
    if let Some((k, c)) = land(a) {
        let img = FB.with(|fb| {
            let mut fb = fb.borrow_mut();
            fb.1 = k;
            fb.3[k].clone()
        });
        if let (Some(b), true) = (img, c == cv) {
            set_pic(ui, cv, slint::Image::from_rgba8_premultiplied(b));
        }
    }
    let Some(an) = a.anim.borrow_mut().take() else {
        return false;
    };
    if an.dead() {
        return false;
    }
    let job = FB.with(|fb| {
        let mut fb = fb.borrow_mut();
        if fb.0 != an.id || fb.2 != cv {
            return Err(an);
        }
        let k = (fb.1 + 1) % tilesmith_render::PICS;
        match fb.3[k].take() {
            Some(buf) => Ok((buf, k, an)),
            None => Err(an),
        }
    });
    let (buf, k, an) = match job {
        Ok(j) => j,
        Err(an) => {
            *a.anim.borrow_mut() = Some(an);
            return false;
        }
    };
    let snap = SNAP.with(|sn| {
        let mut sn = sn.borrow_mut();
        match sn.as_ref() {
            Some((id, x)) if *id == an.id => x.clone(),
            _ => {
                let x = std::sync::Arc::new((a.p.canvas().clone(), a.p.s.clone()));
                *sn = Some((an.id, x.clone()));
                x
            }
        }
    });
    if !worker() {
        *a.anim.borrow_mut() = Some(an);
        return false;
    }
    let sent = WORKER.with(|w| {
        w.borrow().as_ref().map(|(tx, _)| {
            tx.send(Job {
                an,
                buf,
                k,
                cv,
                snap,
                t: clock(),
            })
        })
    });
    match sent {
        Some(Ok(())) => {
            FLY.with(|f| f.set(true));
            true
        }
        Some(Err(e)) => {
            // the drawing thread is gone: back to drawing here next time
            let j = e.0;
            FB.with(|fb| fb.borrow_mut().3[j.k] = Some(j.buf));
            *a.anim.borrow_mut() = Some(j.an);
            WORKER.with(|w| *w.borrow_mut() = None);
            false
        }
        None => false,
    }
}

/// the edited canvas's new picture: in the viewport and on every display showing it
fn set_pic(ui: &AppWindow, cv: usize, img: slint::Image) {
    out::push(cv, &img);
    ui.global::<S>().set_canvas(img);
}

/// the next frame of the moving patterns
fn step_canvas(ui: &AppWindow, a: &App) {
    #[cfg(not(target_os = "android"))]
    {
        let pic = GPU.with(|g| {
            let mut g = g.borrow_mut();
            let g = g.as_mut().filter(|g| g.moving())?;
            g.draw(a.p.canvas(), &a.p.s, clock())
        });
        if let Some(img) = pic {
            set_pic(ui, a.p.ac, img);
            return;
        }
    }
    if !step_anim(ui, a) {
        draw_canvas(ui, a);
    }
}

fn show_marks(ui: &AppWindow, a: &App) {
    let v = ui.global::<V>();
    let ([sel, other, gone, guide], [gf, gs]) = overlay_all(a);
    v.set_ol_glkf(gf.into());
    v.set_ol_glk(gs.into());
    v.set_ol_sel(sel.into());
    v.set_ol_other(other.into());
    v.set_ol_gone(gone.into());
    v.set_ol_guide(guide.into());
    let hi = tray::hi_path(&a.p, &a.tray_pick);
    v.set_ol_hi(if hi.is_empty() {
        "M 0 0".into()
    } else {
        hi.into()
    });
    // Locations: chips for the strip, and a tag on each wall of this canvas that is in one
    use tilesmith_core::sets::{hidden, zone_of, zones};
    let zs = zones(&a.p);
    let hid = hidden(&a.p);
    let chips: Vec<Act> = zs
        .iter()
        .map(|z| Act {
            a: "zhide".into(),
            v: z.id.to_string().into(),
            label: z.name.clone().into(),
            on: !hid.contains(&z.id),
            enabled: true,
            col: panel::hex(&z.c),
            ..Default::default()
        })
        .collect();
    let tags: Vec<ZTag> =
        a.p.canvas()
            .walls
            .iter()
            .filter_map(|w| {
                let z = zs.iter().find(|z| z.id == zone_of(&a.p, w))?;
                let (ww, wh) = tilesmith_core::actions::wall_size(w);
                let g = |k: &str| w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                let name = w
                    .get("name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Wall");
                let hidden = hid.contains(&z.id);
                Some(ZTag {
                    x: g("ox"),
                    y: g("oy"),
                    w: ww as f32,
                    h: wh as f32,
                    c: panel::hex(&z.c),
                    name: if hidden {
                        name.into()
                    } else {
                        z.name.clone().into()
                    },
                    hidden,
                })
            })
            .collect();
    v.set_zany_hidden(!hid.is_empty());
    v.set_zchips(Rc::new(slint::VecModel::from(chips)).into());
    v.set_ztags(Rc::new(slint::VecModel::from(tags)).into());
}

/// which hand-wiring mode a press on the selected wall draws in (manWiring())
fn man_wiring(a: &App) -> Option<bool> {
    match a.ui.edit {
        Edit::Wire if a.p.get_s("wmode") == "Manual" => Some(false),
        Edit::PWire if a.p.get_s("pmode") == "Manual" => Some(true),
        _ => None,
    }
}

/// a press in the viewport at canvas x, y: starts a wall drag, a tile edit or a pan
fn vp_down(a: &mut App, x: f64, y: f64) -> &'static str {
    let hit = a.p.hit_wall(x, y);
    let cur = a.p.canvas().cur;
    if hit == Some(cur) {
        if a.ui.edit == Edit::Glk {
            let mut d = Drag::Glk(None, None, None);
            gl_drag(a, &mut d, x, y);
            a.drag = Some(d);
            return "tile";
        }
        if a.ui.edit == Edit::Gone {
            let mut d = TileDrag::default();
            a.p.gone_drag(&mut d, x, y, true);
            a.drag = Some(Drag::Gone(d));
            return "tile";
        }
        if a.ui.edit == Edit::Half {
            let mut d = TileDrag::default();
            a.p.half_drag(&mut d, x, y, true);
            a.drag = Some(Drag::Half(d));
            return "tile";
        }
        if let Some(pw) = man_wiring(a) {
            let mut d = TileDrag::default();
            let (_, m) = a.p.wire_drag(&mut d, x, y, true, pw);
            a.ui.msg = m.unwrap_or_default();
            a.drag = Some(Drag::Wire(d, pw));
            return "tile";
        }
    }
    match hit {
        Some(i) if a.ui.edit == Edit::None => {
            a.p.select_wall(i);
            let w = a.p.wall();
            let g = |k: &str| w.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
            a.drag = Some(Drag::Wall {
                sx: g("ox"),
                sy: g("oy"),
                cx: x,
                cy: y,
            });
            "wall"
        }
        _ => {
            a.drag = None;
            "pan"
        }
    }
}

/// the mouse moved while pressed (pans are handled by the window)
fn vp_drag(a: &mut App, x: f64, y: f64, alt: bool) {
    let cur = a.p.canvas().cur;
    match &mut a.drag {
        Some(Drag::Wall { sx, sy, cx, cy }) => {
            let (nx, ny) = (
                (*sx as f64 + x - *cx).round(),
                (*sy as f64 + y - *cy).round(),
            );
            let (nx, ny, g) = if alt {
                (nx as i64, ny as i64, Guides::default())
            } else {
                a.p.snap_pos(cur, nx, ny, a.z)
            };
            a.guides = g;
            a.p.move_wall(cur, nx, ny);
        }
        Some(Drag::Gone(d)) => {
            a.p.gone_drag(d, x, y, false);
        }
        Some(Drag::Half(d)) => {
            a.p.half_drag(d, x, y, false);
        }
        Some(Drag::Glk(..)) => {
            let mut d = a.drag.take().unwrap();
            gl_drag(a, &mut d, x, y);
            a.drag = Some(d);
        }
        Some(Drag::Wire(d, pw)) => {
            let pw = *pw;
            let (ch, m) = a.p.wire_drag(d, x, y, false, pw);
            if ch {
                a.ui.msg = m.unwrap_or_default();
            }
        }
        None => {}
    }
}

/// glDrag(): picking faulty tiles along the drag from the last point to x, y on the selected wall
fn gl_drag(a: &mut App, d: &mut Drag, x: f64, y: f64) {
    let Drag::Glk(last, tile, brush) = d else {
        return;
    };
    let (cc, i) = (a.p.ac, a.p.canvas().cur);
    let m = a.p.wall().clone();
    let pc = tilesmith_core::eng::pieces(&tilesmith_core::eng::W::of(&m));
    let g = |k: &str| m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (x0, y0) = last.unwrap_or((x, y));
    let q = g("tw").min(g("th")).max(1.0) / 4.0;
    let n = ((x - x0).hypot(y - y0) / q).ceil().max(1.0) as usize;
    for k in 1..=n {
        let (px, py) = (
            x0 + (x - x0) * k as f64 / n as f64,
            y0 + (y - y0) * k as f64 / n as f64,
        );
        let Some((_, j)) = tilesmith_core::view::piece_at(&m, &pc, px - g("ox"), py - g("oy"))
        else {
            continue;
        };
        let key = pc.list[j].key.clone();
        if tile.as_deref() == Some(key.as_str()) {
            continue;
        }
        tilesmith_render::glitch::pick(a.p.wall_mut(), cc, i, &key, brush);
        *tile = Some(key);
    }
    *last = Some((x, y));
}

/// glGo(): Start / Stop tile faults (panel and toolbar)
fn gl_go(a: &mut App) -> Option<String> {
    use tilesmith_render::glitch;
    let p = &mut a.p;
    if p.get_b("glOn") {
        p.set_value("glOn", json!(false));
        glitch::reset();
        return None;
    }
    let random = p.get_s("glPick") == "Random";
    if !random && !p.canvas().walls.iter().any(|w| !glitch::arr(w).is_empty()) {
        return Some("Pick the faulty tiles first: click Pick tiles under Tile faults, then click tiles in the viewport.".into());
    }
    if a.ui.edit == Edit::Glk {
        a.ui.edit = Edit::None;
    }
    p.set_value("glOn", json!(true));
    gl_on_change(p, true);
    None
}

/// glOnChange(): tile faults switched on or off: the old faults and repairs are forgotten, and new random tiles are
/// rolled when switched on and set to Random
fn gl_on_change(p: &mut Project, on: bool) {
    tilesmith_render::glitch::reset();
    if on && p.get_s("glPick") == "Random" {
        gl_roll(p);
    }
}

fn gl_roll(p: &mut Project) {
    let n = p.get_f("glN").max(1.0) as usize;
    tilesmith_render::glitch::roll(&mut p.cvs, n);
}

/// the press ended: a moved wall is pushed clear of the others; a click on a wall selects it
fn vp_up(a: &mut App, x: f64, y: f64, alt: bool, moved: bool) -> String {
    let name = a.p.get_s("name");
    let l = match a.drag.take() {
        Some(Drag::Wall { .. }) => {
            if moved && !alt {
                let cur = a.p.canvas().cur;
                a.p.keep_gap(cur);
            }
            if moved {
                format!("Moved {}", if name.is_empty() { "wall" } else { &name })
            } else {
                "Select wall".into()
            }
        }
        Some(Drag::Gone(_)) => "Removed or restored tiles".into(),
        Some(Drag::Half(_)) => "Marked half tiles".into(),
        Some(Drag::Glk(..)) => "Picked faulty tiles".into(),
        Some(Drag::Wire(_, pw)) => if pw { "Wired power" } else { "Wired data" }.into(),
        None => {
            if !moved {
                if let Some(i) = a.p.hit_wall(x, y) {
                    a.p.select_wall(i);
                }
            }
            "Select wall".into()
        }
    };
    a.guides = Guides::default();
    l
}

/// unLabel(): "Columns → 8": the setting's label and its new value as the control shows it
fn set_label(a: &App, k: &str, t: &str) -> String {
    let f = a
        .items
        .iter()
        .flat_map(|i| [i.fa, i.fb])
        .find(|f| f.key == k);
    let Some(f) = f else { return "Change".into() };
    let v: String = match f.kind {
        1 => f
            .vals
            .iter()
            .position(|v| v == t)
            .and_then(|i| f.opts.row_data(i))
            .map(|s| s.to_string())
            .unwrap_or(t.into()),
        2 => if t == "true" { "on" } else { "off" }.into(),
        _ => t.into(),
    };
    let v = if v.chars().count() > 28 {
        format!("{}…", v.chars().take(27).collect::<String>())
    } else {
        v
    };
    format!("{} → {v}", f.label.chars().take(40).collect::<String>())
}

/// the button's own text ("Add wall"), or what a picture button does
fn act_label(a: &App, k: &str, v: &str) -> String {
    match k {
        "wsel" | "cvsel" => {
            return if k == "wsel" {
                "Select wall"
            } else {
                "Select canvas"
            }
            .into()
        }
        "wpat" => return "Data pattern".into(),
        "ppat" => return "Power pattern".into(),
        "sw" => return format!("Border color → {v}"),
        "zhide" => return "Hide or show a location".into(),
        "zshowall" => return "Show all locations".into(),
        _ => {}
    }
    a.items
        .iter()
        .flat_map(|i| i.acts.iter().collect::<Vec<_>>())
        .find(|x| x.a == k && x.v == v)
        .map(|x| x.label.trim().chars().take(44).collect())
        .unwrap_or_else(|| "Change".into())
}

/// long web addresses in a value can wrap: a zero-width space after each / _ - and . in them
fn breakable(v: &str) -> String {
    if !v.contains("://") {
        return v.to_string();
    }
    v.split(' ')
        .map(|w| {
            if w.contains("://") {
                w.chars()
                    .flat_map(|c| {
                        if "/_-.".contains(c) {
                            vec![c, '\u{200b}']
                        } else {
                            vec![c]
                        }
                    })
                    .collect()
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// the Engineering data column (info()); sections the user closed stay closed
fn data(a: &App) -> Vec<DataSection> {
    let mut out: Vec<DataSection> = tilesmith_core::info::sections(&a.p)
        .into_iter()
        .map(|x| DataSection {
            open: !a.closed.contains(&x.key),
            key: x.key.into(),
            title: x.title.into(),
            rows: Rc::new(slint::VecModel::from(
                x.rows
                    .into_iter()
                    .map(|r| KV {
                        k: r.k.into(),
                        v: breakable(&r.v).into(),
                        kind: match r.kind {
                            RowKind::Plain => 0,
                            RowKind::Warn => 1,
                            RowKind::Head => 2,
                        },
                    })
                    .collect::<Vec<_>>(),
            ))
            .into(),
            ..Default::default()
        })
        .collect();
    // the Signal path diagram goes after Redundancy
    if let Some((pm, tm)) = tilesmith_render::sig::sig_image(&a.p) {
        let at = out
            .iter()
            .position(|x| x.key == "red")
            .map(|i| i + 1)
            .unwrap_or(1);
        let ih = pm.height() as f32 / pm.width() as f32;
        let im = |p: &tilesmith_render::tiny_skia::Pixmap| {
            slint::Image::from_rgba8_premultiplied(
                slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                    p.data(),
                    p.width(),
                    p.height(),
                ),
            )
        };
        let note = KV {
            k: "Solid: P# lines. Dashed: R# backup lines. Pink dashes: fibre trunk.".into(),
            v: "".into(),
            kind: 3,
        };
        out.insert(
            at,
            DataSection {
                key: "sig".into(),
                title: "Signal path".into(),
                open: !a.closed.contains("sig"),
                rows: Rc::new(slint::VecModel::from(vec![note])).into(),
                img: im(&pm),
                txt: im(&tm),
                ih,
            },
        );
    }
    out
}

/// puts the project into the window: panel rows, canvas picture and figures
/// what the drawing needs from the project beyond the walls: the DVD logo, the crew and vest logo, the LED build
/// settings and length
fn keep_sync(p: &Project) {
    tilesmith_render::dvd::set_upload(p.keep.get("dvd").and_then(|v| v.as_str()));
    tilesmith_render::crew::set_crew(p.keep.get("crew"));
    tilesmith_render::crew::set_logo(p.keep.get("logo").and_then(|v| v.as_str()));
    let end = p
        .cvs
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == p.ac {
                tilesmith_render::build::end_of(p.canvas(), i)
            } else {
                tilesmith_render::build::end_of(c, i)
            }
        })
        .fold(0.0, f64::max);
    tilesmith_render::build::sync(clock(), &p.s, end);
    tilesmith_render::repair::sync(clock(), &p.s);
}

fn show(ui: &AppWindow, a: &App) {
    let s = ui.global::<S>();
    let c = a.p.canvas();
    s.set_canvas_name(c.name.clone().into());
    s.set_wall_name(
        a.p.wall()
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .into(),
    );
    show_canvas(ui, a);
    out::redraw_others(&a.p);
    s.set_data(Rc::new(slint::VecModel::from(data(a))).into());
    let fit: Vec<KV> = tilesmith_core::info::fit_check(&a.p)
        .into_iter()
        .map(|(t, ok)| KV {
            k: t.into(),
            v: "".into(),
            kind: if ok { 0 } else { 1 },
        })
        .collect();
    s.set_fit(Rc::new(slint::VecModel::from(fit)).into());
    put_items(&a.items, panel::items(&a.p, &a.ui, &a.icons));
    let l: Vec<slint::SharedString> = a.un.labels().into_iter().map(Into::into).collect();
    s.set_undo_labels(Rc::new(slint::VecModel::from(l)).into());
    s.set_redo_label(a.un.redo_label().unwrap_or("").into());
    s.set_tog_data(a.p.get_b("showData"));
    s.set_tog_pow(a.p.get_b("showPow"));
    s.set_tog_phase(a.p.get_b("phaseView"));
    s.set_dvd_on(a.p.get_b("dvdOn"));
    s.set_bld_on(tilesmith_render::build::active(clock()));
    s.set_gl_on(a.p.get_b("glOn"));
    // the buttons over the viewport: stop picking faulty tiles, Fix glitch
    s.set_gl_pick(a.ui.edit == Edit::Glk);
    s.set_gl_fix(
        a.p.get_b("glOn")
            && a.ui.edit != Edit::Glk
            && !tilesmith_render::repair::any()
            && tilesmith_render::glitch::count(&a.p.s, a.p.canvas(), a.p.ac, clock()) > 0,
    );
    s.set_hide_eng(a.p.get_b("hideEng"));
    tray::show(ui, &a.p, &a.tray_pick);
}

/// updates the panel rows in place, so a box being typed in keeps its focus
fn put_items(m: &slint::VecModel<Item>, new: Vec<Item>) {
    let n = new.len();
    for (i, it) in new.into_iter().enumerate() {
        if i < m.row_count() {
            m.set_row_data(i, it);
        } else {
            m.push(it);
        }
    }
    while m.row_count() > n {
        m.remove(m.row_count() - 1);
    }
}

/// one of the panel's settings changed: key and the text its control gives
fn set_key(a: &mut App, k: &str, t: &str) {
    // the crew list: name, skin, hair of member i
    if let Some(rest) = k.strip_prefix("crew:") {
        if let Some((i, f)) = rest.split_once(':') {
            if let (Ok(i), Ok(f)) = (i.parse::<usize>(), f.parse::<usize>()) {
                let mut cr = panel::crew_list(&a.p);
                if let Some(c) = cr.get_mut(i).and_then(|c| c.as_array_mut()) {
                    while c.len() < 5 {
                        c.push(json!(null));
                    }
                    c[f] = json!(t);
                }
                a.p.keep.insert("crew".into(), json!(cr));
            }
        }
        return;
    }
    if let Some(id) = k.strip_prefix("dispcv:") {
        if let Ok(i) = t.parse::<usize>() {
            a.ui.disp_pick.insert(id.to_string(), i);
        }
        return;
    }
    if let Some(rest) = k.strip_prefix("dist:") {
        if let Some((i, f)) = rest.split_once(':') {
            if let Ok(i) = i.parse::<usize>() {
                a.p.dist_set(i, f, t);
            }
        }
        return;
    }
    if let Some(rest) = k.strip_prefix("rp:") {
        let mut it = rest
            .split(':')
            .map(|x| x.parse::<usize>().unwrap_or(usize::MAX));
        if let (Some(i), Some(f)) = (it.next(), it.next()) {
            tilesmith_core::sets::rig_edit(&mut a.p, "set", i, f, t);
        }
        return;
    }
    for z in ["zc", "zn", "zw", "zg"] {
        if let Some(rest) = k.strip_prefix(z).and_then(|r| r.strip_prefix(':')) {
            tilesmith_core::sets::zinput(&mut a.p, z, rest, t);
            return;
        }
    }
    match k {
        "rcfg" => {
            a.p.set("rcfg", t);
            let preset = a.p.get_s("preset");
            if let Some(r) = a.ui.rc.iter_mut().find(|r| r.id == t) {
                if !r.models.contains(&preset) {
                    r.models.push(preset);
                    let _ = files::rc_store(r);
                }
            }
            tilesmith_core::rc::sync(&mut a.p, &a.ui.rc);
        }
        "rcVend" | "rcRev" => {
            let id = a.p.get_s("rcfg");
            if let Some(r) = a.ui.rc.iter_mut().find(|r| r.id == id) {
                if k == "rcVend" {
                    r.vendor = t.chars().take(60).collect();
                } else {
                    r.revision = t.chars().take(40).collect();
                }
                let _ = files::rc_store(r);
            }
            tilesmith_core::rc::sync(&mut a.p, &a.ui.rc);
        }
        "cunit" => {
            let was = a.p.get_s("cunit");
            if t == "m" || t == "ft" {
                tilesmith_core::sets::cunit_swap(&mut a.p, &was, t);
                a.p.set("cunit", t);
            }
        }
        // brandPick(): the first model of that brand
        "brand" => {
            if let Some(m) = tables()
                .model_names()
                .into_iter()
                .find(|m| panel::brand_of(m) == t)
            {
                a.p.set("preset", m);
            }
        }
        "cvName" => a.p.canvas_mut().name = t.chars().take(40).collect(),
        "bc" | "shadeC" | "boxCol" => {
            let h = t.trim();
            if h.len() == 7 && h.starts_with('#') && h[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                a.p.set(k, &h.to_lowercase());
            }
        }
        "tFind" => {
            a.ui.find = t.to_string();
            // an exact name picks it straight away (tFindPick)
            let v = t.trim();
            if v != "Custom"
                && (tables().model(v).is_some() || tilesmith_core::ut::get(&a.ui.ut, v).is_some())
            {
                pick_model(a, v);
            }
        }
        "utName" => a.ui.ut_name = t.to_string(),
        "gpuDraw" => {
            a.ui.gpu = t == "true";
            files::gpu_set(a.ui.gpu);
            files::gpu_way_reset();
            a.ui.note = Some(format!(
                "Drawing with the {} from the next start.",
                if a.ui.gpu { "graphics card" } else { "CPU" }
            ));
        }
        "preset" => pick_model(a, t),
        // Tile faults
        "glOn" => {
            let was = a.p.get_b("glOn");
            a.p.set(k, t);
            let on = a.p.get_b("glOn");
            if on != was {
                gl_on_change(&mut a.p, on);
            }
        }
        "glPick" => {
            a.p.set(k, t);
            if t == "Random" && a.p.get_b("glOn") {
                tilesmith_render::glitch::reset();
                gl_roll(&mut a.p);
            }
        }
        "glType" => {
            a.p.set(k, t);
            tilesmith_render::glitch::bump();
        }
        _ => {
            a.p.set(k, t);
            if tilesmith_core::ut::KEYS.contains(&k) {
                if let Some(m) = tilesmith_core::ut::auto(&mut a.p, &mut a.ui.ut) {
                    a.ui.note = Some(m);
                }
                files::ut_store(&a.ui.ut);
            }
        }
    }
    if a.ui.edit == Edit::Half && tables().get("HALF").get(a.p.get_s("preset")).is_none() {
        a.ui.edit = Edit::None;
    }
}

/// the hand-wiring lists (wman / pman): a new empty port or circuit, take off the last tile, or clear
fn man(a: &mut App, key: &str, op: &str) {
    let w = a.p.wall_mut();
    let mut m: Vec<serde_json::Value> = w
        .get(key)
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let empty = |v: &serde_json::Value| v.as_array().is_none_or(|a| a.is_empty());
    match op {
        "new" => {
            if m.last().is_none_or(|l| !empty(l)) {
                m.push(json!([]));
            }
        }
        "undo" => {
            while m.last().is_some_and(empty) {
                m.pop();
            }
            if let Some(l) = m.last_mut().and_then(|l| l.as_array_mut()) {
                l.pop();
            }
        }
        _ => m.clear(),
    }
    w.insert(key.into(), json!(m));
    a.ui.msg.clear();
}

/// picks a tile model for the selected wall: a built-in one (applyPreset) or one of your own
fn pick_model(a: &mut App, t: &str) {
    a.p.set("preset", t);
    if let Some(f) = tilesmith_core::ut::get(&a.ui.ut, t).copied() {
        tilesmith_core::ut::apply(&mut a.p, &f);
    }
    tilesmith_core::ut::sync(&mut a.p, &a.ui.ut);
    a.ui.ut_name.clear();
    a.ui.find.clear();
}

/// rcAdd(): adds a NovaStar receiving card file picked by the user to the library, linked to the current tile model,
/// and selects it for the current wall. A file already in the library is only linked.
fn rc_add(a: &mut App) -> Option<String> {
    let (name, data) = match files::rc_pick()? {
        Ok(x) => x,
        Err(e) => return Some(e),
    };
    let low = name.to_ascii_lowercase();
    let ext = if low.ends_with(".rcfgx") {
        "rcfgx"
    } else if low.ends_with(".rcfg") {
        "rcfg"
    } else {
        return Some("Pick a NovaStar receiving card file (.rcfg or .rcfgx).".into());
    };
    let id = tilesmith_core::rc::sha256_hex(&data);
    let preset = a.p.get_s("preset");
    let msg = if let Some(r) = a.ui.rc.iter_mut().find(|r| r.id == id) {
        if !r.models.contains(&preset) {
            r.models.push(preset.clone());
        }
        let _ = files::rc_store(r);
        format!(
            "{name} is already in your library ({}); it is now linked to {preset}.",
            tilesmith_core::rc::label(r)
        )
    } else {
        let r = tilesmith_core::rc::RcFile {
            id: id.clone(),
            name: name.chars().take(120).collect(),
            ext: ext.into(),
            size: data.len(),
            data,
            models: vec![preset.clone()],
            added: chrono::Utc::now()
                .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                .to_string(),
            ..Default::default()
        };
        if let Err(e) = files::rc_store(&r) {
            return Some(format!(
                "Could not save the receiving card file in this app: {e}"
            ));
        }
        a.ui.rc.push(r);
        format!("Added {name} to your receiving card files for {preset}. Fill in vendor / source and revision below.")
    };
    a.p.set("rcfg", &id);
    tilesmith_core::rc::sync(&mut a.p, &a.ui.rc);
    Some(msg)
}

/// a project was opened: its receiving card files join the library. Returns a line for the status bar, if any.
fn rc_opened(a: &mut App) -> Option<String> {
    if tilesmith_core::ut::from_project(&mut a.p, &mut a.ui.ut) {
        files::ut_store(&a.ui.ut);
    }
    tilesmith_core::ut::sync(&mut a.p, &a.ui.ut);
    let (touched, n) = tilesmith_core::rc::from_project(&a.p, &mut a.ui.rc);
    for id in touched {
        if let Some(r) = a.ui.rc.iter().find(|r| r.id == id) {
            let _ = files::rc_store(r);
        }
    }
    let lib = a.ui.rc.clone();
    tilesmith_core::rc::sync(&mut a.p, &lib);
    (n > 0).then(|| {
        format!(
            "Added {n} receiving card file{} from the project to your library.",
            if n > 1 { "s" } else { "" }
        )
    })
}

/// a panel button: action and value. Returns a line for the status bar, if any.
fn do_act(a: &mut App, act: &str, v: &str) -> Option<String> {
    let i = v.parse::<usize>().unwrap_or(0);
    let p = &mut a.p;
    match act {
        "cvsel" => p.select_canvas(i),
        "cvadd" => p.add_canvas(false),
        "cvdup" => p.add_canvas(true),
        "cvdel" => p.del_canvas(),
        "res" => p.res(v),
        "match" => p.fit_canvas(),
        "wsel" => p.select_wall(i),
        "wadd" => p.add_wall(false),
        "wdup" => p.add_wall(true),
        "wdel" => p.del_wall(),
        "arr" => p.arrange(v),
        "al" => p.align(v),
        "gclr" => p.restore_tiles(),
        "hclr" => {
            p.wall_mut().insert("half".into(), json!([]));
            p.wall_mut().insert("lay".into(), json!({}));
        }
        // toolbar toggles: data paths, power paths, phase colours, the Engineering data column
        "dwtog" => {
            let on = !p.get_b("showData");
            p.set_value("showData", json!(on));
            if !on && a.ui.edit == Edit::Wire {
                a.ui.edit = Edit::None;
            }
        }
        "pwtog" => {
            let on = !p.get_b("showPow");
            p.set_value("showPow", json!(on));
            if !on && a.ui.edit == Edit::PWire {
                a.ui.edit = Edit::None;
            }
        }
        "phtog" => {
            let on = !p.get_b("phaseView");
            p.set_value("phaseView", json!(on));
        }
        "engtog" => {
            let on = !p.get_b("hideEng");
            p.set_value("hideEng", json!(on));
        }
        "sw" => {
            p.set("bc", v);
        }
        "pspec" => p.apply_spec(),
        "rpadd" => tilesmith_core::sets::rig_edit(p, "add", 0, 0, ""),
        "rpdel" => tilesmith_core::sets::rig_edit(p, "del", i, 0, ""),
        "zadd" | "zdel" | "zup" | "zhide" | "zshowall" => {
            tilesmith_core::sets::zact(p, &act[1..], v.parse().unwrap_or(0))
        }
        "wpat" | "ppat" => {
            if let Some((m, c, d)) = panel::sig16().get(i) {
                let ks = if act == "wpat" {
                    ["wmode", "wcorner", "wdir"]
                } else {
                    ["pmode", "pcorner", "pwdir"]
                };
                for (k, x) in ks.iter().zip([m, c, d]) {
                    p.set_value(k, json!(x));
                }
            }
        }
        "hrowb" => p.half_row("bottom"),
        "hrowt" => p.half_row("top"),
        "gedit" | "wedit" | "pedit" | "hedit" | "gledit" => {
            let e = match act {
                "gedit" => Edit::Gone,
                "gledit" => Edit::Glk,
                "hedit" => Edit::Half,
                "wedit" => Edit::Wire,
                _ => Edit::PWire,
            };
            a.ui.edit = if a.ui.edit == e { Edit::None } else { e };
            a.ui.msg.clear();
            if a.ui.edit == Edit::Wire {
                p.set_value("showData", json!(true));
            }
            if a.ui.edit == Edit::PWire {
                p.set_value("showPow", json!(true));
            }
        }
        "wnew" => man(a, "wman", "new"),
        "wundo" => man(a, "wman", "undo"),
        "wclr" => man(a, "wman", "clr"),
        // power cable cards: a circuit chip draws onto that circuit, a spare one starts a new circuit
        "pcc" => {
            p.pc_to_manual();
            if v == "new" {
                tilesmith_core::view::PC_SEL.with(|c| c.set(None));
                man(a, "pman", "new");
            } else {
                tilesmith_core::view::PC_SEL.with(|c| c.set(Some(i)));
            }
            a.ui.edit = Edit::PWire;
            a.p.set_value("showPow", json!(true));
            a.ui.msg = format!(
                "Click or drag across tiles of {} in the viewport.",
                a.p.get_s("name")
            );
        }
        "pcx" => {
            let ac = p.ac;
            let c = p.canvas();
            let pl = tilesmith_core::power::power_plan(&p.s, &c.walls, ac);
            let first = pl.wall_seg.get(c.cur).map(|&si| {
                let sg = &pl.segs[si];
                let k0 = pl.pck0.get(c.cur).copied().unwrap_or(sg.k0);
                sg.c0 + (k0 - sg.k0).div_euclid(sg.n.max(1)) + 1
            });
            let need = pl
                .walls
                .get(c.cur)
                .map(|m| {
                    m.iter()
                        .map(|q| pl.c_cab(q.k) - first.unwrap_or(1) + 1)
                        .max()
                        .unwrap_or(1)
                })
                .unwrap_or(1)
                .max(1);
            let have = need.max(p.get_f("pcabs") as i64);
            match v {
                "add" => p.set_value("pcabs", json!((have + 1).min(24))),
                "rm" => p.set_value("pcabs", json!((have - 1).max(need))),
                _ => {
                    if a.ui.edit == Edit::PWire {
                        a.ui.edit = Edit::None;
                        a.ui.msg.clear();
                    } else {
                        a.p.pc_to_manual();
                        tilesmith_core::view::PC_SEL.with(|c| c.set(None));
                        man(a, "pman", "new");
                        a.ui.edit = Edit::PWire;
                        a.p.set_value("showPow", json!(true));
                        a.ui.msg = format!(
                            "Click or drag across tiles of {} in the viewport.",
                            a.p.get_s("name")
                        );
                    }
                }
            }
        }
        "pnew" => {
            tilesmith_core::view::PC_SEL.with(|c| c.set(None));
            man(a, "pman", "new")
        }
        "pundo" => man(a, "pman", "undo"),
        "pclr" => man(a, "pman", "clr"),
        "cidShow" => p.set_value("pat", json!("cabinet IDs")),
        "dadd" | "hadd" => {
            if let Err(e) = p.dist_add(act == "hadd") {
                return Some(e);
            }
        }
        "drm" => p.dist_rm(i),
        "binder" => {
            return files::fin(files::export_binder(p)).map(|r| r.unwrap_or_else(|e| e));
        }
        "cidPdf" => {
            if !tilesmith_render::binder::cid_any(p) {
                return Some(
                    "Wire the data first: the tiles get their IDs from the data wiring.".into(),
                );
            }
            return files::fin(files::export_cid(p)).map(|r| r.unwrap_or_else(|e| e));
        }
        "rcadd" => return rc_add(a),
        "tfpick" => pick_model(a, v),
        "utsave" => {
            let name = if a.ui.ut_name.is_empty() {
                p.get_s("preset")
            } else {
                a.ui.ut_name.clone()
            };
            let r = tilesmith_core::ut::save_cur(p, &mut a.ui.ut, &mut a.ui.rc, &name);
            return Some(match r {
                Ok((m, touched)) => {
                    files::ut_store(&a.ui.ut);
                    for r in a.ui.rc.iter().filter(|r| touched.contains(&r.id)) {
                        let _ = files::rc_store(r);
                    }
                    a.ui.ut_name.clear();
                    m
                }
                Err(e) => e,
            });
        }
        "utdel" => {
            let m = tilesmith_core::ut::del_cur(p, &mut a.ui.ut);
            files::ut_store(&a.ui.ut);
            a.ui.ut_name.clear();
            return m;
        }
        "rcdel" => {
            let id = p.get_s("rcfg");
            let Some(i) = a.ui.rc.iter().position(|r| r.id == id) else {
                return None;
            };
            let r = a.ui.rc.remove(i);
            files::rc_remove(&r.id);
            for c in p.cvs.iter_mut() {
                for w in c.walls.iter_mut() {
                    if w.get("rcfg").and_then(|v| v.as_str()) == Some(&r.id) {
                        w.insert("rcfg".into(), json!(""));
                    }
                }
            }
            p.set("rcfg", "");
            tilesmith_core::rc::sync(p, &a.ui.rc);
            return Some(format!(
                "Deleted {} from your library. Walls that used it now have no file.",
                r.name
            ));
        }
        "pcfg" => {
            tilesmith_core::rc::sync(p, &a.ui.rc);
            return files::fin(files::export_config(p)).map(|r| r.unwrap_or_else(|e| e));
        }
        "lbl" => {
            return files::fin(files::export_labels(p)).map(|r| r.unwrap_or_else(|e| e));
        }
        "bal" => {
            tilesmith_core::ds::ds_sync(p);
            let cables = tilesmith_core::ds::ds_cables(p);
            let name =
                p.s.get("dists")
                    .and_then(|v| v.as_array())
                    .and_then(|a| {
                        a.iter()
                            .find(|d| d.get("id").and_then(|x| x.as_str()) == Some(v))
                    })
                    .and_then(|d| d.get("name"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("The distro")
                    .to_string();
            let ch = tilesmith_core::ds::ds_balance(&mut p.s, v, &cables);
            return Some(if ch {
                format!("{name} balanced")
            } else {
                format!("{name} is already as even as it can be")
            });
        }
        "balall" => {
            tilesmith_core::ds::ds_sync(p);
            let cables = tilesmith_core::ds::ds_cables(p);
            let ids: Vec<String> =
                p.s.get("dists")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|d| d.get("id").and_then(|x| x.as_str()).map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
            let mut ch = false;
            for id in ids {
                if tilesmith_core::ds::ds_balance(&mut p.s, &id, &cables) {
                    ch = true;
                }
            }
            return Some(if ch {
                "Distros balanced".into()
            } else {
                "Already as even as they can be".into()
            });
        }
        "unpatch" => {
            let _ = tilesmith_core::ds::tray_patch(p, v, None);
        }
        "tray" => {
            let o = p.get_b("trayOpen");
            p.s.insert("trayOpen".into(), json!(!o));
        }
        // the DVD screensaver: on / off (top bar), and the uploaded logo (kept in the project file like today's app)
        "dvdgo" => {
            let on = !p.get_b("dvdOn");
            p.set_value("dvdOn", json!(on));
            if on {
                tilesmith_render::dvd::reset();
            }
        }
        // Technicians: vest logo, crew list
        "lf" => match files::pick_image(1200)? {
            Ok(u) => {
                p.keep.insert("logo".into(), json!(u));
            }
            Err(e) => return Some(e),
        },
        "lfx" => {
            p.keep.insert("logo".into(), serde_json::Value::Null);
        }
        "crsk" | "crface" | "crnoface" | "crrm" | "cradd" | "crrst" => {
            let mut cr = panel::crew_list(p);
            let (i, x) = v.split_once('|').unwrap_or((v, ""));
            let i = i.parse::<usize>().unwrap_or(usize::MAX);
            match act {
                "crsk" => {
                    if let Some(c) = cr.get_mut(i).and_then(|c| c.as_array_mut()) {
                        if c.len() > 1 {
                            c[1] = json!(x);
                        }
                    }
                }
                "crface" => match files::pick_image(256)? {
                    Ok(u) => {
                        if let Some(c) = cr.get_mut(i).and_then(|c| c.as_array_mut()) {
                            while c.len() < 3 {
                                c.push(json!(null));
                            }
                            c[2] = json!(u);
                        }
                    }
                    Err(e) => return Some(e),
                },
                "crnoface" => {
                    if let Some(c) = cr.get_mut(i).and_then(|c| c.as_array_mut()) {
                        if c.len() > 2 {
                            c[2] = json!(null);
                        }
                    }
                }
                "crrm" => {
                    if i < cr.len() {
                        cr.remove(i);
                    }
                }
                "cradd" => {
                    let n = cr.len();
                    let hair = [
                        "#2b1d14", "#4a3020", "#6b4a2b", "#14100c", "#0f0f0f", "#1c1410",
                    ][n % 6];
                    cr.push(json!(["", "#e0ac69", null, hair, ""]));
                }
                _ => cr = vec![],
            }
            p.keep.insert("crew".into(), json!(cr));
        }
        // Tile faults: Start / Stop, Clear picked tiles, New random tiles, Fix glitch
        "glgo" => return gl_go(a),
        "glclr" => {
            p.wall_mut().insert("glk".into(), json!([]));
            tilesmith_render::glitch::reset();
        }
        "glrnd" => gl_roll(p),
        "glfix" => {
            let t = clock();
            if p.cvs
                .iter()
                .enumerate()
                .any(|(i, c)| tilesmith_render::build::state(c, i, t).is_some())
            {
                return Some(
                    "Let the LED build finish (or press Stop) before fixing tiles.".into(),
                );
            }
            if a.ui.edit == Edit::Glk {
                a.ui.edit = Edit::None;
            }
            tilesmith_render::repair::fix(t, &a.p.s, &a.p.cvs);
        }
        // the LED build: Start, Stop, Reset, Play / Pause, and the top-bar Start / Stop LED Build
        "rs" => tilesmith_render::build::start(clock()),
        "bstop" => tilesmith_render::build::stop(),
        "brst" => tilesmith_render::build::reset(),
        "pp" => tilesmith_render::build::pause(clock()),
        "bldgo" => {
            if tilesmith_render::build::active(clock()) {
                tilesmith_render::build::stop()
            } else {
                tilesmith_render::build::start(clock())
            }
        }
        "dvdup" => match files::pick_image(2400)? {
            Ok(u) => {
                p.keep.insert("dvd".into(), json!(u));
                p.set_value("dvdSrc", json!("Uploaded image"));
            }
            Err(e) => return Some(e),
        },
        "pf" | "bxf" => {
            let r = files::pick_image(if act == "pf" { 8192 } else { 2048 })?;
            match r {
                Ok(u) => {
                    let w = p.wall_mut();
                    if act == "pf" {
                        w.insert("patImg".into(), json!(u));
                        w.insert("pat".into(), json!("custom"));
                    } else {
                        w.insert("boxImg".into(), json!(u));
                        w.insert("boxMode".into(), json!("Logo"));
                    }
                }
                Err(e) => return Some(e),
            }
        }
        _ => {}
    }
    None
}

/// runs a future that is already finished or finishes without waiting (wgpu's adapter list on desktop)
#[cfg(not(target_os = "android"))]
fn poll_now<F: std::future::Future>(f: F) -> Option<F::Output> {
    use std::task::{Context, Poll, Waker};
    let mut f = std::pin::pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    for _ in 0..1000 {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return Some(v);
        }
        std::thread::yield_now();
    }
    None
}

/// Export video: the DVD logo loop of every canvas, in the background; pressed again it cancels
fn rec_act(a: &mut App) -> Option<String> {
    if let Some(j) = video::current().filter(|_| video::busy()) {
        j.cancel.store(true, std::sync::atomic::Ordering::SeqCst);
        return None;
    }
    let p = &a.p;
    let say = |a: &mut App, m: String| {
        a.ui.vid_msg = m.clone();
        a.ui.open.insert("sec:Animation Options/vid".into(), true);
        Some(m)
    };
    let (led, dvd) = (p.get_b("vLed"), p.get_b("vDvd"));
    if !led && !dvd {
        return say(a, "Tick LED build or DVD logo first.".into());
    }
    if dvd && !(p.get_b("dvdOn") && p.get_b("dvdLoop")) && !led {
        return say(a, "Turn on \"Bounce a logo around the screen\" and \"Perfect loop\" (DVD screensaver) first.".into());
    }
    // with both ticked and the DVD loop not set up, the LED build video is still made
    let dvd = dvd && p.get_b("dvdOn") && p.get_b("dvdLoop");
    if dvd
        && p.get_s("dvdSrc") == "Uploaded image"
        && p.keep.get("dvd").and_then(|v| v.as_str()).is_none()
    {
        return say(a, "Upload a logo first (DVD screensaver).".into());
    }
    #[cfg(not(target_os = "android"))]
    let fmt = video::format(&p.get_s("vCodec"));
    #[cfg(not(target_os = "android"))]
    let Some(ff) = video::find(fmt.1) else {
        return say(a, video::no_ffmpeg(fmt.0, fmt.1));
    };
    // phones: Android's own H.264 encoder
    #[cfg(target_os = "android")]
    let (fmt, ff) = (video::format("H.264 (.mp4)"), std::path::PathBuf::new());
    let cvs: Vec<(usize, tilesmith_core::project::Canvas)> =
        p.cvs.iter().cloned().enumerate().collect();
    video::start(video::Req {
        led,
        dvd,
        cvs,
        s: p.s.clone(),
        fmt: fmt.0.into(),
        hap: p.get_s("hapFmt"),
        ff,
        t0: clock(),
    });
    a.ui.vid_busy = true;
    say(
        a,
        if led {
            "Exporting the LED build video…"
        } else {
            "Exporting perfect loop…"
        }
        .into(),
    )
}

/// the NDI® and Spout / Syphon settings as they apply while running (the name only when it starts)
#[cfg(not(target_os = "android"))]
fn ndi_cfg(p: &Project, name: Option<String>) -> feed::NdiCfg {
    let (n, d) = feed::ndi_rate(&p.get_s("ndiFps"));
    let nm = p.get_s("ndiName").trim().to_string();
    feed::NdiCfg {
        name: name.unwrap_or(if nm.is_empty() {
            "TileSmith-LED-Out".into()
        } else {
            nm
        }),
        n,
        d,
        idle: p.get_b("ndiIdle"),
    }
}

#[cfg(not(target_os = "android"))]
fn sh_cfg(p: &Project, ui: &panel::Ui, name: Option<String>) -> feed::ShCfg {
    let nm = p.get_s("shName").trim().to_string();
    let fps = p.get_f("shFps");
    let g = p.get_s("shGpu");
    feed::ShCfg {
        name: name.unwrap_or(if nm.is_empty() {
            "TileSmith".into()
        } else {
            nm
        }),
        fps: if [60.0, 50.0, 30.0, 25.0].contains(&fps) {
            fps
        } else {
            60.0
        },
        idle: p.get_b("shIdle"),
        gpu: ui
            .sh_gpus
            .iter()
            .position(|x| *x == g)
            .map(|i| i as i32)
            .unwrap_or(-1),
    }
}

/// after a change: the outputs get the new canvases and settings
#[cfg(not(target_os = "android"))]
fn feed_cfg(p: &Project) {
    if !feed::on() {
        return;
    }
    feed::update(&p.cvs, &p.s);
    FEED_NAMES.with(|n| {
        let n = n.borrow();
        if let Some(nm) = &n.0 {
            let _ = feed::set_ndi(Some(ndi_cfg(p, Some(nm.clone()))), &p.cvs, &p.s);
        }
        if let Some(nm) = &n.1 {
            let gpus = SH_GPUS.with(|g| g.borrow().clone());
            let ui = panel::Ui {
                sh_gpus: gpus,
                ..Default::default()
            };
            let _ = feed::set_sh(Some(sh_cfg(p, &ui, Some(nm.clone()))), &p.cvs, &p.s);
        }
    });
}

#[cfg(not(target_os = "android"))]
thread_local! {
    /// the names NDI® and Spout / Syphon started with (None = off)
    static FEED_NAMES: RefCell<(Option<String>, Option<String>)> = const { RefCell::new((None, None)) };
    static SH_GPUS: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}

/// Start NDI® / Stop NDI®, Start Spout / Stop Spout
#[cfg(not(target_os = "android"))]
fn feed_act(a: &mut App, k: &str) -> Option<String> {
    let p = &a.p;
    if k == "ndi" {
        if feed::ndi_on() {
            let _ = feed::set_ndi(None, &p.cvs, &p.s);
            FEED_NAMES.with(|n| n.borrow_mut().0 = None);
            a.ui.ndi_msg = ("NDI® stopped".into(), false);
            return Some("NDI® stopped.".into());
        }
        let c = ndi_cfg(p, None);
        return match feed::set_ndi(Some(c.clone()), &p.cvs, &p.s) {
            Ok(from) => {
                FEED_NAMES.with(|n| n.borrow_mut().0 = Some(c.name.clone()));
                a.ui.ndi_msg = (
                    format!("● Broadcasting NDI® source: {} ({from})", c.name),
                    false,
                );
                Some(format!("● NDI® source {} is live.", c.name))
            }
            Err(e) => {
                a.ui.ndi_msg = (e.clone(), true);
                a.ui.open.insert("sec:Output options/ndiopt".into(), true);
                Some(e)
            }
        };
    }
    let shn = panel::sh_name();
    if feed::sh_on() {
        let _ = feed::set_sh(None, &p.cvs, &p.s);
        FEED_NAMES.with(|n| n.borrow_mut().1 = None);
        a.ui.sh_msg = (format!("{shn} stopped"), false);
        return Some(format!("{shn} stopped."));
    }
    let c = sh_cfg(p, &a.ui, None);
    match feed::set_sh(Some(c.clone()), &p.cvs, &p.s) {
        Ok(()) => {
            FEED_NAMES.with(|n| n.borrow_mut().1 = Some(c.name.clone()));
            a.ui.sh_msg = (format!("● Starting {shn} {}…", c.name), false);
            Some(format!("● {shn} sender {} is live.", c.name))
        }
        Err(e) => {
            a.ui.sh_msg = (e.clone(), true);
            a.ui.open.insert("sec:Output options/shopt".into(), true);
            Some(e)
        }
    }
}

/// the top bar buttons and the panel's status lines
#[cfg(not(target_os = "android"))]
fn feed_show(ui: &AppWindow, a: &App) {
    let s = ui.global::<S>();
    s.set_ndi_on(feed::ndi_on());
    s.set_sh_on(feed::sh_on());
    put_items(&a.items, panel::items(&a.p, &a.ui, &a.icons));
}

/// once a second while NDI® or Spout runs: the status lines (what is sent, how fast, how long a frame takes)
#[cfg(not(target_os = "android"))]
fn feed_status(a: &mut App) -> bool {
    let st = feed::stat();
    let (was_n, was_s) = (a.ui.ndi_on, a.ui.sh_on);
    a.ui.ndi_on = feed::ndi_on();
    a.ui.sh_on = feed::sh_on();
    let f = |v: f64| format!("{v:.1}");
    let mut ch = was_n != a.ui.ndi_on || was_s != a.ui.sh_on;
    if let Some(e) = &st.ndi_err {
        if !a.ui.ndi_on {
            FEED_NAMES.with(|n| n.borrow_mut().0 = None);
            let m = (format!("NDI® error: {e}"), true);
            ch |= a.ui.ndi_msg != m;
            a.ui.ndi_msg = m;
        }
    } else if a.ui.ndi_on {
        let name = FEED_NAMES
            .with(|n| n.borrow().0.clone())
            .unwrap_or_default();
        let from = feed::ndi::load()
            .map(|l| l.from.clone())
            .unwrap_or_default();
        let m = (
            format!(
                "● NDI® {name}{} · {} fps · {}×{} · per frame: render {} ms, send {} ms{} · {from}",
                if st.sources > 1 {
                    format!(" + {} more (one per canvas)", st.sources - 1)
                } else {
                    String::new()
                },
                st.fps,
                st.w,
                st.h,
                f(st.render_ms),
                f(st.send_ms),
                if a.p.get_b("ndiIdle") && st.still {
                    " · still picture, saving CPU"
                } else {
                    ""
                }
            ),
            false,
        );
        ch |= a.ui.ndi_msg != m;
        a.ui.ndi_msg = m;
    }
    let shn = panel::sh_name();
    if let Some(e) = &st.sh_err {
        if !a.ui.sh_on {
            FEED_NAMES.with(|n| n.borrow_mut().1 = None);
            let m = (e.clone(), true);
            ch |= a.ui.sh_msg != m;
            a.ui.sh_msg = m;
        }
    } else if a.ui.sh_on && !st.sh_name.is_empty() {
        let m = (
            format!(
                "● {shn} sender \"{}\"{} · {} fps · {}×{} · per frame: send {} ms{}{}",
                st.sh_name,
                if st.sources > 1 {
                    format!(" + {} more (one per canvas)", st.sources - 1)
                } else {
                    String::new()
                },
                st.sh_fps,
                st.w,
                st.h,
                f(st.sh_send_ms),
                if a.p.get_b("shIdle") && st.still {
                    " · still picture, saving CPU"
                } else {
                    ""
                },
                if st.sh_gpu.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", st.sh_gpu)
                }
            ),
            false,
        );
        ch |= a.ui.sh_msg != m;
        a.ui.sh_msg = m;
    }
    ch
}

/// fills the Output panel's list of displays and of those taken over, releasing displays that were unplugged or whose
/// canvas was deleted
fn outs_sync(ui: &AppWindow, a: &mut App) {
    a.ui.disp = out::displays(ui);
    out::prune(&a.ui.disp, &a.p);
    a.ui.taken = out::taken();
}

/// Take over Display n / Release Display n
fn disp_act(
    ui: &AppWindow,
    ab: &Rc<RefCell<App>>,
    tick: &Rc<dyn Fn(bool)>,
    k: &str,
    id: &str,
) -> Option<String> {
    if k == "dispoff" {
        out::close(id);
        return Some("Display released.".into());
    }
    let a = ab.borrow();
    let ds = out::displays(ui);
    // (tests: "#2" is the second display in the list)
    let i = ds.iter().position(|d| {
        d.id == id || format!("#{}", ds.iter().position(|x| x.id == d.id).unwrap_or(0) + 1) == id
    })?;
    let id = ds[i].id.as_str();
    let d = ds[i].clone();
    let cv = out::pick_for(id, &a.ui.disp_pick, &a.p);
    let (ab2, wk) = (ab.clone(), ui.as_weak());
    let esc = move |id: String| {
        out::close(&id);
        if let Some(ui) = wk.upgrade() {
            outs_sync(&ui, &mut ab2.borrow_mut());
            show(&ui, &ab2.borrow());
        }
    };
    let t = tick.clone();
    match out::open(
        &d,
        cv,
        &a.p,
        Some(ui.global::<S>().get_canvas()),
        esc,
        move || t(false),
    ) {
        Ok(()) => Some(format!(
            "{} is on {}. Press Esc on that display to release it.",
            a.p.cvs[cv].name,
            out::disp_name(&d, i)
        )),
        Err(e) => Some(format!("Could not open the output window: {e}")),
    }
}

pub fn run() -> Result<(), slint::PlatformError> {
    // Linux (glibc): big pictures freed go back to the system. Left alone, glibc raises the size it hands to the
    // system after each big free, so every frame's or build step's pictures were kept and memory use climbed
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn mallopt(
                param: std::os::raw::c_int,
                value: std::os::raw::c_int,
            ) -> std::os::raw::c_int;
        }
        // M_MMAP_THRESHOLD: 1 MB
        unsafe { mallopt(-3, 1 << 20) };
    }
    #[cfg(windows)]
    crash::catch();
    // a crash goes into the log too (the Windows app has no console to show it)
    let dflt = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        files::log(&format!("CRASH: {i}"));
        dflt(i);
    }));
    // with "Draw with the graphics card" on, the window uses wgpu (Direct3D 12 / Metal / Vulkan) and the canvas is drawn
    // on the card too (gpu.rs); otherwise, or when the card can't be used, Slint's software renderer draws on the CPU
    // (SLINT_BACKEND still overrides both)
    #[cfg(not(target_os = "android"))]
    if std::env::var_os("SLINT_BACKEND").is_none() {
        let sel = |r: &str| {
            slint::BackendSelector::new()
                .backend_name("winit".into())
                .renderer_name(r.into())
                .select()
        };
        // way 0: the fast graphics card when there are two, way 1: the system's default card, both with textures up to
        // 8192 pixels so a 4K canvas fits; way 2: Slint's defaults (2048 px: big canvases are drawn on the CPU)
        let wgpu = |way: u8| {
            let mut st = slint::wgpu_30::WGPUSettings::default();
            if way == 0 {
                st.power_preference = slint::wgpu_30::wgpu::PowerPreference::HighPerformance;
            }
            if way < 2 {
                // only the picture size is raised; wgpu's full default limits ask for more than some cards give (the
                // Radeon 780M closed the app at start)
                st.device_required_limits.max_texture_dimension_2d = 8192;
            }
            slint::BackendSelector::new()
                .backend_name("winit".into())
                .renderer_name("skia".into())
                .require_wgpu_30(slint::wgpu_30::WGPUConfiguration::Automatic(st))
                .select()
        };
        files::log(&format!(
            "TileSmith Rust {} on {} {}, Draw with the graphics card: {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            if files::gpu_on() { "on" } else { "off" }
        ));
        let mut way = if files::gpu_on() { files::gpu_way() } else { 3 };
        if files::gpu_on() {
            // every graphics card wgpu can see, for the log
            let inst =
                slint::wgpu_30::wgpu::Instance::new(slint::wgpu_30::wgpu::InstanceDescriptor {
                    backends: slint::wgpu_30::wgpu::Backends::PRIMARY,
                    ..slint::wgpu_30::wgpu::InstanceDescriptor::new_without_display_handle()
                });
            let ads = poll_now(inst.enumerate_adapters(slint::wgpu_30::wgpu::Backends::PRIMARY));
            for a in ads.unwrap_or_default() {
                let i = a.get_info();
                files::log(&format!(
                    "  card: {} ({:?}, {:?}), largest texture {} px",
                    i.name,
                    i.device_type,
                    i.backend,
                    a.limits().max_texture_dimension_2d
                ));
            }
        }
        // asks the card for a device the way the window will, without a window, so a refusal is logged and skipped
        // instead of closing the app
        let probe = |way: u8| -> Result<(), String> {
            use slint::wgpu_30::wgpu;
            files::log("  checking the card");
            let inst = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::PRIMARY,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let ad = poll_now(inst.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: if way == 0 {
                    wgpu::PowerPreference::HighPerformance
                } else {
                    wgpu::PowerPreference::default()
                },
                ..Default::default()
            }))
            .ok_or("no answer from the card")?
            .map_err(|e| e.to_string())?;
            let mut lim = wgpu::Limits::downlevel_webgl2_defaults();
            if way < 2 {
                lim.max_texture_dimension_2d = 8192;
            }
            let i = ad.get_info();
            files::log(&format!(
                "  card for way {way}: {} ({:?})",
                i.name, i.backend
            ));
            // no graphics card, only the system drawing "card" on the processor (llvmpipe, WARP, SwiftShader): the
            // app's own CPU drawing is faster, so use that (SLINT_WGPU_CPU keeps it, for testing the card's drawing)
            if i.device_type == wgpu::DeviceType::Cpu
                && std::env::var_os("SLINT_WGPU_CPU").is_none()
            {
                return Err("no graphics card, only drawing on the processor: the app's own CPU drawing is used".into());
            }
            let r = poll_now(ad.request_device(&wgpu::DeviceDescriptor {
                required_features: ad.features() - wgpu::Features::all_experimental_mask(),
                required_limits: lim.using_resolution(ad.limits()),
                ..Default::default()
            }))
            .ok_or("no answer from the card")?
            .map(|_| ())
            .map_err(|e| e.to_string());
            files::log("  the card answered");
            r
        };
        let mut refused = false;
        while way < 3 {
            files::log(&format!("trying the graphics card, way {way}"));
            if let Err(e) = probe(way) {
                files::log(&format!("  the card refused: {e}"));
                refused = true;
                way += 1;
                continue;
            }
            files::gpu_trial(Some(way));
            match wgpu(way) {
                Ok(()) => break,
                Err(e) => {
                    files::log(&format!("  failed: {e}"));
                    way += 1;
                }
            }
        }
        if way == 3 {
            files::gpu_trial(None);
            if files::gpu_on() && refused {
                files::log("no graphics card that works: drawing on the CPU");
            } else if files::gpu_on() {
                files::log("the graphics card did not work in earlier starts: drawing on the CPU (turn Draw with the graphics card off and on again to retry)");
            }
            let r = sel("software");
            files::log(&format!(
                "window renderer: CPU (software){}",
                if r.is_err() { " - FAILED" } else { "" }
            ));
        } else {
            files::log(&format!("window renderer: graphics card, way {way}"));
        }
    } else {
        files::log("window renderer: set by SLINT_BACKEND");
    }
    files::log("creating the window");
    let ui = match AppWindow::new() {
        Ok(u) => u,
        Err(e) => {
            files::log(&format!("the window could not be created: {e}"));
            return Err(e);
        }
    };
    files::log("window created");
    // the start counts as working once the app has run 5 seconds
    slint::Timer::single_shot(std::time::Duration::from_secs(5), || {
        files::gpu_trial(None);
        files::log("running for 5 s");
    });
    let items = Rc::new(slint::VecModel::<Item>::default());
    let a = Rc::new(RefCell::new(App {
        p: Project::default(),
        ui: panel::Ui::default(),
        icons: panel::Icons::new(),
        items: items.clone(),
        z: 1.0,
        drag: None,
        guides: Guides::default(),
        un: Undo::new(&Project::default()),
        closed: Default::default(),
        tray_pick: String::new(),
        anim: Default::default(),
    }));
    // the window has set up wgpu: draw the canvas on the same device from now on
    #[cfg(not(target_os = "android"))]
    {
        use slint::ComponentHandle;
        let (ab, wk) = (a.clone(), ui.as_weak());
        let shown = std::cell::Cell::new(false);
        let r = ui.window().set_rendering_notifier(move |st, api| {
            if let slint::RenderingState::AfterRendering = &st {
                if !shown.replace(true) {
                    files::log("first frame shown");
                }
            }
            if let slint::RenderingState::RenderingSetup = &st {
                files::log(&format!("window drawing set up: {api:?}"));
            }
            if let (
                slint::RenderingState::RenderingSetup,
                slint::GraphicsAPI::WGPU30 { device, queue, .. },
            ) = (&st, api)
            {
                let ai = device.adapter_info();
                files::log(&format!(
                    "graphics card: {} ({:?}, {:?}, driver {} {}), largest texture {} px",
                    ai.name,
                    ai.device_type,
                    ai.backend,
                    ai.driver,
                    ai.driver_info,
                    device.limits().max_texture_dimension_2d
                ));
                device.on_uncaptured_error(std::sync::Arc::new(|e| {
                    files::log(&format!("GPU error: {e}"))
                }));
                GPU.with(|g| *g.borrow_mut() = Some(gpu::Gpu::new(device, queue)));
                files::log("canvas drawing on the card ready");
                if let (Some(ui), Ok(a)) = (wk.upgrade(), ab.try_borrow()) {
                    draw_canvas(&ui, &a);
                }
            }
            if let slint::RenderingState::RenderingTeardown = &st {
                files::log("graphics card released");
                GPU.with(|g| *g.borrow_mut() = None);
            }
        });
        if let Err(e) = r {
            files::log(&format!("no window drawing notices: {e:?}"));
        }
    }
    // for screenshots only: MOCK_SCHEME=dark or light overrides the system setting
    match std::env::var("MOCK_SCHEME").as_deref() {
        Ok("dark") => ui.set_force_scheme(1),
        Ok("light") => ui.set_force_scheme(2),
        _ => {}
    }
    let s = ui.global::<S>();
    s.set_version(format!("Rust {}", env!("CARGO_PKG_VERSION")).into());
    ui.global::<P>().set_items(items.into());
    a.borrow_mut().ui.rc = files::rc_load();
    a.borrow_mut().ui.ut = files::ut_load();
    a.borrow_mut().ui.gpu = files::gpu_on();
    s.set_sh_name(panel::sh_name().into());
    #[cfg(target_os = "android")]
    s.set_phone(true);
    // for screenshots only: MOCK_PHONE=WxH shows the phone layout in a window that size
    if let Some((w, h)) = std::env::var("MOCK_PHONE").ok().and_then(|v| {
        v.split_once('x')
            .and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?)))
    }) {
        s.set_phone(true);
        ui.window().set_size(slint::LogicalSize::new(w, h));
    }
    // the graphics cards Spout can share on, read in the background (loading SpoutDX takes a moment)
    #[cfg(windows)]
    let gpu_t = slint::Timer::default();
    #[cfg(windows)]
    {
        static G: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        std::thread::spawn(|| {
            let _ = G.set(feed::spout::gpus());
        });
        let (ab, wk) = (a.clone(), ui.as_weak());
        let t = std::rc::Rc::new(std::cell::Cell::new(false));
        gpu_t.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(500),
            move || {
                if t.get() {
                    return;
                }
                let (Some(g), Some(ui)) = (G.get(), wk.upgrade()) else {
                    return;
                };
                let Ok(mut a) = ab.try_borrow_mut() else {
                    return;
                };
                t.set(true);
                SH_GPUS.with(|x| *x.borrow_mut() = g.clone());
                a.ui.sh_gpus = g.clone();
                feed_show(&ui, &a);
            },
        );
    }
    if let Some(mut p) = files::autoload() {
        tilesmith_core::ds::ds_sync(&mut p);
        let mut a = a.borrow_mut();
        a.un.base(&p);
        a.p = p;
        rc_opened(&mut a);
    }
    // for screenshots only: MOCK_OPEN=id,id opens those panel sections
    if let Ok(ids) = std::env::var("MOCK_OPEN") {
        for id in ids.split(',').filter(|s| !s.is_empty()) {
            let (id, on) = id
                .strip_prefix('-')
                .map(|x| (x, false))
                .unwrap_or((id, true));
            a.borrow_mut().ui.open.insert(id.to_string(), on);
        }
    }
    // one frame of the moving patterns: asked for by the main window (main = true) and by display windows, each time
    // their screen refreshes; the same frame is never drawn twice
    let tick: Rc<dyn Fn(bool)> = {
        let (ab, wk) = (a.clone(), ui.as_weak());
        let last = std::cell::Cell::new(i64::MIN);
        // a screen without vsync (the CPU renderer) can ask for frames far faster than 60 a second: take at most one
        // per 60th of a second, like a 60 Hz screen
        let prev = std::cell::Cell::new(std::time::Instant::now());
        Rc::new(move |main: bool| {
            // on the graphics card every screen refresh is drawn (60, 120, 165 Hz...); on the CPU at most 60 a second,
            // keeping an even beat (the next frame is due 1/60 s after the last one was due, not after it came)
            #[cfg(not(target_os = "android"))]
            let card = GPU.with(|g| g.borrow().as_ref().is_some_and(|g| g.on_card()));
            #[cfg(target_os = "android")]
            let card = false;
            if main {
                STATS.with(|st| st.borrow_mut().tick());
            }
            if !card {
                let (now, due) = (std::time::Instant::now(), prev.get());
                if now < due {
                    return;
                }
                let step = std::time::Duration::from_micros(16_667);
                prev.set(if now - due > step { now } else { due } + step);
            }
            if main {
                FRAMES.with(|f| f.set(f.get() + 1));
            }
            let Ok(a) = ab.try_borrow() else { return };
            if a.drag.is_some() {
                return;
            }
            out::step_others(&a.p);
            let c = a.p.canvas();
            let k = match tilesmith_render::anim_kind(c, &a.p.s, a.p.ac, clock()) {
                0 => return,
                1 => tilesmith_render::step_key(c, clock()),
                _ => (clock() * 1000.0) as i64,
            };
            if k == last.get() {
                return;
            }
            last.set(k);
            if let Some(ui) = wk.upgrade() {
                let t0 = std::time::Instant::now();
                step_canvas(&ui, &a);
                STATS.with(|st| st.borrow_mut().drawn(t0.elapsed().as_secs_f64() * 1000.0));
            }
        })
    };
    // the displays connected, and those taken over, for the Output panel
    outs_sync(&ui, &mut a.borrow_mut());
    keep_sync(&a.borrow().p);
    // the LED build was running when TileSmith closed: it starts again
    if files::build_on() {
        tilesmith_render::build::start(clock());
        keep_sync(&a.borrow().p);
    }
    show(&ui, &a.borrow());
    // every change: redraw, then save the session
    // every change: an undo step when the design changed, redraw, then save the session
    let refresh = {
        let (wk, ab) = (ui.as_weak(), a.clone());
        move |label: String| {
            let ui = wk.unwrap();
            let mut a = ab.borrow_mut();
            let App { un, p, .. } = &mut *a;
            tilesmith_core::ds::ds_sync(p);
            un.check(p, &label);
            keep_sync(&a.p);
            #[cfg(not(target_os = "android"))]
            feed_cfg(&a.p);
            show(&ui, &a);
            files::autosave(&a.p);
        }
    };
    info_wire(&ui, &a, refresh.clone());
    let pg = ui.global::<P>();
    let (ab, r, wk0) = (a.clone(), refresh.clone(), ui.as_weak());
    pg.on_set(move |k, t| {
        let l = set_label(&ab.borrow(), &k, &t);
        set_key(&mut ab.borrow_mut(), &k, &t);
        r(l);
        let note = ab.borrow_mut().ui.note.take();
        if let Some(m) = note {
            wk0.unwrap().global::<S>().set_status(m.into());
        }
    });
    let (ab, r, wk) = (a.clone(), refresh.clone(), ui.as_weak());
    let tk = tick.clone();
    pg.on_act(move |k, v| {
        // a phone's file picker answers later: the same action then runs again with the picked file
        {
            let (w, k2, v2) = (wk.clone(), k.clone(), v.clone());
            files::again(move || {
                if let Some(u) = w.upgrade() {
                    u.global::<P>().invoke_act(k2.clone(), v2.clone());
                }
            });
        }
        if k == "rec" {
            let ui = wk.unwrap();
            let msg = rec_act(&mut ab.borrow_mut());
            let a = ab.borrow();
            put_items(&a.items, panel::items(&a.p, &a.ui, &a.icons));
            if let Some(m) = msg {
                ui.global::<S>().set_status(m.into());
            }
            return;
        }
        #[cfg(not(target_os = "android"))]
        if k == "ndi" || k == "share" {
            let ui = wk.unwrap();
            let msg = feed_act(&mut ab.borrow_mut(), &k);
            feed_show(&ui, &ab.borrow());
            if let Some(m) = msg {
                ui.global::<S>().set_status(m.into());
            }
            return;
        }
        if k == "dispon" || k == "dispoff" {
            let ui = wk.unwrap();
            let msg = disp_act(&ui, &ab, &tk, &k, &v);
            outs_sync(&ui, &mut ab.borrow_mut());
            show(&ui, &ab.borrow());
            if let Some(m) = msg {
                ui.global::<S>().set_status(m.into());
            }
            return;
        }
        let l = act_label(&ab.borrow(), &k, &v);
        // starting the LED build over a moving canvas: it is set up again beside the frames (the next frame sees
        // the build start), not drawn again here, which would stop the picture for a moment
        let starts = k == "bldgo"
            && !tilesmith_render::build::active(clock())
            && (FLY.with(|f| f.get()) || ab.borrow().anim.borrow().is_some());
        let msg = do_act(&mut ab.borrow_mut(), &k, &v);
        KEEP_PIC.with(|x| x.set(starts));
        r(l);
        KEEP_PIC.with(|x| x.set(false));
        if let Some(m) = msg {
            wk.unwrap().global::<S>().set_status(m.into());
        }
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    pg.on_toggle(move |id| {
        let mut a = ab.borrow_mut();
        let cur: Vec<Item> = a.items.iter().collect();
        panel::toggle(&mut a.ui, &cur, &id);
        show(&wk.unwrap(), &a);
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    pg.on_keep(move |id| {
        let mut a = ab.borrow_mut();
        panel::keep(&mut a.ui, &id);
        show(&wk.unwrap(), &a);
    });
    // the viewport
    let vg = ui.global::<V>();
    let (ab, wk) = (a.clone(), ui.as_weak());
    vg.on_down(move |x, y, _alt| {
        let mut a = ab.borrow_mut();
        let cur = (a.p.ac, a.p.canvas().cur);
        let m = vp_down(&mut a, x as f64, y as f64);
        let ui = wk.unwrap();
        // a new selection or a tile edit shows at once; a wall drag waits for the first move
        if m == "tile" || (a.p.ac, a.p.canvas().cur) != cur {
            show(&ui, &a);
        }
        m.into()
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    vg.on_drag(move |x, y, alt| {
        let mut a = ab.borrow_mut();
        vp_drag(&mut a, x as f64, y as f64, alt);
        show_canvas(&wk.unwrap(), &a);
    });
    let (ab, r) = (a.clone(), refresh.clone());
    vg.on_up(move |x, y, alt, moved| {
        let l = vp_up(&mut ab.borrow_mut(), x as f64, y as f64, alt, moved);
        r(l);
    });
    let ab = a.clone();
    vg.on_hover(move |x, y| {
        let a = ab.borrow();
        match a.p.hit_wall(x as f64, y as f64) {
            Some(i) if a.ui.edit != Edit::None => {
                if i == a.p.canvas().cur {
                    2
                } else {
                    0
                }
            }
            Some(_) => 1,
            None => 0,
        }
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    vg.on_zoomed(move |z| {
        let mut a = ab.borrow_mut();
        a.z = z as f64;
        show_marks(&wk.unwrap(), &a);
    });
    let (ab, r) = (a.clone(), refresh.clone());
    s.on_next_pattern(move || {
        ab.borrow_mut().p.next_pattern();
        r("Next pattern".into());
    });
    // a new or opened project can be undone like any other change
    let (wk, ab, r) = (ui.as_weak(), a.clone(), refresh.clone());
    s.on_new_project(move || {
        ab.borrow_mut().p = Project::default();
        r("New project".into());
        wk.unwrap().global::<S>().set_status("New project".into());
    });
    let (wk, ab, r) = (ui.as_weak(), a.clone(), refresh.clone());
    s.on_open_project(move || {
        let ui = wk.unwrap();
        let w = wk.clone();
        files::again(move || {
            if let Some(u) = w.upgrade() {
                u.global::<S>().invoke_open_project();
            }
        });
        match files::open() {
            Some(Ok((p, name))) => {
                ab.borrow_mut().p = p;
                let added = rc_opened(&mut ab.borrow_mut());
                r(format!("Open {name}"));
                ui.global::<S>().set_status(
                    format!(
                        "Opened {name}{}",
                        added.map(|t| format!(". {t}")).unwrap_or_default()
                    )
                    .into(),
                );
            }
            Some(Err(e)) => ui.global::<S>().set_status(e.into()),
            None => {}
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_save_project(move || {
        let ui = wk.unwrap();
        {
            let mut a = ab.borrow_mut();
            let lib = a.ui.rc.clone();
            tilesmith_core::rc::sync(&mut a.p, &lib);
            let ut = a.ui.ut.clone();
            tilesmith_core::ut::sync(&mut a.p, &ut);
        }
        if let Some(r) = files::fin(files::save(&ab.borrow().p)) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_export_resolume(move |v| {
        let ui = wk.unwrap();
        let per_tile = v.contains("per tile");
        ab.borrow_mut()
            .p
            .s
            .insert("resSl".into(), v.as_str().into());
        if let Some(r) = files::fin(files::export_resolume(&ab.borrow().p, per_tile)) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    fn lyr_ui(ui: &AppWindow, p: &tilesmith_core::Project) {
        use tilesmith_render::layers::{lyr_avail, lyr_keys, lyr_why, LYRS};
        let (av, on) = (lyr_avail(p), lyr_keys(p));
        let items: Vec<LyrItem> = LYRS
            .iter()
            .map(|(k, n, _)| LyrItem {
                a: (*k).into(),
                label: (*n).into(),
                on: on.contains(k),
                enabled: av.contains(k),
                sub: lyr_why(k).into(),
            })
            .collect();
        let s = ui.global::<S>();
        s.set_lyr_items(Rc::new(slint::VecModel::from(items)).into());
        let f = p.get_s("lyrFmt");
        s.set_lyr_fmt(if f == "psd" {
            "psd".into()
        } else {
            "svg".into()
        });
    }
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_lyr_open(move || lyr_ui(&wk.unwrap(), &ab.borrow().p));
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_lyr_set_fmt(move |f| {
        ab.borrow_mut()
            .p
            .s
            .insert("lyrFmt".into(), json!(f.as_str()));
        lyr_ui(&wk.unwrap(), &ab.borrow().p);
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_lyr_toggle(move |k| {
        {
            let p = &mut ab.borrow_mut().p;
            let mut off: Vec<String> =
                p.s.get("lyrOff")
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
            match off.iter().position(|x| x == k.as_str()) {
                Some(i) => {
                    off.remove(i);
                }
                None => off.push(k.to_string()),
            }
            p.s.insert("lyrOff".into(), json!(off));
        }
        lyr_ui(&wk.unwrap(), &ab.borrow().p);
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_lyr_save(move || {
        let ui = wk.unwrap();
        if let Some(r) = files::fin(files::export_layers(&ab.borrow().p)) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_export_pdf(move || {
        let ui = wk.unwrap();
        if let Some(r) = files::fin(files::export_pdf(&ab.borrow().p)) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_export_png(move || {
        let ui = wk.unwrap();
        if let Some(r) = files::fin(files::export_png(&ab.borrow().p)) {
            ui.global::<S>().set_status(r.unwrap_or_else(|e| e).into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_undo(move |n| {
        let ui = wk.unwrap();
        let mut a = ab.borrow_mut();
        let App { un, p, .. } = &mut *a;
        if let Some(l) = un.undo(p, n.max(1) as usize) {
            a.drag = None;
            a.ui.edit = Edit::None;
            show(&ui, &a);
            files::autosave(&a.p);
            ui.global::<S>().set_status(format!("Undone: {l}").into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_redo(move || {
        let ui = wk.unwrap();
        let mut a = ab.borrow_mut();
        let App { un, p, .. } = &mut *a;
        if let Some(l) = un.redo(p) {
            a.ui.edit = Edit::None;
            show(&ui, &a);
            files::autosave(&a.p);
            ui.global::<S>().set_status(format!("Redone: {l}").into());
        }
    });
    let (wk, ab) = (ui.as_weak(), a.clone());
    s.on_data_toggle(move |k| {
        let mut a = ab.borrow_mut();
        let k = k.to_string();
        if !a.closed.remove(&k) {
            a.closed.insert(k);
        }
        let ui = wk.unwrap();
        ui.global::<S>()
            .set_data(Rc::new(slint::VecModel::from(data(&a))).into());
    });
    // moving test patterns (animNow / tick in today's app): about 60 frames a second while a pattern moves; a pattern
    // that steps (RGB cycle) is only drawn again when its step changes; with nothing moving the timer does nothing
    // moving test patterns (animNow / tick in today's app): while one moves the window draws a frame every time the
    // screen refreshes (V.frame, from animation-tick), so frames line up with the display instead of a timer of our own;
    // a pattern that steps (RGB cycle) only renders again when its step changes, but the window still counts each frame
    {
        let t = tick.clone();
        ui.global::<V>().on_frame(move || t(true));
    }
    // turns the frame-by-frame drawing on while a pattern moves (and off during a wall drag, which draws itself)
    let anim = slint::Timer::default();
    {
        let (ab, wk) = (a.clone(), ui.as_weak());
        let bsig = std::cell::Cell::new((u64::MAX, u64::MAX));
        let saved = std::cell::Cell::new(None::<bool>);
        anim.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(100),
            move || {
                let t = clock();
                // Fix glitch: finished repairs; when every faulty tile is fixed the faults switch off
                {
                    let Ok(mut am) = ab.try_borrow_mut() else {
                        return;
                    };
                    let am = &mut *am;
                    if tilesmith_render::repair::tick(t, &am.p.s, &am.p.cvs) {
                        am.p.set_value("glOn", json!(false));
                        tilesmith_render::glitch::reset();
                        files::autosave(&am.p);
                        if let Some(ui) = wk.upgrade() {
                            show(&ui, am);
                        }
                    }
                }
                let Ok(a) = ab.try_borrow() else { return };
                let on = a.drag.is_none()
                    && tilesmith_render::anim_kind(a.p.canvas(), &a.p.s, a.p.ac, t) > 0;
                out::set_moving(&a.p, a.drag.is_some());
                // the LED build: walls starting or finishing, pause and play set the picture up again; the toolbar
                // button follows the build, and whether it runs is remembered for the next start
                let sig = tilesmith_render::sig(a.p.canvas(), &a.p.s, a.p.ac, t);
                let others =
                    a.p.cvs
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| *i != a.p.ac)
                        .fold(0u64, |k, (i, c)| {
                            k.wrapping_mul(31)
                                .wrapping_add(tilesmith_render::sig(c, &a.p.s, i, t))
                        });
                let run = tilesmith_render::build::active(t);
                if let Some(ui) = wk.upgrade() {
                    if bsig.get() != (sig, others) {
                        let first = bsig.get() == (u64::MAX, u64::MAX);
                        let was = bsig.get();
                        bsig.set((sig, others));
                        if !first && a.drag.is_none() {
                            // walls starting or finishing while the build plays: the moving picture is set up again
                            // beside the frames (no pause); anything else draws the canvas again now
                            if was.0 != sig {
                                land(&a);
                            }
                            let renewed = was.0 != sig
                                && run
                                && a.anim
                                    .try_borrow_mut()
                                    .ok()
                                    .and_then(|mut x| {
                                        x.as_mut().map(|an| an.renew(a.p.canvas(), &a.p.s, t))
                                    })
                                    .is_some();
                            if was.0 != sig && !renewed {
                                draw_canvas(&ui, &a);
                            }
                            out::redraw_others(&a.p);
                        }
                    }
                    let s = ui.global::<S>();
                    if s.get_bld_on() != run {
                        s.set_bld_on(run);
                    }
                    if saved.get() != Some(run) {
                        saved.set(Some(run));
                        files::set_build_on(run);
                    }
                    let v = ui.global::<V>();
                    if v.get_moving() != on {
                        v.set_moving(on);
                    }
                }
            },
        );
    }
    // for tests only: MOCK_ACT=act[=value];act... presses those buttons 2 seconds after start, one a second
    if let Ok(acts) = std::env::var("MOCK_ACT") {
        for (i, x) in acts.split(';').filter(|x| !x.is_empty()).enumerate() {
            let (k, v) = x.split_once('=').unwrap_or((x, ""));
            let (k, v, wk) = (k.to_string(), v.to_string(), ui.as_weak());
            slint::Timer::single_shot(
                std::time::Duration::from_millis(2000 + 1000 * i as u64),
                move || {
                    if let Some(ui) = wk.upgrade() {
                        if let Some(key) = k.strip_prefix("set:") {
                            ui.global::<P>().invoke_set(key.into(), v.as_str().into());
                        } else if let Some(key) = k.strip_prefix("i:") {
                            // the Info window and Report a bug: i:show, i:bug, i:upd-check, i:pref=font,1 …
                            let ig = ui.global::<I>();
                            match key {
                                "show" => ig.invoke_show(true),
                                "bug" => ig.invoke_bug(),
                                "send" => ig.invoke_bug_send(v.as_str().into()),
                                "upd-check" => ig.invoke_upd_check(),
                                "y" => ig.set_info_y(v.parse().unwrap_or(0.0)),
                                "pref" => {
                                    let (a, b) = v.split_once(',').unwrap_or((v.as_str(), ""));
                                    ig.invoke_pref(a.into(), b.into());
                                }
                                "line" => {
                                    let n: Vec<f32> =
                                        v.split(',').filter_map(|x| x.parse().ok()).collect();
                                    if n.len() >= 4 {
                                        ig.invoke_bug_down(n[0], n[1]);
                                        ig.invoke_bug_move(
                                            (n[0] + n[2]) / 2.0,
                                            (n[1] + n[3]) / 2.0 + 30.0,
                                        );
                                        ig.invoke_bug_move(n[2], n[3]);
                                        ig.invoke_bug_up();
                                    }
                                }
                                _ => {}
                            }
                        } else {
                            ui.global::<P>()
                                .invoke_act(k.as_str().into(), v.as_str().into());
                        }
                    }
                },
            );
        }
    }
    // the DVD screensaver's status line: corner hits so far, or the loop's numbers
    let dvd_t = slint::Timer::default();
    {
        let ab = a.clone();
        dvd_t.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(500),
            move || {
                let Ok(mut a) = ab.try_borrow_mut() else {
                    return;
                };
                // video export: its progress line, and the saved file shown in its folder when it finishes
                if let Some(j) = video::current() {
                    let m = j.msg.lock().unwrap().clone();
                    let busy = !j.done.load(std::sync::atomic::Ordering::SeqCst);
                    if m != a.ui.vid_msg || busy != a.ui.vid_busy {
                        if a.ui.vid_busy && !busy {
                            if let Some(p) = j.out.lock().unwrap().take() {
                                video::show_in_folder(&p);
                            }
                        }
                        a.ui.vid_msg = m;
                        a.ui.vid_busy = busy;
                        put_items(&a.items, panel::items(&a.p, &a.ui, &a.icons));
                    }
                }
                if !a.p.get_b("dvdOn") {
                    return;
                }
                let m = tilesmith_render::dvd::stats(&a.p.s, a.p.ac, a.p.canvas().walls.len());
                if m != a.ui.dvd_msg {
                    a.ui.dvd_msg = m;
                    put_items(&a.items, panel::items(&a.p, &a.ui, &a.icons));
                }
            },
        );
    }
    // NDI® / Spout status lines, once a second
    #[cfg(not(target_os = "android"))]
    let feed_t = slint::Timer::default();
    #[cfg(not(target_os = "android"))]
    {
        let (ab, wk) = (a.clone(), ui.as_weak());
        feed_t.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(1000),
            move || {
                let Some(ui) = wk.upgrade() else { return };
                let Ok(mut a) = ab.try_borrow_mut() else {
                    return;
                };
                if feed_status(&mut a) {
                    feed_show(&ui, &a);
                }
            },
        );
    }
    // a display plugged in or removed: the Output panel follows, and a display that went away is released
    let disp_t = slint::Timer::default();
    {
        let (ab, wk) = (a.clone(), ui.as_weak());
        let last = RefCell::new(String::new());
        disp_t.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(1500),
            move || {
                let Some(ui) = wk.upgrade() else { return };
                let ds = out::displays(&ui);
                let sg = out::sig(&ds);
                if *last.borrow() == sg {
                    return;
                }
                *last.borrow_mut() = sg;
                files::log(&format!(
                    "displays: {}",
                    ds.iter()
                        .enumerate()
                        .map(|(i, d)| format!(
                            "{} = {}{}",
                            out::disp_name(d, i),
                            d.id,
                            if d.primary { " (primary)" } else { "" }
                        ))
                        .collect::<Vec<_>>()
                        .join("; ")
                ));
                let Ok(mut a) = ab.try_borrow_mut() else {
                    return;
                };
                outs_sync(&ui, &mut a);
                show(&ui, &a);
            },
        );
    }
    // " · 60 fps" next to the zoom while something moves, " · still" otherwise (#fpsl)
    let fps_t = slint::Timer::default();
    {
        let (ab, wk) = (a.clone(), ui.as_weak());
        let t0 = std::cell::Cell::new(std::time::Instant::now());
        // TS_FPS_LOG=1 prints the frame rate to the console (for measuring)
        let log_fps = std::env::var_os("TS_FPS_LOG").is_some();
        fps_t.start(
            slint::TimerMode::Repeated,
            std::time::Duration::from_millis(500),
            move || {
                let dt = t0.get().elapsed().as_secs_f64().max(0.001);
                t0.set(std::time::Instant::now());
                let n = FRAMES.with(|f| f.replace(0));
                STATS.with(|st| st.borrow_mut().report(n as f64 / dt, where_drawn()));
                if log_fps {
                    eprintln!("fps {:.1}", n as f64 / dt);
                }
                let moving = ab
                    .try_borrow()
                    .map(|a| tilesmith_render::anim_kind(a.p.canvas(), &a.p.s, a.p.ac, clock()) > 0)
                    .unwrap_or(false);
                if let Some(ui) = wk.upgrade() {
                    ui.global::<S>().set_fps(if moving {
                        format!(" · {} fps{}", (n as f64 / dt).round(), where_drawn()).into()
                    } else {
                        " · still".into()
                    });
                }
            },
        );
    }
    // the power tray
    let tg = ui.global::<T>();
    let (ab, wk) = (a.clone(), ui.as_weak());
    tg.on_pick_chip(move |k| {
        let mut a = ab.borrow_mut();
        a.tray_pick = if a.tray_pick == k.as_str() {
            String::new()
        } else {
            k.to_string()
        };
        let ui = wk.unwrap();
        tray::show(&ui, &a.p, &a.tray_pick);
        show_marks(&ui, &a);
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    tg.on_drag_start(move |k| {
        let mut a = ab.borrow_mut();
        a.tray_pick = k.to_string();
        let ui = wk.unwrap();
        // only the previews and highlights change, so the chip being dragged stays put
        let t = tray::tray(&a.p, &a.tray_pick);
        let g = ui.global::<T>();
        g.set_hint(t.hint.into());
        let cards = g.get_cards();
        for (i, c) in t.cards.into_iter().enumerate() {
            if let Some(old) = cards.row_data(i) {
                for (j, sl) in c.slots.iter().enumerate() {
                    if let Some(mut o) = old.slots.row_data(j) {
                        o.prev = sl.prev.clone();
                        old.slots.set_row_data(j, o);
                    }
                }
            }
        }
        show_marks(&ui, &a);
    });
    let (ab, wk) = (a.clone(), ui.as_weak());
    tg.on_drag_end(move || {
        let mut a = ab.borrow_mut();
        a.tray_pick.clear();
        let ui = wk.unwrap();
        tray::show(&ui, &a.p, "");
        show_marks(&ui, &a);
    });
    let (ab, r, wk) = (a.clone(), refresh.clone(), ui.as_weak());
    tg.on_patch(move |k, slot| {
        let res = {
            let mut a = ab.borrow_mut();
            a.tray_pick.clear();
            let name = tilesmith_core::ds::ds_cables(&a.p)
                .into_iter()
                .find(|c| c.key == k.as_str())
                .map(|c| c.name)
                .unwrap_or("cable".into());
            tilesmith_core::ds::tray_patch(
                &mut a.p,
                &k,
                Some(slot.as_str()).filter(|s| !s.is_empty()),
            )
            .map(|m| (m, name))
        };
        match res {
            Ok((m, name)) => {
                r(format!(
                    "{} {name}",
                    if slot.is_empty() {
                        "Unpatched"
                    } else {
                        "Patched"
                    }
                ));
                if let Some(m) = m {
                    wk.unwrap().global::<S>().set_status(m.into());
                }
            }
            Err(e) => {
                let ui = wk.unwrap();
                let a = ab.borrow();
                show(&ui, &a);
                ui.global::<S>().set_status(e.into());
            }
        }
    });
    let (ab, r, wk) = (a.clone(), refresh.clone(), ui.as_weak());
    tg.on_act(move |k, v| {
        let l = match k.as_str() {
            "balall" => "Balance distros".to_string(),
            "unpatch" => "Unpatch cable".to_string(),
            _ => "Power tray".to_string(),
        };
        let msg = do_act(&mut ab.borrow_mut(), &k, &v);
        r(l);
        if let Some(m) = msg {
            wk.unwrap().global::<S>().set_status(m.into());
        }
    });
    accent::follow(&ui);
    let r = ui.run();
    match &r {
        Ok(()) => files::log("closed"),
        Err(e) => files::log(&format!("the window stopped with an error: {e}")),
    }
    r
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    android::init(&app);
    slint::android::init(app).unwrap();
    run().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        App {
            p: Project::default(),
            ui: panel::Ui::default(),
            icons: panel::Icons::new(),
            items: Rc::new(slint::VecModel::default()),
            z: 1.0,
            drag: None,
            guides: Guides::default(),
            un: Undo::new(&Project::default()),
            closed: Default::default(),
            tray_pick: String::new(),
            anim: Default::default(),
        }
    }

    #[test]
    fn one_section_open() {
        let mut a = app();
        let it = |a: &App| panel::items(&a.p, &a.ui, &a.icons);
        let secs: Vec<String> = it(&a).iter().map(|i| i.id.to_string()).collect();
        assert!(secs.len() >= 2);
        let cur = it(&a);
        panel::toggle(&mut a.ui, &cur, &secs[0]);
        let cur = it(&a);
        panel::toggle(&mut a.ui, &cur, &secs[1]);
        let open: Vec<String> = it(&a)
            .iter()
            .filter(|i| i.kind == 0 && i.open)
            .map(|i| i.id.to_string())
            .collect();
        assert_eq!(open, vec![secs[1].clone()]);
        // a double-click keeps both open
        panel::keep(&mut a.ui, &secs[1]);
        assert_eq!(it(&a).iter().filter(|i| i.kind == 0 && i.open).count(), 2);
    }

    #[test]
    fn panel_edits() {
        let mut a = app();
        // every section starts closed, like today's app
        assert!(panel::items(&a.p, &a.ui, &a.icons)
            .iter()
            .all(|i| i.kind == 0 && !i.open));
        a.ui.open.insert("sec:Canvases".into(), true);
        let n0 = panel::items(&a.p, &a.ui, &a.icons).len();
        assert!(n0 > 10);
        // processor, then a snake data pattern from the 16 icons
        set_key(&mut a, "proc", "Brompton Tessera S4");
        assert!(a.p.get_f("ppx") > 0.0);
        set_key(&mut a, "wmode", "Snake");
        do_act(&mut a, "wpat", "13");
        assert_eq!(a.p.get_s("wmode"), "Snake");
        assert_eq!(a.p.get_s("wcorner"), "Top-right");
        assert_eq!(a.p.get_s("wdir"), "Vertical");
        // brand picks that brand's first model
        set_key(&mut a, "brand", "ROE");
        assert!(a.p.get_s("preset").starts_with("ROE "));
        // a distro, then edit and remove it
        do_act(&mut a, "dadd", "");
        set_key(&mut a, "dist:0:amps", "200");
        assert_eq!(a.p.s["dists"][0]["amps"], json!(200));
        do_act(&mut a, "drm", "0");
        assert_eq!(a.p.s["dists"].as_array().unwrap().len(), 0);
        // hand wiring lists
        do_act(&mut a, "wnew", "");
        do_act(&mut a, "wnew", "");
        assert_eq!(a.p.wall()["wman"], json!([[]]));
        do_act(&mut a, "wclr", "");
        assert_eq!(a.p.wall()["wman"], json!([]));
        // bad colours are ignored, good ones kept
        set_key(&mut a, "bc", "nope");
        set_key(&mut a, "bc", "#FF0000");
        assert_eq!(a.p.get_s("bc"), "#ff0000");
        set_key(&mut a, "cvName", "Main");
        assert_eq!(a.p.canvas().name, "Main");
        // every section open still builds
        for id in [
            "sec:Engineering",
            "sec:Engineering/proc",
            "sec:Engineering/power",
        ] {
            a.ui.open.insert(id.into(), true);
        }
        assert!(panel::items(&a.p, &a.ui, &a.icons).len() > n0);
    }
}

// ---------- the Info window, 📖 Manual, Report a bug and the notices at start (info.rs, bug.rs)

thread_local! {
    /// the latest release found by Check for updates
    static UPD: RefCell<Option<info::Rel>> = const { RefCell::new(None) };
    /// the bug report being marked up
    static BUG: RefCell<Option<bug::Bug>> = const { RefCell::new(None) };
}

/// the Preferences, Updates and Add-ons check boxes into the window
fn info_prefs(ui: &AppWindow) {
    let pr = info::prefs();
    let ig = ui.global::<I>();
    ig.set_upd_auto(pr.upd_auto);
    ig.set_addon_ask(pr.addon_ask);
    ig.set_font(info::FONTS.iter().position(|f| f.0 == pr.font).unwrap_or(0) as i32);
    ig.set_font_family(info::font_family(&pr.font).into());
    let lg = if pr.lang.is_empty() {
        lang::system_lang()
    } else {
        pr.lang.as_str()
    };
    if lg != lang::lang() {
        lang::set_lang(lg);
        let l = ui.global::<L>();
        l.set_rev(l.get_rev() + 1);
    }
    ig.set_lang(
        lang::LANGS
            .iter()
            .position(|l| l.0 == lang::lang())
            .unwrap_or(0) as i32,
    );
}

fn upd_show(ui: &AppWindow, u: &info::Upd) {
    if let info::Upd::Err(e) = u {
        files::log(&format!("update check: {e}"));
    }
    let (m, b) = info::upd_text(u);
    let ig = ui.global::<I>();
    ig.set_upd_msg(m.into());
    ig.set_upd_dl(b.into());
    if let info::Upd::Rel(r) = u {
        UPD.with(|x| *x.borrow_mut() = Some(r.clone()));
    }
}

/// Check for updates. Asked for (auto false): the result shows in the Info window. The daily check at start (auto
/// true) only shows a notice when a newer version exists.
fn upd_check(ui: &AppWindow, auto: bool) {
    if !auto {
        upd_show(ui, &info::Upd::Checking);
        ui.global::<I>().set_upd_busy(true);
    }
    let wk = ui.as_weak();
    std::thread::spawn(move || {
        let u = info::fetch();
        let _ = wk.upgrade_in_event_loop(move |ui| {
            let mut pr = info::prefs();
            pr.upd_last = info::now_ms();
            info::set_prefs(pr);
            ui.global::<I>().set_upd_busy(false);
            if let info::Upd::Rel(r) = &u {
                if auto && info::ver_newer(&r.tag, info::VERSION) {
                    let tag = info::tag_v(&r.tag);
                    let ig = ui.global::<I>();
                    ig.set_note_upd(
                        format!("TileSmith {tag} is available. You have v{}.", info::VERSION)
                            .into(),
                    );
                    ig.set_note_upd_btn(
                        if info::plan(r).is_some() {
                            format!("Update now ({tag})")
                        } else {
                            format!("Download {tag}")
                        }
                        .into(),
                    );
                }
            }
            if !auto || matches!(u, info::Upd::Rel(_)) {
                upd_show(&ui, &u);
            }
        });
    });
}

/// Update now (installs and restarts) where that works here, else the download opens in the browser
fn upd_get(ui: &AppWindow) {
    let Some(r) = UPD.with(|x| x.borrow().clone()) else {
        return;
    };
    if info::plan(&r).is_none() {
        info::open_url(&r.url);
        return;
    }
    #[cfg(not(target_os = "android"))]
    {
        let ig = ui.global::<I>();
        if ig.get_upd_busy() {
            return;
        }
        ig.set_upd_busy(true);
        let wk = ui.as_weak();
        std::thread::spawn(move || {
            let say = |t: String| {
                let _ = wk.upgrade_in_event_loop(move |ui| {
                    let ig = ui.global::<I>();
                    ig.set_upd_msg(t.clone().into());
                    if ig.get_note_upd() != "" {
                        ig.set_note_upd(t.into());
                    }
                });
            };
            match info::install(&r, &say) {
                // TileSmith closes; the update job waits for that, installs, then opens the new version
                Ok(()) => {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    let _ = slint::invoke_from_event_loop(|| {
                        let _ = slint::quit_event_loop();
                    });
                }
                Err(e) => {
                    say(format!("Update failed: {e}"));
                    let _ = wk.upgrade_in_event_loop(|ui| ui.global::<I>().set_upd_busy(false));
                }
            }
        });
    }
}

/// the Add-ons list: whether the NDI® Runtime, ffmpeg and Spout / Syphon are there, with their buttons
#[cfg(not(target_os = "android"))]
fn addon_rows(sc: &info::Scan) -> Vec<AddonRow> {
    let dir = files::addon_dir()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    let rt = info::ndi_rt();
    let mut v = vec![AddonRow {
        ad: if sc.ndi.is_some() { "".into() } else { "ndi".into() },
        name: "NDI® output".into(),
        ok: sc.ndi.is_some(),
        st: match sc.ndi {
            Some(true) => "Built in",
            Some(false) => "Ready",
            None => "Not installed",
        }
        .into(),
        btn: if sc.ndi.is_some() { "" } else if rt.is_some() { "Install NDI® Runtime" } else { "Get NDI® Tools" }.into(),
        note: if sc.ndi.is_some() {
            ""
        } else if rt.is_some() {
            "From Vizrt (ndi.video): downloads NDI’s own Runtime installer and runs it. Windows asks for administrator approval; on a Mac, Apple’s Installer opens. Installing it means you accept NDI’s licence."
        } else {
            "From Vizrt (ndi.video): install the NDI® SDK or NDI® Tools for Linux, then click Check again."
        }
        .into(),
    }];
    let src = info::ff_src();
    let src = src.first();
    v.push(AddonRow {
        ad: "ff".into(),
        name: "Video export (ffmpeg)".into(),
        ok: sc.ff.is_some(),
        st: match sc.ff {
            Some(true) => "Ready",
            Some(false) => "Ready (no HAP encoder)",
            None => "Not installed",
        }
        .into(),
        btn: if sc.ff != Some(true) && src.is_some() { "Download ffmpeg" } else { "" }.into(),
        note: match src {
            Some((_, by)) => format!("From {by}. ffmpeg is free software by the FFmpeg developers (GPL). It is saved in TileSmith’s own folder: {dir}"),
            None => "Install it with your package manager, for example: sudo apt install ffmpeg".into(),
        }
        .into(),
    });
    if cfg!(windows) || cfg!(target_os = "macos") {
        let n = if cfg!(target_os = "macos") {
            "Syphon output"
        } else {
            "Spout output"
        };
        v.push(AddonRow {
            ad: "".into(),
            name: n.into(),
            ok: sc.sh,
            st: if sc.sh {
                "Built in"
            } else {
                "Not in this build"
            }
            .into(),
            btn: "".into(),
            note: "".into(),
        });
    }
    v
}

/// looks for the add-ons in the background (running ffmpeg to list its encoders takes a moment), then fills the list
#[cfg(not(target_os = "android"))]
fn addon_scan(ui: &AppWindow, then: impl FnOnce(&AppWindow, &info::Scan) + Send + 'static) {
    let wk = ui.as_weak();
    std::thread::spawn(move || {
        let sc = info::scan();
        let _ = wk.upgrade_in_event_loop(move |ui| {
            ui.global::<I>()
                .set_addons(Rc::new(slint::VecModel::from(addon_rows(&sc))).into());
            then(&ui, &sc);
        });
    });
}

/// an add-on button: Install NDI® Runtime (or NDI® Tools' page) or Download ffmpeg, progress in that row's note
#[cfg(not(target_os = "android"))]
fn addon_get(ui: &AppWindow, ad: &str) {
    if ad == "ndi" && info::ndi_rt().is_none() {
        info::open_url(info::NDI_TOOLS);
        return;
    }
    let ig = ui.global::<I>();
    if ig.get_addon_busy() {
        return;
    }
    ig.set_addon_busy(true);
    let (wk, ad) = (ui.as_weak(), ad.to_string());
    std::thread::spawn(move || {
        let row = if ad == "ndi" { 0 } else { 1 };
        let say = |t: String| {
            let _ = wk.upgrade_in_event_loop(move |ui| {
                let m = ui.global::<I>().get_addons();
                if let Some(mut r) = m.row_data(row) {
                    r.note = t.into();
                    m.set_row_data(row, r);
                }
            });
        };
        let r = if ad == "ndi" {
            info::get_ndi(&say)
        } else {
            info::get_ff(&say)
        };
        let wk2 = wk.clone();
        let _ = wk.upgrade_in_event_loop(move |ui| {
            ui.global::<I>().set_addon_busy(false);
            match r {
                Ok(()) => addon_scan(&ui, move |ui, sc| {
                    if ad == "ndi" && sc.ndi.is_none() {
                        let m = ui.global::<I>().get_addons();
                        if let Some(mut r) = m.row_data(0) {
                            r.note = "The NDI® Runtime was not found after installing. Click Check again, or restart TileSmith.".into();
                            m.set_row_data(0, r);
                        }
                    }
                }),
                Err(e) => {
                    let _ = wk2;
                    let m = ui.global::<I>().get_addons();
                    if let Some(mut x) = m.row_data(row) {
                        x.note = format!("Download failed: {e}").into();
                        m.set_row_data(row, x);
                    }
                }
            }
        });
    });
}

fn info_wire<R: Fn(String) + Clone + 'static>(ui: &AppWindow, a: &Rc<RefCell<App>>, r: R) {
    let ig = ui.global::<I>();
    ig.set_ver(
        format!(
            "Version {} · build {}",
            info::VERSION,
            env!("TS_BUILD_DATE")
        )
        .into(),
    );
    #[cfg(not(target_os = "android"))]
    {
        ig.set_desk(true);
        let own = feed::ndi::find().is_some_and(|(_, from)| from.contains("next to"));
        ig.set_ndi_inc(
            if own {
                "The desktop app includes the NDI® runtime library from the NDI® SDK (Processing.NDI.Lib.x64.dll on Windows, libndi.dylib on Mac), © Vizrt NDI AB."
            } else {
                "This build does not include the NDI® runtime, so NDI® output uses the NDI® Runtime or NDI® Tools installed on this computer (© Vizrt NDI AB)."
            }
            .into(),
        );
    }
    ui.global::<L>().on_tr(|s, _| lang::tr(&s).into());
    info_prefs(ui);
    let wk = ui.as_weak();
    ig.on_show(move |on| {
        let ui = wk.unwrap();
        let ig = ui.global::<I>();
        ig.set_open(on);
        ig.set_confirm_reset(false);
        #[cfg(not(target_os = "android"))]
        if on {
            addon_scan(&ui, |_, _| {});
        }
    });
    ig.on_link(|u| info::open_url(&u));
    let wk = ui.as_weak();
    ig.on_upd_check(move || upd_check(&wk.unwrap(), false));
    let wk = ui.as_weak();
    ig.on_upd_get(move || upd_get(&wk.unwrap()));
    let (wk, rp) = (ui.as_weak(), r.clone());
    ig.on_pref(move |k, v| {
        let mut pr = info::prefs();
        match k.as_str() {
            "updAuto" => pr.upd_auto = v == "true",
            "addonAsk" => pr.addon_ask = v == "true",
            "font" => {
                pr.font = info::FONTS
                    .get(v.parse::<usize>().unwrap_or(0))
                    .unwrap_or(&info::FONTS[0])
                    .0
                    .into()
            }
            "lang" => {
                pr.lang = lang::LANGS
                    .get(v.parse::<usize>().unwrap_or(0))
                    .unwrap_or(&lang::LANGS[0])
                    .0
                    .into()
            }
            _ => {}
        }
        let relist = k == "lang";
        info::set_prefs(pr);
        info_prefs(&wk.unwrap());
        // the panel's lists are translated when they are made
        if relist {
            rp(String::new());
        }
    });
    #[cfg(not(target_os = "android"))]
    {
        let wk = ui.as_weak();
        ig.on_addon(move |ad| addon_get(&wk.unwrap(), &ad));
        let wk = ui.as_weak();
        ig.on_addon_re(move || addon_scan(&wk.unwrap(), |_, _| {}));
        ig.on_ndi_lic(info::ndi_licence);
        ig.on_sh_lic(info::sh_licence);
    }
    // Reset saved settings: a new project and the preferences back to their defaults (Undo brings the design back)
    let (wk, ab, rr) = (ui.as_weak(), a.clone(), r.clone());
    ig.on_reset(move || {
        ab.borrow_mut().p = Project::default();
        info::set_prefs(info::Prefs::default());
        let ui = wk.unwrap();
        info_prefs(&ui);
        rr("Reset saved settings".into());
        ui.global::<S>()
            .set_status("Saved settings, crew and uploads are back to their defaults.".into());
    });
    let wk = ui.as_weak();
    ig.on_copy_email(move || {
        let ui = wk.unwrap();
        ui.global::<I>().set_copied("Copied!".into());
        let wk = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(1500), move || {
            if let Some(ui) = wk.upgrade() {
                ui.global::<I>().set_copied("".into());
            }
        });
    });
    let wk = ui.as_weak();
    ig.on_manual(move || {
        let ui = wk.unwrap();
        info::open_url(&info::manual_url(ui.global::<S>().get_phone(), "en"));
        ui.global::<S>()
            .set_status("The manual opens in your browser.".into());
    });
    let wk = ui.as_weak();
    ig.on_note(move |k| {
        let ui = wk.unwrap();
        let ig = ui.global::<I>();
        let page = UPD
            .with(|x| x.borrow().as_ref().map(|r| r.page.clone()))
            .unwrap_or(info::UPD_PAGE.into());
        match k.as_str() {
            "upd-dl" => {
                upd_get(&ui);
                if UPD.with(|x| x.borrow().as_ref().is_some_and(|r| info::plan(r).is_none())) {
                    ig.set_note_upd("".into());
                }
            }
            "upd-notes" => {
                info::open_url(&page);
                if k == "upd-notes" && !ig.get_upd_busy() {
                    ig.set_note_upd("".into());
                }
            }
            "upd-x" => ig.set_note_upd("".into()),
            "add-go" => {
                ig.set_note_add("".into());
                ig.invoke_show(true);
            }
            "add-x" => ig.set_note_add("".into()),
            "add-never" => {
                ig.set_note_add("".into());
                let mut pr = info::prefs();
                pr.addon_ask = false;
                info::set_prefs(pr);
                info_prefs(&ui);
            }
            _ => {}
        }
    });
    // Report a bug: the window's picture, taken before the dialog opens
    let wk = ui.as_weak();
    ig.on_bug(move || {
        let ui = wk.unwrap();
        let shot = ui.window().take_snapshot();
        let b = shot
            .ok()
            .and_then(|px| bug::Bug::new(px.as_bytes().to_vec(), px.width(), px.height()));
        let Some(b) = b else {
            ui.global::<S>()
                .set_status("Could not capture a screenshot.".into());
            return;
        };
        let ig = ui.global::<I>();
        let (w, h) = b.size();
        ig.set_bug_w(w as f32);
        ig.set_bug_h(h as f32);
        ig.set_bug_img(b.image());
        BUG.with(|x| *x.borrow_mut() = Some(b));
        ig.set_open(false);
        ig.set_bug_open(true);
    });
    fn bug_do(ui: &AppWindow, f: impl FnOnce(&mut bug::Bug)) {
        BUG.with(|x| {
            if let Some(b) = x.borrow_mut().as_mut() {
                f(b);
                ui.global::<I>().set_bug_img(b.image());
            }
        });
    }
    let wk = ui.as_weak();
    ig.on_bug_down(move |x, y| {
        let ui = wk.unwrap();
        let ig = ui.global::<I>();
        let c = ig.get_pen();
        // the pen width is in the screenshot's pixels, like today's app
        let w = ig.get_pen_w();
        bug_do(&ui, |b| {
            b.down(x, y, [c.red(), c.green(), c.blue(), 255], w)
        });
    });
    let wk = ui.as_weak();
    ig.on_bug_move(move |x, y| bug_do(&wk.unwrap(), |b| b.moved(x, y)));
    let wk = ui.as_weak();
    ig.on_bug_up(move || bug_do(&wk.unwrap(), |b| b.up()));
    let wk = ui.as_weak();
    ig.on_bug_undo(move || bug_do(&wk.unwrap(), |b| b.undo()));
    let wk = ui.as_weak();
    ig.on_bug_clear(move || bug_do(&wk.unwrap(), |b| b.clear()));
    let wk = ui.as_weak();
    ig.on_bug_cancel(move || {
        BUG.with(|x| *x.borrow_mut() = None);
        let ui = wk.unwrap();
        ui.global::<I>().set_bug_open(false);
        ui.global::<I>().set_bug_img(slint::Image::default());
    });
    let wk = ui.as_weak();
    ig.on_bug_send(move |desc| {
        let ui = wk.unwrap();
        let msg = BUG.with(|x| x.borrow().as_ref().map(|b| bug::send(b, &desc)));
        ui.global::<I>().invoke_bug_cancel();
        if let Some(m) = msg {
            ui.global::<S>().set_status(m.into());
        }
    });
    // at start: the daily update check (4 s after opening) and the missing add-ons notice (2.5 s)
    let pr = info::prefs();
    if !cfg!(target_os = "android")
        && pr.upd_auto
        && info::now_ms() - pr.upd_last > 864e5
        && std::env::var_os("MOCK_SCHEME").is_none()
    {
        let wk = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_secs(4), move || {
            if let Some(ui) = wk.upgrade() {
                upd_check(&ui, true);
            }
        });
    }
    #[cfg(not(target_os = "android"))]
    if pr.addon_ask {
        let wk = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(2500), move || {
            let Some(ui) = wk.upgrade() else { return };
            addon_scan(&ui, |ui, sc| {
                let mut miss = vec![];
                if sc.ndi.is_none() {
                    miss.push("NDI® Runtime (NDI® output)");
                }
                if sc.ff.is_none() {
                    miss.push("ffmpeg (video export)");
                }
                if !miss.is_empty() && info::prefs().addon_ask {
                    ui.global::<I>().set_note_add(
                        format!(
                            "Some features need free software from other companies: {}.",
                            miss.join(", ")
                        )
                        .into(),
                    );
                }
            });
        });
    }
}
