//! A canvas split for drawing on the graphics card: everything that stays still is drawn once on the CPU (`under`:
//! background and still patterns, `over`: borders, labels, data and power paths), and each moving wall is described
//! by what the graphics card changes per frame (a colour, the sweep, the colour-cycle tiles, a scroll offset), so no
//! picture has to be sent to the card while a pattern moves. Patterns that can't be split that way (moving pictures,
//! a scrolling moving pattern) are drawn on the CPU each frame (`Kind::Cpu`).
use crate::{build, img, num, render_layers_at, rgb, wall_mask, Ctx, BLD_DRAW, BLD_EXCL};
use crate::{L_BG, L_DATA, L_GRID, L_LAB, L_PAT, L_POW};
use serde_json::{Map, Value};
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::project::Canvas;
use tiny_skia::Pixmap;

/// how a moving wall is drawn by the graphics card
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// one colour for the whole wall (RGB cycle)
    Solid,
    /// the moving rainbow
    Sweep,
    /// colour-cycle tiles (tw, th, gx, gy) under `tex` (lines, labels, footer)
    Tcyc { tw: f32, th: f32, gx: f32, gy: f32 },
    /// `tex` (the still pattern) moved by the scroll offset, wrapping at the edges
    Scroll,
    /// drawn on the CPU each frame and sent to the card
    Cpu,
}

pub struct SWall {
    /// the wall's index on the canvas
    pub i: usize,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// coverage of the wall's tiles, w x h bytes
    pub mask: Vec<u8>,
    pub kind: Kind,
    /// the still picture the kind needs (Tcyc, Scroll), premultiplied RGBA w x h
    pub tex: Option<Pixmap>,
    /// a wall being built (Kind::Cpu): its picture without the crew, and what it was drawn for
    pub bld: bool,
    base: std::sync::Mutex<Option<(i64, Pixmap)>>,
}

/// what a moving wall looks like at one moment (uniforms for the shader)
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// Solid: the colour (0..1)
    pub col: [f32; 4],
    /// Sweep: the clock; Tcyc: step k and slide 0..1; Scroll: offset x, y
    pub a: [f32; 4],
}

pub struct Scene {
    pub cw: u32,
    pub ch: u32,
    /// background and still patterns (the whole picture when nothing moves)
    pub under: Pixmap,
    /// borders, labels and paths over the moving walls (None when nothing moves)
    pub over: Option<Pixmap>,
    pub walls: Vec<SWall>,
    cc: usize,
    /// the walls being built when this was set up (build::sig)
    pub bsig: u64,
}

fn pat_of(m: &Map<String, Value>) -> &str {
    m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade")
}

fn kind_of(m: &Map<String, Value>) -> Kind {
    let p = pat_of(m);
    let sc = img::scrolls(m);
    if img::is_img(p) {
        return Kind::Cpu;
    }
    match p {
        "cycle" => Kind::Solid,
        "sweep" if !sc => Kind::Sweep,
        "tileshade-cycle" if !sc => {
            let wl = W::of(m);
            let pc = pieces(&wl);
            let (gx, gy) = if pc.lay {
                (pc.x0 as f32, pc.y0 as f32)
            } else {
                (0.0, 0.0)
            };
            Kind::Tcyc {
                tw: wl.tw as f32,
                th: wl.th as f32,
                gx,
                gy,
            }
        }
        "sweep" | "tileshade-cycle" => Kind::Cpu,
        _ if sc && p != "cabinet IDs" => Kind::Scroll,
        _ => Kind::Cpu,
    }
}

