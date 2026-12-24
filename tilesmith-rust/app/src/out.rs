//! "Take over a display" (Output options): a borderless full-screen window on another display that shows one canvas
//! pixel for pixel from the top-left, like today's output windows (outOpen / outDraw / dispUI in index.html). Up to 3
//! displays besides the main one; a canvas can be on several displays. Esc on a display releases it.
//!
//! The canvas being edited is shown with the same picture as the viewport (pushed by lib.rs each time it is drawn);
//! another canvas on a display is drawn here, on the CPU, only redrawing its moving walls each frame.
use crate::{AppWindow, OutWin};
use slint::{ComponentHandle, Image};
use std::cell::RefCell;
use std::collections::HashMap;
use tilesmith_core::Project;

/// a display, in the shape the Output panel shows
#[derive(Clone, PartialEq, Debug)]
pub struct Disp {
    pub id: String,
    pub label: String,
    /// its size in pixels
    pub px: (u32, u32),
    pub pos: (i32, i32),
    pub primary: bool,
    /// TileSmith's main window is on it
    pub main: bool,
}

struct Out {
    disp: String,
    cv: usize,
    win: OutWin,
}

/// a canvas other than the one being edited, drawn for its displays
struct Other {
    anim: Option<tilesmith_render::Anim>,
    key: i64,
}

thread_local! {
    static OUTS: RefCell<Vec<Out>> = const { RefCell::new(vec![]) };
    static OTHER: RefCell<HashMap<usize, Other>> = RefCell::new(HashMap::new());
}

/// the displays connected now: the primary one first, then left to right
pub fn displays(ui: &AppWindow) -> Vec<Disp> {
    #[cfg(not(target_os = "android"))]
    {
        use slint::winit_030::WinitWindowAccessor;
        let v = ui.window().with_winit_window(|w| {
            let prim = w.primary_monitor();
            let here = w.current_monitor();
            let same = |a: &slint::winit_030::winit::monitor::MonitorHandle,
                        b: &Option<slint::winit_030::winit::monitor::MonitorHandle>| {
                b.as_ref().is_some_and(|b| b.position() == a.position() && b.size() == a.size())
            };
            let mut v: Vec<Disp> = w
                .available_monitors()
                .enumerate()
                .map(|(i, m)| {
                    let (p, s) = (m.position(), m.size());
                    let name = m.name().unwrap_or_else(|| format!("display{i}"));
                    Disp {
                        id: format!("{name}@{},{}", p.x, p.y),
                        label: clean(&name),
                        px: (s.width, s.height),
                        pos: (p.x, p.y),
                        primary: same(&m, &prim),
                        main: same(&m, &here),
                    }
                })
                .collect();
            // without a primary display reported (Wayland, some Linux), the first one is taken as the main screen
            if !v.iter().any(|d| d.primary) {
                if let Some(d) = v.iter_mut().find(|d| d.main) {
                    d.primary = true;
                } else if let Some(d) = v.first_mut() {
                    d.primary = true;
                }
            }
            v.sort_by_key(|d| (!d.primary, d.pos.0, d.pos.1));
            v
        });
        return v.unwrap_or_default();
    }
    #[allow(unreachable_code)]
    {
        let _ = ui;
        vec![]
    }
}

/// Windows names displays \\.\DISPLAY2: show "DISPLAY2"
fn clean(n: &str) -> String {
    n.trim_start_matches("\\\\.\\").to_string()
}

/// "Display 2: 1920×1080 (DISPLAY2)"
pub fn disp_name(d: &Disp, i: usize) -> String {
    format!(
        "Display {}: {}×{}{}{}",
        i + 1,
        d.px.0,
        d.px.1,
        if d.label.is_empty() { String::new() } else { format!(" ({})", d.label) },
        if d.main { " (TileSmith is here)" } else { "" }
    )
}

/// (display id, canvas) of every display taken over
pub fn taken() -> Vec<(String, usize)> {
    OUTS.with(|o| o.borrow().iter().map(|o| (o.disp.clone(), o.cv)).collect())
}

/// takes over display d with canvas cv; esc runs when Esc is pressed on it, frame on each screen refresh while its
/// canvas moves
pub fn open(
    d: &Disp,
    cv: usize,
    p: &Project,
    cur: Option<Image>,
    esc: impl Fn(String) + 'static,
    frame: impl Fn() + 'static,
) -> Result<(), String> {
    close(&d.id);
    let c = p.cvs.get(cv).ok_or("no such canvas")?;
    let win = OutWin::new().map_err(|e| e.to_string())?;
    win.set_pw(c.cw as i32);
    win.set_ph(c.ch as i32);
    win.window().set_position(slint::PhysicalPosition::new(d.pos.0, d.pos.1));
    win.window().set_size(slint::PhysicalSize::new(d.px.0, d.px.1));
    let id = d.id.clone();
    win.on_esc(move || esc(id.clone()));
    win.on_frame(frame);
    win.show().map_err(|e| e.to_string())?;
    fill(&win, d.clone(), 0);
    OUTS.with(|o| o.borrow_mut().push(Out { disp: d.id.clone(), cv, win }));
    if cv == p.ac {
        if let Some(img) = cur {
            push(cv, &img);
        }
    } else {
        redraw_others(p);
    }
    crate::files::log(&format!("display taken over: {} with canvas {} ({}x{})", d.id, c.name, c.cw, c.ch));
    Ok(())
}

