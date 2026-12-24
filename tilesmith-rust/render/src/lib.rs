//! Draws a canvas (the output raster) at full LED resolution: background, each wall's test pattern, overlays.
//! Ported from render() and patRaw() in index.html. Patterns are drawn by the same rules as today's app; text uses
//! Liberation Sans, which has the same letter widths as Arial (the "sans-serif" of today's app on Windows).
use serde_json::{Map, Value};
use tilesmith_core::eng::{pieces, W};
use tilesmith_core::project::Canvas;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub mod binder;
mod cid;
pub mod img;
pub mod layers;
mod overlay;
pub mod pdf;
pub mod scene;
pub mod sig;
pub mod text;
pub use img::pat;

/// what a wall's pattern needs from outside the wall: the global settings and the wall's cabinet IDs
pub struct Ctx<'a> {
    pub s: &'a Map<String, Value>,
    pub cids: &'a [tilesmith_core::wiring::Cab],
}
pub use tiny_skia;
pub mod build;
mod c2d;
pub mod crew;
pub mod dvd;

/// an RGBA picture of the whole canvas `cc` of the project, as render() draws it in today's app (a still frame of a
/// finished build): background, then per wall its pattern, tile borders and labels, data and power paths
pub fn render(c: &Canvas, s: &Map<String, Value>, cc: usize) -> Pixmap {
    render_layers(c, s, cc, 0xff, None)
}

