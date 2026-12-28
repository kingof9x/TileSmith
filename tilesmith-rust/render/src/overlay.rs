//! What render() in index.html draws over each wall's pattern: tile borders and corner marks, tile labels (ID, pixel
//! address, size), tile position markers, the position label and footer of the tile-shade patterns, and the data and
//! power paths with their badges.
use crate::text::{self, Align, Face};
use crate::{fill_rect, foot_fs, foot_pad, footer, rgb, shade_boxes};
use serde_json::{Map, Value};
use tilesmith_core::cable;
use tilesmith_core::eng::{Pieces, W};
use tilesmith_core::power::{ds_run_phase, Plan};
use tilesmith_core::wiring::{El, Port};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash,
    Transform,
};

/// data port colours (PC)
pub(crate) const PC: [&str; 8] = [
    "#ff4d4d", "#4dff88", "#4da6ff", "#ffd24d", "#d24dff", "#4dfff0", "#ff944d", "#b0ff4d",
];
// the layers drawn (layered export): bits of crate::L_*; everything by default
thread_local! {
    pub static LYR: std::cell::Cell<u8> = const { std::cell::Cell::new(0xff) };
}
fn lyr(b: u8) -> bool {
    LYR.with(|l| l.get() & b != 0)
}
// during the LED build: how many tiles of the wall are installed (the first ones in build order); only those are
// drawn. usize::MAX = all
thread_local! {
    pub static LIT: std::cell::Cell<usize> = const { std::cell::Cell::new(usize::MAX) };
}
fn lit_n() -> usize {
    LIT.with(|l| l.get())
}
// what borders_labels() draws: 1 the tiles' borders, labels and position markers, 2 the position label, 4 the footer;
// and only the tiles that meet this rectangle (x0, y0, x1, y1 in the wall's own pixels) when set. For drawing part of
// a wall again (the LED build, one tile at a time)
thread_local! {
    pub static PARTS: std::cell::Cell<u8> = const { std::cell::Cell::new(7) };
    pub static TILE_IN: std::cell::Cell<Option<(f64, f64, f64, f64)>> = const { std::cell::Cell::new(None) };
}
fn part(b: u8) -> bool {
    PARTS.with(|p| p.get() & b != 0)
}

/// power circuit colours (POWC)
pub(crate) const POWC: [&str; 6] = [
    "#ff9f1c", "#ffd166", "#06d6a0", "#4cc9f0", "#ef476f", "#c77dff",
];
/// phase colours (PHC)
pub(crate) const PHC: [&str; 3] = ["#ffffff", "#f59e0b", "#3b82f6"];
const RED: &str = "#ff3b3b";

fn rgba(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a).unwrap()
}

fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub(crate) fn fill(c: &mut Pixmap, pb: PathBuilder, col: Color) {
    if let Some(p) = pb.finish() {
        c.fill_path(
            &p,
            &paint(col),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

pub(crate) fn stroke(
    c: &mut Pixmap,
    pb: PathBuilder,
    width: f64,
    col: Color,
    dash: &[f64],
    round: bool,
) {
    let Some(p) = pb.finish() else { return };
    let mut st = Stroke {
        width: width as f32,
        ..Default::default()
    };
    if round {
        st.line_cap = LineCap::Round;
        st.line_join = LineJoin::Round;
    }
    if !dash.is_empty() {
        st.dash = StrokeDash::new(dash.iter().map(|&d| d as f32).collect(), 0.0);
    }
    c.stroke_path(&p, &paint(col), &st, Transform::identity(), None);
}

fn stroke_rect(c: &mut Pixmap, x: f64, y: f64, w: f64, h: f64, width: f64, col: Color) {
    if let Some(r) = Rect::from_xywh(x as f32, y as f32, w as f32, h as f32) {
        let mut pb = PathBuilder::new();
        pb.push_rect(r);
        stroke(c, pb, width, col, &[], false);
    }
}

/// roundRect(x, y, w, h, r) like the canvas: the radius shrinks to fit
pub(crate) fn round_rect(pb: &mut PathBuilder, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0) as f32;
    let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
    let k = r * 0.552_284_8;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
}

fn sv<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn on(m: &Map<String, Value>, k: &str) -> bool {
    m.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn is_shade(p: &str) -> bool {
    matches!(p, "tileshade" | "tileshade-clean" | "tileshade-cycle")
}

/// a number as JavaScript prints it (500, 337.5)
fn js(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// posLabel(): the tile-shade patterns' position label on the top-left corner of the wall's first tile
struct PosLabel {
    p: usize,
    t: String,
    f: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// the position label's tile (its place in build order) and box (x, y, w, h in the wall's pixels)
pub(crate) fn pos_box(m: &Map<String, Value>, pc: &Pieces) -> Option<(usize, f64, f64, f64, f64)> {
    pos_label(m, pc).map(|p| (pc.list[p.p].b, p.x, p.y, p.w, p.h))
}

/// does borders_labels() draw the footer over the tiles (a tile-shade pattern that does not scroll)
pub(crate) fn has_footer(m: &Map<String, Value>, scrolling: bool) -> bool {
    is_shade(sv(m, "pat")) && !scrolling
}

fn pos_label(m: &Map<String, Value>, pc: &Pieces) -> Option<PosLabel> {
    let pat = sv(m, "pat");
    if !is_shade(pat) || pat == "tileshade-clean" || pc.list.is_empty() {
        return None;
    }
    let (i, p) = pc.list.iter().enumerate().reduce(|a, q| {
        if q.1.y < a.1.y || (q.1.y == a.1.y && q.1.x < a.1.x) {
            q
        } else {
            a
        }
    })?;
    let f = 12f64.max((pc.bh as f64 / 22.0).min(pc.bw as f64 / 30.0)) * 0.8;
    // a wall drawn in its own picture during the LED build keeps its real place in lox, loy
    let (ox, oy) = match (m.get("lox"), m.get("loy")) {
        (Some(_), Some(_)) => (nf(m, "lox"), nf(m, "loy")),
        _ => (nf(m, "ox"), nf(m, "oy")),
    };
    let t = format!("X {},Y {}", ox as i64 + p.x, oy as i64 + p.y);
    let tw = text::width(&t, f) + f * 0.5;
    Some(PosLabel {
        p: i,
        t,
        f,
        x: p.x as f64 + 4.0,
        y: p.y as f64 + 4.0,
        w: tw.min(p.w as f64 - 8.0),
        h: f * 1.2,
    })
}

/// tposSize(): the tile position marker (up arrow and row from the bottom, right arrow and column)
struct TposZ {
    f: f64,
    w1: f64,
    w: f64,
    h: f64,
}

fn tpos_size(tw: f64, th: f64, row: i64, col: i64) -> TposZ {
    let f = 8f64.max(tw.min(th) * 0.11);
    let w1 = text::width_in(Face::Bold, &row.to_string(), f);
    let w2 = text::width_in(Face::Bold, &col.to_string(), f);
    TposZ {
        f,
        w1,
        w: f * (0.35 * 2.0 + 0.75 + 0.22 + 0.6 + 0.75 + 0.22) + w1 + w2,
        h: f * 1.35,
    }
}

/// tposTop(): the marker's top (tile-local) clear of the tile labels, the wall's text boxes and the footer band
#[allow(clippy::too_many_arguments)]
fn tpos_top(
    tx: f64,
    ty: f64,
    tw: f64,
    th: f64,
    z: &TposZ,
    lab: Option<(f64, f64)>,
    boxes: &[(f64, f64, f64, f64)],
    foot: f64,
    bottom: bool,
) -> f64 {
    let m = 4f64.max(th * 0.04);
    let gap = th * 0.03;
    let px = 4f64.max(tw * 0.06);
    let c1 = th - foot - gap - z.h;
    let t0 = m.max(c1.min(th - m - z.h));
    let hit = |t: f64| {
        if t < m - 0.01 || t + z.h > th - m + 0.01 {
            return true;
        }
        if let Some(l) = lab {
            if t < l.1 + gap * 0.5 && t + z.h > l.0 - gap * 0.5 {
                return true;
            }
        }
        if bottom && t + z.h > th - foot {
            return true;
        }
        let (ax, ay) = (tx + px, ty + t);
        boxes
            .iter()
            .any(|b| ax < b.0 + b.2 && ax + z.w > b.0 && ay < b.1 + b.3 && ay + z.h > b.1)
    };
    if !hit(t0) {
        return t0;
    }
    let mut d = 1.0;
    while d < th {
        for t in [t0 - d, t0 + d] {
            if t >= m && t + z.h <= th - m && !hit(t) {
                return t;
            }
        }
        d += 1.0;
    }
    t0
}

/// tposDraw(): the tile position marker in the lower left of a tile
#[allow(clippy::too_many_arguments)]
fn tpos_draw(c: &mut Pixmap, x: f64, y: f64, tw: f64, row: i64, col: i64, top: f64, z: &TposZ) {
    let f = z.f;
    let (pad, aw, g, sp) = (f * 0.35, f * 0.75, f * 0.22, f * 0.6);
    let px = x + 4f64.max(tw * 0.06);
    let py = y + top;
    let cy = py + z.h / 2.0;
    let hd = aw * 0.4;
    let mut cx = px + pad;
    let mut pb = PathBuilder::new();
    round_rect(&mut pb, px, py, z.w, z.h, z.h * 0.3);
    fill(c, pb, rgba(0, 0, 0, 0.65));
    let lw = 1.2f64.max(f * 0.13);
    let (ax, ah) = (cx + aw / 2.0, f * 0.85);
    let mut pb = PathBuilder::new();
    pb.move_to(ax as f32, (cy + ah / 2.0) as f32);
    pb.line_to(ax as f32, (cy - ah / 2.0) as f32);
    pb.move_to((ax - hd) as f32, (cy - ah / 2.0 + hd) as f32);
    pb.line_to(ax as f32, (cy - ah / 2.0) as f32);
    pb.line_to((ax + hd) as f32, (cy - ah / 2.0 + hd) as f32);
    stroke(c, pb, lw, Color::WHITE, &[], true);
    cx += aw + g;
    text::draw_in(
        c,
        Face::Bold,
        &row.to_string(),
        cx,
        cy + f * 0.05,
        f,
        Color::WHITE,
        Align::Left,
        None,
    );
    cx += z.w1 + sp;
    let mut pb = PathBuilder::new();
    pb.move_to(cx as f32, cy as f32);
    pb.line_to((cx + aw) as f32, cy as f32);
    pb.move_to((cx + aw - hd) as f32, (cy - hd) as f32);
    pb.line_to((cx + aw) as f32, cy as f32);
    pb.line_to((cx + aw - hd) as f32, (cy + hd) as f32);
    stroke(c, pb, lw, Color::WHITE, &[], true);
    cx += aw + g;
    text::draw_in(
        c,
        Face::Bold,
        &col.to_string(),
        cx,
        cy + f * 0.05,
        f,
        Color::WHITE,
        Align::Left,
        None,
    );
}

/// group A of a wall: tile borders and corner marks, labels, position markers, position label and the shade footer
#[allow(clippy::too_many_arguments)]
pub fn borders_labels(
    c: &mut Pixmap,
    s: &Map<String, Value>,
    m: &Map<String, Value>,
    pc: &Pieces,
    wi: usize,
    multi: bool,
    mask: &tiny_skia::Mask,
    scrolling: bool,
) {
    let w = W::of(m);
    let (ox, oy) = (nf(m, "ox"), nf(m, "oy"));
    let (ww, wh) = (pc.bw as f64, pc.bh as f64);
    let pat = sv(m, "pat");
    let pl = pos_label(m, pc);
    let cid = pat == "cabinet IDs";
    let (ids, addr, mm) = (on(s, "ids"), on(s, "addr"), on(s, "mm"));
    let tp = if on(s, "tpos") && !cid {
        let nl = ids as usize + addr as usize + mm as usize;
        let sh = is_shade(pat);
        let mut boxes: Vec<(f64, f64, f64, f64)> = if sh && pat != "tileshade-clean" {
            shade_boxes(m, ww, wh)
                .into_iter()
                .map(|b| (b.x, b.y, b.w, b.h))
                .collect()
        } else {
            vec![]
        };
        if let Some(p) = &pl {
            boxes.push((p.x, p.y, p.w, p.h));
        }
        let foot = if sh {
            foot_fs(m, wh) * 1.2 + foot_pad(m, wh) + 2.0
        } else {
            0.0
        };
        Some((nl, boxes, foot))
    } else {
        None
    };
    let bc = rgb(match sv(s, "bc") {
        "" => "#22d3ee",
        v => v,
    });
    let bt = nf(s, "bt");
    let cnt = lit_n();
    let tin = TILE_IN.with(|t| t.get());
    let meets = |r: &tilesmith_core::eng::Piece| {
        tin.is_none_or(|(x0, y0, x1, y1)| {
            let (x, y) = (r.x as f64, r.y as f64);
            x < x1 && x + r.w as f64 > x0 && y < y1 && y + r.h as f64 > y0
        })
    };
    for r in pc.list.iter().filter(|r| r.b < cnt && part(1) && meets(r)) {
        let (x, y, tw, th) = (ox + r.x as f64, oy + r.y as f64, r.w as f64, r.h as f64);
        let fs = 8f64.max((tw / 9.0).min(th / 7.0));
        let pn = 4f64.max(bt * 2.0);
        if lyr(crate::L_GRID) {
            stroke_rect(c, x + bt / 2.0, y + bt / 2.0, tw - bt, th - bt, bt, bc);
            stroke_rect(
                c,
                x + bt + 0.5,
                y + bt + 0.5,
                tw - 2.0 * bt - 1.0,
                th - 2.0 * bt - 1.0,
                1.0,
                rgba(255, 255, 255, 0.25),
            );
            for (qx, qy) in [
                (x, y),
                (x + tw - pn, y),
                (x, y + th - pn),
                (x + tw - pn, y + th - pn),
            ] {
                fill_rect(c, qx, qy, pn, pn, bc, Transform::identity());
            }
        }
        if !lyr(crate::L_LAB) {
            continue;
        }
        if (ids || addr || mm) && !cid {
            let lab = |c: &mut Pixmap, t: &str, dy: f64, col: Color| {
                let lw = text::width_in(Face::Bold, t, fs) + 8.0;
                fill_rect(
                    c,
                    x + tw / 2.0 - lw / 2.0,
                    y + th / 2.0 + dy - fs / 2.0,
                    lw,
                    fs,
                    rgba(0, 0, 0, 0.65),
                    Transform::identity(),
                );
                text::draw_in(
                    c,
                    Face::Bold,
                    t,
                    x + tw / 2.0,
                    y + th / 2.0 + dy,
                    fs,
                    col,
                    Align::Center,
                    None,
                );
            };
            let mut dy = -fs * 1.1;
            if ids {
                let t = format!(
                    "{}T{:02} [C{}:R{}]{}",
                    if multi {
                        format!("W{} ", wi + 1)
                    } else {
                        String::new()
                    },
                    r.id,
                    r.c + 1,
                    r.r + 1,
                    if r.half { " ½" } else { "" }
                );
                lab(c, &t, dy, Color::WHITE);
                dy += fs * 1.1;
            }
            if addr {
                lab(
                    c,
                    &format!("X: {}-{}, Y: {}-{}", r.x, r.x + r.w, r.y, r.y + r.h),
                    dy,
                    rgb("#ffe066"),
                );
                dy += fs * 1.1;
            }
            if mm {
                lab(
                    c,
                    &format!("{}×{}mm", js(r.mm.0), js(r.mm.1)),
                    dy,
                    rgb("#9fe"),
                );
            }
        }
        if let Some((nl, boxes, foot)) = &tp {
            let lab = if *nl > 0 {
                Some((
                    th / 2.0 - 1.1 * fs - fs / 2.0,
                    th / 2.0 - 1.1 * fs + 1.1 * fs * (*nl as f64 - 1.0) + fs / 2.0,
                ))
            } else {
                None
            };
            let (row, col) = (w.rows - r.r, r.c + 1);
            let z = tpos_size(tw, th, row, col);
            let top = tpos_top(
                r.x as f64,
                r.y as f64,
                tw,
                th,
                &z,
                lab,
                boxes,
                *foot,
                r.y as f64 + th >= wh - 0.5,
            );
            tpos_draw(c, x, y, tw, row, col, top, &z);
        }
    }
    if !lyr(crate::L_LAB) {
        return;
    }
    if let Some(p) = pl.as_ref().filter(|p| pc.list[p.p].b < cnt && part(2)) {
        fill_rect(
            c,
            ox + p.x,
            oy + p.y,
            p.w,
            p.h,
            rgba(0, 0, 0, 0.62),
            Transform::identity(),
        );
        text::draw_max(
            c,
            Face::Sans,
            &p.t,
            ox + p.x + p.f * 0.25,
            oy + p.y + p.h / 2.0,
            p.f,
            Color::WHITE,
            Align::Left,
            None,
            Some(p.w - p.f * 0.4),
        );
    }
    // the footer again over the tile borders, clipped to the tiles
    if is_shade(pat) && !scrolling && cnt > 0 && part(4) {
        if let Some(mut q) = Pixmap::new(pc.bw.max(1) as u32, pc.bh.max(1) as u32) {
            let name = sv(m, "name");
            footer(
                &mut q,
                m,
                if name.is_empty() { "LED Wall" } else { name },
                ww,
                wh,
            );
            q.apply_mask(mask);
            c.draw_pixmap(
                ox as i32,
                oy as i32,
                q.as_ref(),
                &tiny_skia::PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
}

/// lightning bolt h tall, centred on x, y (bolt)
fn bolt(c: &mut Pixmap, x: f64, y: f64, h: f64, col: Color) {
    let s = h / 10.0;
    let mut pb = PathBuilder::new();
    let pts = [
        (1.6, -5.0),
        (-3.2, 1.0),
        (-0.2, 1.0),
        (-1.6, 5.0),
        (3.2, -1.2),
        (0.2, -1.2),
    ];
    for (i, (a, b)) in pts.iter().enumerate() {
        let (px, py) = ((x + a * s) as f32, (y + b * s) as f32);
        if i == 0 {
            pb.move_to(px, py)
        } else {
            pb.line_to(px, py)
        }
    }
    pb.close();
    fill(c, pb, col);
}

/// cabTag(): the home-run length under a run's start badge
fn cab_tag(c: &mut Pixmap, x: f64, y: f64, t: &str, col: Color, f: f64) {
    let tw = text::width_in(Face::Bold, t, f) + f * 0.6;
    let mut pb = PathBuilder::new();
    round_rect(&mut pb, x - tw / 2.0, y - f * 0.65, tw, f * 1.3, f * 0.3);
    fill(c, pb, rgba(0, 0, 0, 0.72));
    text::draw_in(
        c,
        Face::Bold,
        t,
        x,
        y + f * 0.05,
        f,
        col,
        Align::Center,
        None,
    );
}

/// group B of a wall: the data paths (a line per port through its tiles, arrows, P and R badges) and the power paths
/// (a dashed line per circuit, a numbered badge with a bolt at the feed end, a square at the last tile)
#[allow(clippy::too_many_arguments)]
pub fn paths(
    c: &mut Pixmap,
    s: &Map<String, Value>,
    m: &Map<String, Value>,
    pc: &Pieces,
    ports: &[Port],
    pplan: Option<&Plan>,
    wi: usize,
    cc: usize,
) {
    let (ox, oy) = (nf(m, "ox"), nf(m, "oy"));
    let w = W::of(m);
    let (tw, th) = (w.tw as f64, w.th as f64);
    let circs = pplan
        .and_then(|p| p.walls.get(wi))
        .map(|v| v.as_slice())
        .unwrap_or(&[]);
    let both = !ports.is_empty() && !circs.is_empty();
    let cnt = lit_n();
    let cc_ = |e: El| {
        pc.of(e).filter(|p| p.b < cnt).map(|p| {
            (
                ox + p.x as f64 + p.w as f64 / 2.0,
                oy + p.y as f64 + p.h as f64 / 2.0,
                p.w as f64,
                p.h as f64,
            )
        })
    };
    let dp = |e: El| cc_(e).map(|(x, y, w, _)| (x - if both { w * 0.2 } else { 0.0 }, y));
    let pp = |e: El| {
        cc_(e).map(|(x, y, w, h)| {
            if both {
                (x + w * 0.2, y + h * 0.2)
            } else {
                (x, y)
            }
        })
    };
    let mn = tw.min(th);
    let cab = cable::cab_on(s);
    let fib = if cab {
        cable::c_fib(s, m, ports)
    } else {
        cable::Fib {
            far: 0.0,
            by: false,
            fib: false,
        }
    };
    // data paths
    let r0 = 7f64.max(mn / 7.0);
    let lw = 2f64.max(mn / 30.0);
    for pt in ports.iter().filter(|_| lyr(crate::L_DATA)) {
        let col = rgb(if pt.over {
            RED
        } else {
            PC[(pt.p - 1) % PC.len()]
        });
        let t = &pt.tiles;
        for k in 1..t.len() {
            let (Some((px, py)), Some((x, y))) = (dp(t[k - 1]), dp(t[k])) else {
                continue;
            };
            let mut pb = PathBuilder::new();
            pb.move_to(px as f32, py as f32);
            pb.line_to(x as f32, y as f32);
            stroke(
                c,
                pb,
                lw,
                col,
                if pt.over { &[10.0, 6.0] } else { &[] },
                false,
            );
            let a = (y - py).atan2(x - px);
            let (mx, my) = ((x + px) / 2.0, (y + py) / 2.0);
            let q = 6f64.max(mn / 9.0);
            let mut pb = PathBuilder::new();
            pb.move_to((mx + a.cos() * q) as f32, (my + a.sin() * q) as f32);
            pb.line_to(
                (mx + (a + 2.5).cos() * q) as f32,
                (my + (a + 2.5).sin() * q) as f32,
            );
            pb.line_to(
                (mx + (a - 2.5).cos() * q) as f32,
                (my + (a - 2.5).sin() * q) as f32,
            );
            fill(c, pb, col);
        }
        let badge = |c: &mut Pixmap, e: El, lab: &str, ret: bool, dx: f64| {
            let Some((x0, y)) = dp(e) else { return };
            let x = x0 + dx;
            let mut pb = PathBuilder::new();
            if ret {
                round_rect(&mut pb, x - r0, y - r0, 2.0 * r0, 2.0 * r0, r0 * 0.3);
            } else {
                pb.push_circle(x as f32, y as f32, r0 as f32);
            }
            let path = pb.clone();
            fill(c, pb, if ret { rgb("#111") } else { col });
            if ret {
                stroke(c, path, 2f64.max(r0 / 5.0), col, &[], false);
            }
            text::draw_max(
                c,
                Face::Bold,
                lab,
                x,
                y + r0 * 0.05,
                r0 * 0.95,
                if ret { col } else { Color::BLACK },
                Align::Center,
                None,
                Some(r0 * 1.8),
            );
        };
        if let (Some(&a), Some(&b)) = (t.first(), t.last()) {
            let d = if t.len() == 1 { r0 * 1.15 } else { 0.0 };
            badge(c, a, &format!("P{}", pt.p), false, -d);
            badge(c, b, &format!("R{}", pt.p), true, d);
            // the home-run length under the start badge
            if cab {
                if let Some((x, y)) = dp(a) {
                    let m_ = if fib.fib {
                        cable::c_tail_m(s, m, a)
                    } else {
                        cable::c_run_m(s, m, a, false)
                    };
                    cab_tag(
                        c,
                        x - d,
                        y + r0 * 1.25,
                        &cable::c_fmt(s, cable::c_to_u(s, m_)),
                        col,
                        r0 * 0.8,
                    );
                }
            }
        }
    }
    // power paths
    let Some(plan) = pplan else { return };
    if !lyr(crate::L_POW) {
        return;
    }
    let r1 = 7f64.max(mn / 8.0);
    let lw2 = 2f64.max(mn / 36.0);
    for ci in circs {
        let ph = if on(s, "phaseView") {
            ds_run_phase(s, plan, cc, ci.k)
        } else {
            None
        };
        let col = rgb(if ci.over {
            RED
        } else if let Some(p) = &ph {
            PHC[p[0]]
        } else if both {
            "#ffffff"
        } else {
            POWC[((ci.k - 1).rem_euclid(6)) as usize]
        });
        let t = &ci.tiles;
        let seg = |c: &mut Pixmap, dash: &[f64], lw: f64, st: Color| {
            for j in 1..t.len() {
                let (Some((x1, y1)), Some((x2, y2))) = (pp(t[j - 1]), pp(t[j])) else {
                    continue;
                };
                let mut pb = PathBuilder::new();
                pb.move_to(x1 as f32, y1 as f32);
                pb.line_to(x2 as f32, y2 as f32);
                stroke(c, pb, lw, st, dash, true);
            }
        };
        if both {
            seg(c, &[], lw2 * 2.4, Color::BLACK);
        }
        seg(c, &[lw2 * 3.0, lw2 * 2.0], lw2, col);
        if t.len() > 1 {
            if let Some((x, y)) = t.last().and_then(|&e| pp(e)) {
                if both {
                    fill_rect(
                        c,
                        x - r1 * 0.5,
                        y - r1 * 0.5,
                        r1,
                        r1,
                        Color::BLACK,
                        Transform::identity(),
                    );
                }
                fill_rect(
                    c,
                    x - r1 * 0.35,
                    y - r1 * 0.35,
                    r1 * 0.7,
                    r1 * 0.7,
                    col,
                    Transform::identity(),
                );
            }
        }
        if let Some((x, y)) = t.first().and_then(|&e| pp(e)) {
            let lab = match &ph {
                Some(p) => format!(
                    "{} {}",
                    plan.c_label(ci.k),
                    p.iter().map(|&i| ["A", "B", "C"][i]).collect::<String>()
                ),
                None => format!(
                    "{}{}",
                    ci.k,
                    if ci.share > 0 {
                        &"abc"[ci.sidx..ci.sidx + 1]
                    } else {
                        ""
                    }
                ),
            };
            let (pad, bw_, gap) = (r1 * 0.35, r1 * 0.7, r1 * 0.12);
            let tw_ = text::width_in(Face::Bold, &lab, r1 * 0.95);
            let bw = pad * 2.0 + bw_ + gap + tw_;
            let x0 = x - bw / 2.0;
            let mut pb = PathBuilder::new();
            round_rect(&mut pb, x0, y - r1 * 0.75, bw, r1 * 1.5, r1 * 0.35);
            let path = pb.clone();
            fill(c, pb, rgb("#111"));
            stroke(c, path, 2f64.max(r1 / 5.0), col, &[], false);
            bolt(c, x0 + pad + bw_ / 2.0, y, r1 * 1.05, col);
            text::draw_in(
                c,
                Face::Bold,
                &lab,
                x0 + pad + bw_ + gap,
                y + r1 * 0.05,
                r1 * 0.95,
                col,
                Align::Left,
                None,
            );
            if cab {
                let m_ = cable::c_run_m(s, m, ci.tiles[0], true);
                cab_tag(
                    c,
                    x,
                    y + r1 * 1.45,
                    &cable::c_fmt(s, cable::c_to_u(s, m_)),
                    col,
                    r1 * 0.75,
                );
            }
        }
    }
}