impl Scene {
    /// splits canvas cc at clock t
    pub fn new(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> Scene {
        let bsig = build::sig(c, cc, t);
        // walls being built are drawn on the CPU each frame while the build plays (crew walking); paused, the
        // picture is drawn once with them in it
        let busy: Vec<usize> = if build::playing() {
            build::state(c, cc, t)
                .map(|(_, v)| v.iter().enumerate().filter(|(_, w)| !w.done()).map(|(i, _)| i).collect())
                .unwrap_or_default()
        } else {
            vec![]
        };
        let mv: Vec<usize> = c
            .walls
            .iter()
            .enumerate()
            .filter(|(i, w)| crate::moves_in(w, s) || busy.contains(i))
            .map(|(i, _)| i)
            .collect();
        let (cw, ch) = (c.cw.max(1) as u32, c.ch.max(1) as u32);
        if mv.is_empty() {
            return Scene {
                cw,
                ch,
                under: render_layers_at(c, s, cc, 0xff, None, t, &[], BLD_DRAW),
                over: None,
                walls: vec![],
                cc,
                bsig,
            };
        }
        let under = render_layers_at(c, s, cc, L_BG | L_PAT, None, t, &mv, BLD_EXCL);
        let over = render_layers_at(c, s, cc, L_GRID | L_LAB | L_DATA | L_POW, None, t, &[], BLD_EXCL);
        let mut walls = vec![];
        for &i in &mv {
            if busy.contains(&i) {
                let m = &c.walls[i];
                let pc = pieces(&W::of(m));
                let (w, h) = (pc.bw.max(1) as u32, pc.bh.max(1) as u32);
                walls.push(SWall {
                    i,
                    x: num(m, "ox") as i32,
                    y: num(m, "oy") as i32,
                    w,
                    h,
                    mask: vec![255; (w * h) as usize],
                    kind: Kind::Cpu,
                    tex: None,
                    bld: true,
                    base: Default::default(),
                });
                continue;
            }
            let m = &c.walls[i];
            let Some(mask) = wall_mask(&pieces(&W::of(m))) else {
                continue;
            };
            let (w, h) = (mask.width(), mask.height());
            // the DVD logo moves over any pattern: the wall is drawn on the CPU each frame
            let kind = if crate::dvd::on(s) { Kind::Cpu } else { kind_of(m) };
            let tex = match kind {
                Kind::Tcyc { .. } => Pixmap::new(w, h).map(|mut q| {
                    crate::tileshade_at(&mut q, m, false, true, false, w as f64, h as f64, t);
                    q
                }),
                Kind::Scroll => Pixmap::new(w, h).map(|mut q| {
                    crate::pattern_at(&mut q, m, pat_of(m), w as f64, h as f64, 0.0);
                    q
                }),
                _ => None,
            };
            walls.push(SWall {
                i,
                x: num(m, "ox") as i32,
                y: num(m, "oy") as i32,
                w,
                h,
                mask: mask.data().to_vec(),
                kind,
                tex,
                bld: false,
                base: Default::default(),
            });
        }
        Scene {
            cw,
            ch,
            under,
            over: Some(over),
            walls,
            cc,
            bsig,
        }
    }

    /// wall `k` of `walls` at clock t: the shader's values, and for `Kind::Cpu` the pattern picture (unmasked)
    pub fn frame(
        &self,
        k: usize,
        c: &Canvas,
        s: &Map<String, Value>,
        t: f64,
    ) -> (Frame, Option<Pixmap>) {
        let sw = &self.walls[k];
        let Some(m) = c.walls.get(sw.i) else {
            return (Frame::default(), None);
        };
        let (w, h) = (sw.w as f64, sw.h as f64);
        let mut f = Frame::default();
        if sw.bld {
            let Some((pl, v)) = build::state(c, self.cc, t) else { return (f, None) };
            let Some(ws) = v.get(sw.i).filter(|x| !x.done()) else { return (f, None) };
            let key = (ws.cnt as i64)
                .wrapping_mul(1_000_003)
                .wrapping_add((ws.fdy * 4.0).round() as i64)
                .wrapping_mul(1_000_003)
                .wrapping_add(if crate::moves_in(m, s) { (t * 1000.0) as i64 } else { 0 });
            let mut b = sw.base.lock().unwrap();
            if b.as_ref().is_none_or(|b| b.0 != key) {
                let ps = crate::plans(c, s, self.cc);
                *b = crate::build_pic(c, s, self.cc, sw.i, &pl, ws, t, 0xff, &ps).map(|p| (key, p));
            }
            let Some(mut pic) = b.as_ref().map(|x| x.1.clone()) else { return (f, None) };
            crate::build_sprites(&mut pic, 0.0, 0.0, c, s, &pl, sw.i, ws, t);
            return (f, Some(pic));
        }
        match sw.kind {
            Kind::Solid => {
                let cs = [
                    "#f00", "#0f0", "#00f", "#fff", "#000", "#ff0", "#0ff", "#f0f",
                ];
                let cl = rgb(cs[((t / 1.5).floor() as usize) % 8]);
                f.col = [cl.red(), cl.green(), cl.blue(), 1.0];
            }
            Kind::Sweep => f.a[0] = t as f32,
            Kind::Tcyc { .. } => {
                let (u, sl) = (t / crate::TC_STEP, crate::TC_SLIDE / crate::TC_STEP);
                let k = u.floor();
                let fr = u - k;
                let ep = if fr > 1.0 - sl {
                    (fr - 1.0 + sl) / sl
                } else {
                    0.0
                };
                f.a = [
                    (k as i64).rem_euclid(3) as f32,
                    (ep * ep * (3.0 - 2.0 * ep)) as f32,
                    0.0,
                    0.0,
                ];
            }
            Kind::Scroll => {
                let o = img::scroll_off(m, w, h, t);
                f.a = [o.0 as f32, o.1 as f32, 0.0, 0.0];
            }
            Kind::Cpu => {
                let cids = if pat_of(m) == "cabinet IDs" {
                    tilesmith_core::wiring::cab_ids(s, &c.walls)
                } else {
                    vec![]
                };
                let ctx = Ctx {
                    s,
                    cids: cids.get(sw.i).map(|v| v.as_slice()).unwrap_or(&[]),
                };
                let mut q = Pixmap::new(sw.w, sw.h);
                if let Some(q) = q.as_mut() {
                    img::pat(q, &ctx, m, pat_of(m), w, h, t);
                    crate::dvd::draw(q, s, self.cc, sw.i, sw.x as f64, sw.y as f64, c.cw as f64, c.ch as f64, t);
                }
                return (f, q);
            }
        }
        (f, None)
    }
}
