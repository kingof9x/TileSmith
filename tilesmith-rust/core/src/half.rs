//! Editing half tiles on models that also come as a half tile (layGet / laySet / unitAt / halfAct / halfDo /
//! unitDrag / halfRowState / halfRow / halfDrag and the half-tile part of goneDrag in today's app). A wall on a
//! half-tile layout keeps its pieces in `lay` ({s: split, uc / ur: unit grid when last edited, p: [[u, v, units
//! wide, units tall], ...]}).
use crate::eng::{gone_set, lay_on, lay_pieces, pieces, unit_g, UnitG, W};
use crate::project::Project;
use crate::view::TileDrag;
use serde_json::{json, Map, Value};

type L = Vec<[i64; 4]>;

fn ni(m: &Map<String, Value>, k: &str) -> i64 {
    m.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0) as i64
}

/// layDefault(): a full tile in every cell that is not removed
fn lay_default(w: &W, g: &UnitG) -> L {
    let gs = gone_set(w);
    let mut p = vec![];
    for r in 0..w.rows {
        for c in 0..w.cols {
            if !gs.contains(&(r * w.cols + c)) {
                p.push([c * g.ux, r * g.uy, g.full.0, g.full.1]);
            }
        }
    }
    p
}

/// layGet(): the wall's pieces, or full tiles when it has no layout yet
pub fn lay_get(m: &Map<String, Value>) -> L {
    let w = W::of(m);
    let Some(g) = unit_g(&w) else { return vec![] };
    if lay_on(&w) {
        lay_pieces(&w, &g)
    } else {
        lay_default(&w, &g)
    }
}

fn lay_at(l: &L, u: i64, v: i64) -> Option<usize> {
    l.iter()
        .position(|q| u >= q[0] && u < q[0] + q[2] && v >= q[1] && v < q[1] + q[3])
}

/// what a press does on a half-tile wall
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Join { u: i64, v: i64, a: i64, b: i64 },
    Fill,
    Split,
    Clear,
    Out,
    In,
}

impl Project {
    fn lay_set(&mut self, p: L) {
        let m = self.wall().clone();
        let Some(g) = unit_g(&W::of(&m)) else { return };
        let p: Vec<Value> = p.into_iter().map(|q| json!(q)).collect();
        self.wall_mut().insert(
            "lay".into(),
            json!({"s": g.sp.to_string(), "uc": g.uc, "ur": g.ur, "p": p}),
        );
    }

    /// unitAt(): the unit under wall pixel x, y and where inside it (0 to 1)
    fn unit_at(&self, x: f64, y: f64) -> Option<(i64, i64, f64, f64, UnitG)> {
        let m = self.wall();
        let w = W::of(m);
        let g = unit_g(&w)?;
        let (x, y) = if lay_on(&w) {
            let pc = pieces(&w);
            (x + pc.x0 as f64, y + pc.y0 as f64)
        } else {
            (x, y)
        };
        let (uw, uh) = (g.uw.max(1) as f64, g.uh.max(1) as f64);
        if x < 0.0 || y < 0.0 || x >= (g.uc * g.uw) as f64 || y >= (g.ur * g.uh) as f64 {
            return None;
        }
        let (u, v) = ((x / uw).floor() as i64, (y / uh).floor() as i64);
        if u >= g.uc || v >= g.ur {
            return None;
        }
        Some((u, v, x / uw - u as f64, y / uh - v as f64, g))
    }

    /// halfAct(): on the line between two half tiles: join them; on a full tile: keep the half pressed; on an empty
    /// half: put a half tile there; on a half tile: take it out
    fn half_act(&self, x: f64, y: f64) -> Option<Act> {
        let (u, v, fx, fy, g) = self.unit_at(x, y)?;
        let l = lay_get(self.wall());
        let i = lay_at(&l, u, v);
        const E: f64 = 0.22;
        let mut cand = vec![];
        if fx < E {
            cand.push((u - 1, v, true));
        }
        if fx > 1.0 - E {
            cand.push((u + 1, v, true));
        }
        if fy < E {
            cand.push((u, v - 1, false));
        }
        if fy > 1.0 - E {
            cand.push((u, v + 1, false));
        }
        let mut near = false;
        for (u2, v2, hz) in cand {
            let j = lay_at(&l, u2, v2);
            let (Some(i), Some(j)) = (i, j) else { continue };
            if i == j || l[i][2] * l[i][3] != 1 || l[j][2] * l[j][3] != 1 {
                continue;
            }
            let sp = if hz { (2, 1) } else { (1, 2) };
            near = true;
            if sp == g.full || g.side == Some(sp) {
                return Some(Act::Join {
                    u: u.min(u2),
                    v: v.min(v2),
                    a: sp.0,
                    b: sp.1,
                });
            }
        }
        if near {
            return None;
        }
        Some(match i {
            None => Act::Fill,
            Some(i) if l[i][2] * l[i][3] > 1 => Act::Split,
            _ => Act::Clear,
        })
    }

