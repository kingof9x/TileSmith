//! A wall's physical tiles ("pieces") and the totals built on them. Ported from pieces(), goneSet(), unitG(),
//! layPieces(), seqRC() and wst() in index.html: a plain grid minus removed tiles, or a layout of half and full tiles
//! on a half-tile grid for models that have a half version (HALF).
use crate::catalog::tables;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// the fields of a wall that the engineering code reads, as numbers and text
#[derive(Clone, Debug)]
pub struct W<'a> {
    pub m: &'a Map<String, Value>,
    pub cols: i64,
    pub rows: i64,
    pub tw: i64,
    pub th: i64,
    pub wmm: f64,
    pub hmm: f64,
    pub kg: f64,
    pub wmax: f64,
    pub preset: &'a str,
    pub dir: &'a str,
    pub corner: &'a str,
    pub bmode: &'a str,
}

fn n(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}
fn s<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

impl<'a> W<'a> {
    pub fn of(m: &'a Map<String, Value>) -> W<'a> {
        // JavaScript's |0 and Math.floor on the stored numbers
        let i = |k: &str| n(m, k) as i64;
        W {
            m,
            cols: i("cols"),
            rows: i("rows"),
            tw: i("tw"),
            th: i("th"),
            wmm: n(m, "wmm"),
            hmm: n(m, "hmm"),
            kg: n(m, "kg"),
            wmax: n(m, "wmax"),
            preset: s(m, "preset"),
            dir: s(m, "dir"),
            corner: s(m, "corner"),
            bmode: s(m, "bmode"),
        }
    }
    fn is_fly(&self) -> bool {
        self.bmode.starts_with("Flown")
    }
    fn is_roe(&self) -> bool {
        self.preset.starts_with("ROE ")
    }
    /// [half model name, 'h' (split top/bottom) or 'w' (split left/right)]
    fn half_of(&self) -> Option<(&'static str, char)> {
        let h = tables().get("HALF").get(self.preset)?.as_array()?;
        Some((h.first()?.as_str()?, h.get(1)?.as_str()?.chars().next()?))
    }
}

/// seqRC: the column and row of the k-th tile in build order, from the start corner and direction. Flown walls always
/// build row by row from the top.
pub fn seq_rc(w: &W, k: i64) -> (i64, i64) {
    let (cc, rr) = (w.cols, w.rows);
    let right = w.corner.to_lowercase().contains("right");
    if w.is_fly() {
        let r = k / cc;
        let mut c = k % cc;
        if right {
            c = cc - 1 - c;
        }
        return (c, r);
    }
    let (mut c, mut r) = if w.dir == "Vertical" {
        (k / rr, k % rr)
    } else {
        (k % cc, k / cc)
    };
    if right {
        c = cc - 1 - c;
    }
    if w.corner.to_lowercase().starts_with("bottom") {
        r = rr - 1 - r;
    }
    (c, r)
}

/// removed cells of the plain grid, as r*cols+c
pub fn gone_set(w: &W) -> HashSet<i64> {
    let mut g = HashSet::new();
    if let Some(a) = w.m.get("gone").and_then(|v| v.as_array()) {
        for q in a {
            let Some(q) = q.as_array() else { continue };
            let c = q.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
            let r = q.get(1).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
            if c >= 0 && r >= 0 && c < w.cols && r < w.rows {
                g.insert(r * w.cols + c);
            }
        }
    }
    g
}

/// the half-tile unit grid of a half-capable model
#[derive(Clone, Copy, Debug)]
pub struct UnitG {
    pub sp: char,
    pub ux: i64,
    pub uy: i64,
    pub uc: i64,
    pub ur: i64,
    pub uw: i64,
    pub uh: i64,
    pub full: (i64, i64),
    pub side: Option<(i64, i64)>,
}

pub fn unit_g(w: &W) -> Option<UnitG> {
    let (_, sp) = w.half_of()?;
    let v = sp == 'h';
    Some(UnitG {
        sp,
        ux: if v { 1 } else { 2 },
        uy: if v { 2 } else { 1 },
        uc: w.cols * if v { 1 } else { 2 },
        ur: w.rows * if v { 2 } else { 1 },
        uw: if v { w.tw } else { w.tw / 2 },
        uh: if v { w.th / 2 } else { w.th },
        full: if v { (1, 2) } else { (2, 1) },
        side: if w.is_roe() {
            Some(if v { (2, 1) } else { (1, 2) })
        } else {
            None
        },
    })
}

/// layOn: the wall uses a half-tile layout saved for this model's split direction
pub fn lay_on(w: &W) -> bool {
    let Some(g) = unit_g(w) else { return false };
    let Some(l) = w.m.get("lay").and_then(|v| v.as_object()) else {
        return false;
    };
    l.get("p").is_some_and(|p| p.is_array())
        && l.get("s")
            .and_then(|v| v.as_str())
            .and_then(|v| v.chars().next())
            == Some(g.sp)
        && l.get("s").and_then(|v| v.as_str()).map(|v| v.len()) == Some(1)
}

/// layPieces: the layout's pieces fitted to the current grid ([u, v, a, b] in units)
pub fn lay_pieces(w: &W, g: &UnitG) -> Vec<[i64; 4]> {
    let l = w.m.get("lay").and_then(|v| v.as_object()).unwrap();
    let mut occ = HashSet::new();
    let mut out = vec![];
    let ok = |a: i64, b: i64| (a == 1 && b == 1) || (a, b) == g.full || g.side == Some((a, b));
    let mut put = |u: i64, v: i64, a: i64, b: i64, occ: &mut HashSet<i64>| {
        if u < 0 || v < 0 || u + a > g.uc || v + b > g.ur {
            return;
        }
        for i in 0..a {
            for j in 0..b {
                if occ.contains(&((v + j) * g.uc + u + i)) {
                    return;
                }
            }
        }
        for i in 0..a {
            for j in 0..b {
                occ.insert((v + j) * g.uc + u + i);
            }
        }
        out.push([u, v, a, b]);
    };
    let iv = |q: &Vec<Value>, i: usize| q.get(i).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
    for q in l.get("p").and_then(|v| v.as_array()).into_iter().flatten() {
        let Some(q) = q.as_array() else { continue };
        let (u, v, a, b) = (iv(q, 0), iv(q, 1), iv(q, 2), iv(q, 3));
        if ok(a, b) {
            put(u, v, a, b, &mut occ);
        } else if a * b == 2 {
            for i in 0..a {
                for j in 0..b {
                    put(u + i, v + j, 1, 1, &mut occ);
                }
            }
        }
    }
    let gi = |k: &str| {
        l.get(k)
            .and_then(|v| v.as_f64())
            .map(|f| f as i64)
            .filter(|&x| x != 0)
    };
    let (oc, orr) = (gi("uc").unwrap_or(g.uc), gi("ur").unwrap_or(g.ur));
    for r in 0..w.rows {
        for c in 0..w.cols {
            let (u, v) = (c * g.ux, r * g.uy);
            if u + g.ux > oc || v + g.uy > orr {
                put(u, v, g.full.0, g.full.1, &mut occ);
            }
        }
    }
    out
}

/// one physical tile of a wall
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub key: String,
    /// place and size in wall pixels
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    /// grid cell
    pub c: i64,
    pub r: i64,
    /// on a half-tile layout: place [u, v] and size [a, b] in half-tile units (a plain grid: the cell, 1 x 1)
    pub u: i64,
    pub v: i64,
    pub a: i64,
    pub b2: i64,
    pub half: bool,
    pub rot: bool,
    pub side: &'static str,
    /// tile number shown on the canvas (T01...)
    pub id: usize,
    /// place in build order (0 = first)
    pub b: usize,
    pub kg: f64,
    pub watts: f64,
    pub m2: f64,
    pub mm: (f64, f64),
}

