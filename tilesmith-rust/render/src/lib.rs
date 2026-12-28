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
mod par;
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
/// how many pictures a caller of Anim::step_into() may draw into in turn (the window uses 3: one on screen, one
/// just taken off it, one being drawn)
pub const PICS: usize = 3;
pub mod build;
mod c2d;
pub mod crew;
pub(crate) mod cx;
pub mod dvd;
mod fastbuild;
pub mod glitch;
mod hd;
mod pxsculpt;
pub mod repair;
pub mod wfx;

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
    /// the data and power paths, for the wiring animations
    ps: std::sync::Arc<Plans>,
    /// a number of its own: a new Anim means the whole frame changed
    pub id: u64,
    /// the canvas being set up again on another thread (renew()), the frame to write whole for the next frames
    /// once it took over, and whether nothing moves any more (set it up again)
    next: Option<std::sync::mpsc::Receiver<Option<Anim>>>,
    blit: Option<(u8, Pixmap)>,
    dead: bool,
    /// walls whose kept build parts another Anim hands over (not set up here)
    lazy: Vec<usize>,
}

struct AnimWall {
    i: usize,
    x: i32,
    y: i32,
    /// the part of the wall's rectangle on the canvas (from its top left corner): only that is drawn
    vw: u32,
    vh: u32,
    /// what is under the wall's pattern (background, other walls) and what goes over it (borders, labels, paths)
    under: Pixmap,
    over: Pixmap,
    mask: Option<tiny_skia::Mask>,
    /// a wall drawn whole each frame (being built, tile faults, a repair): its picture without what moves, what it
    /// was drawn for, and the paths drawn over the faults
    bld: std::sync::Mutex<Option<SpPic>>,
    /// a wiring animation plays over this wall: its tiles, and its picture when the pattern under it is still
    fx: Option<(tilesmith_core::eng::Pieces, Option<Vec<u8>>)>,
    /// the moving pattern and the wall's finished pixels, kept from frame to frame
    buf: std::sync::Mutex<(Option<Pixmap>, Option<Pixmap>)>,
    /// a wall being built drawn from kept parts (only what changed is drawn again)
    fast: std::sync::Mutex<Option<fastbuild::FastWall>>,
}

/// special_frame()'s cache: what it was drawn for, the wall's picture up to the tile borders and labels (without the
/// pattern when the pattern moves: then also what goes under the pattern and the installed tiles), the data and power
/// paths
pub(crate) struct SpPic {
    key: i64,
    a: Pixmap,
    lo: Option<(Pixmap, tiny_skia::Mask)>,
    b: Option<Pixmap>,
    ps: std::sync::Arc<Plans>,
    /// the frame being drawn and the moving pattern, kept from frame to frame
    work: Option<Pixmap>,
    q: Option<Pixmap>,
}

/// the part of a w x h rectangle at x, y that is on a cw x ch canvas, from the rectangle's top left corner (all of it
/// when the corner is off the canvas to the left or top)
pub(crate) fn vis(x: i32, y: i32, w: u32, h: u32, cw: f64, ch: f64) -> (u32, u32) {
    if x < 0 || y < 0 {
        return (w, h);
    }
    let cl = |v: u32, room: f64| (v as f64).min(room).max(1.0) as u32;
    (cl(w, cw - x as f64), cl(h, ch - y as f64))
}

/// a wiring animation is the only reason walls are drawn whole each frame (no tile faults or repairs): those walls
/// can be drawn like moving patterns with the animation added on top
fn fx_only(s: &Map<String, Value>) -> bool {
    wfx::on(s) && !glitch::on(s) && !repair::any()
}