/// render() at clock t (seconds), for the patterns that move (T in today's app)
pub fn render_at(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> Pixmap {
    render_layers_at(c, s, cc, 0xff, None, t, &[], BLD_DRAW)
}

/// does wall m's picture change with time (moving, stepping or scrolling pattern)
pub fn moves(m: &Map<String, Value>) -> bool {
    matches!(
        m.get("pat").and_then(|v| v.as_str()).unwrap_or(""),
        "sweep" | "cycle" | "tileshade-cycle"
    ) || img::scrolls(m)
}

/// does wall m's picture change with time, the DVD logo included
pub fn moves_in(m: &Map<String, Value>, s: &Map<String, Value>) -> bool {
    moves(m) || dvd::on(s)
}

/// a canvas being animated: everything that does not move is drawn once, and each frame only redraws the moving
/// walls' patterns inside their own rectangles (the layer cache of today's app)
pub struct Anim {
    /// the whole canvas as last drawn
    pub frame: Pixmap,
    walls: Vec<AnimWall>,
    cc: usize,
    /// the walls being built when this was set up (build::sig)
    pub bsig: u64,
}

struct AnimWall {
    i: usize,
    x: i32,
    y: i32,
    /// what is under the wall's pattern (background, other walls) and what goes over it (borders, labels, paths)
    under: Pixmap,
    over: Pixmap,
    mask: Option<tiny_skia::Mask>,
    /// a wall being built: its picture without the crew, and what it was drawn for
    bld: Option<(i64, Pixmap)>,
}

fn crop(src: &Pixmap, x: i32, y: i32, w: u32, h: u32) -> Option<Pixmap> {
    let mut o = Pixmap::new(w, h)?;
    o.draw_pixmap(
        -x,
        -y,
        src.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    Some(o)
}

impl Anim {
    /// draws canvas cc at clock t and keeps what the next frames need; None when nothing on it moves
    pub fn new(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> Option<Anim> {
        let busy: Vec<usize> = build::state(c, cc, t)
            .map(|(_, v)| v.iter().enumerate().filter(|(_, w)| !w.done()).map(|(i, _)| i).collect())
            .unwrap_or_default();
        let mv: Vec<usize> = c
            .walls
            .iter()
            .enumerate()
            .filter(|(i, w)| moves_in(w, s) && !busy.contains(i))
            .map(|(i, _)| i)
            .collect();
        if mv.is_empty() && busy.is_empty() {
            return None;
        }
        let under = render_layers_at(c, s, cc, L_BG | L_PAT, None, t, &mv, BLD_EXCL);
        let over = render_layers_at(c, s, cc, L_GRID | L_LAB | L_DATA | L_POW, None, t, &[], BLD_EXCL);
        let mut walls = vec![];
        for &i in &mv {
            let w = &c.walls[i];
            let Some(mask) = wall_mask(&pieces(&W::of(w))) else {
                continue;
            };
            let (x, y) = (num(w, "ox") as i32, num(w, "oy") as i32);
            let (Some(u), Some(o)) = (
                crop(&under, x, y, mask.width(), mask.height()),
                crop(&over, x, y, mask.width(), mask.height()),
            ) else {
                continue;
            };
            walls.push(AnimWall {
                i,
                x,
                y,
                under: u,
                over: o,
                mask: Some(mask),
                bld: None,
            });
        }
        for &i in &busy {
            let w = &c.walls[i];
            let pc = pieces(&W::of(w));
            let (x, y) = (num(w, "ox") as i32, num(w, "oy") as i32);
            let (bw, bh) = (pc.bw.max(1) as u32, pc.bh.max(1) as u32);
            let (Some(u), Some(o)) = (crop(&under, x, y, bw, bh), Pixmap::new(1, 1)) else {
                continue;
            };
            walls.push(AnimWall {
                i,
                x,
                y,
                under: u,
                over: o,
                mask: None,
                bld: None,
            });
        }
        let mut frame = under;
        frame.draw_pixmap(
            0,
            0,
            over.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let mut a = Anim { frame, walls, cc, bsig: build::sig(c, cc, t) };
        a.step(c, s, t);
        Some(a)
    }

    /// redraws the moving walls at clock t
    pub fn step(&mut self, c: &Canvas, s: &Map<String, Value>, t: f64) {
        let cids = if c
            .walls
            .iter()
            .any(|w| w.get("pat").and_then(|v| v.as_str()) == Some("cabinet IDs"))
        {
            tilesmith_core::wiring::cab_ids(s, &c.walls)
        } else {
            vec![]
        };
        let bs = if self.walls.iter().any(|w| w.mask.is_none()) {
            build::state(c, self.cc, t)
        } else {
            None
        };
        let mut ps: Option<Plans> = None;
        let (fw, fh) = (self.frame.width() as i32, self.frame.height() as i32);
        // plain loops: tiny-skia's draw_pixmap goes through its general pipeline, several times slower for this
        for aw in &mut self.walls {
            let Some(w) = c.walls.get(aw.i) else { continue };
            let Some(mask) = &aw.mask else {
                // a wall being built: its picture (drawn again when a tile goes in, the wall is raised or the pattern
                // moves), then the crew on top, over what is under the wall
                let Some((pl, v)) = &bs else { continue };
                let Some(ws) = v.get(aw.i).filter(|x| !x.done()) else { continue };
                let still = !moves_in(w, s);
                let key = (ws.cnt as i64)
                    .wrapping_mul(1_000_003)
                    .wrapping_add((ws.fdy * 4.0).round() as i64)
                    .wrapping_mul(1_000_003)
                    .wrapping_add(if still { 0 } else { (t * 1000.0) as i64 });
                if aw.bld.as_ref().is_none_or(|b| b.0 != key) {
                    let ps = ps.get_or_insert_with(|| plans(c, s, self.cc));
                    if let Some(p) = build_pic(c, s, self.cc, aw.i, pl, ws, t, 0xff, ps) {
                        aw.bld = Some((key, p));
                    }
                }
                let Some((_, base)) = &aw.bld else { continue };
                let mut pic = base.clone();
                build_sprites(&mut pic, 0.0, 0.0, c, s, pl, aw.i, ws, t);
                let (ww, wh) = (pic.width() as i32, pic.height() as i32);
                let (u, pq) = (aw.under.data(), pic.data());
                let fd = self.frame.data_mut();
                for y in 0..wh {
                    let fy = aw.y + y;
                    if fy < 0 || fy >= fh {
                        continue;
                    }
                    for x in 0..ww {
                        let fx = aw.x + x;
                        if fx < 0 || fx >= fw {
                            continue;
                        }
                        let b = ((y * ww + x) * 4) as usize;
                        let d = ((fy * fw + fx) * 4) as usize;
                        let pa = pq[b + 3] as u32;
                        if pa == 255 {
                            fd[d..d + 4].copy_from_slice(&pq[b..b + 4]);
                        } else if pa == 0 {
                            fd[d..d + 4].copy_from_slice(&u[b..b + 4]);
                        } else {
                            for j in 0..4 {
                                fd[d + j] = (pq[b + j] as u32 + (u[b + j] as u32 * (255 - pa) + 127) / 255).min(255) as u8;
                            }
                        }
                    }
                }
                continue;
            };
            let ctx = Ctx {
                s,
                cids: cids.get(aw.i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let (ww, wh) = (mask.width(), mask.height());
            let Some(mut q) = Pixmap::new(ww, wh) else {
                continue;
            };
            let pat = w.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(&mut q, &ctx, w, pat, ww as f64, wh as f64, t);
            dvd::draw(&mut q, s, self.cc, aw.i, aw.x as f64, aw.y as f64, c.cw as f64, c.ch as f64, t);
            let (m, u, o, pq) = (mask.data(), aw.under.data(), aw.over.data(), q.data());
            let fd = self.frame.data_mut();
            for y in 0..wh as i32 {
                let fy = aw.y + y;
                if fy < 0 || fy >= fh {
                    continue;
                }
                for x in 0..ww as i32 {
                    let fx = aw.x + x;
                    if fx < 0 || fx >= fw {
                        continue;
                    }
                    let k = (y * ww as i32 + x) as usize;
                    let b = k * 4;
                    // the pattern through the tile mask (coverage m) over what is under the wall
                    let a = m[k] as u32;
                    let oa = o[b + 3] as u32;
                    let d = ((fy * fw + fx) * 4) as usize;
                    // most pixels: a whole tile with nothing over it, or opaque overlay
                    if oa == 255 {
                        fd[d..d + 4].copy_from_slice(&o[b..b + 4]);
                        continue;
                    }
                    if oa == 0 && (a == 255 || a == 0) {
                        fd[d..d + 4].copy_from_slice(if a == 255 {
                            &pq[b..b + 4]
                        } else {
                            &u[b..b + 4]
                        });
                        continue;
                    }
                    let mut px = [0u32; 4];
                    for j in 0..4 {
                        px[j] = (pq[b + j] as u32 * a + u[b + j] as u32 * (255 - a) + 127) / 255;
                    }
                    // the overlays on top (premultiplied source-over)
                    for j in 0..4 {
                        fd[d + j] =
                            (o[b + j] as u32 + (px[j] * (255 - oa) + 127) / 255).min(255) as u8;
                    }
                }
            }
        }
    }
}

/// what makes the canvas move: 0 nothing, 1 a pattern that steps (redraw when `step_key` changes), 2 every frame
/// (animNow(): moving patterns and scrolling)
pub fn anim_kind(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> u8 {
    if !c.walls.is_empty() && (dvd::on(s) || build::moving(c, cc, t)) {
        return 2;
    }
    let mut k = 0;
    for w in &c.walls {
        let p = w.get("pat").and_then(|v| v.as_str()).unwrap_or("");
        if p == "sweep" || img::scrolls(w) {
            return 2;
        }
        if p == "cycle" || p == "tileshade-cycle" {
            k = 1;
        }
    }
    k
}

/// the frame number of the stepping patterns at clock t: the picture only changes when this does (STEP_S, TC_STEP and
/// the TC_SLIDE slide in today's tick())
pub fn step_key(c: &Canvas, t: f64) -> i64 {
    let mut k = 0i64;
    for w in &c.walls {
        match w.get("pat").and_then(|v| v.as_str()).unwrap_or("") {
            "cycle" => k = k.wrapping_mul(31).wrapping_add((t / 1.5).floor() as i64),
            "tileshade-cycle" => {
                let u = t / 2.5;
                let fr = u - u.floor();
                // during the slide every frame is new
                let f = if fr > 1.0 - 1.5 / 2.5 {
                    (t * 60.0).floor() as i64
                } else {
                    u.floor() as i64 * 100_000
                };
                k = k.wrapping_mul(31).wrapping_add(f);
            }
            _ => {}
        }
    }
    k
}

/// layers of the layered export (bits for render_layers)
pub const L_BG: u8 = 1;
pub const L_PAT: u8 = 2;
pub const L_GRID: u8 = 4;
pub const L_LAB: u8 = 8;
pub const L_DATA: u8 = 16;
pub const L_POW: u8 = 32;

/// render() drawing only the layers in `bits` (on a transparent picture unless the background is one), and only wall
/// `only` when given
pub fn render_layers(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    bits: u8,
    only: Option<usize>,
) -> Pixmap {
    render_layers_at(c, s, cc, bits, only, 0.0, &[], BLD_OFF)
}

/// render_layers_at: the LED build is not shown (finished walls, for exports)
pub(crate) const BLD_OFF: u8 = 0;
/// walls being built are drawn as they are at that moment, with the crew
pub(crate) const BLD_DRAW: u8 = 1;
/// walls being built are left out (drawn separately each frame)
pub(crate) const BLD_EXCL: u8 = 2;

/// what the overlays need from all the walls of a canvas: data ports, power circuits, cabinet IDs
pub(crate) struct Plans {
    plan: Vec<Vec<tilesmith_core::wiring::Port>>,
    ppl: Option<tilesmith_core::power::Plan>,
    cids: Vec<Vec<tilesmith_core::wiring::Cab>>,
}

pub(crate) fn plans(c: &Canvas, s: &Map<String, Value>, cc: usize) -> Plans {
    use tilesmith_core::{power, wiring};
    let flag = |k: &str| s.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    Plans {
        plan: if flag("showData") && wiring::proc_on(s) {
            wiring::port_plan(s, &c.walls)
        } else {
            vec![]
        },
        ppl: if flag("showPow") && power::pd_on(s) {
            Some(power::power_plan(s, &c.walls, cc))
        } else {
            None
        },
        cids: if c
            .walls
            .iter()
            .any(|w| w.get("pat").and_then(|v| v.as_str()) == Some("cabinet IDs"))
        {
            wiring::cab_ids(s, &c.walls)
        } else {
            vec![]
        },
    }
}

/// one wall while it is being built, in a picture of the wall's own rectangle (render() in today's app for a wall
/// whose build is not done): tiles not yet installed as dashed outlines, the motor rig of a flown wall, then the
/// pattern, borders, labels and paths of the installed tiles only, moved down by the flown wall's hang
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_pic(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    i: usize,
    pl: &build::CPlan,
    ws: &build::WS,
    t: f64,
    bits: u8,
    ps: &Plans,
) -> Option<Pixmap> {
    let m = c.walls.get(i)?;
    let wp = pl.walls.get(i)?;
    let pc = &*wp.pc;
    let (ww, wh) = (pc.bw.max(1) as u32, pc.bh.max(1) as u32);
    let mut pic = Pixmap::new(ww, wh)?;
    let w = W::of(m);
    let (ox, oy) = (num(m, "ox"), num(m, "oy"));
    let fdy = ws.fdy;
    let _keep = overlay::LYR.with(|l| l.replace(bits));
    if ws.cnt < ws.n && bits & L_GRID != 0 {
        let mut pb = PathBuilder::new();
        for p in pc.list.iter().filter(|p| p.b >= ws.cnt) {
            if let Some(r) = Rect::from_xywh(p.x as f32 + 0.5, p.y as f32 + 0.5, p.w as f32 - 1.0, p.h as f32 - 1.0) {
                pb.push_rect(r);
            }
        }
        overlay::stroke(&mut pic, pb, 1.0, rgb("#2a3340"), &[8.0, 8.0], false);
    }
    if fdy != 0.0 && bits & L_PAT != 0 {
        crew::draw_rig(&mut pic, ww as f64, w.tw as f64, w.th as f64, fdy);
    }
    // the installed tiles
    let mut lit = tiny_skia::Mask::new(ww, wh)?;
    {
        let mut pb = PathBuilder::new();
        for p in pc.list.iter().filter(|p| p.b < ws.cnt) {
            if let Some(r) = Rect::from_xywh(p.x as f32, p.y as f32, p.w as f32, p.h as f32) {
                pb.push_rect(r);
            }
        }
        if let Some(path) = pb.finish() {
            lit.fill_path(&path, FillRule::Winding, false, Transform::identity());
        }
    }
    if ws.cnt > 0 && bits & L_PAT != 0 {
        if let Some(mut q) = Pixmap::new(ww, wh) {
            let ctx = Ctx {
                s,
                cids: ps.cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let pat = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(&mut q, &ctx, m, pat, ww as f64, wh as f64, t);
            dvd::draw(&mut q, s, cc, i, ox, oy + fdy, c.cw as f64, c.ch as f64, t);
            q.apply_mask(&lit);
            pic.draw_pixmap(0, fdy.round() as i32, q.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
        }
    }
    // the overlays drawn in the wall's own picture: the wall at 0, fdy (its real place for the position label)
    let mut m2 = m.clone();
    m2.insert("ox".into(), Value::from(0.0));
    m2.insert("oy".into(), Value::from(fdy.round()));
    m2.insert("lox".into(), Value::from(ox));
    m2.insert("loy".into(), Value::from(oy));
    let _lit = overlay::LIT.with(|l| l.replace(ws.cnt));
    overlay::borders_labels(&mut pic, s, &m2, pc, i, c.walls.len() > 1, &lit, img::scrolls(m));
    overlay::paths(
        &mut pic,
        s,
        &m2,
        pc,
        ps.plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
        ps.ppl.as_ref(),
        i,
        cc,
    );
    overlay::LIT.with(|l| l.set(usize::MAX));
    overlay::LYR.with(|l| l.set(0xff));
    Some(pic)
}

/// the crew of a wall being built and the lock sparkle, drawn into the wall's picture (placed at ox, oy in pm)
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_sprites(
    pm: &mut Pixmap,
    ox: f64,
    oy: f64,
    c: &Canvas,
    s: &Map<String, Value>,
    pl: &build::CPlan,
    i: usize,
    ws: &build::WS,
    t: f64,
) {
    let (Some(m), Some(wp)) = (c.walls.get(i), pl.walls.get(i)) else { return };
    let w = W::of(m);
    let (ww, wh) = (wp.pc.bw as f64, wp.pc.bh as f64);
    if let Some(sl) = build::slot(wp, ws) {
        let wall = crew::Wall {
            ww,
            wh,
            tw: w.tw as f64,
            th: w.th as f64,
            corner: w.corner,
            slot: sl,
            ch: c.ch as f64,
            cx: num(m, "ox"),
        };
        crew::draw_tech(pm, ox, oy, &wall, ws, &crew::Look::of(s), &crew::crew(), t);
    }
    if let Some((k, a)) = ws.spark {
        if let Some(p) = wp.pc.seq.get(k).map(|&j| &wp.pc.list[j]) {
            crew::sparkle(
                pm,
                ox,
                oy,
                ww,
                wh,
                p.x as f64 + p.w as f64 / 2.0,
                p.y as f64 + p.h as f64 / 2.0 + ws.fdy,
                (w.tw.max(w.th)) as f64,
                a,
            );
        }
    }
}

/// a over b, premultiplied, for the rectangle of `a` placed at x, y in `b`
pub(crate) fn over_at(b: &mut Pixmap, a: &Pixmap, x: i32, y: i32) {
    b.draw_pixmap(x, y, a.as_ref(), &tiny_skia::PixmapPaint::default(), Transform::identity(), None);
}

/// `skip`: walls whose pattern is left out
pub(crate) fn render_layers_at(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    bits: u8,
    only: Option<usize>,
    t: f64,
    skip: &[usize],
    bld: u8,
) -> Pixmap {
    let mut pm = Pixmap::new(c.cw.max(1) as u32, c.ch.max(1) as u32).expect("canvas size");
    if bits & L_BG != 0 {
        pm.fill(rgb("#050608"));
    }
    let ps = plans(c, s, cc);
    let (plan, ppl, cids) = (&ps.plan, &ps.ppl, &ps.cids);
    let bs = if bld == BLD_OFF { None } else { build::state(c, cc, t) };
    let multi = c.walls.len() > 1;
    for (i, w) in c.walls.iter().enumerate() {
        if only.is_some_and(|o| o != i) {
            continue;
        }
        if let Some((pl, v)) = &bs {
            if v.get(i).is_some_and(|x| !x.done()) {
                if bld == BLD_DRAW {
                    if let Some(mut pic) = build_pic(c, s, cc, i, pl, &v[i], t, bits, &ps) {
                        if bits & L_PAT != 0 {
                            build_sprites(&mut pic, 0.0, 0.0, c, s, pl, i, &v[i], t);
                        }
                        over_at(&mut pm, &pic, num(w, "ox") as i32, num(w, "oy") as i32);
                    }
                }
                continue;
            }
        }
        let _keep = overlay::LYR.with(|l| l.replace(bits));
        let ctx = Ctx {
            s,
            cids: cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
        };
        let pc = pieces(&W::of(w));
        let Some(mask) = wall_mask(&pc) else { continue };
        if bits & L_PAT != 0 && !skip.contains(&i) {
            wall(&mut pm, &ctx, w, &mask, t, (cc, i, c.cw as f64, c.ch as f64));
        }
        overlay::borders_labels(&mut pm, s, w, &pc, i, multi, &mask, img::scrolls(w));
        overlay::paths(
            &mut pm,
            s,
            w,
            &pc,
            plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            ppl.as_ref(),
            i,
            cc,
        );
    }
    overlay::LYR.with(|l| l.set(0xff));
    pm
}

pub(crate) fn num(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

pub fn rgb(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    let n = u32::from_str_radix(h, 16).unwrap_or(0);
    let (r, g, b) = if h.len() == 3 {
        (((n >> 8) & 15) * 17, ((n >> 4) & 15) * 17, (n & 15) * 17)
    } else {
        ((n >> 16) & 255, (n >> 8) & 255, n & 255)
    };
    Color::from_rgba8(r as u8, g as u8, b as u8, 255)
}

/// mixW(h, t): the colour h mixed towards white by t (0 = h, 1 = white)
pub fn mix_w(hex: &str, t: f64) -> Color {
    let c = rgb(hex).to_color_u8();
    let m = |q: u8| (q as f64 + (255.0 - q as f64) * t).round() as u8;
    Color::from_rgba8(m(c.red()), m(c.green()), m(c.blue()), 255)
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub fn fill_rect(pm: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, c: Color, t: Transform) {
    if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
        // like canvas fillRect: edges on fractions of a pixel are smoothed
        pm.fill_rect(r, &paint(c), t, None);
    }
}

/// the wall's tiles as a mask in wall pixels (the pattern shows only on real tiles)
pub(crate) fn wall_mask(p: &tilesmith_core::eng::Pieces) -> Option<tiny_skia::Mask> {
    let mut mask = tiny_skia::Mask::new(p.bw.max(1) as u32, p.bh.max(1) as u32)?;
    let mut pb = PathBuilder::new();
    for t in &p.list {
        if let Some(r) = Rect::from_xywh(t.x as f32, t.y as f32, t.w as f32, t.h as f32) {
            pb.push_rect(r);
        }
    }
    if let Some(path) = pb.finish() {
        mask.fill_path(&path, FillRule::Winding, false, Transform::identity());
    }
    Some(mask)
}

/// one wall's test pattern, clipped to the wall's tiles
fn wall(pm: &mut Pixmap, ctx: &Ctx, m: &Map<String, Value>, mask: &tiny_skia::Mask, t: f64, at: (usize, usize, f64, f64)) {
    let (ox, oy) = (num(m, "ox"), num(m, "oy"));
    let (ww, wh) = (mask.width() as f64, mask.height() as f64);
    // draw the pattern into its own picture, then copy it onto the canvas through a mask of the wall's tiles
    let Some(mut q) = Pixmap::new(mask.width(), mask.height()) else {
        return;
    };
    let pat = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
    img::pat(&mut q, ctx, m, pat, ww, wh, t);
    dvd::draw(&mut q, ctx.s, at.0, at.1, ox, oy, at.2, at.3, t);
    q.apply_mask(mask);
    pm.draw_pixmap(
        ox as i32,
        oy as i32,
        q.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
}

/// patRaw(): the generated patterns. Not every pattern is ported yet: the rest draw black.
/// `t` is the clock in seconds (T in today's app) for the patterns that move.
pub fn pattern(c: &mut Pixmap, m: &Map<String, Value>, p: &str, w: f64, h: f64) {
    pattern_at(c, m, p, w, h, 0.0)
}

pub fn pattern_at(c: &mut Pixmap, m: &Map<String, Value>, p: &str, w: f64, h: f64, t: f64) {
    let id = Transform::identity();
    let whole = |c: &mut Pixmap, sh: tiny_skia::Shader| {
        if let Some(r) = Rect::from_xywh(0.0, 0.0, w as f32, h as f32) {
            let mut pt = Paint::default();
            pt.shader = sh;
            c.fill_rect(r, &pt, id, None);
        }
    };
    match p {
        "sweep" => {
            let stops = (0..=6)
                .map(|i| stop(i as f64 / 6.0, hsl((i as f64 * 60.0 + t * 60.0) % 360.0)))
                .collect();
            if let Some(g) = lin((0.0, 0.0), (w, 0.0), stops) {
                whole(c, g);
            }
            let v = vec![
                stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.7).unwrap()),
                stop(0.5, Color::from_rgba(1.0, 1.0, 1.0, 0.0).unwrap()),
                stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.6).unwrap()),
            ];
            if let Some(g) = lin((0.0, 0.0), (0.0, h), v) {
                whole(c, g);
            }
        }
        "pixel1" => {
            // white on every other pixel (top-left and bottom-right of each 2 x 2), see-through between
            let (pw, ph) = (c.width() as usize, c.height() as usize);
            let px = c.pixels_mut();
            for y in 0..ph {
                for x in 0..pw {
                    if (x + y) % 2 == 0 {
                        px[y * pw + x] =
                            tiny_skia::PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();
                    }
                }
            }
        }
        "circles" => {
            fill_rect(c, 0.0, 0.0, w, h, rgb("#1c1c1c"), id);
            let m_ = w.min(h);
            let mut pb = PathBuilder::new();
            pb.push_circle((w / 2.0) as f32, (h / 2.0) as f32, (m_ * 0.45) as f32);
            for (a, b) in [(0.12, 0.18), (0.88, 0.18), (0.12, 0.82), (0.88, 0.82)] {
                pb.push_circle((w * a) as f32, (h * b) as f32, (m_ * 0.12) as f32);
            }
            for (x0, y0, x1, y1) in [
                (0.0, h / 2.0, w, h / 2.0),
                (w / 2.0, 0.0, w / 2.0, h),
                (0.0, 0.0, w, h),
                (w, 0.0, 0.0, h),
            ] {
                pb.move_to(x0 as f32, y0 as f32);
                pb.line_to(x1 as f32, y1 as f32);
            }
            stroke(c, pb, 3.0, Color::WHITE);
        }
        "gradH" | "gradV" => {
            let end = if p == "gradH" { (w, 0.0) } else { (0.0, h) };
            if let Some(g) = lin(
                (0.0, 0.0),
                end,
                vec![stop(0.0, Color::BLACK), stop(1.0, Color::WHITE)],
            ) {
                whole(c, g);
            }
        }
        "rgbramp" => {
            for (i, q) in ["#f00", "#0f0", "#00f", "#fff"].iter().enumerate() {
                if let (Some(g), Some(r)) = (
                    lin(
                        (0.0, 0.0),
                        (w, 0.0),
                        vec![stop(0.0, Color::BLACK), stop(1.0, rgb(q))],
                    ),
                    Rect::from_xywh(
                        0.0,
                        (i as f64 * h / 4.0) as f32,
                        w as f32,
                        (h / 4.0 + 1.0) as f32,
                    ),
                ) {
                    let mut pt = Paint::default();
                    pt.shader = g;
                    c.fill_rect(r, &pt, id, None);
                }
            }
        }
        "zone" => {
            fill_rect(c, 0.0, 0.0, w, h, Color::BLACK, id);
            let rr = w.hypot(h) / 2.0;
            let mut pb = PathBuilder::new();
            let mut k = 1.0f64;
            loop {
                let r = k.sqrt() * 6f64.max(rr / 45.0);
                if r > rr {
                    break;
                }
                pb.push_circle((w / 2.0) as f32, (h / 2.0) as f32, r as f32);
                k += 1.0;
            }
            stroke(c, pb, 1.0, Color::WHITE);
        }
        "cycle" => {
            let cs = [
                "#f00", "#0f0", "#00f", "#fff", "#000", "#ff0", "#0ff", "#f0f",
            ];
            fill_rect(
                c,
                0.0,
                0.0,
                w,
                h,
                rgb(cs[((t / 1.5).floor() as usize) % 8]),
                id,
            );
        }
        "tileshade-cycle" => tileshade_at(c, m, false, true, true, w, h, t),
        "ramp" => {
            for i in 0..16 {
                let g = (i as f64 * 255.0 / 15.0).round() as u8;
                fill_rect(
                    c,
                    i as f64 * w / 16.0,
                    0.0,
                    w / 16.0 + 1.0,
                    h,
                    Color::from_rgba8(g, g, g, 255),
                    id,
                );
            }
        }
        "tileshade" | "tileshade-clean" => {
            tileshade_at(c, m, p == "tileshade-clean", false, true, w, h, t)
        }
        "white" | "red" | "green" | "blue" | "black" | "gray50" => {
            let col = match p {
                "white" => "#fff",
                "red" => "#f00",
                "green" => "#0f0",
                "blue" => "#00f",
                "black" => "#000",
                _ => "#808080",
            };
            fill_rect(c, 0.0, 0.0, w, h, rgb(col), id);
        }
        _ => fill_rect(c, 0.0, 0.0, w, h, Color::BLACK, id),
    }
}

/// the tile-shade pattern: tiles in the wall's shade and the shade mixed half way to white, a cross and a circle,
/// the wall name and size in the middle and the footer line
/// `tiles` false leaves the tiles out (the graphics card draws the colour-cycle tiles under the rest)
pub(crate) fn tileshade_at(
    c: &mut Pixmap,
    m: &Map<String, Value>,
    clean: bool,
    cyc: bool,
    tiles: bool,
    w: f64,
    h: f64,
    t: f64,
) {
    let id = Transform::identity();
    let wl = W::of(m);
    let shade = m
        .get("shadeC")
        .and_then(|v| v.as_str())
        .unwrap_or("#3f8080");
    let (tw, th) = (wl.tw as f64, wl.th as f64);
    // wOff: a half-tile layout's offset inside its grid
    let pc = pieces(&wl);
    let (gx, gy) = if pc.lay {
        (pc.x0 as f64, pc.y0 as f64)
    } else {
        (0.0, 0.0)
    };
    // tileshade-cycle: each step lasts TC_STEP s; for the last TC_SLIDE s the next colour slides in from the left
    let (u, sl) = (t / TC_STEP, TC_SLIDE / TC_STEP);
    let k = u.floor() as i64;
    let fr = u - k as f64;
    let ep = if fr > 1.0 - sl {
        (fr - 1.0 + sl) / sl
    } else {
        0.0
    };
    let sp = ep * ep * (3.0 - 2.0 * ep);
    for r in 0..if tiles { wl.rows } else { 0 } {
        for q in 0..wl.cols {
            let (x, y) = (q as f64 * tw - gx, r as f64 * th - gy);
            if cyc {
                tcyc_tile(c, (q + 2 * r) as i64 + k, x, y, tw, th, sp);
                continue;
            }
            let col = if (q + r) % 2 != 0 {
                mix_w(shade, 0.5)
            } else {
                rgb(shade)
            };
            fill_rect(c, x, y, tw, th, col, id);
        }
    }
    let lw = (h / 700.0).max(1.5);
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, 0.0);
    pb.line_to(w as f32, h as f32);
    pb.move_to(w as f32, 0.0);
    pb.line_to(0.0, h as f32);
    pb.push_circle((w / 2.0) as f32, (h / 2.0) as f32, (h / 4.0) as f32);
    if let Some(path) = pb.finish() {
        // a dark edge keeps the lines visible on the white tiles of the cycle pattern
        if cyc {
            c.stroke_path(
                &path,
                &paint(Color::BLACK),
                &Stroke {
                    width: (lw * 2.6) as f32,
                    ..Default::default()
                },
                id,
                None,
            );
        }
        c.stroke_path(
            &path,
            &paint(Color::WHITE),
            &Stroke {
                width: lw as f32,
                ..Default::default()
            },
            id,
            None,
        );
    }
    let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("LED Wall");
    if !clean {
        for b in shade_boxes(m, w, h) {
            fill_rect(c, b.x, b.y, b.w, b.h, b.bg, id);
            text::draw(
                c,
                &b.t,
                b.x + b.w / 2.0,
                b.y + b.h / 2.0,
                b.fs,
                b.fg,
                text::Align::Center,
            );
        }
    }
    footer(c, m, name, w, h);
}

/// a text box of the tile-shade pattern, in wall pixels
pub struct TBox {
    pub t: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub bg: Color,
    pub fg: Color,
    pub fs: f64,
}

/// shadeBoxes(): the two labels in the middle of the tile-shade pattern (wall name, and W x H), so other text can avoid them
pub fn shade_boxes(m: &Map<String, Value>, w: f64, h: f64) -> Vec<TBox> {
    let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("LED Wall");
    let f = 12f64.max((h / 22.0).min(w / 30.0));
    [
        (
            name.to_string(),
            h / 2.0 - f * 0.65,
            Color::from_rgba8(235, 240, 240, 235),
            Color::from_rgba8(17, 17, 17, 255),
        ),
        (
            format!("W {} X H {}", w as i64, h as i64),
            h / 2.0 + f * 0.6,
            Color::from_rgba8(17, 17, 17, 255),
            Color::WHITE,
        ),
    ]
    .into_iter()
    .map(|(t, y, bg, fg)| {
        let tw_ = text::width(&t, f) + f * 0.5;
        TBox {
            t,
            x: w / 2.0 - tw_ / 2.0,
            y: y - f * 0.6,
            w: tw_,
            h: f * 1.2,
            bg,
            fg,
            fs: f,
        }
    })
    .collect()
}

/// footer size: grows with the wall but never taller than about a tenth of a tile (footFs, footPad)
pub fn foot_fs(m: &Map<String, Value>, h: f64) -> f64 {
    10f64.max((h / 50.0).min(num(m, "th") * 0.1))
}
pub fn foot_pad(m: &Map<String, Value>, h: f64) -> f64 {
    2f64.max((h / 300.0).min(num(m, "th") * 0.02))
}

const TCYC: [&str; 3] = ["#ff0000", "#00ff00", "#0000ff"];
pub(crate) const TC_STEP: f64 = 2.5;
pub(crate) const TC_SLIDE: f64 = 1.5;

/// tcycTile: one tile of the colour-cycle pattern: colour i, with colour i+1 sliding in from the left as p goes 0 to 1
fn tcyc_tile(c: &mut Pixmap, i: i64, x: f64, y: f64, tw: f64, th: f64, p: f64) {
    let id = Transform::identity();
    let a = rgb(TCYC[i.rem_euclid(3) as usize]);
    if p <= 0.0 {
        fill_rect(c, x, y, tw, th, a, id);
        return;
    }
    let b = rgb(TCYC[(i + 1).rem_euclid(3) as usize]);
    let o = tw.min((tw * p).round());
    fill_rect(c, x + o, y, tw - o, th, a, id);
    fill_rect(c, x, y, o, th, b, id);
}

fn stop(p: f64, c: Color) -> tiny_skia::GradientStop {
    tiny_skia::GradientStop::new(p as f32, c)
}

fn lin(
    a: (f64, f64),
    b: (f64, f64),
    stops: Vec<tiny_skia::GradientStop>,
) -> Option<tiny_skia::Shader<'static>> {
    tiny_skia::LinearGradient::new(
        tiny_skia::Point::from_xy(a.0 as f32, a.1 as f32),
        tiny_skia::Point::from_xy(b.0 as f32, b.1 as f32),
        stops,
        tiny_skia::SpreadMode::Pad,
        Transform::identity(),
    )
}

fn stroke(c: &mut Pixmap, pb: PathBuilder, width: f64, col: Color) {
    if let Some(path) = pb.finish() {
        c.stroke_path(
            &path,
            &paint(col),
            &Stroke {
                width: width as f32,
                ..Default::default()
            },
            Transform::identity(),
            None,
        );
    }
}

/// CSS hsl(h, 100%, 50%)
pub(crate) fn hsl(h: f64) -> Color {
    let f = |n: f64| {
        let k = (n + h / 30.0) % 12.0;
        0.5 - 0.5 * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    };
    let q = |v: f64| (v * 255.0).round() / 255.0;
    Color::from_rgba(q(f(0.0)) as f32, q(f(8.0)) as f32, q(f(4.0)) as f32, 1.0).unwrap()
}

/// shadeFooter: wall name, position, columns x rows, tile count, resolution and aspect ratio, shrunk to fit the wall
pub(crate) fn footer(c: &mut Pixmap, m: &Map<String, Value>, name: &str, w: f64, h: f64) {
    let wl = W::of(m);
    let pc = pieces(&wl);
    let n = pc.list.len();
    let ft = format!(
        "{} / Position: X {}, Y {} / {}.0 Columns X {}.0 Rows - {} Cabinets Total{} / Resolution: {} x {} ( {} ) / Aspect Ratio: {:.2}",
        if name.is_empty() { "LED Wall" } else { name },
        num(m, "ox") as i64,
        num(m, "oy") as i64,
        wl.cols,
        wl.rows,
        n,
        if pc.nh > 0 { format!(" ({} half)", pc.nh) } else { String::new() },
        w as i64,
        h as i64,
        (w * h) as i64,
        w / h
    );
    let th = wl.th as f64;
    let mut fs = 10f64.max((h / 50.0).min(th * 0.1));
    let fw = text::width(&ft, fs) + fs * 0.5;
    if fw > w * 0.98 {
        fs *= w * 0.98 / fw;
    }
    let pad = 2f64.max((h / 300.0).min(th * 0.02));
    let tw_ = text::width(&ft, fs) + fs * 0.5;
    let y = h - fs * 0.6 - pad;
    fill_rect(
        c,
        w / 2.0 - tw_ / 2.0,
        y - fs * 0.6,
        tw_,
        fs * 1.2,
        Color::from_rgba8(235, 240, 240, 235),
        Transform::identity(),
    );
    text::draw(
        c,
        &ft,
        w / 2.0,
        y,
        fs,
        Color::from_rgba8(17, 17, 17, 255),
        text::Align::Center,
    );
}
