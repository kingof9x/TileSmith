//! Data wiring: which tiles each processor output port drives, in cable order. Ported from autoChains(),
//! blockGrid(), powGrid(), manChains(), layChains(), wallChains(), keepTiles() and portPlan() in index.html.
//! The same rules serve power circuits (power.rs), with `pw` set.
use crate::catalog::tables;
use crate::eng::{gone_set, lay_on, pieces, Pieces, W};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// a wiring entry: the cell (c, r) on a plain grid, or the tile's unit place (u, v) on a half-tile layout
pub type El = (i64, i64);

/// wiring preferences (WFILL); power uses the same order (PFILL)
pub const WFILL: [&str; 5] = [
    "Fewest ports",
    "Whole rows or columns",
    "One continuous path",
    "Horizontal",
    "Vertical",
];

/// one processor output port
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// port number, counted across all walls of the canvas (P1, P2...)
    pub p: usize,
    pub tiles: Vec<El>,
    pub px: i64,
    /// the wall has half tiles, so the port is checked by pixels, not by tile count
    pub half: bool,
    /// more than the port can drive
    pub over: bool,
}

fn sn<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

fn nf(m: &Map<String, Value>, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

/// procOn(): a processor is chosen
pub fn proc_on(s: &Map<String, Value>) -> bool {
    let p = tables().get("PROC");
    p.get(sn(s, "proc")).is_some_and(|v| !v.is_null())
}

/// tpp(): whole tiles one port can drive (0 without a processor)
pub fn tpp(s: &Map<String, Value>, w: &W) -> i64 {
    let ppx = nf(s, "ppx");
    if proc_on(s) && ppx > 0.0 {
        (ppx / (w.tw * w.th).max(1) as f64).floor() as i64
    } else {
        0
    }
}

/// path through a block in local coordinates [along the line, line number]
pub fn block_path(len: i64, nl: i64, snake: bool) -> Vec<(i64, i64)> {
    let mut o = Vec::with_capacity((len * nl).max(0) as usize);
    for l in 0..nl {
        for k in 0..len {
            o.push((if snake && l % 2 != 0 { len - 1 - k } else { k }, l));
        }
    }
    o
}

/// split n into `parts` near-equal runs: [(start, length), ...]
pub fn split_n(n: i64, parts: i64) -> Vec<(i64, i64)> {
    let mut o = vec![];
    let mut a = 0;
    for i in 0..parts {
        let s = n / parts + if i < n % parts { 1 } else { 0 };
        o.push((a, s));
        a += s;
    }
    o
}

fn less(s: &[f64], g: &[f64], eps: f64) -> bool {
    for (a, b) in s.iter().zip(g) {
        if (a - b).abs() > eps {
            return a < b;
        }
    }
    false
}

/// blockGrid(): Fewest ports / Whole rows: how many blocks along (nx) and across (ny) the lines; fewest ports first,
/// then (snake) at least 2 lines per block, then longest lines
fn block_grid(l: i64, nl: i64, t: i64, fill: &str, sn: bool) -> (i64, i64) {
    let mut g: Option<(i64, i64, [f64; 4])> = None;
    for nx in 1..=l {
        let bl = (l + nx - 1) / nx;
        if bl > t {
            continue;
        }
        if fill == WFILL[1] && nx != (l + l.min(t) - 1) / l.min(t) {
            continue;
        }
        let per = nl.min(t / bl).max(1);
        let ny = (nl + per - 1) / per;
        let s = [
            if nx > 1 && l <= t { 1.0 } else { 0.0 },
            (nx * ny) as f64,
            if sn && (nl + ny - 1) / ny.max(1) < 2 {
                1.0
            } else {
                0.0
            },
            nx as f64,
        ];
        if g.as_ref().is_none_or(|g| less(&s, &g.2, 0.0)) {
            g = Some((nx, ny, s));
        }
    }
    g.map(|g| (g.0, g.1)).unwrap_or((l.max(1), nl.max(1)))
}

/// powGrid(): power, Fewest circuits: equal blocks of at most t tiles, fewest blocks, evenly loaded
fn pow_grid(l: i64, nl: i64, t: i64) -> Option<(i64, i64)> {
    let mut g: Option<(i64, i64, [f64; 3])> = None;
    for nx in 1..=l {
        let bl = (l + nx - 1) / nx;
        if bl > t {
            continue;
        }
        for ny in 1..=nl {
            let bn = (nl + ny - 1) / ny;
            if bl * bn > t || (nx > 1 && l <= t && bl < bn) {
                continue;
            }
            let mx = (bl * bn) as f64;
            let mn = ((l / nx) * (nl / ny)) as f64;
            let s = [
                (nx * ny) as f64 + (mx - mn) / mx,
                if nx > 1 { 1.0 } else { 0.0 },
                nx as f64,
            ];
            if g.as_ref().is_none_or(|g| less(&s, &g.2, 1e-9)) {
                g = Some((nx, ny, s));
            }
        }
    }
    g.map(|g| (g.0, g.1))
}

/// the settings autoChains() reads from a wall: grid size and the pattern
#[derive(Clone, Copy)]
pub struct Pat<'a> {
    pub cols: i64,
    pub rows: i64,
    pub mode: &'a str,
    pub corner: &'a str,
    pub dir: &'a str,
    pub fill: &'a str,
    /// power circuits (Fewest circuits uses powGrid)
    pub pw: bool,
}

