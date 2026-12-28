//! The LED build of a wall on the CPU, drawn from parts kept between frames: what is under the pattern, the pattern,
//! and what goes over it (borders, labels, footer, paths). When a tile is installed only its square is drawn again,
//! and each frame only the area the technicians move in is put together and copied out. Without this every installed
//! tile meant drawing the whole wall again (150-300 ms on a 4K wall).
use crate::{build, dvd, img, overlay, par, Ctx, Plans};
use serde_json::{Map, Value};
use tilesmith_core::eng::Pieces;
use tilesmith_core::project::Canvas;
use tiny_skia::{Color, Pixmap};

/// a rectangle x0, y0, x1, y1 (x1, y1 not included) in the wall's own pixels
pub(crate) type IRect = (i32, i32, i32, i32);

fn union(a: Option<IRect>, b: Option<IRect>) -> Option<IRect> {
    match (a, b) {
        (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))),
        (a, None) => a,
        (None, b) => b,
    }
}

/// r without what is inside cut: up to 4 rectangles
pub(crate) fn minus(r: IRect, cut: IRect) -> Vec<IRect> {
    let (x0, y0, x1, y1) = (
        cut.0.max(r.0),
        cut.1.max(r.1),
        cut.2.min(r.2),
        cut.3.min(r.3),
    );
    if x1 <= x0 || y1 <= y0 {
        return vec![r];
    }
    [
        (r.0, r.1, r.2, y0),
        (r.0, y1, r.2, r.3),
        (r.0, y0, x0, y1),
        (x1, y0, r.2, y1),
    ]
    .into_iter()
    .filter(|q| q.2 > q.0 && q.3 > q.1)
    .collect()
}

fn clip(r: IRect, w: i32, h: i32) -> Option<IRect> {
    let r = (r.0.max(0), r.1.max(0), r.2.min(w), r.3.min(h));
    (r.2 > r.0 && r.3 > r.1).then_some(r)
}

pub(crate) struct FastWall {
    /// tiles installed
    cnt: usize,
    /// the pattern moves (drawn each frame)
    mvp: bool,
    w: u32,
    h: u32,
    /// the dashed outlines of the tiles still to come and (a still pattern) the pattern on
    /// the installed tiles
    base: Pixmap,
    /// borders, labels, position label and footer of the installed tiles
    top: Pixmap,
    /// the data and power paths, when the wall has any
    paths: Option<Pixmap>,
    /// a still pattern, the whole wall
    pat: Option<Pixmap>,
    /// a moving pattern, this frame
    q: Option<Pixmap>,
    /// the installed tiles (255) of the wall
    lit: Vec<u8>,
    /// the tile-shade footer (drawn over the installed tiles)
    foot: Option<Pixmap>,
    /// the technicians and the sparkle this frame (a picture of the box they can reach, at its place), and where
    /// they were drawn in the last frames
    spr: Option<(i32, i32, Pixmap)>,
    hist: [Option<IRect>; crate::PICS],
    /// what changed last frame besides the technicians
    chg: Vec<Vec<IRect>>,
    /// what changed this frame before the technicians were drawn
    pend: Vec<IRect>,
    /// frames that still put the whole wall together (after setting up: the window's pictures hold older frames)
    full: u8,
    /// the wall with its place at 0, 0 (its real place kept for the labels)
    m2: Map<String, Value>,
    pos: Option<(usize, f64, f64, f64, f64)>,
    pc: std::sync::Arc<Pieces>,
}

/// can the LED build of wall i be drawn this way: no tile faults, repairs or wiring animations, and not hanging
pub(crate) fn ok(s: &Map<String, Value>, ws: &build::WS) -> bool {
    ws.fdy == 0.0 && !crate::glitch::on(s) && !crate::repair::any() && !crate::wfx::on(s)
}

fn src_over(d: &mut [u8], p: &[u8], a: u32) {
    // p (premultiplied) with coverage a over d
    let pa = (p[3] as u32 * a + 127) / 255;
    if pa == 0 {
        return;
    }
    if pa == 255 && a == 255 {
        d.copy_from_slice(p);
        return;
    }
    for j in 0..4 {
        let pj = if a == 255 {
            p[j] as u32
        } else {
            (p[j] as u32 * a + 127) / 255
        };
        d[j] = (pj + (d[j] as u32 * (255 - pa) + 127) / 255).min(255) as u8;
    }
}