#[derive(Clone, Debug)]
pub struct Pieces {
    pub list: Vec<Piece>,
    pub lay: bool,
    pub g: Option<UnitG>,
    pub x0: i64,
    pub y0: i64,
    pub bw: i64,
    pub bh: i64,
    /// half tiles
    pub nh: usize,
    /// removed cells of a plain grid
    pub ng: usize,
    /// list index by tile key: "c,r" on a plain grid, "u,v" on a half-tile layout (also the wiring entry, see `El`)
    pub by: HashMap<(i64, i64), usize>,
    /// half-tile layouts: list index of the tile covering each unit (v * uc + u)
    pub um: HashMap<i64, usize>,
    /// list indexes in build order
    pub seq: Vec<usize>,
}

impl Pieces {
    /// pieceOf(): the tile of a wiring entry
    pub fn of(&self, e: (i64, i64)) -> Option<&Piece> {
        self.by.get(&e).map(|&i| &self.list[i])
    }
}

/// pieces(): the wall as a list of physical tiles
pub fn pieces(w: &W) -> Pieces {
    let g = unit_g(w);
    let lay = lay_on(w);
    let mut ord = HashMap::new();
    for i in 0..w.cols * w.rows {
        let (c, r) = seq_rc(w, i);
        ord.insert(r * w.cols + c, i);
    }
    let mut list = vec![];
    let mut o = vec![];
    if lay {
        let g = g.unwrap();
        let hq = w.half_of().and_then(|(h, _)| tables().model(h));
        for [u, v, a, b] in lay_pieces(w, &g) {
            let (c, r) = (u / g.ux, v / g.uy);
            let half = a * b == 1;
            let rot = !half && a != g.full.0;
            let side = if half {
                if g.sp == 'h' {
                    if v % 2 != 0 {
                        "bottom"
                    } else {
                        "top"
                    }
                } else if u % 2 != 0 {
                    "right"
                } else {
                    "left"
                }
            } else if rot {
                "on its side"
            } else {
                ""
            };
            let (kg, watts, m2, mm) = if half {
                match hq {
                    Some(q) => (q.kg, q.wmax, q.wmm * q.hmm / 1e6, (q.wmm, q.hmm)),
                    None => (
                        w.kg / 2.0,
                        w.wmax / 2.0,
                        w.wmm * w.hmm / 2e6,
                        if g.sp == 'h' {
                            (w.wmm, w.hmm / 2.0)
                        } else {
                            (w.wmm / 2.0, w.hmm)
                        },
                    ),
                }
            } else {
                (
                    w.kg,
                    w.wmax,
                    w.wmm * w.hmm / 1e6,
                    if rot { (w.hmm, w.wmm) } else { (w.wmm, w.hmm) },
                )
            };
            o.push(
                ord.get(&(r * w.cols + c)).copied().unwrap_or(0) * 4
                    + (v - r * g.uy) * 2
                    + (u - c * g.ux),
            );
            list.push(Piece {
                key: format!("{u},{v}"),
                x: u * g.uw,
                y: v * g.uh,
                w: a * g.uw,
                h: b * g.uh,
                c,
                r,
                u,
                v,
                a,
                b2: b,
                half,
                rot,
                side,
                id: 0,
                b: 0,
                kg,
                watts,
                m2,
                mm,
            });
        }
        // tile numbers run top to bottom, then left to right
        let mut idx: Vec<usize> = (0..list.len()).collect();
        idx.sort_by_key(|&i| (list[i].y, list[i].x));
        for (k, i) in idx.into_iter().enumerate() {
            list[i].id = k + 1;
        }
    } else {
        let gs = gone_set(w);
        for r in 0..w.rows {
            for c in 0..w.cols {
                let i = r * w.cols + c;
                if gs.contains(&i) {
                    continue;
                }
                o.push(ord.get(&i).copied().unwrap_or(0) * 4);
                list.push(Piece {
                    key: format!("{c},{r}"),
                    x: c * w.tw,
                    y: r * w.th,
                    w: w.tw,
                    h: w.th,
                    c,
                    r,
                    u: c,
                    v: r,
                    a: 1,
                    b2: 1,
                    half: false,
                    rot: false,
                    side: "",
                    id: (i + 1) as usize,
                    b: 0,
                    kg: w.kg,
                    watts: w.wmax,
                    m2: w.wmm * w.hmm / 1e6,
                    mm: (w.wmm, w.hmm),
                });
            }
        }
    }
    // build order (a stable sort, like Array.prototype.sort)
    let mut seq: Vec<usize> = (0..list.len()).collect();
    seq.sort_by_key(|&i| o[i]);
    for (k, &i) in seq.iter().enumerate() {
        list[i].b = k;
    }
    let by = list
        .iter()
        .enumerate()
        .map(|(i, p)| ((p.u, p.v), i))
        .collect();
    let mut um = HashMap::new();
    if let (true, Some(g)) = (lay, &g) {
        for (k, p) in list.iter().enumerate() {
            for i in 0..p.a {
                for j in 0..p.b2 {
                    um.insert((p.v + j) * g.uc + p.u + i, k);
                }
            }
        }
    }
    let (mut x0, mut y0, mut bw, mut bh) = (0, 0, w.cols * w.tw, w.rows * w.th);
    if lay && !list.is_empty() {
        x0 = list.iter().map(|p| p.x).min().unwrap();
        y0 = list.iter().map(|p| p.y).min().unwrap();
        bw = list.iter().map(|p| p.x + p.w).max().unwrap() - x0;
        bh = list.iter().map(|p| p.y + p.h).max().unwrap() - y0;
        for p in &mut list {
            p.x -= x0;
            p.y -= y0;
        }
    }
    let nh = list.iter().filter(|p| p.half).count();
    let ng = if lay { 0 } else { gone_set(w).len() };
    Pieces {
        list,
        lay,
        g,
        x0,
        y0,
        bw,
        bh,
        nh,
        ng,
        by,
        um,
        seq,
    }
}