/// makes the window fill its display (borderless full screen) and hides the pointer on it; the window may only exist
/// a moment after show(), so this tries again a few times
fn fill(win: &OutWin, d: Disp, n: u32) {
    #[cfg(not(target_os = "android"))]
    {
        use slint::winit_030::{winit, WinitWindowAccessor};
        let done = win.window().with_winit_window(|w| {
            let m = w.available_monitors().find(|m| {
                let p = m.position();
                p.x == d.pos.0 && p.y == d.pos.1 && m.size().width == d.px.0
            });
            w.set_fullscreen(Some(winit::window::Fullscreen::Borderless(m)));
            w.set_cursor_visible(false);
            w.set_title("TileSmith output");
        });
        if done.is_none() && n < 20 {
            let wk = win.as_weak();
            slint::Timer::single_shot(std::time::Duration::from_millis(50), move || {
                if let Some(w) = wk.upgrade() {
                    fill(&w, d, n + 1);
                }
            });
        }
    }
    #[cfg(target_os = "android")]
    let _ = (win, d, n);
}

/// releases display id
pub fn close(id: &str) {
    let gone: Vec<Out> = OUTS.with(|o| {
        let mut o = o.borrow_mut();
        let (g, keep): (Vec<Out>, Vec<Out>) = o.drain(..).partition(|x| x.disp == id);
        *o = keep;
        g
    });
    for g in gone {
        let _ = g.win.hide();
        crate::files::log(&format!("display released: {}", g.disp));
    }
    forget_unused();
}

/// releases every display not in the list any more (unplugged), and every one showing a canvas that is gone
pub fn prune(ds: &[Disp], p: &Project) -> bool {
    let bad: Vec<String> = OUTS.with(|o| {
        o.borrow()
            .iter()
            .filter(|x| !ds.iter().any(|d| d.id == x.disp) || x.cv >= p.cvs.len())
            .map(|x| x.disp.clone())
            .collect()
    });
    for b in &bad {
        close(b);
    }
    !bad.is_empty()
}

fn forget_unused() {
    let used: Vec<usize> = OUTS.with(|o| o.borrow().iter().map(|x| x.cv).collect());
    OTHER.with(|m| m.borrow_mut().retain(|k, _| used.contains(k)));
}

/// the new picture of canvas cv (the one being edited) for its displays
pub fn push(cv: usize, img: &Image) {
    OUTS.with(|o| {
        for x in o.borrow().iter().filter(|x| x.cv == cv) {
            let s = img.size();
            x.win.set_pw(s.width as i32);
            x.win.set_ph(s.height as i32);
            x.win.set_pic(img.clone());
        }
    });
}

fn pic(pm: &tilesmith_render::tiny_skia::Pixmap) -> Image {
    let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(pm.data(), pm.width(), pm.height());
    Image::from_rgba8_premultiplied(buf)
}

/// draws again every canvas other than the edited one that is on a display (after any change)
pub fn redraw_others(p: &Project) {
    let cvs: Vec<usize> = OUTS.with(|o| o.borrow().iter().map(|x| x.cv).filter(|&c| c != p.ac).collect());
    let t = crate::clock();
    let mut done = vec![];
    for cv in cvs {
        if done.contains(&cv) {
            continue;
        }
        done.push(cv);
        let Some(c) = p.cvs.get(cv) else { continue };
        let an = tilesmith_render::Anim::new(c, &p.s, cv, t);
        let img = match &an {
            Some(x) => pic(&x.frame),
            None => pic(&tilesmith_render::render_at(c, &p.s, cv, t)),
        };
        push(cv, &img);
        OTHER.with(|m| m.borrow_mut().insert(cv, Other { anim: an, key: i64::MIN }));
    }
    forget_unused();
}

/// the next frame of every other canvas on a display whose patterns move
pub fn step_others(p: &Project) {
    let t = crate::clock();
    let cvs: Vec<usize> = OTHER.with(|m| m.borrow().keys().copied().collect());
    for cv in cvs {
        if cv == p.ac {
            continue;
        }
        let Some(c) = p.cvs.get(cv) else { continue };
        let k = match tilesmith_render::anim_kind(c, &p.s, cv, t) {
            0 => continue,
            1 => tilesmith_render::step_key(c, t),
            _ => (t * 1000.0) as i64,
        };
        let img = OTHER.with(|m| {
            let mut m = m.borrow_mut();
            let o = m.get_mut(&cv)?;
            if o.key == k {
                return None;
            }
            o.key = k;
            let a = o.anim.as_mut()?;
            a.step(c, &p.s, t);
            Some(pic(&a.frame))
        });
        if let Some(img) = img {
            push(cv, &img);
        }
    }
}

/// tells each display window whether its canvas moves (it then asks for a frame every screen refresh)
pub fn set_moving(p: &Project, still: bool) {
    OUTS.with(|o| {
        for x in o.borrow().iter() {
            let m = !still && p.cvs.get(x.cv).is_some_and(|c| tilesmith_render::anim_kind(c, &p.s, x.cv, crate::clock()) > 0);
            if x.win.get_moving() != m {
                x.win.set_moving(m);
            }
        }
    });
}

/// the canvas picked for display id in the panel, the one it shows when taken over, or the edited canvas
pub fn pick_for(id: &str, picks: &HashMap<String, usize>, p: &Project) -> usize {
    if let Some(t) = taken().into_iter().find(|t| t.0 == id) {
        return t.1;
    }
    picks.get(id).copied().filter(|&c| c < p.cvs.len()).unwrap_or(p.ac)
}

/// a short signature of the connected displays, to notice one being plugged in or removed
pub fn sig(ds: &[Disp]) -> String {
    ds.iter().map(|d| format!("{}:{}x{}:{}", d.id, d.px.0, d.px.1, d.main)).collect::<Vec<_>>().join("|")
}

/// the sorted list as the panel uses it: displays other than the primary one, at most 3, with their number
pub fn extra(ds: &[Disp]) -> Vec<(usize, Disp)> {
    ds.iter().cloned().enumerate().filter(|(_, d)| !d.primary).take(3).collect()
}