    /// halfDo(): carries out a half-tile edit at unit u, v
    fn half_do(&mut self, a: Act, u: i64, v: i64) -> bool {
        let m = self.wall().clone();
        let l = lay_get(&m);
        let i = lay_at(&l, u, v);
        let without = |l: &L, ks: &[usize]| -> L {
            l.iter()
                .enumerate()
                .filter(|(k, _)| !ks.contains(k))
                .map(|(_, q)| *q)
                .collect()
        };
        let n = match a {
            Act::Join { u, v, a, b } => {
                let (Some(x), Some(y)) = (lay_at(&l, u, v), lay_at(&l, u + a - 1, v + b - 1))
                else {
                    return false;
                };
                if x == y {
                    return false;
                }
                let mut n = without(&l, &[x, y]);
                n.push([u, v, a, b]);
                n
            }
            Act::Fill if i.is_none() => {
                let mut n = l.clone();
                n.push([u, v, 1, 1]);
                n
            }
            Act::Split => match i {
                Some(i) if l[i][2] * l[i][3] > 1 => {
                    let mut n = without(&l, &[i]);
                    n.push([u, v, 1, 1]);
                    n
                }
                _ => return false,
            },
            Act::Clear => match i {
                Some(i) if l[i][2] * l[i][3] == 1 => without(&l, &[i]),
                _ => return false,
            },
            Act::Out => match i {
                Some(i) => without(&l, &[i]),
                None => return false,
            },
            Act::In if i.is_none() => {
                let Some(g) = unit_g(&W::of(&m)) else {
                    return false;
                };
                let (cu, cv) = (u.div_euclid(g.ux) * g.ux, v.div_euclid(g.uy) * g.uy);
                let free =
                    (0..g.ux).all(|s| (0..g.uy).all(|t| lay_at(&l, cu + s, cv + t).is_none()));
                let mut n = l.clone();
                n.push(if free {
                    [cu, cv, g.full.0, g.full.1]
                } else {
                    [u, v, 1, 1]
                });
                n
            }
            _ => return false,
        };
        if n.is_empty() {
            return false;
        }
        self.lay_set(n);
        true
    }

    /// unitDrag(): the press decides the action (`first`), dragging repeats it on every unit crossed. x, y are canvas
    /// pixels.
    fn unit_drag(
        &mut self,
        d: &mut TileDrag,
        x: f64,
        y: f64,
        down: bool,
        first: &dyn Fn(&Project, f64, f64, i64, i64) -> Option<Act>,
    ) -> bool {
        let m = self.wall().clone();
        let Some(g) = unit_g(&W::of(&m)) else {
            return false;
        };
        let (x0, y0) = d.last.unwrap_or((x, y));
        let n = ((x - x0).hypot(y - y0) / (g.uw.min(g.uh).max(1) as f64 / 4.0))
            .ceil()
            .max(1.0) as usize;
        let (ox, oy) = (ni(&m, "ox") as f64, ni(&m, "oy") as f64);
        let mut how_down = down;
        let mut ch = false;
        for k in 1..=n {
            let (px, py) = (
                x0 + (x - x0) * k as f64 / n as f64 - ox,
                y0 + (y - y0) * k as f64 / n as f64 - oy,
            );
            let Some((u, v, ..)) = self.unit_at(px, py) else {
                continue;
            };
            let key = format!("{u},{v}");
            if d.tile.as_deref() == Some(&key) {
                continue;
            }
            d.tile = Some(key);
            if how_down {
                d.act = first(self, px, py, u, v);
                if let Some(Act::Join { .. }) = d.act {
                    ch |= self.half_do(d.act.unwrap(), u, v);
                    d.act = None;
                }
                how_down = false;
            }
            if let Some(a) = d.act {
                ch |= self.half_do(a, u, v);
            }
        }
        d.last = Some((x, y));
        ch
    }

    /// halfDrag(): Mark half tiles in the viewport
    pub fn half_drag(&mut self, d: &mut TileDrag, x: f64, y: f64, down: bool) -> bool {
        self.unit_drag(d, x, y, down, &|p, px, py, _, _| p.half_act(px, py))
    }