/// autoChains(): automatic chains for the Snake / Linear patterns with the five wiring preferences, t tiles each at most
pub fn auto_chains(w: Pat, t: i64) -> Vec<Vec<El>> {
    let (c_, r_) = (w.cols, w.rows);
    let v = w.dir == "Vertical";
    let rt = w.corner.to_ascii_lowercase().contains("right");
    let bt = w.corner.to_ascii_lowercase().starts_with("bottom");
    let sn = w.mode == "Snake";
    let (l, nl) = if v { (r_, c_) } else { (c_, r_) };
    let fill = if WFILL.contains(&w.fill) {
        w.fill
    } else {
        WFILL[0]
    };
    let at = |a: i64, b: i64| {
        let (mut c, mut r) = if v { (b, a) } else { (a, b) };
        if rt {
            c = c_ - 1 - c;
        }
        if bt {
            r = r_ - 1 - r;
        }
        (c, r)
    };
    let t = t.max(1);
    let mut out = vec![];
    if fill == WFILL[2] {
        let all: Vec<El> = block_path(l, nl, sn)
            .into_iter()
            .map(|(a, b)| at(a, b))
            .collect();
        for ch in all.chunks(t as usize) {
            out.push(ch.to_vec());
        }
        return out;
    }
    let band = if fill == WFILL[3] {
        'h'
    } else if fill == WFILL[4] {
        'v'
    } else {
        ' '
    };
    // bands that cross the pattern's lines span every line and hold as many tiles along them as fit
    if band != ' ' && (band == 'h') == v {
        let ny = (nl + nl.min(t) - 1) / nl.min(t).max(1);
        let ba = (nl + ny - 1) / ny.max(1);
        let per = l.min((t / ba.max(1)).max(1));
        let nx = (l + per - 1) / per;
        for (a0, na) in split_n(l, nx) {
            for (b0, nb) in split_n(nl, ny) {
                out.push(
                    block_path(na, nb, sn)
                        .into_iter()
                        .map(|(a, b)| at(a0 + a, b0 + b))
                        .collect(),
                );
            }
        }
        return out;
    }
    let pg = if w.pw && fill == WFILL[0] && band == ' ' {
        pow_grid(l, nl, t)
    } else {
        None
    };
    let (nx, ny) =
        pg.unwrap_or_else(|| block_grid(l, nl, t, if band != ' ' { WFILL[1] } else { fill }, sn));
    for (b0, nb) in split_n(nl, ny) {
        for (a0, na) in split_n(l, nx) {
            out.push(
                block_path(na, nb, sn)
                    .into_iter()
                    .map(|(a, b)| at(a0 + a, b0 + b))
                    .collect(),
            );
        }
    }
    out
}

/// an entry of a hand-drawn path: [c, r] on a plain grid, "u,v" on a half-tile layout
fn el_of(v: &Value, lay: bool) -> Option<El> {
    match v {
        Value::Array(a) if !lay => Some((a.first()?.as_f64()? as i64, a.get(1)?.as_f64()? as i64)),
        Value::String(s) if lay => {
            let (a, b) = s.split_once(',')?;
            Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
        }
        _ => None,
    }
}

/// manChains(): the wall's hand-drawn data (wman) or power (pman) paths, cleaned: entries of the wrong kind for the
/// layout, tiles that no longer exist and tiles listed twice are dropped
pub fn man_chains(m: &Map<String, Value>, pc: &Pieces, key: &str) -> Vec<Vec<El>> {
    let mut seen = HashSet::new();
    let Some(a) = m.get(key).and_then(|v| v.as_array()) else {
        return vec![];
    };
    a.iter()
        .map(|ch| {
            ch.as_array()
                .map(|ch| {
                    ch.iter()
                        .filter_map(|e| el_of(e, pc.lay))
                        .filter(|e| pc.by.contains_key(e) && seen.insert(*e))
                        .collect()
                })
                .unwrap_or_default()
        })
        .collect()
}