impl FastWall {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        c: &Canvas,
        s: &Map<String, Value>,
        cc: usize,
        i: usize,
        pc: std::sync::Arc<Pieces>,
        cnt: usize,
        t: f64,
        ps: &Plans,
        under: &Pixmap,
    ) -> Option<FastWall> {
        let m = c.walls.get(i)?;
        let (w, h) = (under.width(), under.height());
        let mvp = crate::moves_in(m, s);
        let (lo, _) = crate::build_pic_p(c, s, cc, i, &pc, cnt, 0.0, t, 0xff, ps, true, 1, (w, h))?;
        let mut base = lo;
        if (base.width(), base.height()) != (w, h) {
            return None;
        }
        let lit = crate::lit_mask(&pc, cnt, (w, h))?.data().to_vec();
        let (ww, wh) = (pc.bw.max(1) as f64, pc.bh.max(1) as f64);
        let pat = if mvp {
            None
        } else {
            let mut p = Pixmap::new(w, h)?;
            let ctx = Ctx {
                s,
                cids: ps.cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let pn = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(&mut p, &ctx, m, pn, ww, wh, t);
            let (pd, ld) = (p.data(), &lit);
            let stride = w as usize * 4;
            par::rows(base.data_mut(), stride, par::threads(), |y0, band| {
                for (r, row) in band.chunks_exact_mut(stride).enumerate() {
                    let o = (y0 + r) * w as usize;
                    for x in 0..w as usize {
                        let a = ld[o + x] as u32;
                        if a != 0 {
                            src_over(
                                &mut row[x * 4..x * 4 + 4],
                                &pd[(o + x) * 4..(o + x) * 4 + 4],
                                a,
                            );
                        }
                    }
                }
            });
            Some(p)
        };
        let (ox, oy) = (crate::num(m, "ox"), crate::num(m, "oy"));
        let mut m2 = m.clone();
        m2.insert("ox".into(), Value::from(0.0));
        m2.insert("oy".into(), Value::from(0.0));
        m2.insert("lox".into(), Value::from(ox));
        m2.insert("loy".into(), Value::from(oy));
        let foot = if overlay::has_footer(m, img::scrolls(m)) {
            let mut q = Pixmap::new(w, h)?;
            let name = m.get("name").and_then(|v| v.as_str()).unwrap_or("");
            crate::footer(
                &mut q,
                &m2,
                if name.is_empty() { "LED Wall" } else { name },
                ww,
                wh,
            );
            Some(q)
        } else {
            None
        };
        let has_paths = ps.plan.get(i).is_some_and(|v| !v.is_empty())
            || ps
                .ppl
                .as_ref()
                .and_then(|p| p.walls.get(i))
                .is_some_and(|v| !v.is_empty());
        let mut f = FastWall {
            cnt,
            mvp,
            w,
            h,
            base,
            top: Pixmap::new(w, h)?,
            paths: if has_paths {
                Some(Pixmap::new(w, h)?)
            } else {
                None
            },
            pat,
            q: None,
            lit,
            foot,
            spr: None,
            hist: [None; crate::PICS],
            chg: vec![],
            pend: vec![],
            full: crate::PICS as u8,
            pos: overlay::pos_box(m, &pc),
            m2,
            pc,
        };
        f.draw_top(c, s, i, (0, 0, w as i32, h as i32));
        f.draw_paths(c, s, cc, i, ps);
        Some(f)
    }

    /// the size this was set up for
    pub(crate) fn fits(
        &self,
        s: &Map<String, Value>,
        m: &Map<String, Value>,
        under: &Pixmap,
        cnt: usize,
        pc: &std::sync::Arc<Pieces>,
    ) -> bool {
        (self.w, self.h) == (under.width(), under.height())
            && self.mvp == crate::moves_in(m, s)
            && cnt >= self.cnt
            && (std::sync::Arc::ptr_eq(&self.pc, pc)
                || (self.pc.list.len(), self.pc.bw, self.pc.bh) == (pc.list.len(), pc.bw, pc.bh))
    }

    /// `top` inside r again: borders and labels of the installed tiles that reach into it, the position label, then
    /// the footer over the installed tiles
    fn draw_top(&mut self, c: &Canvas, s: &Map<String, Value>, i: usize, r: IRect) {
        let Some(r) = clip(r, self.w as i32, self.h as i32) else {
            return;
        };
        let (rw, rh) = ((r.2 - r.0) as u32, (r.3 - r.1) as u32);
        let Some(mut tmp) = Pixmap::new(rw, rh) else {
            return;
        };
        let mut m3 = self.m2.clone();
        m3.insert("ox".into(), Value::from(-r.0 as f64));
        m3.insert("oy".into(), Value::from(-r.1 as f64));
        // a tile's labels can reach a little past it, so the tiles next to r are drawn too
        let (tw, th) = (
            self.pc.list.first().map(|p| p.w).unwrap_or(0) as f64,
            self.pc.list.first().map(|p| p.h).unwrap_or(0) as f64,
        );
        let k0 = overlay::LIT.with(|l| l.replace(self.cnt));
        let k1 = overlay::PARTS.with(|p| p.replace(3));
        let k2 = overlay::TILE_IN.with(|t| {
            t.replace(Some((
                r.0 as f64 - tw,
                r.1 as f64 - th,
                r.2 as f64 + tw,
                r.3 as f64 + th,
            )))
        });
        let k3 = overlay::LYR.with(|l| l.replace(0xff));
        if let Some(dm) = tiny_skia::Mask::new(1, 1) {
            let scrolls = img::scrolls(&c.walls[i]);
            overlay::borders_labels(
                &mut tmp,
                s,
                &m3,
                &self.pc,
                i,
                c.walls.len() > 1,
                &dm,
                scrolls,
            );
        }
        overlay::LIT.with(|l| l.set(k0));
        overlay::PARTS.with(|p| p.set(k1));
        overlay::TILE_IN.with(|t| t.set(k2));
        overlay::LYR.with(|l| l.set(k3));
        // the footer over the installed tiles, then into `top`
        let w = self.w as usize;
        let td = tmp.data_mut();
        let dst = self.top.data_mut();
        for y in 0..rh as usize {
            for x in 0..rw as usize {
                let (wx, wy) = (r.0 as usize + x, r.1 as usize + y);
                let k = wy * w + wx;
                let tp = &mut td[(y * rw as usize + x) * 4..(y * rw as usize + x) * 4 + 4];
                if let Some(f) = &self.foot {
                    let a = self.lit[k] as u32;
                    if a != 0 && self.cnt > 0 {
                        src_over(tp, &f.data()[k * 4..k * 4 + 4], a);
                    }
                }
                dst[k * 4..k * 4 + 4].copy_from_slice(tp);
            }
        }
    }

    fn draw_paths(&mut self, c: &Canvas, s: &Map<String, Value>, cc: usize, i: usize, ps: &Plans) {
        let Some(p) = self.paths.as_mut() else { return };
        p.fill(Color::TRANSPARENT);
        let k0 = overlay::LIT.with(|l| l.replace(self.cnt));
        let k3 = overlay::LYR.with(|l| l.replace(0xff));
        let _ = c;
        overlay::paths(
            p,
            s,
            &self.m2,
            &self.pc,
            ps.plan.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            ps.ppl.as_ref(),
            i,
            cc,
        );
        overlay::LIT.with(|l| l.set(k0));
        overlay::LYR.with(|l| l.set(k3));
    }

    /// tiles cnt0.. up to cnt are now installed: their squares again in every part; returns what changed
    fn advance(
        &mut self,
        c: &Canvas,
        s: &Map<String, Value>,
        cc: usize,
        i: usize,
        cnt: usize,
        ps: &Plans,
    ) -> Vec<IRect> {
        let cnt0 = self.cnt;
        self.cnt = cnt;
        let (w, h) = (self.w as i32, self.h as i32);
        let mut out = vec![];
        let new: Vec<IRect> = self
            .pc
            .list
            .iter()
            .filter(|p| p.b >= cnt0 && p.b < cnt)
            .filter_map(|p| {
                clip(
                    (
                        p.x as i32,
                        p.y as i32,
                        (p.x + p.w) as i32,
                        (p.y + p.h) as i32,
                    ),
                    w,
                    h,
                )
            })
            .collect();
        let ww = w as usize;
        for &r in &new {
            for y in r.1..r.3 {
                for x in r.0..r.2 {
                    let k = y as usize * ww + x as usize;
                    self.lit[k] = 255;
                    let b = k * 4;
                    let bd = self.base.data_mut();
                    bd[b..b + 4].fill(0);
                    if let Some(p) = &self.pat {
                        src_over(&mut bd[b..b + 4], &p.data()[b..b + 4], 255);
                    }
                }
            }
        }
        let mg = self.pc.list.first().map(|p| p.w.max(p.h)).unwrap_or(0) as i32 / 4 + 4;
        for &r in &new {
            let e = (r.0 - mg, r.1 - mg, r.2 + mg, r.3 + mg);
            self.draw_top(c, s, i, e);
            out.extend(clip(e, w, h));
        }
        if let Some((b, x, y, pw, ph)) = self.pos {
            if b >= cnt0 && b < cnt {
                let e = (
                    x.floor() as i32 - 2,
                    y.floor() as i32 - 2,
                    (x + pw).ceil() as i32 + 2,
                    (y + ph).ceil() as i32 + 2,
                );
                self.draw_top(c, s, i, e);
                out.extend(clip(e, w, h));
            }
        }
        if self.paths.is_some() {
            self.draw_paths(c, s, cc, i, ps);
            out = vec![(0, 0, w, h)];
        }
        out
    }

    /// this frame, first part: tiles installed since the last frame, and the moving pattern (on every core)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn pre(
        &mut self,
        c: &Canvas,
        s: &Map<String, Value>,
        cc: usize,
        i: usize,
        t: f64,
        ws: &build::WS,
        ps: &Plans,
    ) {
        if ws.cnt > self.cnt {
            let r = self.advance(c, s, cc, i, ws.cnt, ps);

            self.pend.extend(r);
        }
        let Some(m) = c.walls.get(i) else { return };
        if self.mvp {
            let mut q = match self.q.take() {
                Some(mut q) => {
                    q.fill(Color::TRANSPARENT);
                    q
                }
                None => match Pixmap::new(self.w, self.h) {
                    Some(q) => q,
                    None => return,
                },
            };
            let ctx = Ctx {
                s,
                cids: ps.cids.get(i).map(|v| v.as_slice()).unwrap_or(&[]),
            };
            let pn = m.get("pat").and_then(|v| v.as_str()).unwrap_or("tileshade");
            img::pat(
                &mut q,
                &ctx,
                m,
                pn,
                self.pc.bw.max(1) as f64,
                self.pc.bh.max(1) as f64,
                t,
            );
            dvd::draw(
                &mut q,
                s,
                cc,
                i,
                crate::num(m, "ox"),
                crate::num(m, "oy"),
                c.cw as f64,
                c.ch as f64,
                t,
            );
            self.q = Some(q);
        }
    }

    /// this frame, second part (the walls side by side on the cores): the technicians. Returns the rectangles to
    /// put together and copy out.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn sprites(
        &mut self,
        c: &Canvas,
        s: &Map<String, Value>,
        i: usize,
        t: f64,
        pl: &build::CPlan,
        ws: &build::WS,
    ) -> Vec<IRect> {
        let (w, h) = (self.w as i32, self.h as i32);
        // the technicians, in a strip of the wall's width over the rows they can reach (they walk in from the side):
        // a picture kept from frame to frame, cleared where they were drawn last
        let old = self.spr.take();
        self.spr = crate::sprite_box(c, pl, i, ws).and_then(|(_, y0, _, y1)| {
            // rows from a multiple of 64, so pixel-snapped crew styles land on the same pixels as in the whole wall
            let y0 = (y0.floor() as i32).max(0) & !63;
            let y1 = (y1.ceil() as i32).min(h).max(y0 + 1);
            let sh = (y1 - y0) as u32;
            let p = match old {
                Some((_, oy, mut p)) if oy == y0 && p.height() == sh => {
                    if let Some(r) = self.hist[0] {
                        let ww = self.w as usize;
                        let d = p.data_mut();
                        for y in r.1.max(y0)..r.3.min(y1) {
                            let o = (y - y0) as usize * ww;
                            d[(o + r.0 as usize) * 4..(o + r.2 as usize) * 4].fill(0);
                        }
                    }
                    p
                }
                _ => Pixmap::new(self.w, sh)?,
            };
            let mut p = p;
            crate::build_sprites(&mut p, 0.0, -y0 as f64, c, s, pl, i, ws, t);
            Some((0, y0, p))
        });
        let now = self
            .spr
            .as_ref()
            .and_then(|(x0, y0, p)| bbox(p, 1).map(|r| (r.0 + x0, r.1 + y0, r.2 + x0, r.3 + y0)));
        let moved = self.hist.iter().fold(now, |a, b| union(a, *b));
        self.hist.rotate_right(1);
        self.hist[0] = now;
        let chg = std::mem::take(&mut self.pend);
        // the window shows two pictures in turn: this one also needs what changed for the other one last frame
        let mut d: Vec<IRect> = if self.full > 0 || self.mvp {
            self.full = self.full.saturating_sub(1);
            vec![(0, 0, w, h)]
        } else {
            let mut d: Vec<IRect> = self.chg.iter().flatten().copied().collect();
            d.extend(chg.iter().copied());
            d.extend(moved);
            d
        };
        // what changed in the frames the other pictures have not had yet
        self.chg.insert(0, chg);
        self.chg.truncate(crate::PICS - 1);
        d.retain(|r| r.2 > r.0 && r.3 > r.1);
        d
    }

    /// taken over by a new set-up of the canvas (new pictures in the window): the first frames are written whole
    pub(crate) fn renew(&mut self) {
        self.full = crate::PICS as u8;
        self.hist = [None; crate::PICS];
        self.chg.clear();
    }

    /// the wall's pixels inside r (what is under it, base, moving pattern, top, paths, technicians) written onto
    /// the frame (rows of fw pixels) with the wall at ax, ay
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn put(
        &self,
        r: IRect,
        under: &Pixmap,
        fd: &mut [u8],
        fw: i32,
        fh: i32,
        ax: i32,
        ay: i32,
        nt: usize,
    ) {
        // the part of r on the frame
        let (x0, x1) = (r.0.max(-ax).max(0), r.2.min(fw - ax).min(self.w as i32));
        let (y0, y1) = (r.1.max(-ay).max(0), r.3.min(fh - ay).min(self.h as i32));
        if x1 <= x0 || y1 <= y0 || (under.width(), under.height()) != (self.w, self.h) {
            return;
        }
        let ww = self.w as usize;
        let row = (fw * 4) as usize;
        let (ud, bd, td, ld) = (under.data(), self.base.data(), self.top.data(), &self.lit);
        let sp = self
            .spr
            .as_ref()
            .map(|(x0, y0, p)| (*x0, *y0, p.width() as i32, p.height() as i32, p.data()));
        let qd = self.q.as_ref().map(|q| q.data());
        let pd = self.paths.as_ref().map(|p| p.data());
        let (fr0, fr1) = ((ay + y0) as usize, (ay + y1) as usize);
        let (xa, xb) = (x0 as usize, x1 as usize);
        // over each pixel of d where p shows (alpha above 0)
        fn lay(d: &mut [u8], p: &[u8]) {
            for (px, s) in d.chunks_exact_mut(4).zip(p.chunks_exact(4)) {
                match s[3] {
                    0 => {}
                    255 => px.copy_from_slice(s),
                    _ => src_over(px, s, 255),
                }
            }
        }
        par::rows(&mut fd[fr0 * row..fr1 * row], row, nt, |b0, band| {
            for (k, dst) in band.chunks_exact_mut(row).enumerate() {
                let y = (fr0 + b0 + k) as i32 - ay;
                let o = y as usize * ww;
                let d = &mut dst[(ax as usize + xa) * 4..(ax as usize + xb) * 4];
                d.copy_from_slice(&ud[(o + xa) * 4..(o + xb) * 4]);
                lay(d, &bd[(o + xa) * 4..(o + xb) * 4]);
                if let Some(q) = qd {
                    let qr = &q[(o + xa) * 4..(o + xb) * 4];
                    for ((px, s), &a) in d
                        .chunks_exact_mut(4)
                        .zip(qr.chunks_exact(4))
                        .zip(&ld[o + xa..o + xb])
                    {
                        if a == 255 && s[3] == 255 {
                            px.copy_from_slice(s);
                        } else if a != 0 {
                            src_over(px, s, a as u32);
                        }
                    }
                }
                lay(d, &td[(o + xa) * 4..(o + xb) * 4]);
                if let Some(p) = pd {
                    lay(d, &p[(o + xa) * 4..(o + xb) * 4]);
                }
                if let Some((sx, sy, sw, sh, sd)) = sp {
                    let v = y - sy;
                    let (u0, u1) = (x0.max(sx), x1.min(sx + sw));
                    if v >= 0 && v < sh && u1 > u0 {
                        let so = (v * sw) as usize;
                        lay(
                            &mut d[(u0 - x0) as usize * 4..(u1 - x0) as usize * 4],
                            &sd[(so + (u0 - sx) as usize) * 4..(so + (u1 - sx) as usize) * 4],
                        );
                    }
                }
            }
        });
    }
}

/// the box of the pixels drawn (alpha above 0) in p
fn bbox(p: &Pixmap, nt: usize) -> Option<IRect> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let d = p.data();
    let band = h.div_ceil(nt.max(1)).max(1);
    let parts = par::map(h.div_ceil(band), nt, |k| {
        let (r0, r1) = (k * band, ((k + 1) * band).min(h));
        let mut b: Option<IRect> = None;
        for y in r0..r1 {
            let rowd = &d[y * w * 4..(y + 1) * w * 4];
            let Some(xa) = rowd.chunks_exact(4).position(|px| px[3] != 0) else {
                continue;
            };
            let xb = w - rowd
                .chunks_exact(4)
                .rev()
                .position(|px| px[3] != 0)
                .unwrap_or(0);
            b = union(b, Some((xa as i32, y as i32, xb as i32, y as i32 + 1)));
        }
        b
    });
    parts.into_iter().fold(None, union)
}