    /// goneDrag() on a half-tile layout: a press on a tile takes the whole tile out, on an empty spot puts one back
    pub fn gone_drag_lay(&mut self, d: &mut TileDrag, x: f64, y: f64, down: bool) -> bool {
        self.unit_drag(d, x, y, down, &|p, _, _, u, v| {
            Some(if lay_at(&lay_get(p.wall()), u, v).is_some() {
                Act::Out
            } else {
                Act::In
            })
        })
    }

    /// halfRowState(): for half-height models, whether the bottom or top row is already half tiles (None when the
    /// model splits the other way)
    pub fn half_row_state(&self, side: &str) -> Option<bool> {
        let m = self.wall();
        let g = unit_g(&W::of(m))?;
        if g.sp != 'h' {
            return None;
        }
        let l = lay_get(m);
        let (out, keep) = if side == "bottom" {
            (g.ur - 1, g.ur - 2)
        } else {
            (0, 1)
        };
        let cover = |v: i64| l.iter().any(|q| v >= q[1] && v < q[1] + q[3]);
        Some(!cover(out) && cover(keep))
    }

    /// halfRow(): turns the bottom or top row into half tiles, or back into full tiles
    pub fn half_row(&mut self, side: &str) {
        let Some(half) = self.half_row_state(side) else {
            return;
        };
        let m = self.wall().clone();
        let Some(g) = unit_g(&W::of(&m)) else { return };
        let l = lay_get(&m);
        let (out, keep) = if side == "bottom" {
            (g.ur - 1, g.ur - 2)
        } else {
            (0, 1)
        };
        let n: L = if !half {
            l.into_iter()
                .filter(|q| !(q[3] == 1 && q[1] == out))
                .map(|q| {
                    if q[1] <= out && out < q[1] + q[3] {
                        [
                            q[0],
                            if side == "bottom" { q[1] } else { 1 },
                            q[2],
                            q[3] - 1,
                        ]
                    } else {
                        q
                    }
                })
                .collect()
        } else {
            let mut occ = std::collections::HashSet::new();
            for q in &l {
                for i in 0..q[2] {
                    for j in 0..q[3] {
                        occ.insert((q[1] + j) * g.uc + q[0] + i);
                    }
                }
            }
            l.into_iter()
                .map(|q| {
                    if q[2] == 1 && q[3] == 1 && q[1] == keep && !occ.contains(&(out * g.uc + q[0]))
                    {
                        [q[0], keep.min(out), 1, 2]
                    } else {
                        q
                    }
                })
                .collect()
        };
        self.lay_set(n);
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn half_rows_and_marking() {
        let mut p = Project::default();
        p.set("preset", "ROE Black Quartz BQ3.9");
        p.set("cols", "3");
        p.set("rows", "2");
        assert_eq!(p.half_row_state("bottom"), Some(false));
        p.half_row("bottom");
        assert_eq!(p.half_row_state("bottom"), Some(true));
        let pc = pieces(&W::of(p.wall()));
        assert_eq!((pc.list.len(), pc.nh), (6, 3));
        p.half_row("bottom");
        assert_eq!(p.half_row_state("bottom"), Some(false));
        assert_eq!(pieces(&W::of(p.wall())).nh, 0);
        // press in the middle of the top half of the first tile: keep that half
        let (tw, th) = (p.get_f("tw"), p.get_f("th"));
        let mut d = TileDrag::default();
        assert!(p.half_drag(&mut d, tw / 2.0, th / 4.0, true));
        let pc = pieces(&W::of(p.wall()));
        assert_eq!((pc.list.len(), pc.nh), (6, 1));
        // press on the empty bottom half: a half tile goes there
        let mut d = TileDrag::default();
        assert!(p.half_drag(&mut d, tw / 2.0, th * 0.75, true));
        let pc = pieces(&W::of(p.wall()));
        assert_eq!((pc.list.len(), pc.nh), (7, 2));
        // press on the line between those two halves: join them again
        let mut d = TileDrag::default();
        assert!(p.half_drag(&mut d, tw / 2.0, th / 2.0 - 1.0, true));
        assert_eq!(pieces(&W::of(p.wall())).nh, 0);
        // remove a tile on the layout, then put it back
        let mut d = TileDrag::default();
        assert!(p.gone_drag_lay(&mut d, tw * 1.5, th * 0.5, true));
        assert_eq!(pieces(&W::of(p.wall())).list.len(), 5);
        let mut d = TileDrag::default();
        assert!(p.gone_drag_lay(&mut d, tw * 1.5, th * 0.5, true));
        assert_eq!(pieces(&W::of(p.wall())).list.len(), 6);
    }
}