/// layChains(): half-tile layouts: one path over the unit grid in the chosen pattern, tiles in the order the path
/// reaches them, cut wherever the next tile would overload the port or circuit
pub fn lay_chains(
    pc: &Pieces,
    mode: &str,
    corner: &str,
    dir: &str,
    fits: &dyn Fn(&[usize]) -> bool,
) -> Vec<Vec<El>> {
    let Some(g) = &pc.g else { return vec![] };
    let p = Pat {
        cols: g.uc,
        rows: g.ur,
        mode,
        corner,
        dir,
        fill: WFILL[2],
        pw: false,
    };
    let path = auto_chains(p, g.uc * g.ur)
        .into_iter()
        .next()
        .unwrap_or_default();
    let mut seen = HashSet::new();
    let mut order = vec![];
    for (u, v) in path {
        if let Some(&i) = pc.um.get(&(v * g.uc + u)) {
            if seen.insert(i) {
                order.push(i);
            }
        }
    }
    let mut out: Vec<Vec<usize>> = vec![];
    let mut ch: Vec<usize> = vec![];
    for i in order {
        let mut nx = ch.clone();
        nx.push(i);
        if !ch.is_empty() && !fits(&nx) {
            out.push(std::mem::take(&mut ch));
        }
        ch.push(i);
    }
    if !ch.is_empty() {
        out.push(ch);
    }
    out.into_iter()
        .map(|c| {
            c.into_iter()
                .map(|i| (pc.list[i].u, pc.list[i].v))
                .collect()
        })
        .collect()
}

/// wallChains(): the wall's data paths, one per port: none without a processor, the hand-drawn ones in Manual mode,
/// else the automatic pattern filled up to the pixels a port drives
pub fn wall_chains(s: &Map<String, Value>, m: &Map<String, Value>) -> Vec<Vec<El>> {
    let mode = sn(m, "wmode");
    if !proc_on(s) || mode == "None" {
        return vec![];
    }
    let w = W::of(m);
    let pc = pieces(&w);
    if mode == "Manual" {
        return man_chains(m, &pc, "wman");
    }
    let t = tpp(s, &w);
    if t < 1 {
        return vec![];
    }
    if lay_on(&w) {
        let ppx = nf(s, "ppx");
        let fits = |ch: &[usize]| {
            ch.iter()
                .map(|&i| (pc.list[i].w * pc.list[i].h) as f64)
                .sum::<f64>()
                <= ppx
        };
        return lay_chains(&pc, mode, sn(m, "wcorner"), sn(m, "wdir"), &fits);
    }
    auto_chains(
        Pat {
            cols: w.cols,
            rows: w.rows,
            mode,
            corner: sn(m, "wcorner"),
            dir: sn(m, "wdir"),
            fill: sn(m, "wfill"),
            pw: false,
        },
        t,
    )
}

/// keepTiles(): drop removed tiles from the chains; for Snake / Linear, also join neighbouring chains that now fit on
/// one port or circuit, so holes in the wall do not leave half-empty ports behind
pub fn keep_tiles(w: &W, chs: Vec<Vec<El>>, t: i64, manual: bool, cont: bool) -> Vec<Vec<El>> {
    if lay_on(w) {
        return chs;
    }
    let gs = gone_set(w);
    if gs.is_empty() {
        return chs;
    }
    let f: Vec<Vec<El>> = chs
        .into_iter()
        .map(|ch| {
            ch.into_iter()
                .filter(|&(c, r)| !gs.contains(&(r * w.cols + c)))
                .collect::<Vec<_>>()
        })
        .filter(|ch| !ch.is_empty())
        .collect();
    if manual || t <= 0 {
        return f;
    }
    if cont {
        let all: Vec<El> = f.into_iter().flatten().collect();
        return all.chunks(t as usize).map(|c| c.to_vec()).collect();
    }
    let mut out: Vec<Vec<El>> = vec![];
    for ch in f {
        match out.last_mut() {
            Some(l) if (l.len() + ch.len()) as i64 <= t => l.extend(ch),
            _ => out.push(ch),
        }
    }
    out
}