/// wst(): a wall's totals
#[derive(Clone, Debug, PartialEq)]
pub struct Totals {
    /// tiles
    pub n: usize,
    pub nh: usize,
    pub ng: usize,
    /// wall size in pixels
    pub pw: i64,
    pub ph: i64,
    /// LED pixels
    pub px: i64,
    /// wall size in metres
    pub mw: f64,
    pub mh: f64,
    /// area m², weight kg, peak power kW
    pub area: f64,
    pub kg: f64,
    pub pk: f64,
}

pub fn totals(w: &W) -> Totals {
    let p = pieces(w);
    let (pw, ph) = if p.lay {
        (p.bw, p.bh)
    } else {
        (w.cols * w.tw, w.rows * w.th)
    };
    let mw = pw as f64 / w.tw as f64 * w.wmm / 1000.0;
    let mh = ph as f64 / w.th as f64 * w.hmm / 1000.0;
    let (mut px, mut a, mut kg, mut watts) = (0, 0.0, 0.0, 0.0);
    for q in &p.list {
        px += q.w * q.h;
        a += q.m2;
        kg += q.kg;
        watts += q.watts;
    }
    Totals {
        n: p.list.len(),
        nh: p.nh,
        ng: p.ng,
        pw,
        ph,
        px,
        mw,
        mh,
        area: a,
        kg,
        pk: watts / 1000.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;

    #[test]
    fn default_wall() {
        let p = Project::default();
        let t = totals(&W::of(p.wall()));
        assert_eq!((t.n, t.pw, t.ph, t.px), (24, 1152, 768, 884_736));
        assert!(
            (t.area - 6.0).abs() < 1e-9
                && (t.kg - 151.2).abs() < 1e-9
                && (t.pk - 2.88).abs() < 1e-9
        );
    }

    #[test]
    fn build_order() {
        let p = Project::default();
        let w = W::of(p.wall());
        assert_eq!(seq_rc(&w, 0), (0, 0));
        assert_eq!(seq_rc(&w, 7), (1, 1));
    }
}