/// walls drawn whole each frame on canvas cc at clock t: walls being built (only while the build plays when `play`),
/// and walls whose tile faults move or that have a fault over a moving pattern
pub(crate) fn special(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    t: f64,
    play: bool,
) -> Vec<usize> {
    let mut v: Vec<usize> = if !play || build::playing() {
        build::state(c, cc, t)
            .map(|(_, v)| {
                v.iter()
                    .enumerate()
                    .filter(|(_, w)| !w.done())
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default()
    } else {
        vec![]
    };
    for i in 0..c.walls.len() {
        if !v.contains(&i) && fx_special(c, s, cc, i, t) {
            v.push(i);
        }
    }
    v
}

/// tile faults that make wall i drawn whole each frame
pub(crate) fn fx_special(c: &Canvas, s: &Map<String, Value>, cc: usize, i: usize, t: f64) -> bool {
    let Some(m) = c.walls.get(i) else {
        return false;
    };
    // a wiring animation plays over every wall
    if wfx::on(s) {
        return true;
    }
    if !glitch::on(s) {
        return false;
    }
    let pc = pieces(&W::of(m));
    glitch::wall_moves(s, c, cc, i, &pc, t)
        || (moves_in(m, s) && glitch::wall_on(s, c, cc, i, &pc, t))
}

/// what the moving parts of canvas cc were set up for: the walls being built and the walls drawn whole for tile
/// faults (a change means setting up again)
pub fn sig(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> u64 {
    let mut k = build::sig(c, cc, t);
    if glitch::on(s) || repair::any() || wfx::on(s) {
        k = k.wrapping_mul(31).wrapping_add(7);
        for i in 0..c.walls.len() {
            let pc = pieces(&W::of(&c.walls[i]));
            k = k.wrapping_mul(131).wrapping_add(
                fx_special(c, s, cc, i, t) as u64 * 2 + glitch::wall_on(s, c, cc, i, &pc, t) as u64,
            );
        }
    }
    k
}

/// one frame of a wall drawn whole (see `special`), in a picture of the wall's rectangle: the wall as built so far,
/// its tile faults, the paths, then the crew (LED build, Fix glitch). `cache` keeps what does not change each frame.
pub(crate) fn special_frame(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    i: usize,
    t: f64,
    cache: &mut Option<SpPic>,
) -> Option<Pixmap> {
    let bw = build_of(c, cc, i, t);
    special_draw(c, s, cc, i, t, cache, false, bw, None).cloned()
}

/// wall i's build plan and progress at clock t, while it is being built
pub(crate) fn build_of(
    c: &Canvas,
    cc: usize,
    i: usize,
    t: f64,
) -> Option<(std::sync::Arc<build::CPlan>, build::WS)> {
    build::state(c, cc, t)
        .and_then(|(pl, v)| v.get(i).filter(|w| !w.done()).cloned().map(|w| (pl, w)))
}

/// special_frame() drawn into the cache's own picture; `cut` draws only the part of the wall on the canvas
#[allow(clippy::too_many_arguments)]
pub(crate) fn special_draw<'a>(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    i: usize,
    t: f64,
    cache: &'a mut Option<SpPic>,
    cut: bool,
    bw: Option<(std::sync::Arc<build::CPlan>, build::WS)>,
    under: Option<&Pixmap>,
) -> Option<&'a Pixmap> {
    let m = c.walls.get(i)?;
    let pc: std::sync::Arc<tilesmith_core::eng::Pieces> = match &bw {
        Some((pl, _)) => pl.walls.get(i)?.pc.clone(),
        None => std::sync::Arc::new(pieces(&W::of(m))),
    };
    let (cnt, fdy) = bw
        .as_ref()
        .map(|(_, w)| (w.cnt, w.fdy))
        .unwrap_or((pc.list.len(), 0.0));
    let gl = glitch::wall_on(s, c, cc, i, &pc, t);
    // a moving pattern is drawn each frame between the parts kept; everything else only when the build moves on
    let mvp = moves_in(m, s);
    let key = (cnt as i64)
        .wrapping_mul(1_000_003)
        .wrapping_add((fdy * 4.0).round() as i64)
        .wrapping_mul(3)
        .wrapping_add(gl as i64)
        .wrapping_mul(3)
        .wrapping_add(mvp as i64);
    let (ox, oy) = (num(m, "ox"), num(m, "oy"));
    let full = (pc.bw.max(1) as u32, pc.bh.max(1) as u32);
    if cache.as_ref().is_none_or(|b| b.key != key) {
        let ps = plans(c, s, cc);
        // only the part on the canvas is drawn
        let cap = if cut {
            vis(
                ox as i32,
                oy as i32,
                full.0,
                full.1,
                c.cw as f64,
                c.ch as f64,
            )
        } else {
            full
        };
        *cache = if mvp {
            let lo = build_pic_p(c, s, cc, i, &pc, cnt, fdy, t, 0xff, &ps, true, 1, cap);
            let up = build_pic_p(c, s, cc, i, &pc, cnt, fdy, t, 0xff, &ps, true, 4, cap);
            match (
                lo.map(|(p, b)| (onto(under, p), b)),
                up,
                lit_mask(&pc, cnt, cap),
            ) {
                (Some((lo, _)), Some((a, b)), Some(lit)) => Some(SpPic {
                    key,
                    a,
                    lo: Some((lo, lit)),
                    b,
                    ps: std::sync::Arc::new(ps),
                    work: None,
                    q: None,
                }),
                _ => None,
            }
        } else {
            build_pic_p(c, s, cc, i, &pc, cnt, fdy, t, 0xff, &ps, true, 7, cap)
                .map(|(a, b)| (onto(under, a), b))
                .map(|(a, b)| SpPic {
                    key,
                    a,
                    lo: None,
                    b,
                    ps: std::sync::Arc::new(ps),
                    work: None,
                    q: None,
                })
        };
    }
    let sp = cache.as_mut()?;
    let ps = sp.ps.clone();
    // the frame starts from the kept picture (what is under the pattern when it moves)
    let base = sp.lo.as_ref().map(|l| &l.0).unwrap_or(&sp.a);
    if sp
        .work
        .as_ref()
        .is_none_or(|w| w.width() != base.width() || w.height() != base.height())
    {
        sp.work = Some(base.clone());
    } else if let Some(w) = sp.work.as_mut() {
        w.data_mut().copy_from_slice(base.data());
    }
    let mut pic = sp.work.take()?;
    match &sp.lo {
        None => {}
        Some((lo, lit)) => {
            // what is under the pattern, the pattern through the installed tiles (moved down by a flown wall's
            // hang), then the borders and labels
            let (pw, ph) = (lo.width() as usize, lo.height() as usize);
            let mut q = match sp
                .q
                .take()
                .filter(|q| q.width() as usize == pw && q.height() as usize == ph)
            {
                Some(mut q) => {
                    q.fill(Color::TRANSPARENT);
                    q
                }
                None => Pixmap::new(pw as u32, ph as u32)?,
            };
            let ctx = Ctx {
                s,
                cids: ps.cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let pat = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(
                &mut q,
                &ctx,
                m,
                pat,
                pc.bw.max(1) as f64,
                pc.bh.max(1) as f64,
                t,
            );
            dvd::draw(&mut q, s, cc, i, ox, oy + fdy, c.cw as f64, c.ch as f64, t);
            let (qd, md, ad) = (q.data(), lit.data(), sp.a.data());
            let dy = fdy.round() as i64;
            par::rows(pic.data_mut(), pw * 4, par::threads(), |y0, band| {
                for (r, row) in band.chunks_exact_mut(pw * 4).enumerate() {
                    let y = (y0 + r) as i64;
                    let sy = y - dy;
                    for x in 0..pw {
                        let d = x * 4;
                        if sy >= 0 && (sy as usize) < ph {
                            let k = sy as usize * pw + x;
                            let a = md[k] as u32;
                            if a != 0 {
                                let pa = (qd[k * 4 + 3] as u32 * a + 127) / 255;
                                for j in 0..4 {
                                    let p = (qd[k * 4 + j] as u32 * a + 127) / 255;
                                    row[d + j] = (p + (row[d + j] as u32 * (255 - pa) + 127) / 255)
                                        .min(255)
                                        as u8;
                                }
                            }
                        }
                        let b = (y as usize * pw + x) * 4;
                        let ua = ad[b + 3] as u32;
                        if ua == 255 {
                            row[d..d + 4].copy_from_slice(&ad[b..b + 4]);
                        } else if ua != 0 {
                            for j in 0..4 {
                                row[d + j] = (ad[b + j] as u32
                                    + (row[d + j] as u32 * (255 - ua) + 127) / 255)
                                    .min(255) as u8;
                            }
                        }
                    }
                }
            });
            sp.q = Some(q);
        }
    }
    if gl {
        glitch::draw(&mut pic, s, c, cc, i, &pc, cnt, 0.0, fdy.round(), t);
    }
    if let Some(b) = &sp.b {
        over_at(&mut pic, b, 0, 0);
    }
    if let Some((pl, ws)) = &bw {
        build_sprites(&mut pic, 0.0, 0.0, c, s, pl, i, ws, t);
    }
    repair::draw(&mut pic, num(m, "ox"), num(m, "oy"), s, c, cc, i, t);
    wfx::draw(&mut pic, s, c, cc, i, &pc, cnt, fdy, t, &ps);
    sp.work = Some(pic);
    sp.work.as_ref()
}

/// copies the part r (x0, y0, x1, y1) of a w x h picture (rows of w pixels) onto the frame (rows of fw pixels)
/// with the picture at x, y, cut to the frame, on up to nt threads
#[allow(clippy::too_many_arguments)]
fn copy_sub(
    fd: &mut [u8],
    fw: i32,
    fh: i32,
    px: &[u8],
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    r: (i32, i32, i32, i32),
    nt: usize,
) {
    let (x0, x1) = ((-x).max(0).max(r.0), w.min(fw - x).min(r.2));
    let (r0, r1) = ((y + r.1).max(y).max(0), (y + h.min(r.3)).min(fh));
    if x1 <= x0 || r1 <= r0 {
        return;
    }
    let row = (fw * 4) as usize;
    let n = ((x1 - x0) * 4) as usize;
    par::rows(
        &mut fd[r0 as usize * row..r1 as usize * row],
        row,
        nt,
        |b0, band| {
            for (r, dst) in band.chunks_exact_mut(row).enumerate() {
                let sy = r0 + (b0 + r) as i32 - y;
                let s0 = ((sy * w + x0) * 4) as usize;
                let d0 = ((x + x0) * 4) as usize;
                dst[d0..d0 + n].copy_from_slice(&px[s0..s0 + n]);
            }
        },
    );
}

/// p drawn over `under` when given (same size), else p
fn onto(under: Option<&Pixmap>, p: Pixmap) -> Pixmap {
    match under.filter(|u| u.width() == p.width() && u.height() == p.height()) {
        Some(u) => {
            let mut o = u.clone();
            over_at(&mut o, &p, 0, 0);
            o
        }
        None => p,
    }
}

pub(crate) fn crop(src: &Pixmap, x: i32, y: i32, w: u32, h: u32) -> Option<Pixmap> {
    // rows copied (the same as drawing src at -x, -y onto a clear picture)
    let mut o = Pixmap::new(w, h)?;
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    let (x0, x1) = (x.max(0), (x + w as i32).min(sw));
    if x1 > x0 {
        let (sd, od) = (src.data(), o.data_mut());
        for r in y.max(0)..(y + h as i32).min(sh) {
            let so = ((r * sw + x0) * 4) as usize;
            let oo = (((r - y) * w as i32 + (x0 - x)) * 4) as usize;
            let n = ((x1 - x0) * 4) as usize;
            od[oo..oo + n].copy_from_slice(&sd[so..so + n]);
        }
    }
    Some(o)
}

/// src over dst (premultiplied, the same size), on every core
pub(crate) fn over_all(dst: &mut Pixmap, src: &Pixmap) {
    if (dst.width(), dst.height()) != (src.width(), src.height()) {
        return over_at(dst, src, 0, 0);
    }
    let stride = dst.width() as usize * 4;
    let sd = src.data();
    par::rows(dst.data_mut(), stride, par::threads(), |y0, band| {
        let s = &sd[y0 * stride..y0 * stride + band.len()];
        for (d, p) in band.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            let a = p[3] as u32;
            if a == 255 {
                d.copy_from_slice(p);
            } else if a != 0 {
                for j in 0..4 {
                    d[j] = (p[j] as u32 + (d[j] as u32 * (255 - a) + 127) / 255).min(255) as u8;
                }
            }
        }
    });
}

/// one moving wall's pixels on the canvas (its visible rectangle, rows of vw pixels): the pattern through the tile
/// mask over what is under the wall, the overlays on top, then the wiring animation. Also the picture to keep when
/// the pattern under a wiring animation is still.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
fn anim_wall(
    aw: &AnimWall,
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    cids: &[Vec<tilesmith_core::wiring::Cab>],
    t: f64,
    ps: &Plans,
    nt: usize,
    vb: (i32, i32, i32, i32),
) -> Option<Option<Vec<u8>>> {
    let w = c.walls.get(aw.i)?;
    let mask = aw.mask.as_ref()?;
    let (vw, vh) = (aw.vw as usize, aw.vh as usize);
    let still = aw.fx.is_some() && !moves_in(w, s);
    let mut keep = None;
    let mut bufs = aw.buf.lock().ok()?;
    let (qb, ob) = &mut *bufs;
    let fresh = |b: &mut Option<Pixmap>, clear: bool| -> Option<()> {
        match b {
            Some(p) if p.width() as usize == vw && p.height() as usize == vh => {
                if clear {
                    p.fill(Color::TRANSPARENT)
                }
            }
            _ => *b = Some(Pixmap::new(vw as u32, vh as u32)?),
        }
        Some(())
    };
    // every pixel of the wall's picture that is used is written below
    fresh(ob, false)?;
    // only the rows and columns shown (all of them under a wiring animation, which reads the whole picture)
    let (bx0, by0, bx1, by1) = if aw.fx.is_some() {
        (0, 0, vw, vh)
    } else {
        (
            vb.0.max(0) as usize,
            vb.1.max(0) as usize,
            (vb.2.max(0) as usize).min(vw),
            (vb.3.max(0) as usize).min(vh),
        )
    };
    let out = ob.as_mut()?;
    match aw.fx.as_ref().and_then(|f| f.1.as_ref()).filter(|_| still) {
        Some(b) => out.data_mut().copy_from_slice(b),
        None => {
            let ctx = Ctx {
                s,
                cids: cids.get(aw.i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let (ww, wh) = (mask.width() as usize, mask.height() as usize);
            fresh(qb, true)?;
            let q = qb.as_mut()?;
            let pat = w.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(q, &ctx, w, pat, ww as f64, wh as f64, t);
            dvd::draw(
                q,
                s,
                cc,
                aw.i,
                aw.x as f64,
                aw.y as f64,
                c.cw as f64,
                c.ch as f64,
                t,
            );
            let (m, u, o, pq) = (mask.data(), aw.under.data(), aw.over.data(), q.data());
            par::rows(
                &mut out.data_mut()[by0 * vw * 4..by1.max(by0) * vw * 4],
                vw * 4,
                nt,
                |y0, band| {
                    for (r, row) in band.chunks_exact_mut(vw * 4).enumerate() {
                        let y = by0 + y0 + r;
                        for x in bx0..bx1 {
                            let b = (y * vw + x) * 4;
                            let d = x * 4;
                            // the pattern through the tile mask (coverage a) over what is under the wall
                            let a = m[y * ww + x] as u32;
                            let oa = o[b + 3] as u32;
                            // most pixels: a whole tile with nothing over it, or opaque overlay
                            if oa == 255 {
                                row[d..d + 4].copy_from_slice(&o[b..b + 4]);
                                continue;
                            }
                            if oa == 0 && (a == 255 || a == 0) {
                                row[d..d + 4].copy_from_slice(if a == 255 {
                                    &pq[b..b + 4]
                                } else {
                                    &u[b..b + 4]
                                });
                                continue;
                            }
                            for j in 0..4 {
                                let px = (pq[b + j] as u32 * a + u[b + j] as u32 * (255 - a) + 127)
                                    / 255;
                                // the overlays on top (premultiplied source-over)
                                row[d + j] = (o[b + j] as u32 + (px * (255 - oa) + 127) / 255)
                                    .min(255) as u8;
                            }
                        }
                    }
                },
            );
            let _ = wh;
            if still {
                keep = Some(out.data().to_vec());
            }
        }
    }
    if let Some((pc, _)) = &aw.fx {
        // the glow adds light to the wall's real pixels, as in render()
        wfx::draw(out, s, c, cc, aw.i, pc, usize::MAX, 0.0, t, ps);
    }
    Some(keep)
}

impl Anim {
    /// draws canvas cc at clock t and keeps what the next frames need; None when nothing on it moves
    pub fn new(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> Option<Anim> {
        Self::new_after(c, s, cc, t, None)
    }

    /// new() taking over what `prev` (the same canvas set up before, about to be dropped) keeps of the walls still
    /// being built, so a wall starting or finishing does not mean drawing the others again from nothing
    pub fn new_after(
        c: &Canvas,
        s: &Map<String, Value>,
        cc: usize,
        t: f64,
        prev: Option<&mut Anim>,
    ) -> Option<Anim> {
        Self::make(c, s, cc, t, prev, &[])
    }

    /// the canvas set up again on another thread (walls starting or finishing during the LED build) while this
    /// one goes on drawing frames; step_into() takes the new one over when it is ready, with the same id (the
    /// window's pictures stay), and writes its frame whole. dead() tells when nothing moves any more.
    pub fn renew(&mut self, c: &Canvas, s: &Map<String, Value>, t: f64) {
        let have: Vec<usize> = self
            .walls
            .iter()
            .filter(|w| w.fast.lock().map(|f| f.is_some()).unwrap_or(false))
            .map(|w| w.i)
            .collect();
        let (c, s, cc) = (c.clone(), s.clone(), self.cc);
        let (tx, rx) = std::sync::mpsc::channel();
        let tls = par::Tls::get();
        let ok = std::thread::Builder::new()
            .name("canvas set-up".into())
            .spawn(move || {
                tls.set();
                // beside the frames on one core, unless nothing is handed over (the build starting): then on all of
                // them, so it starts soon, still giving way to the frames
                if !have.is_empty() {
                    par::one_thread();
                }
                par::low_priority();
                let _ = tx.send(Self::make(&c, &s, cc, t, None, &have));
            });
        if ok.is_ok() {
            self.next = Some(rx);
        } else {
            self.dead = true;
        }
    }

    /// nothing moves any more (after renew()): the caller draws the canvas again
    pub fn dead(&self) -> bool {
        self.dead
    }

    /// is a renew() still being set up
    pub fn renewing(&self) -> bool {
        self.next.is_some()
    }

    fn make(
        c: &Canvas,
        s: &Map<String, Value>,
        cc: usize,
        t: f64,
        prev: Option<&mut Anim>,
        lazy: &[usize],
    ) -> Option<Anim> {
        let fxo = fx_only(s);
        let mut busy: Vec<usize> = special(c, s, cc, t, false);
        if fxo {
            // only the walls being built are drawn whole; the wiring animation goes over the others
            let bl: Vec<usize> = build::state(c, cc, t)
                .map(|(_, v)| {
                    v.iter()
                        .enumerate()
                        .filter(|(_, w)| !w.done())
                        .map(|(i, _)| i)
                        .collect()
                })
                .unwrap_or_default();
            busy.retain(|i| bl.contains(i));
        }
        let mv: Vec<usize> = c
            .walls
            .iter()
            .enumerate()
            .filter(|(i, w)| (fxo || moves_in(w, s)) && !busy.contains(i))
            .map(|(i, _)| i)
            .collect();
        if mv.is_empty() && busy.is_empty() {
            return None;
        }
        let (cw, ch) = (c.cw as f64, c.ch as f64);
        let under = render_layers_at(c, s, cc, L_BG | L_PAT, None, t, &mv, BLD_ANIM);
        let over = render_layers_at(
            c,
            s,
            cc,
            L_GRID | L_LAB | L_DATA | L_POW,
            None,
            t,
            &[],
            BLD_ANIM,
        );
        let mut walls = vec![];
        for &i in &mv {
            let w = &c.walls[i];
            let pc = pieces(&W::of(w));
            let Some(mask) = wall_mask(&pc) else {
                continue;
            };
            let (x, y) = (num(w, "ox") as i32, num(w, "oy") as i32);
            let (vw, vh) = vis(x, y, mask.width(), mask.height(), cw, ch);
            let (Some(u), Some(o)) = (crop(&under, x, y, vw, vh), crop(&over, x, y, vw, vh)) else {
                continue;
            };
            walls.push(AnimWall {
                i,
                x,
                y,
                vw,
                vh,
                under: u,
                over: o,
                mask: Some(mask),
                bld: Default::default(),
                fx: fxo.then_some((pc, None)),
                buf: Default::default(),
                fast: Default::default(),
            });
        }
        for &i in &busy {
            let w = &c.walls[i];
            let pc = pieces(&W::of(w));
            let (x, y) = (num(w, "ox") as i32, num(w, "oy") as i32);
            let (vw, vh) = vis(x, y, pc.bw.max(1) as u32, pc.bh.max(1) as u32, cw, ch);
            let (Some(u), Some(o)) = (crop(&under, x, y, vw, vh), Pixmap::new(1, 1)) else {
                continue;
            };
            walls.push(AnimWall {
                i,
                x,
                y,
                vw,
                vh,
                under: u,
                over: o,
                mask: None,
                bld: Default::default(),
                fx: None,
                buf: Default::default(),
                fast: Default::default(),
            });
        }
        // the walls in the canvas's order, so where walls overlap the later one is on top as in render()
        walls.sort_by_key(|w| w.i);
        if let Some(p) = prev.filter(|p| p.cc == cc) {
            for aw in walls.iter_mut().filter(|w| w.mask.is_none()) {
                let Some(pw) = p
                    .walls
                    .iter_mut()
                    .find(|q| q.i == aw.i && q.mask.is_none() && (q.x, q.y) == (aw.x, aw.y))
                else {
                    continue;
                };
                if let (Ok(mut a), Ok(mut b)) = (pw.fast.lock(), aw.fast.lock()) {
                    *b = a.take();
                    if let Some(f) = b.as_mut() {
                        f.renew();
                    }
                }
            }
        }
        let mut frame = under;
        over_all(&mut frame, &over);
        let ps = std::sync::Arc::new(plans(c, s, cc));
        static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let mut a = Anim {
            frame,
            walls,
            cc,
            bsig: sig(c, s, cc, t),
            ps,
            id,
            next: None,
            blit: None,
            dead: false,
            lazy: lazy.to_vec(),
        };
        a.step(c, s, t);
        a.lazy.clear();
        Some(a)
    }

    /// the rectangles step() redraws (x, y, width, height; may reach past the frame's edges)
    pub fn regions(&self) -> Vec<(i32, i32, u32, u32)> {
        self.walls
            .iter()
            .map(|w| {
                (
                    w.x,
                    w.y,
                    w.vw.max(w.under.width()),
                    w.vh.max(w.under.height()),
                )
            })
            .collect()
    }

    /// redraws the moving walls at clock t
    pub fn step(&mut self, c: &Canvas, s: &Map<String, Value>, t: f64) {
        let mut f = std::mem::replace(&mut self.frame, Pixmap::new(1, 1).expect("1 x 1"));
        let (w, h) = (f.width(), f.height());
        self.step_into(c, s, t, f.data_mut(), w, h);
        self.frame = f;
    }

    /// the frame as drawn when this was set up, leaving a 1 x 1 picture: for a caller that keeps its own copies and
    /// redraws them with step_into()
    pub fn take_frame(&mut self) -> Pixmap {
        std::mem::replace(&mut self.frame, Pixmap::new(1, 1).expect("1 x 1"))
    }

    /// step() into another copy of the frame (premultiplied RGBA rows of fw pixels), which must hold the frame as
    /// drawn when this was set up everywhere outside regions()
    pub fn step_into(
        &mut self,
        c: &Canvas,
        s: &Map<String, Value>,
        t: f64,
        fd: &mut [u8],
        fw: u32,
        fh: u32,
    ) {
        // a new set-up ready: it takes over (the kept build parts of the walls handed over), with this one's id
        let ready = match self.next.as_ref().map(|r| r.try_recv()) {
            Some(Ok(n)) => Some(n),
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => Some(None),
            _ => None,
        };
        if let Some(n) = ready {
            self.next = None;
            match n {
                None => {
                    self.dead = true;
                    return;
                }
                Some(mut n) => {
                    for aw in n.walls.iter_mut().filter(|w| w.mask.is_none()) {
                        let Some(pw) = self
                            .walls
                            .iter_mut()
                            .find(|q| q.i == aw.i && q.mask.is_none())
                        else {
                            continue;
                        };
                        if let (Ok(mut a), Ok(mut b)) = (pw.fast.lock(), aw.fast.lock()) {
                            if b.is_none() {
                                *b = a.take();
                            }
                        }
                    }
                    for aw in &n.walls {
                        if let Ok(mut f) = aw.fast.lock() {
                            if let Some(f) = f.as_mut() {
                                f.renew();
                            }
                        }
                    }
                    let fr = std::mem::replace(&mut n.frame, Pixmap::new(1, 1).expect("1 x 1"));
                    n.id = self.id;
                    n.blit = Some((PICS as u8, fr));
                    *self = n;
                }
            }
        }
        if let Some((k, fr)) = self.blit.as_mut() {
            if fr.data().len() == fd.len() {
                let stride = fw as usize * 4;
                let src = fr.data();
                par::rows(fd, stride, par::threads(), |y0, band| {
                    band.copy_from_slice(&src[y0 * stride..y0 * stride + band.len()])
                });
            }
            *k -= 1;
            if *k == 0 {
                self.blit = None;
            }
        }
        let cids = if c
            .walls
            .iter()
            .any(|w| w.get("pat").and_then(|v| v.as_str()) == Some("cabinet IDs"))
        {
            tilesmith_core::wiring::cab_ids(s, &c.walls)
        } else {
            vec![]
        };
        let (fw, fh) = (fw as i32, fh as i32);
        let nt = par::threads();
        // walls drawn whole (being built, tile faults, a repair) use this thread's caches, so they are drawn here
        // (on this thread when tile faults or a repair are on, which keep pictures per thread; else on every core)
        let st = build::state(c, self.cc, t);
        let bw = |i: usize| {
            st.as_ref().and_then(|(pl, v)| {
                v.get(i)
                    .filter(|w| !w.done())
                    .cloned()
                    .map(|w| (pl.clone(), w))
            })
        };
        // a wall drawn from kept build parts goes on that way when it is finished, until the canvas is set up again
        let done_ws = |i: usize| -> Option<(std::sync::Arc<build::CPlan>, build::WS)> {
            if let Some((pl, v)) = st.as_ref() {
                return v.get(i).cloned().map(|w| (pl.clone(), w));
            }
            let pl = build::plan(c, self.cc);
            let n = pl.walls.get(i)?.pc.list.len();
            Some((
                pl,
                build::WS {
                    cnt: n,
                    n,
                    ph: build::Ph::Done,
                    pt: 0.0,
                    i: n,
                    m: -1,
                    fdy: 0.0,
                    spark: None,
                },
            ))
        };
        let kept = |k: usize| {
            self.walls[k]
                .fast
                .lock()
                .map(|f| f.is_some())
                .unwrap_or(false)
        };
        let bw = |i: usize| {
            bw(i).or_else(|| {
                self.walls
                    .iter()
                    .position(|w| w.i == i)
                    .filter(|&k| kept(k))
                    .and_then(|_| done_ws(i))
            })
        };
        let sp_all: Vec<usize> = (0..self.walls.len())
            .filter(|&k| self.walls[k].mask.is_none())
            .collect();
        // walls being built with nothing else moving on them: only what changed is drawn again
        let (fsp, sp): (Vec<usize>, Vec<usize>) = sp_all
            .into_iter()
            .partition(|&k| bw(self.walls[k].i).is_some_and(|(_, w)| fastbuild::ok(s, &w)));
        let (ps, cc) = (&*self.ps, self.cc);
        let wsof = |k: usize| -> Option<(
            std::sync::Arc<build::CPlan>,
            build::WS,
            std::sync::Arc<tilesmith_core::eng::Pieces>,
        )> {
            let (pl, ws) = bw(self.walls[k].i)?;
            let pc = pl.walls.get(self.walls[k].i)?.pc.clone();
            Some((pl, ws, pc))
        };
        // the tiles installed and the moving patterns, a wall at a time on every core
        for &k in &fsp {
            let aw = &self.walls[k];
            let (Some((_, ws, pc)), Ok(mut f)) = (wsof(k), aw.fast.lock()) else {
                continue;
            };
            if self.lazy.contains(&aw.i) && f.is_none() {
                continue;
            }
            if !f
                .as_ref()
                .is_some_and(|f| f.fits(s, &c.walls[aw.i], &aw.under, ws.cnt, &pc))
            {
                *f = fastbuild::FastWall::new(c, s, cc, aw.i, pc, ws.cnt, t, ps, &aw.under);
            }
            if let Some(f) = f.as_mut() {
                f.pre(c, s, cc, aw.i, t, &ws, ps);
            }
        }
        // the technicians, the walls side by side on the cores
        let fr = par::map(fsp.len(), nt, |j| {
            let aw = &self.walls[fsp[j]];
            let (pl, ws, _) = wsof(fsp[j])?;
            let mut f = aw.fast.lock().ok()?;
            Some(f.as_mut()?.sprites(c, s, aw.i, t, &pl, &ws))
        });
        let mut fdirty: Vec<Option<Vec<fastbuild::IRect>>> =
            (0..self.walls.len()).map(|_| None).collect();
        for (j, &k) in fsp.iter().enumerate() {
            fdirty[k] = fr[j].clone();
        }
        // where walls overlap the later one is on top, and every wall drawn this frame writes its whole rectangle
        // or keeps what it wrote: a wall writes nothing where a later one is
        for &k in &fsp {
            let a = &self.walls[k];
            let Some(d) = fdirty[k].as_mut() else {
                continue;
            };
            for b in &self.walls[k + 1..] {
                let cut = (
                    b.x - a.x,
                    b.y - a.y,
                    b.x - a.x + b.vw as i32,
                    b.y - a.y + b.vh as i32,
                );
                *d = d.iter().flat_map(|&r| fastbuild::minus(r, cut)).collect();
            }
        }
        let draw = |k: usize| -> bool {
            let aw = &self.walls[k];
            if let Ok(mut f) = aw.fast.lock() {
                *f = None;
            }
            let Ok(mut b) = aw.bld.lock() else {
                return false;
            };
            special_draw(
                c,
                s,
                self.cc,
                aw.i,
                t,
                &mut b,
                true,
                bw(aw.i),
                Some(&aw.under),
            )
            .is_some()
        };
        let ok: Vec<bool> = if glitch::on(s) || repair::any() {
            sp.iter().map(|&k| draw(k)).collect()
        } else {
            par::map(sp.len(), nt, |j| draw(sp[j]))
        };
        let mut whole = vec![false; self.walls.len()];
        for (j, &k) in sp.iter().enumerate() {
            whole[k] = ok[j];
        }
        // the moving patterns, the walls spread over the cores (and each wall's rows when there are few walls)
        // the parts of wall k's rectangle (in its own pixels) no later wall covers
        let rects: Vec<(i32, i32, i32, i32)> = self
            .walls
            .iter()
            .map(|w| (w.x, w.y, w.x + w.vw as i32, w.y + w.vh as i32))
            .collect();
        let uncovered = |k: usize| -> Vec<fastbuild::IRect> {
            let (x, y) = (rects[k].0, rects[k].1);
            let mut v = vec![(0, 0, rects[k].2 - x, rects[k].3 - y)];
            for b in &rects[k + 1..] {
                v = v
                    .iter()
                    .flat_map(|&r| fastbuild::minus(r, (b.0 - x, b.1 - y, b.2 - x, b.3 - y)))
                    .collect();
            }
            v
        };
        let jobs: Vec<usize> = (0..self.walls.len())
            .filter(|&k| self.walls[k].mask.is_some())
            .collect();
        let inner = (nt / jobs.len().max(1)).max(1);
        let walls = &self.walls;
        // a moving wall is put together only inside the box of its parts no later wall covers
        let vbox = |k: usize| {
            uncovered(k)
                .into_iter()
                .reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)))
        };
        let done = par::map(jobs.len(), nt, |j| match vbox(jobs[j]) {
            Some(v) => anim_wall(&walls[jobs[j]], c, s, cc, &cids, t, ps, inner, v),
            None => Some(None),
        });
        let mut done = jobs
            .into_iter()
            .zip(done)
            .collect::<std::collections::HashMap<_, _>>();
        for (k, aw) in self.walls.iter_mut().enumerate() {
            if let Some(r) = done.remove(&k) {
                let Some(keep) = r else { continue };
                if let (Some(kp), Some(fx)) = (keep, aw.fx.as_mut()) {
                    fx.1 = Some(kp);
                }
                let Ok(bufs) = aw.buf.lock() else { continue };
                let Some(px) = bufs.1.as_ref().map(|p| p.data()) else {
                    continue;
                };
                // copy the wall's rows onto the canvas, but not where a later wall is
                for r in uncovered(k) {
                    copy_sub(
                        fd,
                        fw,
                        fh,
                        px,
                        aw.vw as i32,
                        aw.vh as i32,
                        aw.x,
                        aw.y,
                        r,
                        nt,
                    );
                }
                continue;
            }
            if let Some(d) = fdirty[k].take() {
                if let Ok(f) = aw.fast.lock() {
                    if let Some(f) = f.as_ref() {
                        for r in d {
                            f.put(r, &aw.under, fd, fw, fh, aw.x, aw.y, nt);
                        }
                    }
                }
                continue;
            }
            if !whole[k] {
                continue;
            }
            let Ok(bg) = aw.bld.lock() else { continue };
            let Some(pic) = bg.as_ref().and_then(|b| b.work.as_ref()) else {
                continue;
            };
            // a wall drawn whole: already over what is under it when the sizes match, so its rows are copied
            let (ww, wh) = (pic.width() as i32, pic.height() as i32);
            if (pic.width(), pic.height()) == (aw.under.width(), aw.under.height()) {
                for r in uncovered(k) {
                    copy_sub(fd, fw, fh, pic.data(), ww, wh, aw.x, aw.y, r, nt);
                }
                continue;
            }
            let (u, pq) = (aw.under.data(), pic.data());
            let uw = aw.under.width() as i32;
            let (ax, ay) = (aw.x, aw.y);
            let (r0, r1) = (ay.max(0), (ay + wh.min(aw.under.height() as i32)).min(fh));
            if r1 <= r0 {
                continue;
            }
            let band = &mut fd[(r0 * fw * 4) as usize..(r1 * fw * 4) as usize];
            par::rows(band, (fw * 4) as usize, nt, |b0, rows| {
                for (r, row) in rows.chunks_exact_mut((fw * 4) as usize).enumerate() {
                    let y = r0 + (b0 + r) as i32 - ay;
                    for x in 0..ww.min(uw) {
                        let fx = ax + x;
                        if fx < 0 || fx >= fw {
                            continue;
                        }
                        let b = ((y * ww + x) * 4) as usize;
                        let bu = ((y * uw + x) * 4) as usize;
                        let d = (fx * 4) as usize;
                        let pa = pq[b + 3] as u32;
                        if pa == 255 {
                            row[d..d + 4].copy_from_slice(&pq[b..b + 4]);
                        } else if pa == 0 {
                            row[d..d + 4].copy_from_slice(&u[bu..bu + 4]);
                        } else {
                            for j in 0..4 {
                                row[d + j] = (pq[b + j] as u32
                                    + (u[bu + j] as u32 * (255 - pa) + 127) / 255)
                                    .min(255) as u8;
                            }
                        }
                    }
                }
            });
        }
    }
}

/// what makes the canvas move: 0 nothing, 1 a pattern that steps (redraw when `step_key` changes), 2 every frame
/// (animNow(): moving patterns and scrolling)
pub fn anim_kind(c: &Canvas, s: &Map<String, Value>, cc: usize, t: f64) -> u8 {
    if !c.walls.is_empty() && (dvd::on(s) || build::moving(c, cc, t)) {
        return 2;
    }
    if (glitch::on(s) || repair::any() || wfx::on(s))
        && (0..c.walls.len()).any(|i| fx_special(c, s, cc, i, t))
    {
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
/// like BLD_EXCL, but walls under a wiring animation are drawn when the animation is all that moves them (Anim)
pub(crate) const BLD_ANIM: u8 = 3;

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
    pc: &tilesmith_core::eng::Pieces,
    cnt: usize,
    fdy: f64,
    t: f64,
    bits: u8,
    ps: &Plans,
    split: bool,
) -> Option<(Pixmap, Option<Pixmap>)> {
    build_pic_p(
        c,
        s,
        cc,
        i,
        pc,
        cnt,
        fdy,
        t,
        bits,
        ps,
        split,
        7,
        (pc.bw.max(1) as u32, pc.bh.max(1) as u32),
    )
}

/// the installed tiles of a wall being built (the first `cnt` in build order), in a picture of size `cap`
fn lit_mask(
    pc: &tilesmith_core::eng::Pieces,
    cnt: usize,
    cap: (u32, u32),
) -> Option<tiny_skia::Mask> {
    let mut lit = tiny_skia::Mask::new(cap.0, cap.1)?;
    let mut pb = PathBuilder::new();
    for p in pc.list.iter().filter(|p| p.b < cnt) {
        if let Some(r) = Rect::from_xywh(p.x as f32, p.y as f32, p.w as f32, p.h as f32) {
            pb.push_rect(r);
        }
    }
    if let Some(path) = pb.finish() {
        lit.fill_path(&path, FillRule::Winding, false, Transform::identity());
    }
    Some(lit)
}

/// build_pic() drawing only some `parts`: 1 what goes under the pattern (outlines of tiles still to come, the motor
/// rig), 2 the pattern, 4 what goes over it (borders, labels, paths); in a picture of size `cap` (the part of the
/// wall's rectangle on the canvas)
#[allow(clippy::too_many_arguments)]
fn build_pic_p(
    c: &Canvas,
    s: &Map<String, Value>,
    cc: usize,
    i: usize,
    pc: &tilesmith_core::eng::Pieces,
    cnt: usize,
    fdy: f64,
    t: f64,
    bits: u8,
    ps: &Plans,
    split: bool,
    parts: u8,
    cap: (u32, u32),
) -> Option<(Pixmap, Option<Pixmap>)> {
    let m = c.walls.get(i)?;
    let n = pc.list.len();
    let (ww, wh) = (pc.bw.max(1) as u32, pc.bh.max(1) as u32);
    let (pw, ph) = (cap.0.clamp(1, ww), cap.1.clamp(1, wh));
    let mut pic = Pixmap::new(pw, ph)?;
    let w = W::of(m);
    let (ox, oy) = (num(m, "ox"), num(m, "oy"));
    let _keep = overlay::LYR.with(|l| l.replace(bits));
    if cnt < n && bits & L_GRID != 0 && parts & 1 != 0 {
        let mut pb = PathBuilder::new();
        for p in pc.list.iter().filter(|p| p.b >= cnt) {
            if let Some(r) = Rect::from_xywh(
                p.x as f32 + 0.5,
                p.y as f32 + 0.5,
                p.w as f32 - 1.0,
                p.h as f32 - 1.0,
            ) {
                pb.push_rect(r);
            }
        }
        overlay::stroke(&mut pic, pb, 1.0, rgb("#2a3340"), &[8.0, 8.0], false);
    }
    if fdy != 0.0 && bits & L_PAT != 0 && parts & 1 != 0 {
        crew::draw_rig(&mut pic, ww as f64, w.tw as f64, w.th as f64, fdy);
    }
    // the installed tiles
    let lit = lit_mask(pc, cnt, (pw, ph))?;
    if cnt > 0 && bits & L_PAT != 0 && parts & 2 != 0 {
        if let Some(mut q) = Pixmap::new(pw, ph) {
            let ctx = Ctx {
                s,
                cids: ps.cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let pat = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(&mut q, &ctx, m, pat, ww as f64, wh as f64, t);
            dvd::draw(&mut q, s, cc, i, ox, oy + fdy, c.cw as f64, c.ch as f64, t);
            q.apply_mask(&lit);
            pic.draw_pixmap(
                0,
                fdy.round() as i32,
                q.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
    if parts & 4 == 0 {
        return Some((pic, None));
    }
    // the overlays drawn in the wall's own picture: the wall at 0, fdy (its real place for the position label)
    let mut m2 = m.clone();
    m2.insert("ox".into(), Value::from(0.0));
    m2.insert("oy".into(), Value::from(fdy.round()));
    m2.insert("lox".into(), Value::from(ox));
    m2.insert("loy".into(), Value::from(oy));
    let _lit = overlay::LIT.with(|l| l.replace(cnt.min(n)));
    overlay::borders_labels(
        &mut pic,
        s,
        &m2,
        pc,
        i,
        c.walls.len() > 1,
        &lit,
        img::scrolls(m),
    );
    // tile faults go between the labels and the paths; `split` leaves them out and keeps the paths apart
    let gl = bits & L_PAT != 0 && glitch::wall_on(s, c, cc, i, pc, t);
    if gl && !split {
        glitch::draw(&mut pic, s, c, cc, i, pc, cnt, 0.0, fdy.round(), t);
    }
    let mut b = if gl && split {
        Pixmap::new(pw, ph)
    } else {
        None
    };
    overlay::paths(
        b.as_mut().unwrap_or(&mut pic),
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
    Some((pic, b))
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
    let (Some(m), Some(wp)) = (c.walls.get(i), pl.walls.get(i)) else {
        return;
    };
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
        let st = s
            .get("tstyle")
            .and_then(|v| v.as_str())
            .unwrap_or("Classic");
        if cx::style_on(st) {
            if ws.ph != build::Ph::Hoist
                && ws.ph != build::Ph::Wait
                && ws.ph != build::Ph::Done
                && ws.n > 0
            {
                let det = cx::px_of(s);
                hd::set_time(t);
                cx::draw_build(
                    pm,
                    ox,
                    oy,
                    &wall,
                    ws,
                    &crew::Look::of(s),
                    &crew::crew(),
                    st,
                    det,
                    crew::tech_box(&wall).0,
                );
            }
        } else {
            crew::draw_tech(pm, ox, oy, &wall, ws, &crew::Look::of(s), &crew::crew(), t);
        }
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

/// a box (x0, y0, x1, y1, in the wall's pixels) that holds everything build_sprites() draws for wall i now
pub(crate) fn sprite_box(
    c: &Canvas,
    pl: &build::CPlan,
    i: usize,
    ws: &build::WS,
) -> Option<(f64, f64, f64, f64)> {
    let (m, wp) = (c.walls.get(i)?, pl.walls.get(i)?);
    let w = W::of(m);
    let (ww, wh) = (wp.pc.bw as f64, wp.pc.bh as f64);
    let mut b: Option<(f64, f64, f64, f64)> = None;
    let mut add = |r: (f64, f64, f64, f64)| {
        b = Some(match b {
            Some(a) => (a.0.min(r.0), a.1.min(r.1), a.2.max(r.2), a.3.max(r.3)),
            None => r,
        })
    };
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
        // every crew style stays inside the Classic technician's box (checked with each style)
        let (x0, y0, x1, y1) = crew::tech_bounds(&wall);
        add((
            (x0 - 8.0).max(0.0),
            (y0 - 8.0).max(0.0),
            (x1 + 8.0).min(ww),
            (y1 + 8.0).min(wh),
        ));
    }
    if let Some((k, _)) = ws.spark {
        if let Some(p) = wp.pc.seq.get(k).map(|&j| &wp.pc.list[j]) {
            let r = (w.tw.max(w.th)) as f64 + 8.0;
            let (x, y) = (
                p.x as f64 + p.w as f64 / 2.0,
                p.y as f64 + p.h as f64 / 2.0 + ws.fdy,
            );
            add((
                (x - r).max(0.0),
                (y - r).max(0.0),
                (x + r).min(ww),
                (y + r).min(wh),
            ));
        }
    }
    b
}

/// a over b, premultiplied, for the rectangle of `a` placed at x, y in `b`
pub(crate) fn over_at(b: &mut Pixmap, a: &Pixmap, x: i32, y: i32) {
    b.draw_pixmap(
        x,
        y,
        a.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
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
    let bs = if bld == BLD_OFF {
        None
    } else {
        build::state(c, cc, t)
    };
    let multi = c.walls.len() > 1;
    for (i, w) in c.walls.iter().enumerate() {
        if only.is_some_and(|o| o != i) {
            continue;
        }
        if let Some((pl, v)) = &bs {
            if v.get(i).is_some_and(|x| !x.done()) {
                if bld == BLD_DRAW {
                    if let Some((mut pic, _)) = build_pic(
                        c,
                        s,
                        cc,
                        i,
                        &pl.walls[i].pc,
                        v[i].cnt,
                        v[i].fdy,
                        t,
                        bits,
                        &ps,
                        false,
                    ) {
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
        if (bld == BLD_EXCL || (bld == BLD_ANIM && !fx_only(s))) && fx_special(c, s, cc, i, t) {
            continue;
        }
        let pc = pieces(&W::of(w));
        let Some(mask) = wall_mask(&pc) else { continue };
        if bits & L_PAT != 0 && !skip.contains(&i) {
            wall(
                &mut pm,
                &ctx,
                w,
                &mask,
                t,
                (cc, i, c.cw as f64, c.ch as f64),
            );
        }
        overlay::borders_labels(&mut pm, s, w, &pc, i, multi, &mask, img::scrolls(w));
        if bits & L_PAT != 0 && glitch::wall_on(s, c, cc, i, &pc, t) {
            glitch::draw(
                &mut pm,
                s,
                c,
                cc,
                i,
                &pc,
                usize::MAX,
                num(w, "ox"),
                num(w, "oy"),
                t,
            );
        }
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
    // the technicians of a tile repair
    if bld == BLD_DRAW && bits & L_PAT != 0 && repair::any() {
        for i in 0..c.walls.len() {
            if only.is_none_or(|o| o == i) {
                repair::draw(&mut pm, 0.0, 0.0, s, c, cc, i, t);
            }
        }
    }
    // the wiring animations, over each wall
    if bld == BLD_DRAW && bits & L_PAT != 0 && wfx::on(s) {
        for (i, w) in c.walls.iter().enumerate() {
            if only.is_some_and(|o| o != i) {
                continue;
            }
            let b = bs.as_ref().and_then(|(pl, v)| {
                v.get(i)
                    .filter(|x| !x.done())
                    .map(|x| (pl.walls[i].pc.clone(), x.cnt, x.fdy))
            });
            let (pc, cnt, fdy) = match b {
                Some(b) => b,
                None => (std::sync::Arc::new(pieces(&W::of(w))), usize::MAX, 0.0),
            };
            // drawn on a copy of the wall's rectangle (the glow adds light to what is under it), then put back
            let (x, y) = (num(w, "ox") as i32, num(w, "oy") as i32);
            if let Some(mut q) = crop(&pm, x, y, pc.bw.max(1) as u32, pc.bh.max(1) as u32) {
                wfx::draw(&mut q, s, c, cc, i, &pc, cnt, fdy, t, &ps);
                pm.draw_pixmap(
                    x,
                    y,
                    q.as_ref(),
                    &tiny_skia::PixmapPaint {
                        blend_mode: tiny_skia::BlendMode::Source,
                        ..Default::default()
                    },
                    Transform::identity(),
                    None,
                );
            }
        }
    }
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
fn wall(
    pm: &mut Pixmap,
    ctx: &Ctx,
    m: &Map<String, Value>,
    mask: &tiny_skia::Mask,
    t: f64,
    at: (usize, usize, f64, f64),
) {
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
            // a rainbow across, then white fading to black down over it. Each gradient is drawn once into a single
            // row or column and the two are mixed per pixel (on every core): the same picture, many times faster
            // than filling the whole wall twice
            let (pw, ph) = (c.width(), c.height());
            let (Some(mut hr), Some(mut vc)) = (Pixmap::new(pw, 1), Pixmap::new(1, ph)) else {
                return;
            };
            let stops = (0..=6)
                .map(|i| stop(i as f64 / 6.0, hsl((i as f64 * 60.0 + t * 60.0) % 360.0)))
                .collect();
            if let (Some(g), Some(r)) = (
                lin((0.0, 0.0), (w, 0.0), stops),
                Rect::from_xywh(0.0, 0.0, w as f32, 1.0),
            ) {
                hr.fill_rect(
                    r,
                    &Paint {
                        shader: g,
                        ..Default::default()
                    },
                    id,
                    None,
                );
            }
            let v = vec![
                stop(0.0, Color::from_rgba(1.0, 1.0, 1.0, 0.7).unwrap()),
                stop(0.5, Color::from_rgba(1.0, 1.0, 1.0, 0.0).unwrap()),
                stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.6).unwrap()),
            ];
            if let (Some(g), Some(r)) = (
                lin((0.0, 0.0), (0.0, h), v),
                Rect::from_xywh(0.0, 0.0, 1.0, h as f32),
            ) {
                vc.fill_rect(
                    r,
                    &Paint {
                        shader: g,
                        ..Default::default()
                    },
                    id,
                    None,
                );
            }
            let (hd, vd) = (hr.data(), vc.data());
            let stride = pw as usize * 4;
            // the rainbow is solid: what is there does not show through it, so each row is the rainbow scaled by
            // one number plus the row's colour (a table per row; the same sums)
            let solid = hd.chunks_exact(4).all(|p| p[3] == 255);
            par::rows(c.data_mut(), stride, par::threads(), |y0, band| {
                for (r, row) in band.chunks_exact_mut(stride).enumerate() {
                    let v = &vd[(y0 + r) * 4..(y0 + r) * 4 + 4];
                    let va = 255 - v[3] as u32;
                    if solid {
                        let mut lut = [0u8; 256];
                        for (x, l) in lut.iter_mut().enumerate() {
                            *l = ((x as u32 * va + 127) / 255) as u8;
                        }
                        let (v0, v1, v2, v3) = (v[0] as u32, v[1] as u32, v[2] as u32, v[3] as u32);
                        for (d, hp) in row.chunks_exact_mut(4).zip(hd.chunks_exact(4)) {
                            d[0] = (v0 + lut[hp[0] as usize] as u32).min(255) as u8;
                            d[1] = (v1 + lut[hp[1] as usize] as u32).min(255) as u8;
                            d[2] = (v2 + lut[hp[2] as usize] as u32).min(255) as u8;
                            d[3] = (v3 + lut[hp[3] as usize] as u32).min(255) as u8;
                        }
                        continue;
                    }
                    for (d, hp) in row.chunks_exact_mut(4).zip(hd.chunks_exact(4)) {
                        // the row's colour under the column's (premultiplied source-over, twice: onto what is there)
                        let ha = 255 - hp[3] as u32;
                        for j in 0..4 {
                            let under = hp[j] as u32 + (d[j] as u32 * ha + 127) / 255;
                            d[j] = (v[j] as u32 + (under.min(255) * va + 127) / 255).min(255) as u8;
                        }
                    }
                }
            });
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