/// portPlan(): the data ports of every wall of a canvas, numbered across the walls, with over-capacity flags
pub fn port_plan(s: &Map<String, Value>, walls: &[Map<String, Value>]) -> Vec<Vec<Port>> {
    let mut p = 0;
    let ppx = nf(s, "ppx");
    walls
        .iter()
        .map(|m| {
            let w = W::of(m);
            let t = tpp(s, &w);
            let pc = pieces(&w);
            let q = pc.lay || pc.nh > 0;
            keep_tiles(
                &w,
                wall_chains(s, m),
                t,
                sn(m, "wmode") == "Manual",
                sn(m, "wfill") == WFILL[2],
            )
            .into_iter()
            .filter(|ch| !ch.is_empty())
            .map(|ch| {
                let px: i64 = ch
                    .iter()
                    .map(|&e| pc.of(e).map(|x| x.w * x.h).unwrap_or(0))
                    .sum();
                p += 1;
                let over = if q {
                    px as f64 > ppx
                } else {
                    ch.len() as i64 > t
                };
                Port {
                    p,
                    tiles: ch,
                    px,
                    half: q,
                    over,
                }
            })
            .collect()
        })
        .collect()
}

/// one tile's cabinet ID (cabIds)
#[derive(Clone, Debug, PartialEq)]
pub struct Cab {
    /// port number across the canvas
    pub p: usize,
    /// processor number and its own port number
    pub s: usize,
    pub ps: usize,
    /// place on the port (1 = first)
    pub k: usize,
    /// the tile (wiring entry)
    pub e: El,
    /// the ID as printed: "1:P2:07" or "P12-07"
    pub id: String,
    pub col: i64,
    pub row: i64,
    pub half: bool,
}

/// cabIds(): every tile's cabinet ID, one list per wall in data order. Ports fill processor 1, then 2, like the
/// processor config export.
pub fn cab_ids(s: &Map<String, Value>, walls: &[Map<String, Value>]) -> Vec<Vec<Cab>> {
    let plan = if proc_on(s) {
        port_plan(s, walls)
    } else {
        walls.iter().map(|_| vec![]).collect()
    };
    let pp = (nf(s, "pports") as usize).max(1);
    let glob = tables().get("CIDFMT").get(1).and_then(|v| v.as_str()) == Some(sn(s, "cidFmt"));
    walls
        .iter()
        .zip(plan)
        .map(|(m, ports)| {
            let pc = pieces(&W::of(m));
            let mut out = vec![];
            for port in ports {
                for (k, &e) in port.tiles.iter().enumerate() {
                    let Some(q) = pc.of(e) else { continue };
                    let (sv, ps) = ((port.p - 1) / pp + 1, (port.p - 1) % pp + 1);
                    let id = if glob {
                        format!("P{}-{:02}", port.p, k + 1)
                    } else {
                        format!("{sv}:P{ps}:{:02}", k + 1)
                    };
                    let (col, row) = if pc.lay {
                        (q.u + 1, q.v + 1)
                    } else {
                        (q.c + 1, q.r + 1)
                    };
                    out.push(Cab {
                        p: port.p,
                        s: sv,
                        ps,
                        k: k + 1,
                        e,
                        id,
                        col,
                        row,
                        half: q.half,
                    });
                }
            }
            out
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pat(
        cols: i64,
        rows: i64,
        mode: &'static str,
        corner: &'static str,
        dir: &'static str,
        fill: &'static str,
    ) -> Pat<'static> {
        Pat {
            cols,
            rows,
            mode,
            corner,
            dir,
            fill,
            pw: false,
        }
    }

    #[test]
    fn snake_fewest_ports() {
        // 6 x 4 wall, 10 tiles a port: 3 ports of 2 rows... blockGrid picks the fewest chains
        let c = auto_chains(
            pat(6, 4, "Snake", "Top-left", "Horizontal", "Fewest ports"),
            10,
        );
        assert_eq!(c.iter().map(|c| c.len()).sum::<usize>(), 24);
        assert!(c.iter().all(|c| c.len() <= 10));
        assert_eq!(c[0][0], (0, 0));
    }

    #[test]
    fn continuous_path_cuts_where_full() {
        let c = auto_chains(
            pat(
                4,
                3,
                "Snake",
                "Bottom-right",
                "Vertical",
                "One continuous path",
            ),
            5,
        );
        assert_eq!(c.len(), 3);
        assert_eq!(c[0][0], (3, 2));
        assert_eq!(c[0][..4], [(3, 2), (3, 1), (3, 0), (2, 0)]);
    }

    #[test]
    fn split_evenly() {
        assert_eq!(split_n(7, 3), vec![(0, 3), (3, 2), (5, 2)]);
    }
}
